//! A stop asked from one of the threads of the scheduler or from a task never waits for itself,
//! and the end of a task of the reserve is a guard, whatever way it leaves
//! (docs/design/ordonnanceur.md §3.10, §3.24 « 1 bis », §4). Every test waits for a fact,
//! within a bound of time, never for a delay.

mod journal_lines;
mod l2_common;
mod poll;
mod released;

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc};
use std::time::Instant;

use journal_lines::journal_lines;
use l2_common::{LIMIT, one_level, quiet_config, until, within};
use released::Released;
use t3dd_base::{ModuleName, NanoDuration};
use t3dd_command::{JobPriority, JobStep};
use t3dd_tasks::test_support::DOES_NOTHING;
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CompletionPort, CoreOccupancy, Count, Family, FrameTask,
    GraphError, GraphSpec, JobTraits, NativeThreads, NoThreads, NodeKind, NodeOrigin, NodeSpec,
    OsThreadId, ParticipantIndex, PerfHintSink, PerfHintState, PlanInput, PortId, RunInput,
    RunOutcome, RunReport, Scheduler, SchedulerConfig, SteppedJob, TaskContext, TaskError,
    TaskFault, TaskKind, TaskPayload, TaskSettings, TaskTraits, ThreadProvider, TimerSpec,
    VersionBase, WaitReport, WorkPlan, graph_codes,
};

/// The tests that stop a scheduler without a wait, one at a time: each reads the lines of the
/// journal that such a stop writes, and counts its own only.
static STOPS_WITHOUT_WAIT: Mutex<()> = Mutex::new(());

/// Holds the stops without a wait to this test alone.
fn alone() -> MutexGuard<'static, ()> {
    STOPS_WITHOUT_WAIT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// What `cell` noted so far.
fn read_noted<T: Copy>(cell: &Mutex<Option<T>>) -> Option<T> {
    cell.lock().ok().and_then(|value| *value)
}

/// The bodies a provider started, and those that ended.
#[derive(Clone, Default)]
struct Bodies {
    started: Arc<AtomicU32>,
    ended: Arc<AtomicU32>,
}

impl Bodies {
    /// Whether every body started ended: no thread of the scheduler parked for good.
    fn all_ended(&self) -> bool {
        until(|| self.ended.load(Ordering::Acquire) == self.started.load(Ordering::Acquire))
    }

    /// Whether no body ended yet.
    fn none_ended(&self) -> bool {
        self.ended.load(Ordering::Acquire) == 0
    }
}

/// Counts a body that ended, by return or by a panic.
struct EndOf(Arc<AtomicU32>);

impl Drop for EndOf {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}

/// The threads of the system, each body counted as it starts and as it ends.
struct CountingThreads(Bodies);

impl ThreadProvider for CountingThreads {
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        // The two threads the start calibrates the wake on are not threads of the scheduler:
        // they end before the start returns.
        if t3dd_tasks::WAKE_CALIBRATION_THREADS.contains(&name) {
            return NativeThreads.spawn(name, stack_bytes, body);
        }
        let ended = Arc::clone(&self.0.ended);
        // Counted before its thread can end; given back if the system refuses the thread.
        self.0.started.fetch_add(1, Ordering::AcqRel);
        let spawned = NativeThreads.spawn(
            name,
            stack_bytes,
            Box::new(move || {
                let _end = EndOf(ended);
                body();
            }),
        );
        if spawned.is_err() {
            self.0.started.fetch_sub(1, Ordering::AcqRel);
        }
        spawned
    }

    fn max_threads(&self) -> u32 {
        NativeThreads.max_threads()
    }

    fn caller_may_block(&self) -> bool {
        NativeThreads.caller_may_block()
    }
}

/// A scheduler of `config` on threads counted by the `Bodies` returned.
fn counted(config: &SchedulerConfig) -> Result<(Arc<Scheduler>, Bodies), TaskError> {
    let bodies = Bodies::default();
    let scheduler = Scheduler::start_with(
        config,
        &one_level(8),
        Box::new(CountingThreads(bodies.clone())),
    )?;
    Ok((Arc::new(scheduler), bodies))
}

/// The lines of the journal a stop without a wait wrote so far.
fn stop_lines() -> usize {
    journal_lines(None, "stops from one of its threads or from a task")
}

/// CR1: the last handle of the scheduler dropped by a task on one of its workers — the stop
/// runs on that worker, waits for no worker, and returns; each thread of the scheduler then
/// ends, the worker that stopped it included.
#[test]
fn last_scheduler_dropped_on_a_worker_returns() {
    within(|| {
        let _alone = alone();
        let (scheduler, bodies) = counted(&SchedulerConfig::for_tests(1, 0))?;
        let (release, released) = mpsc::channel::<()>();
        let passed = Arc::new(AtomicBool::new(false));
        let held = Arc::clone(&scheduler);
        let noted = Arc::clone(&passed);
        scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                let _ = released.recv();
                drop(held);
                noted.store(true, Ordering::Release);
            }),
        )?;
        drop(scheduler);
        let _ = release.send(());
        assert!(
            until(|| passed.load(Ordering::Acquire)),
            "the drop never returned"
        );
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// CR1: a task that owns the scheduler stops it — the stop returns, says its worker still in
/// place, and every thread of the scheduler ends.
#[test]
fn stop_called_inside_a_task_returns() {
    within(|| {
        let _alone = alone();
        let (scheduler, bodies) = counted(&SchedulerConfig::for_tests(1, 0))?;
        let (release, released) = mpsc::channel::<()>();
        let left = Arc::new(Mutex::new(None));
        let held = Arc::clone(&scheduler);
        let noted = Arc::clone(&left);
        scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                let _ = released.recv();
                if let Ok(owned) = Arc::try_unwrap(held) {
                    let report = owned.stop();
                    if let Ok(mut left) = noted.lock() {
                        *left = Some(report.workers_left);
                    }
                }
            }),
        )?;
        drop(scheduler);
        let _ = release.send(());
        assert!(
            until(|| read_noted(&left).is_some()),
            "the stop never returned"
        );
        assert!(
            read_noted(&left).is_some_and(|left| left >= 1),
            "{:?}",
            read_noted(&left)
        );
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A sink of the performance hint that takes up the scheduler by its weak handle, holds it
/// until the test lets it go, then drops it — the last handle, on the worker of service.
struct DroppingSink {
    scheduler: Weak<Scheduler>,
    released: mpsc::Receiver<()>,
    taken: Arc<AtomicBool>,
    passed: Arc<AtomicBool>,
}

impl PerfHintSink for DroppingSink {
    fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
        if let Some(scheduler) = self.scheduler.upgrade() {
            self.taken.store(true, Ordering::Release);
            let _ = self.released.recv();
            drop(scheduler);
            self.passed.store(true, Ordering::Release);
        }
        PerfHintState::Absent
    }

    fn report_actual(&mut self, _work_ns: u64) {}

    fn set_target(&mut self, _target_ns: u64) {}

    fn close(&mut self) {}
}

/// CR1: the sink of the performance hint drops the last handle on the worker of service that
/// serves it — the stop returns, and every thread of the scheduler ends.
#[test]
fn last_scheduler_dropped_in_the_sink_of_the_hint_returns() {
    within(|| {
        let _alone = alone();
        let (scheduler, bodies) = counted(&with_hint(1, 1))?;
        let (release, released) = mpsc::channel::<()>();
        let taken = Arc::new(AtomicBool::new(false));
        let passed = Arc::new(AtomicBool::new(false));
        scheduler.set_perf_hint(Box::new(DroppingSink {
            scheduler: Arc::downgrade(&scheduler),
            released,
            taken: Arc::clone(&taken),
            passed: Arc::clone(&passed),
        }));
        assert!(until(|| taken.load(Ordering::Acquire)));
        drop(scheduler);
        let _ = release.send(());
        assert!(
            until(|| passed.load(Ordering::Acquire)),
            "the drop never returned"
        );
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The body of a boxed task.
type Body = Box<dyn FnOnce(&TaskContext<'_>) + Send>;

/// A task that holds its worker until `release`, once it noted it began.
fn holder(began: &Arc<AtomicBool>, release: &Arc<AtomicBool>) -> Body {
    let began = Arc::clone(began);
    let release = Arc::clone(release);
    Box::new(move |_| {
        began.store(true, Ordering::Release);
        let _ = until(|| release.load(Ordering::Acquire));
    })
}

/// CR1: a task an attached thread runs by `pump` drops the last handle while the one worker of
/// frame is held by a task the test lets go only after the stop returned: the stop waits for no
/// worker, though the attached thread is no worker.
#[test]
fn stop_inside_a_task_of_an_attached_thread_waits_for_no_worker() {
    within(|| {
        let _alone = alone();
        let (scheduler, bodies) = counted(&SchedulerConfig::for_tests(1, 0))?;
        let began = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let _released = Released(Arc::clone(&release));
        scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), holder(&began, &release))?;
        assert!(until(|| began.load(Ordering::Acquire)));
        let mut me = scheduler.attach_current_thread(
            AttachedRole::Participant("stopper"),
            CoreOccupancy::Sleeping,
        )?;
        let passed = Arc::new(AtomicBool::new(false));
        let held = Arc::clone(&scheduler);
        let noted = Arc::clone(&passed);
        // The one worker is held: only the attached thread takes it.
        scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                drop(held);
                noted.store(true, Ordering::Release);
            }),
        )?;
        drop(scheduler);
        assert!(
            until(|| {
                assert!(
                    me.pump(NanoDuration(u64::MAX)).is_ok(),
                    "the pump was refused"
                );
                passed.load(Ordering::Acquire)
            }),
            "the stop never returned"
        );
        assert!(
            bodies.none_ended(),
            "the worker held left before it was let go"
        );
        release.store(true, Ordering::Release);
        drop(me);
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A task that holds its worker until the stop is written — read by a post refused with
/// `task.stopping` —, once it noted it began.
fn held_until_the_stop(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    HELD_BEGAN.store(true, Ordering::Release);
    let _ = until(|| {
        ctx.spawn_fixed(&DOES_NOTHING, TaskPayload::default(), Band::Frame)
            == Err(TaskError::Stopping)
    });
}

/// Whether `held_until_the_stop` began.
static HELD_BEGAN: AtomicBool = AtomicBool::new(false);

static HELD_UNTIL_THE_STOP: TaskKind = TaskKind {
    name: "test.held_until_the_stop",
    run: held_until_the_stop,
};

/// CR1, the ordinary way: a thread outside every task takes the scheduler back and stops it
/// while its one worker of frame is held by a task that ends once the stop is written — the
/// stop waits for it, and returns with no worker left.
#[test]
fn stop_from_a_thread_outside_tasks_still_waits() {
    within(|| {
        let (scheduler, bodies) = counted(&SchedulerConfig::for_tests(1, 0))?;
        scheduler.spawn_fixed(&HELD_UNTIL_THE_STOP, TaskPayload::default(), Band::Frame)?;
        assert!(until(|| HELD_BEGAN.load(Ordering::Acquire)));
        let Ok(owned) = Arc::try_unwrap(scheduler) else {
            panic!("the test holds the one handle of the scheduler");
        };
        let report = owned.stop();
        assert_eq!(report.workers_left, 0);
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// CR1: the stop without a wait says it once in the journal, at the level `info`; a second
/// stop of the same scheduler says nothing more.
#[test]
fn a_stop_without_wait_says_it_once() {
    within(|| {
        let _alone = alone();
        let before = stop_lines();
        let (scheduler, bodies) = counted(&SchedulerConfig::for_tests(1, 0))?;
        let passed = Arc::new(AtomicBool::new(false));
        let held = Arc::clone(&scheduler);
        let noted = Arc::clone(&passed);
        let (release, released) = mpsc::channel::<()>();
        scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                let _ = released.recv();
                let _ = held.stop_here();
                let _ = held.stop_here();
                drop(held);
                noted.store(true, Ordering::Release);
            }),
        )?;
        drop(scheduler);
        let _ = release.send(());
        assert!(
            until(|| passed.load(Ordering::Acquire)),
            "the stop never returned"
        );
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        assert_eq!(stop_lines(), before + 1);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A port of end whose destructor reads its own cell: it unregisters itself again, and notes
/// the answer.
struct SelfReadingPort {
    scheduler: Weak<Scheduler>,
    id: Arc<Mutex<Option<PortId>>>,
    answer: Arc<Mutex<Option<Result<(), GraphError>>>>,
}

impl CompletionPort for SelfReadingPort {
    fn finish(&self, _input: Box<dyn RunInput>, _report: &RunReport, _outcome: RunOutcome) {}
}

impl Drop for SelfReadingPort {
    fn drop(&mut self) {
        if let (Some(scheduler), Some(id)) = (self.scheduler.upgrade(), read_noted(&self.id)) {
            let answer = scheduler.unregister_port(id);
            if let Ok(mut noted) = self.answer.lock() {
                *noted = Some(answer);
            }
        }
    }
}

/// CR1, a port: unregistered, it leaves its cell, the cell is given back, then it is dropped —
/// its destructor, which reads that cell, finds it free and the port gone, never held.
#[test]
fn unregister_port_drops_the_port_outside_its_cell() {
    within(|| {
        // No task runs: the workers of the default do.
        let (scheduler, _bodies) = counted(&quiet_config())?;
        let id = Arc::new(Mutex::new(None));
        let answer = Arc::new(Mutex::new(None));
        let port = scheduler
            .register_port(Arc::new(SelfReadingPort {
                scheduler: Arc::downgrade(&scheduler),
                id: Arc::clone(&id),
                answer: Arc::clone(&answer),
            }))
            .unwrap_or_else(|error| panic!("{error}"));
        if let Ok(mut id) = id.lock() {
            *id = Some(port);
        }
        assert_eq!(scheduler.unregister_port(port), Ok(()));
        assert_eq!(read_noted(&answer), Some(Err(GraphError::UnknownPort)));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The lines of the journal a start without a wait wrote so far.
fn start_lines() -> usize {
    journal_lines(None, "starts from a task or on a worker")
}

/// The start of a scheduler inside a task of another waits for none of its workers and says it
/// once in the journal, at the level `info`.
#[test]
fn a_start_without_wait_says_it_once() {
    within(|| {
        let _alone = alone();
        let before = start_lines();
        // The worker that starts the second scheduler keeps the stacks of a worker of a game: the
        // default ones, not the small ones of the tests.
        let defaults = SchedulerConfig::default();
        let (first, bodies) = counted(&SchedulerConfig {
            stack_bytes_frame: defaults.stack_bytes_frame,
            stack_bytes_service: defaults.stack_bytes_service,
            ..SchedulerConfig::for_tests(1, 0)
        })?;
        let started = Arc::new(Mutex::new(None));
        let noted = Arc::clone(&started);
        first.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                let second = Scheduler::start(&SchedulerConfig::for_tests(2, 0), &one_level(8));
                if let Ok(mut started) = noted.lock() {
                    *started = Some(second.map(|second| second.worker_counts().frame));
                }
            }),
        )?;
        assert!(
            until(|| read_noted(&started).is_some()),
            "the start never returned"
        );
        assert_eq!(read_noted(&started), Some(Ok(2)));
        assert_eq!(start_lines(), before + 1);
        drop(first);
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A scheduler without a worker, and the test thread attached to run its tasks.
fn threadless(config: &SchedulerConfig) -> Result<(Scheduler, AttachedThread), TaskError> {
    let scheduler = Scheduler::start_with(config, &one_level(4), Box::new(NoThreads))?;
    let me = scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
    Ok((scheduler, me))
}

/// A boxed task that panics.
fn panicking() -> Body {
    Box::new(|_| panic!("a task of the test panics"))
}

/// Runs the tasks queued on `me`; whether a panic came out of them. A pump refused is a failure
/// of the test, never read as one that did not panic.
fn pump_caught(me: &mut AttachedThread) -> bool {
    let pumped = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
        me.pump(NanoDuration(u64::MAX))
    }));
    if let Ok(Err(refused)) = pumped {
        panic!("the pump was refused: {refused}");
    }
    pumped.is_err()
}

/// CR2, on an attached thread: a task of the reserve that panics out of `pump` ends — its waiter
/// reads `task.task_panicked`, and its slot is free again.
#[test]
fn a_task_that_panics_out_of_pump_gives_its_slot_back() {
    within(|| {
        let (scheduler, mut me) = threadless(&SchedulerConfig::for_tests(0, 0))?;
        let handle = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), panicking())?;
        assert!(pump_caught(&mut me), "the task did not panic");
        assert_eq!(me.wait_task(handle), Err(TaskError::TaskPanicked));
        assert_eq!(scheduler.status().pool_in_use, 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The fewest boxed slots `task.boxed_task_slots` admits.
const SLOTS: u32 = *TaskSettings::BOXED_TASK_SLOTS_RANGE.start();

/// Settings without a worker, with the fewest boxed slots.
fn smallest_reserve() -> SchedulerConfig {
    let mut config = SchedulerConfig::for_tests(0, 0);
    config.boxed_task_slots = Count::Set(SLOTS);
    config
}

/// CR2: a reserve of `k` boxed slots keeps its count after three times `k` panics, each
/// waited for: `k` tasks posted at once are all taken.
#[test]
fn the_reserve_keeps_its_count_after_panics() {
    within(|| {
        let (scheduler, mut me) = threadless(&smallest_reserve())?;
        for _ in 0..3 * SLOTS {
            let handle = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), panicking())?;
            assert!(pump_caught(&mut me), "the task did not panic");
            assert_eq!(me.wait_task(handle), Err(TaskError::TaskPanicked));
        }
        for _ in 0..SLOTS {
            scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_| {}))?;
        }
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Runs one task that returns on `me`, and waits for it: it reads done.
fn one_returning_task(scheduler: &Scheduler, me: &mut AttachedThread) -> Result<(), TaskError> {
    let handle = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_| {}))?;
    assert!(!pump_caught(me));
    assert_eq!(me.wait_task(handle), Ok(WaitReport::Done));
    Ok(())
}

/// CR2: the smallest reserve of boxed slots — A panics; the slots that follow it in the free
/// list, first come first served, each take a task that returns; then B takes A's slot and
/// panics: the wait for A reads `task.outcome_lost`, the wait for B `task.task_panicked`. Then
/// as many tasks that return, each waited for, bring B's slot back to the head of the free list:
/// C takes it and reads done, the mark B left there notwithstanding.
#[test]
fn outcome_of_a_panic_overwritten_reads_outcome_lost() {
    within(|| {
        let (scheduler, mut me) = threadless(&smallest_reserve())?;
        let first = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), panicking())?;
        assert!(pump_caught(&mut me), "A did not panic");
        for _ in 1..SLOTS {
            one_returning_task(&scheduler, &mut me)?;
        }
        let second = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), panicking())?;
        assert!(pump_caught(&mut me), "B did not panic");
        assert_eq!(me.wait_task(first), Err(TaskError::OutcomeLost));
        assert_eq!(me.wait_task(second), Err(TaskError::TaskPanicked));
        for _ in 1..SLOTS {
            one_returning_task(&scheduler, &mut me)?;
        }
        let third = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_| {}))?;
        assert!(!pump_caught(&mut me));
        assert_eq!(me.wait_task(third), Ok(WaitReport::Done));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Posts by `post` until `ran` is set, at most `LIMIT`: whether it was. No pause between two
/// posts: each fills a place of the queues, which only the poster could empty.
fn post_until(ran: &AtomicBool, mut post: impl FnMut()) -> bool {
    let started = Instant::now();
    while !ran.load(Ordering::Acquire) {
        if started.elapsed() > LIMIT {
            return false;
        }
        post();
    }
    true
}

/// Whether a task posted past the full queues ran inside its parent.
static RAN_INSIDE: AtomicBool = AtomicBool::new(false);

fn note_inside(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    RAN_INSIDE.store(true, Ordering::Release);
}

static NOTE_INSIDE: TaskKind = TaskKind {
    name: "test.note_inside",
    run: note_inside,
};

/// The parent is in its call that posts the task that panics.
static PARENT_POSTING: AtomicBool = AtomicBool::new(false);
/// The task that panics ran inside that call: on the spot, not queued.
static PANICKED_IN_PARENT: AtomicBool = AtomicBool::new(false);

fn panic_inside(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    PANICKED_IN_PARENT.store(PARENT_POSTING.load(Ordering::Acquire), Ordering::Release);
    panic!("a task run inside its parent panics");
}

static PANIC_INSIDE: TaskKind = TaskKind {
    name: "test.panic_inside",
    run: panic_inside,
};

/// CR2, a task run on the spot: its parent fills the queues — a task posted past them runs
/// inside it — then posts one that panics there. Once every task queued ran, every slot of the
/// reserve is free again, the parent's and the one that panicked included.
#[test]
fn a_task_run_inline_that_panics_gives_its_slot_back() {
    within(|| {
        let (scheduler, mut me) = threadless(&SchedulerConfig::for_tests(0, 0))?;
        scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(|ctx| {
                let filled = post_until(&RAN_INSIDE, || {
                    let _ = ctx.spawn_fixed(&NOTE_INSIDE, TaskPayload::default(), Band::Frame);
                });
                if !filled {
                    return;
                }
                PARENT_POSTING.store(true, Ordering::Release);
                let _ = ctx.spawn_fixed(&PANIC_INSIDE, TaskPayload::default(), Band::Frame);
                PARENT_POSTING.store(false, Ordering::Release);
            }),
        )?;
        let panicked = pump_caught(&mut me);
        assert!(
            RAN_INSIDE.load(Ordering::Acquire),
            "no task posted past the full queues ran inside its parent within the bound"
        );
        assert!(panicked, "the task inside did not panic");
        assert!(!pump_caught(&mut me));
        assert!(
            PANICKED_IN_PARENT.load(Ordering::Acquire),
            "the task that panicked was queued, not run on the spot"
        );
        assert_eq!(scheduler.status().pool_in_use, 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Whether a child posted past the full queues ran inside the batch of its node.
static CHILD_RAN_INSIDE: AtomicBool = AtomicBool::new(false);

fn note_child_inside(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    CHILD_RAN_INSIDE.store(true, Ordering::Release);
}

static NOTE_CHILD_INSIDE: TaskKind = TaskKind {
    name: "test.note_child_inside",
    run: note_child_inside,
};

/// The batch of the node is in its call that posts the child that panics.
static NODE_POSTING: AtomicBool = AtomicBool::new(false);
/// The child that panics ran inside that call: on the spot, not queued.
static CHILD_PANICKED_IN_NODE: AtomicBool = AtomicBool::new(false);

fn child_panics_inside(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    CHILD_PANICKED_IN_NODE.store(NODE_POSTING.load(Ordering::Acquire), Ordering::Release);
    panic!("a child run inside the batch of its node panics");
}

static CHILD_PANICS_INSIDE: TaskKind = TaskKind {
    name: "test.child_panics_inside",
    run: child_panics_inside,
};

/// The node of a template whose batch fills the queues with children — a child posted past them
/// runs inside it — then posts one that panics there.
struct FillsThenPanics;

impl FrameTask for FillsThenPanics {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, ctx: &TaskContext<'_>, _blocks: core::ops::Range<u32>) -> Result<(), TaskFault> {
        let filled = post_until(&CHILD_RAN_INSIDE, || {
            let _ = ctx.spawn_child(&NOTE_CHILD_INSIDE, TaskPayload::default());
        });
        if !filled {
            return Ok(());
        }
        NODE_POSTING.store(true, Ordering::Release);
        let _ = ctx.spawn_child(&CHILD_PANICS_INSIDE, TaskPayload::default());
        NODE_POSTING.store(false, Ordering::Release);
        Ok(())
    }
}

/// CR2, a child of a node run on the spot (`RunNow`): its panic stays its node's — the run ends,
/// failed by that node, a node of the template — and once every child queued ran, every slot
/// of the reserve is free again. The end is looked for, never waited for.
#[test]
fn a_child_run_now_that_panics_gives_its_slot_back() {
    within(|| {
        let (scheduler, mut me) = threadless(&SchedulerConfig::for_tests(0, 0))?;
        let mut node = NodeSpec::new(
            "fills_then_panics",
            ModuleName("test"),
            NodeKind::Parallel(Box::new(FillsThenPanics)),
        );
        node.origin = NodeOrigin::Template;
        let compiled = scheduler
            .compile_graph(GraphSpec::new("test", vec![node]))
            .unwrap_or_else(|error| panic!("{error}"));
        let Ok(graph) = compiled.bind(&mut ()) else {
            panic!("not bound");
        };
        let slot = scheduler
            .reserve_graph_slot()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(scheduler.install_graph(slot, graph).is_ok());
        let ticket = me
            .run_graph(slot, Band::Frame, VersionBase(0))
            .unwrap_or_else(|error| panic!("{error}"));
        let mut outcome = None;
        assert!(
            until(|| {
                assert!(!pump_caught(&mut me), "the panic left its node");
                outcome = me.is_done(ticket);
                outcome.is_some()
            }),
            "the run never ended"
        );
        assert!(
            CHILD_RAN_INSIDE.load(Ordering::Acquire),
            "no child posted past the full queues ran inside its node within the bound"
        );
        assert_eq!(
            outcome,
            Some(RunOutcome::Failed {
                node: "fills_then_panics",
                origin: NodeOrigin::Template,
                code: graph_codes::NODE_PANICKED,
            })
        );
        assert!(
            CHILD_PANICKED_IN_NODE.load(Ordering::Acquire),
            "the child that panicked was queued, not run on the spot"
        );
        assert!(until(|| {
            assert!(!pump_caught(&mut me));
            scheduler.status().pool_in_use == 0
        }));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A scheduler of `config` on counted threads, and the test thread attached as `Main`: it takes
/// only its own box, so that every task posted runs on a worker.
fn on_workers(
    config: &SchedulerConfig,
) -> Result<(Arc<Scheduler>, Bodies, AttachedThread), TaskError> {
    let (scheduler, bodies) = counted(config)?;
    let me = scheduler.attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)?;
    Ok((scheduler, bodies, me))
}

/// A boxed task that notes the participant that runs it.
fn noting(noted: &Arc<Mutex<Option<ParticipantIndex>>>) -> Body {
    let noted = Arc::clone(noted);
    Box::new(move |ctx| {
        if let Ok(mut noted) = noted.lock() {
            *noted = Some(ctx.participant());
        }
    })
}

/// CR2, on a worker: a task of the reserve that panics ends — whoever waits for it reads
/// `task.task_panicked`.
#[test]
fn a_task_that_panics_on_a_worker_ends_and_its_waiter_reads_task_panicked() {
    within(|| {
        let (scheduler, _bodies, mut me) = on_workers(&SchedulerConfig::for_tests(1, 0))?;
        let handle = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), panicking())?;
        assert_eq!(me.wait_task(handle), Err(TaskError::TaskPanicked));
        assert!(until(|| scheduler.status().pool_in_use == 0));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// CR2: one place of blocking task (`task.service.max_blocking = 1`); a blocking task panics on
/// its worker, and the next blocking task runs and ends.
#[test]
fn a_blocking_task_that_panics_gives_its_blocking_place_back() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.max_blocking = Count::Set(1);
        let (scheduler, _bodies, mut me) = on_workers(&config)?;
        let blocking = TaskTraits {
            blocking: true,
            ..TaskTraits::default()
        };
        let first = scheduler.spawn_boxed(Band::Deferred, blocking, panicking())?;
        assert_eq!(me.wait_task(first), Err(TaskError::TaskPanicked));
        let next = scheduler.spawn_boxed(Band::Deferred, blocking, Box::new(|_| {}))?;
        assert_eq!(me.wait_task(next), Ok(WaitReport::Done));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// CR2: the one worker of frame survives a task of the application that panics — a task posted
/// after runs, on the same participant, and no thread of the scheduler ended.
#[test]
fn a_worker_survives_a_panicking_task_and_keeps_its_place() {
    within(|| {
        let (scheduler, bodies, mut me) = on_workers(&SchedulerConfig::for_tests(1, 0))?;
        let before = Arc::new(Mutex::new(None));
        let handle = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), noting(&before))?;
        assert_eq!(me.wait_task(handle), Ok(WaitReport::Done));
        let handle = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), panicking())?;
        assert_eq!(me.wait_task(handle), Err(TaskError::TaskPanicked));
        let after = Arc::new(Mutex::new(None));
        let handle = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), noting(&after))?;
        assert_eq!(me.wait_task(handle), Ok(WaitReport::Done));
        assert!(read_noted(&before).is_some());
        assert_eq!(
            read_noted(&after),
            read_noted(&before),
            "another participant ran the task"
        );
        assert!(bodies.none_ended(), "the worker ended");
        assert_eq!(scheduler.status().live_workers, 1);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// CR2: after a panic of the application taken up on its one worker, the stop returns and no
/// worker is left.
#[test]
fn stop_after_a_caught_panic_returns() {
    within(|| {
        let (scheduler, bodies, mut me) = on_workers(&SchedulerConfig::for_tests(1, 0))?;
        let handle = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), panicking())?;
        assert_eq!(me.wait_task(handle), Err(TaskError::TaskPanicked));
        drop(me);
        let Ok(owned) = Arc::try_unwrap(scheduler) else {
            panic!("the test holds the one handle of the scheduler");
        };
        assert_eq!(owned.stop().workers_left, 0);
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A sink of the performance hint whose first target panics; each target after it runs `then`.
struct PanicsOnceSink {
    opened: Arc<AtomicBool>,
    panicked: bool,
    then: Box<dyn FnMut() + Send>,
}

impl PanicsOnceSink {
    /// A sink not opened yet, `opened` set when it opens.
    fn new(opened: &Arc<AtomicBool>, then: impl FnMut() + Send + 'static) -> Box<Self> {
        Box::new(Self {
            opened: Arc::clone(opened),
            panicked: false,
            then: Box::new(then),
        })
    }
}

impl PerfHintSink for PanicsOnceSink {
    fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
        self.opened.store(true, Ordering::Release);
        PerfHintState::Active
    }

    fn report_actual(&mut self, _work_ns: u64) {}

    fn set_target(&mut self, _target_ns: u64) {
        if !self.panicked {
            self.panicked = true;
            panic!("the sink of the test panics");
        }
        (self.then)();
    }

    fn close(&mut self) {}
}

/// The period of a frame the tests of the performance hint start from.
const FRAME_PERIOD: NanoDuration = NanoDuration(16_666_667);

/// The settings of the tests of the performance hint: `frame` workers of frame and `service` of
/// service, the hint on, a period known.
fn with_hint(frame: u32, service: u32) -> SchedulerConfig {
    let mut config = SchedulerConfig::for_tests(frame, service);
    config.perf_hint = true;
    config.initial_frame_period = Some(FRAME_PERIOD);
    config
}

/// Asks the sink of `scheduler` a new target at each look, until `done` says so: whether it did,
/// within the bound of a wait of the tests.
fn new_targets_until(scheduler: &Scheduler, mut done: impl FnMut() -> bool) -> bool {
    let mut period = FRAME_PERIOD.0;
    until(|| {
        period += 1;
        scheduler.set_target_frame_period(NanoDuration(period));
        done()
    })
}

/// CR2: the sink of the performance hint panics once on the worker of service; its session goes
/// back to its place, and the sink receives the next target.
#[test]
fn a_panicking_sink_of_the_hint_is_served_again() {
    within(|| {
        let (scheduler, bodies) = counted(&with_hint(1, 1))?;
        let opened = Arc::new(AtomicBool::new(false));
        let targets = Arc::new(AtomicU32::new(0));
        let counted_targets = Arc::clone(&targets);
        scheduler.set_perf_hint(PanicsOnceSink::new(&opened, move || {
            counted_targets.fetch_add(1, Ordering::AcqRel);
        }));
        assert!(
            until(|| opened.load(Ordering::Acquire)),
            "the sink never opened"
        );
        assert!(
            new_targets_until(&scheduler, || targets.load(Ordering::Acquire) > 0),
            "the sink was never served again"
        );
        assert!(bodies.none_ended(), "the worker of service ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A sink of the performance hint that notes each call of its `open`, and may panic as it opens
/// or closes.
struct FaultySink {
    open_called: Arc<AtomicBool>,
    panics_on_open: bool,
    panics_on_close: bool,
}

impl FaultySink {
    /// A sink not opened yet, `open_called` set as its `open` is called, before it may panic.
    fn new(
        open_called: &Arc<AtomicBool>,
        panics_on_open: bool,
        panics_on_close: bool,
    ) -> Box<Self> {
        Box::new(Self {
            open_called: Arc::clone(open_called),
            panics_on_open,
            panics_on_close,
        })
    }
}

impl PerfHintSink for FaultySink {
    fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
        self.open_called.store(true, Ordering::Release);
        assert!(
            !self.panics_on_open,
            "the sink of the test panics as it opens"
        );
        PerfHintState::Active
    }

    fn report_actual(&mut self, _work_ns: u64) {}

    fn set_target(&mut self, _target_ns: u64) {}

    fn close(&mut self) {
        assert!(
            !self.panics_on_close,
            "the sink of the test panics as it closes"
        );
    }
}

/// An active sink of the hint panics as it closes, replaced: the sink that replaces it is not
/// lost with it, and opens at a later rest of the worker of service, which survives.
#[test]
fn a_sink_that_panics_as_it_closes_loses_not_the_next_one() {
    within(|| {
        let (scheduler, bodies) = counted(&with_hint(0, 1))?;
        let first = Arc::new(AtomicBool::new(false));
        scheduler.set_perf_hint(FaultySink::new(&first, false, true));
        assert!(
            until(|| first.load(Ordering::Acquire)),
            "the first sink never opened"
        );
        let next = Arc::new(AtomicBool::new(false));
        scheduler.set_perf_hint(FaultySink::new(&next, false, false));
        assert!(
            until(|| next.load(Ordering::Acquire)),
            "the sink set after one that panicked as it closed never opened"
        );
        // Its `open` returned before the session is said active: the state is waited for.
        assert!(
            until(|| scheduler.status().perf_hint == PerfHintState::Active),
            "the sink set after one that panicked as it closed is said {:?}",
            scheduler.status().perf_hint
        );
        assert!(bodies.none_ended(), "the worker of service ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// An active sink of the hint replaced by one that panics as it opens: once its `open` was
/// called and the worker of service ran a task after it, the session is said absent, never
/// active, and that worker survives.
#[test]
fn a_sink_that_panics_as_it_opens_is_not_said_active() {
    within(|| {
        let (scheduler, bodies) = counted(&with_hint(0, 1))?;
        let first = Arc::new(AtomicBool::new(false));
        scheduler.set_perf_hint(FaultySink::new(&first, false, false));
        assert!(
            until(|| first.load(Ordering::Acquire)),
            "the first sink never opened"
        );
        let refused = Arc::new(AtomicBool::new(false));
        scheduler.set_perf_hint(FaultySink::new(&refused, true, false));
        assert!(
            until(|| refused.load(Ordering::Acquire)),
            "the sink that panics as it opens was never called to open"
        );
        // The one worker of service runs this task past the panic of `open`, taken up by its
        // frontier: what that panic left is written by then.
        let ran = Arc::new(AtomicBool::new(false));
        let noted = Arc::clone(&ran);
        scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| noted.store(true, Ordering::Release)),
        )?;
        assert!(
            until(|| ran.load(Ordering::Acquire)),
            "the worker of service never ran a task after the panic of the sink"
        );
        assert_eq!(
            scheduler.status().perf_hint,
            PerfHintState::Absent,
            "a sink that panicked as it opened is not said absent"
        );
        assert!(bodies.none_ended(), "the worker of service ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// An active sink of the hint panics as it closes, the setting turned off: the session is said
/// absent, as the setting asks, never left active; the worker of service survives.
#[test]
fn a_sink_that_panics_as_the_setting_closes_it_is_not_said_active() {
    within(|| {
        let mut config = with_hint(0, 1);
        let (scheduler, bodies) = counted(&config)?;
        let opened = Arc::new(AtomicBool::new(false));
        scheduler.set_perf_hint(FaultySink::new(&opened, false, true));
        assert!(
            until(|| scheduler.status().perf_hint == PerfHintState::Active),
            "the sink never opened"
        );
        config.perf_hint = false;
        scheduler.apply(&config, &one_level(8))?;
        assert!(
            until(|| scheduler.status().perf_hint == PerfHintState::Absent),
            "a sink that panicked as the setting closed it is said {:?}",
            scheduler.status().perf_hint
        );
        assert!(bodies.none_ended(), "the worker of service ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// What an attach asked from the code of the application answered: `None` until it was asked.
type AttachAnswer = Arc<Mutex<Option<Result<(), TaskError>>>>;

/// Asks an attach of the calling thread to `scheduler`, and notes its answer whole: an attach
/// that should have been refused reads at once, never as a wait to the bound of time.
fn note_attach(scheduler: &Weak<Scheduler>, answer: &AttachAnswer) {
    if let Some(scheduler) = scheduler.upgrade() {
        let attached = scheduler
            .attach_current_thread(AttachedRole::Participant("asked"), CoreOccupancy::Sleeping)
            .map(drop);
        if let Ok(mut answer) = answer.lock() {
            *answer = Some(attached);
        }
    }
}

/// CR2 (h): after a panic of the sink on the worker of service, a wait the sink asks at a later
/// rest is refused as a worker's (`task.wait_on_worker`), and a wait a task of that worker asks
/// as a task's (`task.wait_inside_task`): the mark of the worker was put back.
#[test]
fn a_panicking_sink_restores_its_mark() {
    within(|| {
        // The sink and the task hold the scheduler a moment: the last handle may fall on the
        // worker, a stop without a wait.
        let _alone = alone();
        let (scheduler, bodies) = counted(&with_hint(0, 1))?;
        let opened = Arc::new(AtomicBool::new(false));
        let from_sink: AttachAnswer = Arc::new(Mutex::new(None));
        let (weak, noted) = (Arc::downgrade(&scheduler), Arc::clone(&from_sink));
        scheduler.set_perf_hint(PanicsOnceSink::new(&opened, move || {
            note_attach(&weak, &noted);
        }));
        assert!(
            until(|| opened.load(Ordering::Acquire)),
            "the sink never opened"
        );
        assert!(new_targets_until(&scheduler, || read_noted(&from_sink).is_some()));
        assert_eq!(read_noted(&from_sink), Some(Err(TaskError::WaitOnWorker)));
        let from_task: AttachAnswer = Arc::new(Mutex::new(None));
        let (weak, noted) = (Arc::downgrade(&scheduler), Arc::clone(&from_task));
        scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| note_attach(&weak, &noted)),
        )?;
        assert!(until(|| read_noted(&from_task).is_some()));
        assert_eq!(read_noted(&from_task), Some(Err(TaskError::WaitInsideTask)));
        // Every thread ended — the line of a stop that fell on the worker written — before the
        // other stops without a wait count theirs.
        drop(scheduler);
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A sink whose targets ask an attach of the calling thread, and note its answer.
struct AttachingSink {
    scheduler: Weak<Scheduler>,
    answer: AttachAnswer,
}

impl PerfHintSink for AttachingSink {
    fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
        PerfHintState::Active
    }

    fn report_actual(&mut self, _work_ns: u64) {}

    fn set_target(&mut self, _target_ns: u64) {
        note_attach(&self.scheduler, &self.answer);
    }

    fn close(&mut self) {}
}

/// CR4: no worker of service; the test thread, an attached participant, keeps time and serves
/// the sink of the hint as a task no place marks: an attach the sink asks there is refused,
/// `task.wait_inside_task`, as on a worker.
#[test]
fn the_sink_of_the_hint_on_an_attached_keeper_may_not_wait() {
    within(|| {
        let (scheduler, mut me) = threadless(&with_hint(0, 0))?;
        let scheduler = Arc::new(scheduler);
        let answer: AttachAnswer = Arc::new(Mutex::new(None));
        scheduler.set_perf_hint(Box::new(AttachingSink {
            scheduler: Arc::downgrade(&scheduler),
            answer: Arc::clone(&answer),
        }));
        assert!(
            new_targets_until(&scheduler, || {
                assert!(
                    me.pump(NanoDuration(u64::MAX)).is_ok(),
                    "the pump was refused"
                );
                read_noted(&answer).is_some()
            }),
            "the sink was never served"
        );
        assert_eq!(read_noted(&answer), Some(Err(TaskError::WaitInsideTask)));
        drop(me);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A timer kind that panics.
fn panic_due(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    panic!("a timer of the test panics");
}

static PANIC_DUE: TaskKind = TaskKind {
    name: "test.panic_due",
    run: panic_due,
};

/// The sleepers of the family of service.
fn service_asleep(scheduler: &Scheduler) -> u32 {
    let at = Family::ALL
        .iter()
        .position(|family| *family == Family::Service);
    at.and_then(|at| scheduler.status().asleep.get(at).copied())
        .unwrap_or(0)
}

/// CR2 (e): no worker of service; the test thread, an attached participant, keeps time. It waits
/// for a task held on a worker of frame, parked among the sleepers of service, when another
/// thread sets a deadline already past — which wakes it as a poster does, counted as searching
/// —, and the timer it runs then panics out of its wait. Its count of search is given back, and
/// a task posted for the service then wakes another participant asleep, which runs it.
#[test]
fn a_panic_out_of_a_wait_gives_its_search_back() {
    within(|| {
        let (scheduler, _bodies) = counted(&SchedulerConfig::for_tests(2, 0))?;
        let release = Arc::new(AtomicBool::new(false));
        let _released = Released(Arc::clone(&release));
        let (began, also_began) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let held =
            scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), holder(&began, &release))?;
        let other = scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            holder(&also_began, &release),
        )?;
        assert!(until(
            || began.load(Ordering::Acquire) && also_began.load(Ordering::Acquire)
        ));
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("keeper"), CoreOccupancy::Sleeping)?;
        let setter = {
            let scheduler = Arc::clone(&scheduler);
            std::thread::spawn(move || {
                if until(|| service_asleep(&scheduler) == 1) {
                    scheduler.wake_service_at(
                        scheduler.clock().now(),
                        &PANIC_DUE,
                        TaskPayload::default(),
                    );
                }
            })
        };
        let waited = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| me.wait_task(held)));
        assert!(waited.is_err(), "the timer did not panic out of the wait");
        assert!(setter.join().is_ok());
        assert!(
            until(|| scheduler.status().searching == [0, 0]),
            "a count of search was left: {:?}",
            scheduler.status().searching
        );
        // Another participant asleep among the sleepers of service, waiting for the other task
        // held: a task posted for the service wakes it.
        let ran = Arc::new(AtomicBool::new(false));
        let sleeper = {
            let scheduler = Arc::clone(&scheduler);
            std::thread::spawn(move || {
                let mut other_me = scheduler.attach_current_thread(
                    AttachedRole::Participant("sleeper"),
                    CoreOccupancy::Sleeping,
                )?;
                other_me.wait_task(other)
            })
        };
        assert!(until(|| service_asleep(&scheduler) == 1));
        let noted = Arc::clone(&ran);
        scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| noted.store(true, Ordering::Release)),
        )?;
        assert!(
            until(|| ran.load(Ordering::Acquire)),
            "the task posted for the service was never taken"
        );
        release.store(true, Ordering::Release);
        assert!(matches!(sleeper.join(), Ok(Ok(WaitReport::Done))));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A job in steps whose step waits for the test to let it go, then goes on; it holds a handle
/// of its scheduler — the cycle a job of the registry makes — and notes its drop.
struct HeldStep {
    began: Arc<AtomicBool>,
    release: Arc<AtomicBool>,
    dropped: Arc<AtomicBool>,
    _scheduler: Arc<Scheduler>,
}

impl SteppedJob for HeldStep {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        self.began.store(true, Ordering::Release);
        let _ = until(|| self.release.load(Ordering::Acquire));
        JobStep::Continue
    }
}

impl Drop for HeldStep {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Release);
    }
}

/// A step that runs through a stop that does not wait — asked by a task, which the test thread
/// or the worker of frame runs, whichever takes it first — answers `Continue` once the stop
/// passed: it posts its job no more and lets it go, so that its drop gives its outcome, and every
/// thread of the scheduler ends.
#[test]
fn a_step_running_through_a_stop_that_does_not_wait_gives_its_outcome() {
    within(|| {
        let _alone = alone();
        let (scheduler, bodies) = counted(&SchedulerConfig::for_tests(1, 1))?;
        let (began, release, dropped) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let _released = Released(Arc::clone(&release));
        scheduler.job_spawner().spawn_job(
            Box::new(HeldStep {
                began: Arc::clone(&began),
                release: Arc::clone(&release),
                dropped: Arc::clone(&dropped),
                _scheduler: Arc::clone(&scheduler),
            }),
            JobTraits {
                priority: JobPriority::Normal,
                blocking: false,
            },
        )?;
        assert!(until(|| began.load(Ordering::Acquire)));
        let mut me = scheduler.attach_current_thread(
            AttachedRole::Participant("stopper"),
            CoreOccupancy::Sleeping,
        )?;
        let stopper = Arc::clone(&scheduler);
        let stopped = Arc::new(AtomicBool::new(false));
        let noted = Arc::clone(&stopped);
        scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                let _ = stopper.stop_here();
                noted.store(true, Ordering::Release);
            }),
        )?;
        assert!(until(|| {
            assert!(
                me.pump(NanoDuration(u64::MAX)).is_ok(),
                "the pump was refused"
            );
            stopped.load(Ordering::Acquire)
        }));
        drop(me);
        release.store(true, Ordering::Release);
        assert!(
            until(|| dropped.load(Ordering::Acquire)),
            "the job of the step was never let go"
        );
        drop(scheduler);
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The period of the timers of the tests of time kept.
const TIMER_PERIOD: NanoDuration = NanoDuration(5_000_000);

/// The rounds of `PANICS_ONCE` and of `KEEPS_TIME`, and whether the first panicked: armed by
/// `a_timer_that_panics_leaves_time_kept` alone.
static PANICS_ONCE_FIRED: AtomicU32 = AtomicU32::new(0);
static KEEPS_TIME_FIRED: AtomicU32 = AtomicU32::new(0);
static TIMER_PANICKED: AtomicBool = AtomicBool::new(false);

/// A periodic timer that panics at its first due, and counts the next.
fn panics_once(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    if !TIMER_PANICKED.swap(true, Ordering::AcqRel) {
        panic!("a timer of the test panics at its first due");
    }
    PANICS_ONCE_FIRED.fetch_add(1, Ordering::AcqRel);
}

static PANICS_ONCE: TaskKind = TaskKind {
    name: "test.panics_once",
    run: panics_once,
};

fn keeps_time(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    KEEPS_TIME_FIRED.fetch_add(1, Ordering::AcqRel);
}

static KEEPS_TIME: TaskKind = TaskKind {
    name: "test.keeps_time",
    run: keeps_time,
};

/// A timer of `kind`, first due one period from now, periodic or not.
fn timer(scheduler: &Scheduler, kind: &'static TaskKind, periodic: bool) -> TimerSpec {
    TimerSpec {
        name: kind.name,
        module: ModuleName("test"),
        kind,
        payload: TaskPayload::default(),
        first_due: scheduler
            .clock()
            .now()
            .saturating_add(NanoDuration(TIMER_PERIOD.0)),
        period: periodic.then_some(TIMER_PERIOD),
        tolerance_ns: None,
    }
}

/// CR2, a timer: two periodic timers armed before the panic, on the worker of service that
/// keeps time; one panics at its first due. Both still fire after it, without any arming since:
/// the timer that panicked is armed again, and the deadline was set again.
#[test]
fn a_timer_that_panics_leaves_time_kept() {
    within(|| {
        let (scheduler, bodies) = counted(&SchedulerConfig::for_tests(1, 1))?;
        scheduler.arm_timer(timer(&scheduler, &PANICS_ONCE, true))?;
        scheduler.arm_timer(timer(&scheduler, &KEEPS_TIME, true))?;
        assert!(until(|| TIMER_PANICKED.load(Ordering::Acquire)));
        let kept = KEEPS_TIME_FIRED.load(Ordering::Acquire);
        assert!(
            until(|| PANICS_ONCE_FIRED.load(Ordering::Acquire) >= 2
                && KEEPS_TIME_FIRED.load(Ordering::Acquire) >= kept + 2),
            "time stopped: {} rounds of the timer that panicked, {} of the other",
            PANICS_ONCE_FIRED.load(Ordering::Acquire),
            KEEPS_TIME_FIRED.load(Ordering::Acquire)
        );
        assert!(bodies.none_ended(), "the worker of service ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Whether `ONE_SHOT_PANICS` ran.
static ONE_SHOT_PANICKED: AtomicBool = AtomicBool::new(false);

fn one_shot_panics(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    ONE_SHOT_PANICKED.store(true, Ordering::Release);
    panic!("a timer of one due of the test panics");
}

static ONE_SHOT_PANICS: TaskKind = TaskKind {
    name: "test.one_shot_panics",
    run: one_shot_panics,
};

/// CR2, a timer of one due that panics gives its place back: the list no longer shows it, and
/// `task.max_timers` timers are armed again.
#[test]
fn a_one_shot_timer_that_panics_gives_its_place_back() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.timers.max_timers = 2;
        let (scheduler, _bodies) = counted(&config)?;
        scheduler.arm_timer(timer(&scheduler, &ONE_SHOT_PANICS, false))?;
        assert!(until(|| ONE_SHOT_PANICKED.load(Ordering::Acquire)));
        assert!(
            until(|| scheduler.timer_list().is_empty()),
            "the timer that panicked is still listed"
        );
        // Timers that count nothing: the rounds of `KEEPS_TIME` are another test's measure.
        for _ in 0..config.timers.max_timers {
            scheduler.arm_timer(timer(&scheduler, &DOES_NOTHING, true))?;
        }
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// `task.panic.capture_backtrace` off: a panic of the application on a worker is still taken
/// up — the hook that counts the panics is installed by every start, capture or not — and is
/// counted as one of the application.
#[test]
fn a_panic_of_the_application_is_taken_up_without_capture() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 0);
        config.graph.capture_backtrace = false;
        let (scheduler, bodies, mut me) = on_workers(&config)?;
        let handle = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), panicking())?;
        assert_eq!(me.wait_task(handle), Err(TaskError::TaskPanicked));
        let after = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_| {}))?;
        assert_eq!(me.wait_task(after), Ok(WaitReport::Done));
        assert!(bodies.none_ended(), "the worker ended");
        let status = scheduler.status();
        assert_eq!(
            (
                status.worker_panics_application,
                status.worker_panics_engine
            ),
            (1, 0)
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

thread_local! {
    /// The attachment B of the test of `pump` inside a task, which the task bound to A borrows.
    static ATTACHMENT_B: core::cell::RefCell<Option<AttachedThread>> =
        const { core::cell::RefCell::new(None) };
}

/// What `pump` of B answered from inside the task bound to A.
static PUMP_INSIDE: Mutex<Option<Result<(), TaskError>>> = Mutex::new(None);
/// Whether the task bound to B ran.
static BOUND_TO_B_RAN: AtomicBool = AtomicBool::new(false);

/// The task bound to A: it pumps B, and notes the answer.
fn pumps_b(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let answer = ATTACHMENT_B.with(|cell| {
        cell.borrow_mut()
            .as_mut()
            .map(|b| b.pump(NanoDuration(u64::MAX)).map(drop))
    });
    if let Ok(mut noted) = PUMP_INSIDE.lock() {
        *noted = answer;
    }
}

static PUMPS_B: TaskKind = TaskKind {
    name: "test.pumps_b",
    run: pumps_b,
};

fn bound_to_b(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    BOUND_TO_B_RAN.store(true, Ordering::Release);
}

static BOUND_TO_B: TaskKind = TaskKind {
    name: "test.bound_to_b",
    run: bound_to_b,
};

/// A thread attached twice, A and B, each as `Main` of its own scheduler, each with its task
/// bound: the task bound to A, run by `A.pump`, pumps B — refused at once,
/// `task.wait_inside_task`, the task bound to B not run; out of the task, `B.pump` runs it.
#[test]
fn pump_inside_a_task_is_refused_at_once() {
    within(|| {
        let first = Scheduler::start_with(
            &SchedulerConfig::for_tests(0, 0),
            &one_level(4),
            Box::new(NoThreads),
        )?;
        let second = Scheduler::start_with(
            &SchedulerConfig::for_tests(0, 0),
            &one_level(4),
            Box::new(NoThreads),
        )?;
        let mut a = first.attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)?;
        let b = second.attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)?;
        let (Some(a_id), Some(b_id)) = (a.id(), b.id()) else {
            panic!("both attachments run tasks");
        };
        ATTACHMENT_B.with(|cell| *cell.borrow_mut() = Some(b));
        first.spawn_fixed_to(a_id, &PUMPS_B, TaskPayload::default(), Band::Frame)?;
        second.spawn_fixed_to(b_id, &BOUND_TO_B, TaskPayload::default(), Band::Frame)?;
        assert!(a.pump(NanoDuration(u64::MAX))?.ran >= 1);
        assert_eq!(
            read_noted(&PUMP_INSIDE),
            Some(Err(TaskError::WaitInsideTask))
        );
        assert!(
            !BOUND_TO_B_RAN.load(Ordering::Acquire),
            "the task of B ran inside the task of A"
        );
        let Some(mut b) = ATTACHMENT_B.with(|cell| cell.borrow_mut().take()) else {
            panic!("B is kept");
        };
        assert!(b.pump(NanoDuration(u64::MAX))?.ran >= 1);
        assert!(BOUND_TO_B_RAN.load(Ordering::Acquire));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
