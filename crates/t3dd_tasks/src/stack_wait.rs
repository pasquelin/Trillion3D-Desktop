//! The stacks of panics the pump could not write, and who wakes the host for them
//! (docs/design/ordonnanceur.md amendment 25 point 15).
//!
//! The pump (`TaskEvents::observe`) leaves a stack when an image is in flight, when a thread is
//! inside the hook of panics, or when an installation holds a body. Under
//! `task.panic.on_system = stop`, it then marks that stacks wait (under `suspend` they wait for
//! its next pass: no wake, so that a task that panics at each pass never keeps the host up). From
//! that mark on, what holds them is watched, and its end wakes the host, whose next service point
//! writes them: nothing polls, and a host at rest stays at rest until then.
//!
//! Nothing is added to the path of an image. The close of a run and the turn of a worker each
//! read one word already; a bit of that word, raised only while stacks wait, asks them to look.
//! An attached thread reads its own at the entry of its waits and pumps, with the request of
//! priming, and once more after the tasks it ran there.
//!
//! Every watch follows one order: the mark (or the bit) written, a sequentially consistent
//! barrier, then what holds the stacks read again. Its end writes first, then reads the mark: one
//! of the two sees the other, so no end is missed.

use core::sync::atomic::{AtomicBool, Ordering, fence};
use std::sync::{Mutex, Weak};
use std::thread::Thread;

use t3dd_base::sync::MutexThroughPoison;

use crate::diagnostics::{HostWake, panic_in_the_hook};
use crate::participant::{Poster, Route, Shared, ask_stacks, post_ref, serves_frame};
use crate::queue::{Band, TaskRef, Token};

/// What holds the stacks of an image: one holder at a time, the next one found by the look the
/// end of this one makes.
enum ImageHolder {
    /// A run of a frame band is open.
    Run,
    /// The participant of this place runs a task of a frame band.
    Running(usize),
    /// A task of a frame band waits in a queue.
    Queued,
}

/// What an image in flight holds the stacks by. The queues before the participants: a task taken
/// between the two reads is seen at the one that runs it.
fn image_holder(shared: &Shared) -> Option<ImageHolder> {
    if shared.runs_open.load(Ordering::SeqCst) > 0 {
        return Some(ImageHolder::Run);
    }
    if shared.frame_queued() {
        return Some(ImageHolder::Queued);
    }
    (0..shared.slots.len())
        .find(|place| runs_frame(shared, *place))
        .map(ImageHolder::Running)
}

/// Whether the participant of `place` runs a task of a frame band.
fn runs_frame(shared: &Shared, place: usize) -> bool {
    shared.slots.get(place).is_some_and(|slot| {
        slot.state
            .running_band(Ordering::SeqCst)
            .is_some_and(Band::is_frame)
    })
}

/// Whether the pump may resolve one more stack now: no image nor run of a frame band in flight,
/// and no thread inside the hook of panics, which takes the same lock.
pub(crate) fn stacks_may_resolve(shared: &Shared) -> bool {
    image_holder(shared).is_none() && !panic_in_the_hook()
}

/// Looks whether the stacks that wait may be written now: the host woken when they may; else what
/// holds them watched, its end looking again. Nothing when no stack waits. Off every image: after
/// a refusal of the pump, and at the ends it watches.
pub(crate) fn look(shared: &Shared) {
    while shared.signals.stacks_wait() {
        let watched = match image_holder(shared) {
            Some(ImageHolder::Run) => Some(crate::preparation::stacks_at_run_end(shared)),
            Some(ImageHolder::Running(place)) => Some(ask_place(shared, place)),
            Some(ImageHolder::Queued) => watch_queues(shared),
            None if panic_in_the_hook() => shared
                .preparation
                .this()
                .map(|this| wait_for_the_hook(Looker::Pump(this))),
            None => {
                if shared.signals.take_stacks_wait() {
                    shared.signals.wake_host(HostWake::StacksFreed);
                }
                return;
            }
        };
        match watched {
            Some(true) => return,
            // What held them ended meanwhile: another look.
            Some(false) => {}
            // Nobody to ask: the mark down, the host left asleep — woken, it would find them
            // held still, and turn for nothing. Its next service point watches again.
            None => {
                let _waited = shared.signals.take_stacks_wait();
                return;
            }
        }
    }
}

/// The look posted in a queue, played by the participant of `place`: it looks once this task
/// ended, its own mark down, which would hold the stacks still.
pub(crate) fn look_at_end_of(shared: &Shared, place: usize) {
    shared.signals.look_left_the_queue();
    ask_stacks(&shared.slots[place].state);
}

/// Asks the participant of `place`, seen at a task of a frame band, to look: a worker as that
/// task ends, an attached thread as its pump or its wait ends, or before it sleeps.
/// Whether the task still runs, so that the request is read after it. No queue is needed: none
/// can be full.
fn ask_place(shared: &Shared, place: usize) -> bool {
    ask_stacks(&shared.slots[place].state);
    fence(Ordering::SeqCst);
    runs_frame(shared, place)
}

/// Watches the tasks of a frame band that wait out of an image: a look posted behind them, one at
/// most — two would each find the other in the queue, and post again without end. Their
/// shelf full, those who serve it are asked instead: each looks after a task it took from it, and
/// the shelf has room by then. Whether a watch is in place; `None` when nobody serves the frame.
fn watch_queues(shared: &Shared) -> Option<bool> {
    if shared.signals.mark_look_posted() {
        return Some(true);
    }
    let look = TaskRef::token(Token::StacksLook);
    if post_ref(shared, look, Band::Frame, Poster::Outside, true) == Route::Queued {
        return Some(true);
    }
    shared.signals.look_left_the_queue();
    let mut asked = false;
    for place in 0..shared.slots.len() {
        if serves_frame(shared, place) {
            ask_stacks(&shared.slots[place].state);
            asked = true;
        }
    }
    fence(Ordering::SeqCst);
    asked.then(|| shared.frame_queued())
}

/// Who looks when the last thread inside the hook of panics leaves it.
enum Looker {
    /// The scheduler whose stacks wait.
    Pump(Weak<Shared>),
    /// The thread of a stop that waits to write the last ones.
    Stop(Thread),
}

/// The lookers of the process: the hook is one for every scheduler.
static LOOKERS: Mutex<Vec<Looker>> = Mutex::new(Vec::new());

/// Whether a looker waits: one load at the end of the hook when none does.
static LOOKERS_WAIT: AtomicBool = AtomicBool::new(false);

/// Keeps `looker` until the last thread inside the hook leaves it: whether one is still inside.
fn wait_for_the_hook(looker: Looker) -> bool {
    {
        let mut lookers = LOOKERS.locked();
        let known = lookers.iter().any(|held| match (held, &looker) {
            (Looker::Pump(held), Looker::Pump(new)) => held.ptr_eq(new),
            (Looker::Stop(held), Looker::Stop(new)) => held.id() == new.id(),
            _ => false,
        });
        if !known {
            lookers.push(looker);
        }
        LOOKERS_WAIT.store(true, Ordering::SeqCst);
    }
    panic_in_the_hook()
}

/// A thread left the hook of panics, its count lowered: the last one out tells the lookers.
/// After a panic only.
pub(crate) fn left_the_hook() {
    if !LOOKERS_WAIT.load(Ordering::SeqCst) || panic_in_the_hook() {
        return;
    }
    let lookers = {
        let mut lookers = LOOKERS.locked();
        LOOKERS_WAIT.store(false, Ordering::SeqCst);
        core::mem::take(&mut *lookers)
    };
    for looker in lookers {
        match looker {
            Looker::Pump(shared) => {
                if let Some(shared) = shared.upgrade() {
                    look(&shared);
                }
            }
            Looker::Stop(thread) => thread.unpark(),
        }
    }
}

/// Parks this thread until no thread is inside the hook of panics, at most `limit`.
pub(crate) fn wait_out_the_hook(limit: core::time::Duration) {
    if wait_for_the_hook(Looker::Stop(std::thread::current())) {
        std::thread::park_timeout(limit);
    }
}

/// The hold of a body by an installation, let go as it falls: the pump that found the body held
/// is told. Declared before the hold, so that it falls after it. Off the frame.
pub(crate) struct BodyLetGo<'a>(pub(crate) &'a Shared);

impl Drop for BodyLetGo<'_> {
    fn drop(&mut self) {
        // The hold let go, then the mark read: a barrier between.
        fence(Ordering::SeqCst);
        look(self.0);
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    use t3dd_base::NanoDuration;
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_until};
    use t3dd_command::Registry;
    use t3dd_command::test_support::test_registry;
    use t3dd_topology::CpuTopology;
    use t3dd_topology::test_support::TEST_CORES;

    use super::{BodyLetGo, LOOKERS, Looker};
    use crate::commands::{TASK_SET, TaskEvents};
    use crate::diagnostics::{HostWake, PanicInTheHook, WorkerStack};
    use crate::fixed::TaskTraits;
    use crate::graph::{GraphSpec, NodeKind, NodeSpec, PanicPolicy};
    use crate::participant::{
        AttachedRole, AttachedThread, Count, Family, Inboxed, Scheduler, SchedulerConfig,
        push_to_inbox, until,
    };
    use crate::queue::{Band, TaskRef, Token};
    use crate::test_support::{AlwaysPanics, installed, reserved_slot};
    use crate::threads::{CoreOccupancy, NativeThreads};

    /// Fixed (test): the places of a queue a test fills.
    const FEW_SLOTS: u32 = 64;

    /// A scheduler, its pump, and the wakes of its host for the stacks.
    struct Pumped {
        scheduler: Arc<Scheduler>,
        registry: Registry,
        events: TaskEvents,
        wakes: Arc<AtomicUsize>,
    }

    impl Pumped {
        /// On `frame` workers of frame.
        fn new(frame: u32) -> Self {
            Self::with(&SchedulerConfig::for_tests(frame, 0))
        }

        /// On the configuration `config`, a panic stopping the engine: the rule under which the
        /// host is woken for the stacks.
        fn with(config: &SchedulerConfig) -> Self {
            let mut config = *config;
            config.graph.panic_on_system = PanicPolicy::Stop;
            Self::under(&config)
        }

        /// On the configuration `config`, its rule of panics kept.
        fn under(config: &SchedulerConfig) -> Self {
            let started = CpuTopology::given_one_level(TEST_CORES)
                .map_err(|error| error.to_string())
                .and_then(|topology| {
                    Scheduler::start_with(config, &topology, Box::new(NativeThreads))
                        .map_err(|error| error.to_string())
                });
            let scheduler = match started {
                Ok(scheduler) => Arc::new(scheduler),
                Err(error) => panic!("the scheduler starts: {error}"),
            };
            let registry = test_registry(&[&TASK_SET], Vec::new())
                .unwrap_or_else(|error| panic!("the registry: {error}"));
            let events = TaskEvents::new(&registry, &scheduler);
            let wakes = Arc::new(AtomicUsize::new(0));
            let told = Arc::clone(&wakes);
            assert!(scheduler.set_host_waker(Box::new(move |why| {
                if why == HostWake::StacksFreed {
                    told.fetch_add(1, Ordering::SeqCst);
                }
            })));
            Self {
                scheduler,
                registry,
                events,
                wakes,
            }
        }

        /// A stack of a panic of a worker, kept for the pump.
        fn keep_one(&self) {
            self.scheduler
                .shared
                .signals
                .keep_worker_stack(WorkerStack {
                    place: 0,
                    family: Some(Family::Frame),
                    stack: std::backtrace::Backtrace::force_capture(),
                });
        }

        /// A service point: the stacks of the workers left.
        fn pass(&mut self) -> usize {
            self.events.observe(&self.registry, &self.scheduler);
            self.scheduler.shared.signals.worker_stacks_left()
        }

        /// Service points while the stack is held wake nobody, however many come.
        fn held(&mut self) {
            for _ in 0..3 {
                assert_eq!(self.pass(), 1, "written while it is held");
            }
            assert_eq!(self.wakes.load(Ordering::SeqCst), 0, "woken while held");
        }

        /// What held the stack ended: the host is woken, and its service point writes it.
        fn freed(&mut self) {
            let wakes = Arc::clone(&self.wakes);
            assert!(
                until(|| wakes.load(Ordering::SeqCst) > 0),
                "nobody wakes the host for the stack"
            );
            // Another test of the program may be inside the hook of panics at this moment: its
            // end then wakes the host again.
            assert!(until(|| self.pass() == 0), "the stack is not written");
        }

        /// This thread attached as a participant.
        fn attached(&self) -> AttachedThread {
            match self
                .scheduler
                .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
            {
                Ok(me) => me,
                Err(error) => panic!("attached: {error}"),
            }
        }
    }

    /// The close of the last run wakes the host, the closes before it do not.
    #[test]
    fn the_close_of_the_last_run_wakes_the_host() {
        let mut pumped = Pumped::new(0);
        pumped.keep_one();
        pumped.scheduler.open_frame_run();
        pumped.scheduler.open_frame_run();
        pumped.held();
        pumped.scheduler.close_frame_run();
        pumped.held();
        pumped.scheduler.close_frame_run();
        pumped.freed();
    }

    /// Under `suspend`, a task of the host that panics at each of its passes, its image still
    /// there at the look of the pump, never wakes the host: it stays at rest, and its next pass
    /// writes the stacks. Fault posed: the stacks watched under every rule → woken at each pass.
    #[test]
    fn a_task_that_panics_at_each_pass_leaves_the_host_at_rest() {
        let mut config = SchedulerConfig::for_tests(1, 0);
        config.graph.panic_on_system = PanicPolicy::Suspend;
        config.graph.capture_backtrace = true;
        // Each panic told, and its stack kept.
        config.overflow_report_interval = NanoDuration(0);
        let mut pumped = Pumped::under(&config);
        let scheduler = Arc::clone(&pumped.scheduler);
        let signals = &scheduler.shared.signals;
        for _ in 0..3 {
            let kept = signals.stacks_kept();
            scheduler.open_frame_run();
            let posted = scheduler.spawn_boxed(
                Band::Frame,
                TaskTraits::default(),
                Box::new(|_ctx| panic!("a task of the test panics at each pass")),
            );
            assert!(posted.is_ok(), "posted");
            assert!(until(|| signals.stacks_kept() > kept), "its stack is kept");
            assert_eq!(pumped.pass(), 1, "written while the image runs");
            // Read here, not by the wake alone: another test inside the hook would delay it.
            assert!(!signals.stacks_wait(), "the stacks are watched");
            scheduler.close_frame_run();
            assert!(until(|| !scheduler.shared.frame_in_flight()), "it ends");
            assert_eq!(pumped.wakes.load(Ordering::SeqCst), 0, "the host is woken");
        }
        assert!(until(|| pumped.pass() == 0), "the stack is not written");
    }

    /// Two looks asked while a task waits in a queue — the pump's, then an installation's — post
    /// one task: the queue ends empty. Fault posed: each posts its own → each finds the other in
    /// the queue and posts again, without end.
    #[test]
    fn two_looks_never_post_each_other_again() {
        let mut pumped = Pumped::new(0);
        let mut me = pumped.attached();
        let posted =
            pumped
                .scheduler
                .spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_ctx| {}));
        assert!(posted.is_ok(), "posted");
        pumped.keep_one();
        pumped.held();
        drop(BodyLetGo(&pumped.scheduler.shared));
        let ends =
            (0..FEW_SLOTS).any(|_| matches!(me.pump(NanoDuration(0)), Ok(report) if report.idle));
        assert!(ends, "the looks post each other again without end");
        pumped.freed();
    }

    /// The stack written before the end of what was watched: that end wakes nobody. Fault posed:
    /// the mark left up by the pass that writes → the host woken for nothing.
    #[test]
    fn a_stack_already_written_wakes_nobody() {
        let mut pumped = Pumped::new(0);
        pumped.keep_one();
        let scheduler = Arc::clone(&pumped.scheduler);
        scheduler.open_frame_run();
        pumped.held();
        // The run closed, its look not made yet: another pass comes first.
        scheduler.shared.runs_open.fetch_sub(1, Ordering::SeqCst);
        assert!(until(|| pumped.pass() == 0), "the stack is not written");
        crate::preparation::at_run_end(&scheduler.shared);
        assert_eq!(pumped.wakes.load(Ordering::SeqCst), 0, "woken for nothing");
    }

    /// The attached thread that waits for the very task that holds the stack: it looks as its
    /// wait ends, and does not pump again. Fault posed: no look at the end of a wait → nobody
    /// wakes the host.
    #[test]
    fn the_end_of_a_wait_wakes_the_host() {
        let pumped = Pumped::new(0);
        let mut me = pumped.attached();
        let scheduler = Arc::clone(&pumped.scheduler);
        let pumped = Arc::new(std::sync::Mutex::new(pumped));
        let inside = Arc::clone(&pumped);
        let posted = scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_ctx| {
                let mut pumped = inside.locked();
                pumped.keep_one();
                pumped.held();
            }),
        );
        let Ok(handle) = posted else {
            panic!("posted");
        };
        assert!(me.wait_task(handle).is_ok(), "waited");
        pumped.locked().freed();
    }

    /// The last thread inside the hook of panics wakes the host as it leaves.
    #[test]
    fn the_end_of_the_hook_wakes_the_host() {
        let mut pumped = Pumped::new(0);
        pumped.keep_one();
        let panicking = PanicInTheHook::enter();
        pumped.held();
        drop(panicking);
        pumped.freed();
    }

    /// A worker at a task of a frame band, out of any run, looks as that task ends.
    #[test]
    fn the_end_of_the_task_of_a_worker_wakes_the_host() {
        let mut pumped = Pumped::new(1);
        let (inside, release) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let (entered, let_go) = (Arc::clone(&inside), Arc::clone(&release));
        let released = Lift::releasing(&release);
        let posted = pumped.scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_ctx| {
                entered.store(true, Ordering::SeqCst);
                held_until(&let_go);
            }),
        );
        assert!(posted.is_ok(), "posted");
        assert!(until(|| inside.load(Ordering::SeqCst)), "the task runs");
        pumped.keep_one();
        pumped.held();
        drop(released);
        pumped.freed();
    }

    /// A task of a frame band that waits in a queue, then runs on the attached thread, out of any
    /// run: the task posted behind it looks once it ended.
    #[test]
    fn the_end_of_a_queued_task_wakes_the_host() {
        let mut pumped = Pumped::new(0);
        let mut me = pumped.attached();
        let posted =
            pumped
                .scheduler
                .spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_ctx| {}));
        assert!(posted.is_ok(), "posted");
        pumped.keep_one();
        pumped.held();
        assert!(me.pump(NanoDuration(u64::MAX)).is_ok());
        pumped.freed();
    }

    /// The shelf of the frame full, no room for the look: nobody wakes the host while it is full,
    /// however many service points come; the thread that empties it does. Fault posed: the host
    /// woken when no look can be posted → « woken while held », the host turning for nothing.
    #[test]
    fn a_full_shelf_wakes_the_host_once_emptied() {
        let mut pumped = Pumped::with(&SchedulerConfig {
            global_queue_slots: Count::Set(FEW_SLOTS),
            ..SchedulerConfig::for_tests(0, 0)
        });
        let mut me = pumped.attached();
        let mut posted = 0;
        while pumped
            .scheduler
            .spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_ctx| {}))
            .is_ok()
        {
            posted += 1;
        }
        assert!(posted > 0, "the shelf takes tasks");
        pumped.keep_one();
        pumped.held();
        assert!(me.pump(NanoDuration(u64::MAX)).is_ok());
        pumped.freed();
    }

    /// The shelf of the frame full and nobody to empty it: nobody wakes the host, and the next
    /// service point after the shelf was emptied writes the stack.
    #[test]
    fn a_full_shelf_nobody_serves_leaves_the_host_asleep() {
        let mut pumped = Pumped::with(&SchedulerConfig {
            global_queue_slots: Count::Set(FEW_SLOTS),
            ..SchedulerConfig::for_tests(0, 0)
        });
        while pumped
            .scheduler
            .spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_ctx| {}))
            .is_ok()
        {}
        pumped.keep_one();
        pumped.held();
        let mut me = pumped.attached();
        assert!(me.pump(NanoDuration(u64::MAX)).is_ok());
        assert!(until(|| pumped.pass() == 0), "the stack is not written");
    }

    /// The attached thread at a task of a frame band: it looks once it has nothing more to do.
    #[test]
    fn the_end_of_the_task_of_an_attached_thread_wakes_the_host() {
        attached_at_a_task(false, NanoDuration(u64::MAX));
    }

    /// The same, its inbox full: it needs no room there.
    #[test]
    fn a_full_inbox_wakes_the_host_once_emptied() {
        attached_at_a_task(true, NanoDuration(u64::MAX));
    }

    /// The same, the thread leaving before it looked: it looks as it leaves.
    #[test]
    fn a_thread_that_leaves_wakes_the_host() {
        attached_at_a_task(false, NanoDuration(0));
    }

    /// The stack held by a task of a frame band on the attached thread, its inbox full when
    /// `full`, which pumps for `budget`, then leaves: the host woken then, not before.
    fn attached_at_a_task(full: bool, budget: NanoDuration) {
        let pumped = Pumped::with(&SchedulerConfig {
            attached_inbox_slots: FEW_SLOTS,
            ..SchedulerConfig::for_tests(0, 0)
        });
        let mut me = pumped.attached();
        let Some(id) = me.id() else {
            panic!("the thread has a place");
        };
        let scheduler = Arc::clone(&pumped.scheduler);
        let shared = std::sync::Mutex::new(Some(pumped));
        let shared = Arc::new(shared);
        let inside = Arc::clone(&shared);
        let posted = scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_ctx| {
                let mut pumped = inside.locked();
                if let Some(pumped) = pumped.as_mut() {
                    let shared = &pumped.scheduler.shared;
                    let task = TaskRef::token(Token::Retire).to_bits();
                    while full
                        && push_to_inbox(shared, id.participant().0, None, task, Band::Service)
                            == Inboxed::Pushed
                    {}
                    pumped.keep_one();
                    pumped.held();
                }
            }),
        );
        assert!(posted.is_ok(), "posted");
        assert!(me.pump(budget).is_ok());
        drop(me);
        let Some(mut pumped) = shared.locked().take() else {
            panic!("the pump is given back");
        };
        pumped.freed();
    }

    /// An installation that holds a body wakes the host as it lets the body go.
    #[test]
    fn the_end_of_an_installation_wakes_the_host() {
        let mut pumped = Pumped::new(0);
        let slot = reserved_slot(&pumped.scheduler);
        let node = NodeSpec::new(
            "held",
            t3dd_base::test_support::TEST_MODULE,
            NodeKind::Parallel(Box::new(AlwaysPanics)),
        );
        installed(&pumped.scheduler, slot, GraphSpec::new("test", vec![node]));
        let scheduler = Arc::clone(&pumped.scheduler);
        let shared = &scheduler.shared;
        let Some(state) = shared.graphs.slot(slot.index) else {
            panic!("the slot is made");
        };
        let told = BodyLetGo(shared);
        let body = state.body.borrow_mut();
        shared.signals.stack_kept();
        for _ in 0..3 {
            pumped.pass();
        }
        assert_eq!(pumped.wakes.load(Ordering::SeqCst), 0, "woken while held");
        drop(body);
        drop(told);
        pumped.freed();
    }

    /// The last stacks of a stop: a thread stuck inside the hook holds them the limit at most,
    /// the stack then counted as left; the thread gone, they are written.
    #[test]
    fn a_thread_stuck_in_the_hook_never_holds_the_stop() {
        let pumped = Pumped::new(0);
        pumped.scheduler.stop_here();
        pumped.keep_one();
        let panicking = PanicInTheHook::enter();
        assert_eq!(pumped.scheduler.write_last_stacks(NanoDuration(1)), 1);
        let limit = NanoDuration(u64::try_from(TEST_WAIT_LIMIT.as_nanos()).unwrap_or(u64::MAX));
        std::thread::scope(|scope| {
            let stopping = scope.spawn(|| pumped.scheduler.write_last_stacks(limit));
            // The thread leaves the hook only once the stop waits for it.
            let waits = || {
                let lookers = LOOKERS.locked();
                lookers.iter().any(|looker| {
                    matches!(looker, Looker::Stop(held) if held.id() == stopping.thread().id())
                })
            };
            assert!(until(|| waits() || stopping.is_finished()), "it never ends");
            drop(panicking);
            assert!(matches!(stopping.join(), Ok(0)), "the stack is not written");
        });
        assert_eq!(pumped.scheduler.shared.signals.worker_stacks_left(), 0);
    }
}
