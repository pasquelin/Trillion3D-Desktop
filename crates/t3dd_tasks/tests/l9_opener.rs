//! What the opener opens for a module, and closes after its stop (docs/design/ordonnanceur.md
//! §3.11, §3.12, §4): the timers of the module disarmed, its threads never asked to stop
//! asked, a watch of those asked before; nothing of another module touched; a watch reads the
//! thread of its handle, and a stop asked for a thread that ended never reaches the one that
//! takes its place.

mod l4_common;
mod poll;

use std::sync::mpsc;

use l4_common::{one_level, until, within, workers};
use t3dd_base::{ModuleName, Nanos};
use t3dd_tasks::{
    CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread, OwnedReport,
    Scheduler, TaskContext, TaskError, TaskKind, TaskOpener, TaskPayload, ThreadKind, TimerHandle,
    TimerSpec,
};

/// How far after the test a timer of the test is due: an hour, in nanoseconds.
const FAR_AHEAD_NS: u64 = 3_600_000_000_000;

fn never(_ctx: &TaskContext<'_>, _payload: TaskPayload) {}

static NEVER: TaskKind = TaskKind {
    name: "test.opener.never",
    run: never,
};

/// A timer of `module`, of one due far after the test.
fn arm(
    scheduler: &Scheduler,
    opener: &TaskOpener,
    name: &'static str,
    module: &'static str,
) -> Result<TimerHandle, TaskError> {
    let now = scheduler.clock().now();
    opener.arm_timer(TimerSpec {
        name,
        module: ModuleName(module),
        kind: &NEVER,
        payload: TaskPayload([0; 4]),
        first_due: Nanos(now.0.saturating_add(FAR_AHEAD_NS)),
        period: None,
        tolerance_ns: None,
    })
}

fn spec(name: &'static str) -> DedicatedSpec {
    DedicatedSpec {
        name,
        role: DedicatedRole::Service,
        class: None,
        stack_bytes: None,
        occupancy: CoreOccupancy::Sleeping,
    }
}

/// The body of a dedicated thread of the tests.
type Body = Box<dyn FnOnce(&DedicatedContext) + Send>;

/// A body that returns once asked to stop.
fn until_asked() -> Body {
    Box::new(|context| {
        while !context.should_stop() {
            std::thread::yield_now();
        }
    })
}

/// A body that returns only once `release` is dropped, asked to stop or not.
fn until_released() -> (mpsc::Sender<()>, Body) {
    let (release, released) = mpsc::channel::<()>();
    let body: Body = Box::new(move |_context| {
        let _ = released.recv();
    });
    (release, body)
}

/// The names of the timers armed now.
fn armed(scheduler: &Scheduler) -> Vec<&'static str> {
    scheduler
        .timer_list()
        .iter()
        .map(|reading| reading.name)
        .collect()
}

/// Waits for `thread` to end.
fn ended(thread: &DedicatedThread) -> bool {
    until(|| thread.is_finished())
}

/// After the stop of a module: its two timers disarmed; its thread nobody asked, asked and
/// counted, and it ends; its thread asked before, not counted but watched, still running.
#[test]
fn owned_timers_and_threads_are_closed_by_module() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let alpha = ModuleName("alpha");
        arm(&scheduler, &opener, "test.alpha.first", "alpha")?;
        arm(&scheduler, &opener, "test.alpha.second", "alpha")?;
        let forgotten =
            opener.spawn_dedicated_for(alpha, spec("test-alpha-forgotten"), until_asked())?;
        let (release, body) = until_released();
        let asked = opener.spawn_dedicated_for(alpha, spec("test-alpha-asked"), body)?;
        asked.request_stop();

        let mut report = OwnedReport::default();
        opener.close_owned(alpha, &mut report);
        assert_eq!(report.timers_disarmed, 2);
        assert!(armed(&scheduler).is_empty(), "{:?}", armed(&scheduler));
        assert_eq!(report.threads_asked, 1, "only the thread nobody asked");
        assert!(ended(&forgotten), "the thread asked by the close ends");
        assert_eq!(report.still_running.len(), 1);
        let watch = &report.still_running[0];
        assert!(watch.stop_requested() && !watch.is_finished());

        drop(release);
        assert!(ended(&asked));
        assert!(watch.is_finished());
        let mut again = OwnedReport::default();
        opener.close_owned(alpha, &mut again);
        assert_eq!(
            (
                again.timers_disarmed,
                again.threads_asked,
                again.still_running.len()
            ),
            (0, 0, 0),
            "nothing is left to close"
        );
        let _ = scheduler.stop();
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The close of one module leaves the timers and threads of another, and those opened for no
/// module, as they were.
#[test]
fn close_owned_leaves_other_modules() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        arm(&scheduler, &opener, "test.alpha.timer", "alpha")?;
        arm(&scheduler, &opener, "test.beta.timer", "beta")?;
        let beta =
            opener.spawn_dedicated_for(ModuleName("beta"), spec("test-beta"), until_asked())?;
        let nobody = opener.spawn_dedicated(spec("test-nobody"), until_asked())?;

        let mut report = OwnedReport::default();
        opener.close_owned(ModuleName("alpha"), &mut report);
        assert_eq!(report.timers_disarmed, 1);
        assert_eq!(report.threads_asked, 0);
        assert!(report.still_running.is_empty());
        assert_eq!(armed(&scheduler), ["test.beta.timer"]);
        assert!(!beta.watch().stop_requested() && !beta.is_finished());
        assert!(!nobody.watch().stop_requested() && !nobody.is_finished());

        beta.request_stop();
        nobody.request_stop();
        assert!(ended(&beta) && ended(&nobody));
        let _ = scheduler.stop();
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A watch reads the thread of its handle: not asked, then asked by a clone of the watch, the
/// handle sees the stop; ended, every watch reads it ended.
#[test]
fn thread_watch_reads_the_same_thread() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let thread = opener.spawn_dedicated(spec("test-watched"), until_asked())?;
        let watch = thread.watch();
        let other = watch.clone();
        assert!(!watch.stop_requested() && !watch.is_finished());
        other.request_stop();
        assert!(watch.stop_requested());
        assert!(ended(&thread));
        assert!(watch.is_finished() && other.is_finished());
        let _ = scheduler.stop();
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The word of the stop of a place only rises, and each thread reads it against its own
/// generation, in every order of the race: the first thread of a place is born not asked; a
/// thread asked, then ended, leaves its successor in the same place not asked; a stop asked late
/// for an ended thread, before the stop of its successor, does not stop the successor, and,
/// after it, does not erase it.
#[test]
fn stop_requests_in_every_order_reach_only_their_thread() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let (release, body) = until_released();
        let first = opener.spawn_dedicated(spec("test-first"), body)?;
        assert!(
            !first.watch().stop_requested(),
            "the first thread of a place was born asked to stop"
        );
        first.request_stop();
        assert!(first.watch().stop_requested());
        drop(release);
        assert!(ended(&first));

        let (release, body) = until_released();
        let second = opener.spawn_dedicated(spec("test-second"), body)?;
        assert!(
            !second.watch().stop_requested(),
            "the stop of the thread before reached the one in its place"
        );
        drop(release);
        assert!(ended(&second));

        let successor = opener.spawn_dedicated(spec("test-successor"), until_asked())?;
        first.request_stop();
        second.watch().request_stop();
        assert!(
            !successor.watch().stop_requested(),
            "a late stop of an ended thread reached the one in its place"
        );
        assert!(!successor.is_finished());
        successor.request_stop();
        first.request_stop();
        second.request_stop();
        assert!(
            successor.watch().stop_requested(),
            "a late stop of an ended thread erased the stop of the one in its place"
        );
        assert!(ended(&successor));
        let _ = scheduler.stop();
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A dedicated thread whose body panics dies, and gives its place back: it reads ended, the
/// list no longer holds it, and its count in `task.max_dedicated_threads` returns.
#[test]
fn a_panicking_dedicated_thread_frees_its_place() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let dedicated = |scheduler: &Scheduler| {
            scheduler
                .thread_list()
                .iter()
                .filter(|record| matches!(record.kind, ThreadKind::Dedicated(_)))
                .count()
        };
        let panicking = opener.spawn_dedicated(
            spec("test-panicking"),
            Box::new(|_context| panic!("the thread panics on purpose")),
        )?;
        assert!(ended(&panicking), "the panicking thread never read ended");
        assert_eq!(dedicated(&scheduler), 0);
        let after = opener.spawn_dedicated(spec("test-after-panic"), until_asked())?;
        assert_eq!(dedicated(&scheduler), 1);
        after.request_stop();
        assert!(ended(&after));
        let _ = scheduler.stop();
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
