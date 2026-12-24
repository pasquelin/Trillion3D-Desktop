//! A work off the loop that answers it once: the one way the editor starts one, so that the loop
//! always learns its end, an answer or a panic that gave none. It is a task of the scheduler of the
//! host.

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, Weak};

use t3dd_base::sync::MutexThroughPoison as _;
use t3dd_command::{JobPriority, JobStep};
use t3dd_tasks::{JobTraits, SteppedJob, TaskContext, TaskOpener};

/// Wakes the loop with `wake` as it is dropped: at the end of the body of a thread, a panic
/// included.
struct WakeAtEnd<W: FnMut()>(W);

impl<W: FnMut()> Drop for WakeAtEnd<W> {
    fn drop(&mut self) {
        (self.0)();
    }
}

thread_local! {
    /// What opens the tasks of the scheduler of the host, on the thread of the loop, which alone
    /// starts works: none without a host.
    static TASKS: RefCell<Option<TaskOpener>> = const { RefCell::new(None) };
    /// Held by the last task started, until the scheduler lets go of it.
    static LAST: RefCell<Weak<()>> = const { RefCell::new(Weak::new()) };
}

/// The works the calling thread starts from now on are tasks of the scheduler `tasks` opens.
pub(crate) fn run_on(tasks: TaskOpener) {
    TASKS.set(Some(tasks));
}

/// The host stops: the works the calling thread starts from now on run on threads of their own,
/// until another host gives its tasks ([`run_on`]).
pub(crate) fn run_apart() {
    TASKS.set(None);
}

/// Gives `act` what opens the tasks of the scheduler of the host, on the thread of the loop; none
/// without a host.
pub(crate) fn with_tasks<R>(act: impl FnOnce(Option<&TaskOpener>) -> R) -> R {
    TASKS.with_borrow(|tasks| act(tasks.as_ref()))
}

/// A work that answers once. Dropped before it ran (the scheduler stops), it wakes the loop too,
/// once its way is gone: its fields are dropped in their order.
struct Work<T, F, W: FnMut()> {
    name: &'static str,
    /// Its body and the way of its answer, taken as it runs.
    body: Option<(F, Sender<T>)>,
    _woken: WakeAtEnd<W>,
}

impl<T, F: FnOnce() -> T, W: FnMut()> Work<T, F, W> {
    fn run(&mut self) {
        if let Some((work, answer)) = self.body.take() {
            let _ = answer.send(work());
        }
    }
}

/// The work as a job of one step. It is held apart, so that a refusal of the scheduler gives it
/// back.
struct Task<T, F, W: FnMut()> {
    name: &'static str,
    held: Arc<Mutex<Option<Work<T, F, W>>>>,
    /// Read by [`LAST`] alone.
    _under_way: Arc<()>,
}

impl<T, F, W> SteppedJob for Task<T, F, W>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    W: FnMut() + Send + 'static,
{
    fn step(&mut self, _: &TaskContext<'_>) -> JobStep {
        // The lock let go first: a work that panics leaves it whole.
        let work = self.held.locked().take();
        if let Some(mut work) = work {
            work.run();
        }
        JobStep::Done
    }

    fn name(&self) -> &'static str {
        self.name
    }
}

/// Fixed (structure): how the scheduler takes a work of the editor: a person waits for it; it reads
/// the disk or computes in one piece, so the workers of service alone take it, never one of the
/// images.
const TRAITS: JobTraits = JobTraits {
    priority: JobPriority::Interactive,
    blocking: true,
    indivisible: true,
    preparation: false,
};

/// Starts the work `name`, which answers once with what `work` gives, then wakes the loop with
/// `wake`; a panic of `work`, or a scheduler that stops before it, wakes it too, and its end is then
/// read ([`answer_of`]). A task of the scheduler of the host; without a host, when the scheduler
/// refuses it (no worker of service, its table full), or while the task before still works, a thread
/// of that name, never joined: its answer is the last thing it does but the wake. One task at once:
/// the scheduler plays few that block, one on a small machine, and a disk that does not answer would
/// hold the opening of a scene.
pub(crate) fn start<T: Send + 'static>(
    name: &'static str,
    wake: impl FnMut() + Send + 'static,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<Receiver<T>> {
    let (answer, answered) = channel();
    let work = Work {
        name,
        body: Some((work, answer)),
        _woken: WakeAtEnd(wake),
    };
    let free = LAST.with_borrow(|last| last.strong_count() == 0);
    let tasks = TASKS.with_borrow(Clone::clone).filter(|_| free);
    let Some(tasks) = tasks else {
        return on_a_thread(work).map(|()| answered);
    };
    let held = Arc::new(Mutex::new(Some(work)));
    let under_way = Arc::new(());
    LAST.set(Arc::downgrade(&under_way));
    let task = Task {
        name,
        held: Arc::clone(&held),
        _under_way: under_way,
    };
    if tasks.spawn_job(Box::new(task), TRAITS).is_err() {
        let refused = held.locked().take();
        if let Some(work) = refused {
            on_a_thread(work)?;
        }
    }
    Ok(answered)
}

/// Runs `work` on a thread of its own.
fn on_a_thread<T, F, W>(mut work: Work<T, F, W>) -> std::io::Result<()>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    W: FnMut() + Send + 'static,
{
    std::thread::Builder::new()
        .name(work.name.to_owned())
        .spawn(move || work.run())
        .map(drop)
}

/// What came of a thread that answers on `answered`: its answer; `Err` when it ended without one
/// (a panic), the way gone; none while it works.
pub(crate) fn answer_of<T>(answered: &Receiver<T>) -> Option<Result<T, ()>> {
    match answered.try_recv() {
        Ok(answer) => Some(Ok(answer)),
        Err(TryRecvError::Disconnected) => Some(Err(())),
        Err(TryRecvError::Empty) => None,
    }
}

/// What came of the thread waited for in `slot` ([`answer_of`]), with what `slot` holds besides:
/// `slot` then emptied, an end without an answer too, so that the next thread can be started.
pub(crate) fn taken<T, U>(slot: &mut Option<(Receiver<T>, U)>) -> Option<(Result<T, ()>, U)> {
    let answer = answer_of(&slot.as_ref()?.0)?;
    slot.take().map(|(_, held)| (answer, held))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_host::{EDITOR_PROGRAM, HostStart, HostWake, arguments};
    use crate::test_kit::{host_turn, until};

    /// A thread that panics before its answer, as the reader of a project or the maker of a world
    /// may, wakes the loop once its way is gone: its end is read at that wake, and the slot is
    /// free for the next. Faults caught: no wake on a panic, or a wake before the way is let go,
    /// and a slot held for ever.
    #[test]
    fn a_thread_that_panics_before_its_answer_wakes_the_loop_with_its_end() {
        let limit = t3dd_base::test_support::TEST_WAIT_LIMIT;
        let (woken, wakes) = channel();
        let wake = move || {
            let _ = woken.send(());
        };
        let started = start("answering-test", wake, || -> u32 {
            panic!("the thread of the test panics before its answer");
        });
        let Ok(answered) = started else {
            panic!("the thread of the test starts");
        };
        let mut slot = Some((answered, "the launch"));
        assert!(wakes.recv_timeout(limit).is_ok(), "the loop is woken");
        assert_eq!(taken(&mut slot), Some((Err(()), "the launch")));
        assert!(slot.is_none(), "the next ask finds the slot free");
    }

    /// A thread at work leaves its slot held; its answer, once given, is there at the wake and
    /// empties the slot. Fault caught: a wake before the answer, never read.
    #[test]
    fn an_answer_is_read_at_the_wake_of_its_thread() {
        let limit = t3dd_base::test_support::TEST_WAIT_LIMIT;
        let (woken, wakes) = channel();
        let (go, gone) = channel::<()>();
        let wake = move || {
            let _ = woken.send(());
        };
        let started = start("answering-test", wake, move || {
            let _ = gone.recv();
            7_u32
        });
        let Ok(answered) = started else {
            panic!("the thread of the test starts");
        };
        let mut slot = Some((answered, ()));
        assert_eq!(taken(&mut slot), None, "a thread at work");
        assert!(slot.is_some());
        assert!(go.send(()).is_ok());
        assert!(wakes.recv_timeout(limit).is_ok(), "the loop is woken");
        assert_eq!(taken(&mut slot), Some((Ok(7), ())));
        assert!(slot.is_none());
    }

    /// With a host, a work is a task of its scheduler, no thread made; one the scheduler lets go of
    /// before it ran, or refuses once stopped, still tells the loop. Faults posed: the work started
    /// on a thread of its own → its name; a work dropped with no wake → the loop waits for ever.
    #[test]
    fn a_work_is_a_task_of_the_scheduler_of_the_host() {
        let limit = t3dd_base::test_support::TEST_WAIT_LIMIT;
        // The join gives this thread the scheduler of the host.
        let mut turn = host_turn();
        let folder = turn.alone();
        let started = HostStart::begin(
            arguments(&folder.project(), &[], &folder.facts()),
            (limit, limit),
            &crate::engine_settings::FOLLOWED,
            (HostWake::new(), EDITOR_PROGRAM),
        );
        let (link, served) = started
            .join(limit)
            .unwrap_or_else(|absent| panic!("the host starts: {}", absent.why));
        let named = || {
            std::thread::current()
                .name()
                .is_some_and(|name| name == "answering-test")
        };
        let given = |answered: std::io::Result<Receiver<bool>>| {
            answered
                .unwrap_or_else(|error| panic!("started: {error}"))
                .recv_timeout(limit)
        };
        let (woken, wakes) = channel();
        let wake = move || {
            let _ = woken.send(());
        };
        let on_its_thread = given(start("answering-test", wake.clone(), named));
        assert_eq!(on_its_thread, Ok(false), "a worker runs it");
        assert!(wakes.recv_timeout(limit).is_ok(), "the loop is woken");
        // A task that waits (a disk that does not answer) holds none of the works after it.
        let let_go = until(|| LAST.with_borrow(|last| last.strong_count() == 0));
        assert!(let_go, "the scheduler lets go of a task done");
        let (go, gone) = channel::<()>();
        let slow = start("answering-test", wake.clone(), move || {
            let _ = gone.recv();
            named()
        });
        let on_its_thread = given(start("answering-test", wake.clone(), named));
        assert_eq!(on_its_thread, Ok(true), "a thread beside the task");
        assert!(go.send(()).is_ok());
        assert_eq!(given(slow), Ok(false), "a worker ran the slow one");
        for _ in 0..2 {
            assert!(wakes.recv_timeout(limit).is_ok(), "the loop is woken");
        }
        drop(served);
        assert!(link.stop_within(limit), "the host ends");
        let on_its_thread = given(start("answering-test", wake, named));
        assert_eq!(on_its_thread, Ok(true), "a thread, the scheduler gone");
        assert!(wakes.recv_timeout(limit).is_ok(), "the loop is woken");
    }
}
