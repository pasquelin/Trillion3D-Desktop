//! What the opener opens for a module, and closes after its stop (docs/design/ordonnanceur.md
//! §3.11, §3.12, §4): the timers of the module disarmed, its threads never asked to stop
//! asked, a watch of those asked before; nothing of another module touched; a watch reads the
//! thread of its handle, and a stop asked for a thread that ended never reaches the one that
//! takes its place. What a module posted and that still waits never outlives the stop of the
//! scheduler.

mod l4_common;
mod poll;

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use l4_common::{one_level, until, within, workers};
use t3dd_base::{HasErrorCode, ModuleName, Nanos};
use t3dd_tasks::{
    Band, CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread,
    ExclusiveOutcome, ExclusiveTask, GraphError, GraphSpec, LaneSpec, NodeKind, NodeSpec,
    OrderConstraint, OwnedReport, RunInput, Scheduler, TaskContext, TaskError, TaskFault, TaskKind,
    TaskOpener, TaskOwner, TaskPayload, TaskTraits, ThreadKind, TimerHandle, TimerSpec,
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

/// The life `instance` of the module `module`.
fn life(module: &'static str, instance: u32) -> TaskOwner {
    TaskOwner {
        module: ModuleName(module),
        instance,
    }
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
/// counted, and it ends; closed again, nothing is left.
#[test]
fn owned_timers_and_threads_are_closed_by_module() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let alpha = life("alpha", 1);
        arm(&scheduler, &opener, "test.alpha.first", "alpha")?;
        arm(&scheduler, &opener, "test.alpha.second", "alpha")?;
        let forgotten =
            opener.spawn_dedicated_for(alpha, spec("test-alpha-forgotten"), until_asked())?;

        let mut report = OwnedReport::default();
        opener.close_owned(alpha, &mut report);
        assert_eq!(report.timers_disarmed, 2);
        assert!(armed(&scheduler).is_empty(), "{:?}", armed(&scheduler));
        assert_eq!(report.threads_asked, 1);
        assert!(ended(&forgotten), "the thread asked by the close ends");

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

/// After the stop of a module, every thread of its life still running is watched: the one its
/// module forgot, asked and counted by the close, and the one it asked itself, not counted; the
/// watches go into the vector the caller reserved, which does not grow, and read each thread
/// until it ends.
#[test]
fn close_owned_watches_every_living_thread() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let alpha = life("alpha", 1);
        let (release_forgotten, body) = until_released();
        let forgotten = opener.spawn_dedicated_for(alpha, spec("test-alpha-forgotten"), body)?;
        let (release_asked, body) = until_released();
        let asked = opener.spawn_dedicated_for(alpha, spec("test-alpha-asked"), body)?;
        asked.request_stop();

        let mut report = OwnedReport {
            still_running: Vec::with_capacity(2),
            ..OwnedReport::default()
        };
        let reserved = report.still_running.as_ptr();
        opener.close_owned(alpha, &mut report);
        assert_eq!(report.threads_asked, 1, "only the thread nobody asked");
        assert_eq!(
            report.still_running.as_ptr(),
            reserved,
            "the close allocated"
        );
        let mut names: Vec<&str> = report
            .still_running
            .iter()
            .map(|watch| watch.name())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["test-alpha-asked", "test-alpha-forgotten"]);
        assert!(
            report
                .still_running
                .iter()
                .all(|watch| watch.stop_requested() && !watch.is_finished())
        );

        drop((release_forgotten, release_asked));
        assert!(ended(&forgotten) && ended(&asked));
        assert!(report.still_running.iter().all(|watch| watch.is_finished()));
        let _ = scheduler.stop();
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The close of one life of a module leaves the timers and threads of another module, those
/// opened for no module, and the threads of an earlier life of the same module, as they were;
/// the timers of the module go, whatever life armed them.
#[test]
fn close_owned_leaves_other_modules() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        arm(&scheduler, &opener, "test.alpha.timer", "alpha")?;
        arm(&scheduler, &opener, "test.beta.timer", "beta")?;
        let beta = opener.spawn_dedicated_for(life("beta", 2), spec("test-beta"), until_asked())?;
        let earlier = opener.spawn_dedicated_for(
            life("alpha", 1),
            spec("test-alpha-earlier"),
            until_asked(),
        )?;
        let nobody = opener.spawn_dedicated(spec("test-nobody"), until_asked())?;

        let mut report = OwnedReport::default();
        opener.close_owned(life("alpha", 2), &mut report);
        assert_eq!(report.timers_disarmed, 1);
        assert_eq!(report.threads_asked, 0);
        assert!(report.still_running.is_empty());
        assert_eq!(armed(&scheduler), ["test.beta.timer"]);
        assert!(!beta.watch().stop_requested() && !beta.is_finished());
        assert!(!nobody.watch().stop_requested() && !nobody.is_finished());
        assert!(
            !earlier.watch().stop_requested() && !earlier.is_finished(),
            "the close of a life reached a thread of a life before"
        );

        beta.request_stop();
        nobody.request_stop();
        earlier.request_stop();
        assert!(ended(&beta) && ended(&nobody) && ended(&earlier));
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

/// Threads opened one per window, by index: the list shows each as `<name>-<index>`, each body
/// reads its own index, a thread opened without one reads none.
#[test]
fn indexed_threads_are_listed_by_index() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let (told, indexes) = mpsc::channel::<Option<u32>>();
        let mut threads = Vec::new();
        for index in [0, 3] {
            let told = told.clone();
            threads.push(opener.spawn_dedicated_indexed_for(
                life("window", 1),
                spec("test-window"),
                index,
                Box::new(move |context| {
                    let _ = told.send(context.index());
                    while !context.should_stop() {
                        std::thread::yield_now();
                    }
                }),
            )?);
        }
        let plain = opener.spawn_dedicated(
            spec("test-plain"),
            Box::new(move |context| {
                let _ = told.send(context.index());
            }),
        )?;
        let mut read: Vec<Option<u32>> = indexes.iter().take(3).collect();
        read.sort_unstable();
        assert_eq!(read, [None, Some(0), Some(3)]);
        let names: Vec<String> = scheduler
            .thread_list()
            .into_iter()
            .map(|record| record.name)
            .filter(|name| name.starts_with("test-window"))
            .collect();
        assert_eq!(names, ["test-window-0", "test-window-3"]);
        assert_eq!(threads[0].watch().name(), "test-window");
        assert!(ended(&plain));
        for thread in &threads {
            thread.request_stop();
            assert!(ended(thread));
        }
        let _ = scheduler.stop();
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The threads still running of the lives of a module before a given one: those of the same
/// module and of a smaller life only, and none once they ended.
#[test]
fn threads_of_earlier_lives_are_counted() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let earlier =
            opener.spawn_dedicated_for(life("pad", 1), spec("test-pad-1"), until_asked())?;
        let current =
            opener.spawn_dedicated_for(life("pad", 2), spec("test-pad-2"), until_asked())?;
        let other =
            opener.spawn_dedicated_for(life("other", 1), spec("test-other"), until_asked())?;
        assert_eq!(opener.threads_alive(ModuleName("pad"), 2), 1);
        assert_eq!(opener.threads_alive(ModuleName("pad"), 1), 0);
        earlier.request_stop();
        assert!(ended(&earlier));
        assert_eq!(opener.threads_alive(ModuleName("pad"), 2), 0);
        for thread in [&current, &other] {
            thread.request_stop();
            assert!(ended(thread));
        }
        let _ = scheduler.stop();
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A boxed task still queued when the scheduler stops — its one worker of service held until
/// then — and that holds the state of the scheduler through the handle of a thread, as a module
/// holds the registry that runs on it: the stop drops it, never run, and what it held with it.
#[test]
fn nothing_queued_outlives_scheduler_stop() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let opener = scheduler.task_opener();
        let began = Arc::new(AtomicBool::new(false));
        let holding = Arc::clone(&began);
        let holder = opener.clone();
        scheduler.spawn_boxed(
            Band::Deferred,
            TaskTraits::default(),
            Box::new(move |_ctx| {
                holding.store(true, Ordering::Release);
                let probe = LaneSpec {
                    name: "test.holds_the_worker",
                    max_concurrent: NonZeroU32::MIN,
                    capacity: NonZeroU32::MIN,
                    band: Band::Deferred,
                };
                while !matches!(holder.open_lane(probe), Err(TaskError::Stopping)) {
                    std::thread::yield_now();
                }
            }),
        )?;
        assert!(until(|| began.load(Ordering::Acquire)));

        let ended_thread = opener.spawn_dedicated(spec("test-held-state"), until_asked())?;
        ended_thread.request_stop();
        assert!(ended(&ended_thread));
        let held = Arc::new(());
        let kept = Arc::clone(&held);
        let ran = Arc::new(AtomicBool::new(false));
        let running = Arc::clone(&ran);
        scheduler.spawn_boxed(
            Band::Deferred,
            TaskTraits::default(),
            Box::new(move |_ctx| {
                running.store(true, Ordering::Release);
                drop((kept, ended_thread));
            }),
        )?;
        let _ = scheduler.stop();
        assert!(!ran.load(Ordering::Acquire), "the queued task ran");
        assert_eq!(
            Arc::strong_count(&held),
            1,
            "the queued task outlived the stop of the scheduler"
        );
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// An exclusive node of the tests, which does nothing.
struct Idle;

impl ExclusiveTask for Idle {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Two nodes, the second after the first; `broken`, the second after a node that is not.
fn two_nodes(broken: bool) -> GraphSpec {
    let node = |name| {
        NodeSpec::new(
            name,
            ModuleName("test"),
            NodeKind::Exclusive(Box::new(Idle)),
        )
    };
    let first = node("test.first");
    let mut second = node("test.second");
    let before = if broken { 7 } else { 0 };
    second.order.push(OrderConstraint::After(before));
    GraphSpec::new("test.compiled", vec![first, second])
}

/// The code of a refusal, `None` for a graph compiled.
fn refusal<T>(compiled: Result<T, GraphError>) -> Option<&'static str> {
    compiled.err().map(|error| error.code().as_str())
}

/// The handle compiles on another thread what the scheduler compiles, refuses what it refuses,
/// and reads the same places of participants and the same clock. It is copied, so it holds
/// nothing of the shared state of the scheduler: past the stop, it still compiles and reads
/// the same places.
#[test]
fn graph_compiler_compiles_like_the_scheduler() {
    within(|| -> Result<(), TaskError> {
        let scheduler = Scheduler::start(&workers(1, 1), &one_level(4))?;
        let compiler = scheduler.graph_compiler();
        let held = compiler;
        let by_handle = std::thread::scope(|scope| {
            scope
                .spawn(move || held.compile_graph(two_nodes(false)))
                .join()
        })
        .unwrap_or_else(|_| panic!("the compiling thread panicked"));
        match (scheduler.compile_graph(two_nodes(false)), by_handle) {
            (Ok(one), Ok(other)) => assert_eq!(one.node_count(), other.node_count()),
            _ => panic!("a graph the scheduler compiles was refused"),
        }
        let refused = refusal(compiler.compile_graph(two_nodes(true)));
        assert!(refused.is_some(), "a broken graph was compiled");
        assert_eq!(refused, refusal(scheduler.compile_graph(two_nodes(true))));
        assert_eq!(compiler.participant_slots(), scheduler.participant_slots());
        let before = scheduler.clock().now();
        let read = compiler.clock().now();
        let after = scheduler.clock().now();
        assert!(
            before <= read && read <= after,
            "the handle reads another clock"
        );
        let slots = scheduler.participant_slots();
        let _ = scheduler.stop();
        assert_eq!(compiler.participant_slots(), slots);
        assert!(
            compiler.compile_graph(two_nodes(false)).is_ok(),
            "the handle no longer compiles past the stop"
        );
        Ok(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
