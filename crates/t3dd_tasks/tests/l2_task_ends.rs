//! A stop asked from one of the threads of the scheduler or from a task never waits for itself,
//! and the end of a task of the reserve is a guard, whatever way it leaves
//! (docs/design/ordonnanceur.md §3.10, §3.24 « 1 bis », §4). Every test waits for a fact,
//! within a bound of time, never for a delay.

mod l2_common;
mod poll;
mod released;

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc};

use l2_common::{one_level, quiet_config, until, within};
use released::Released;
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, Band, CompletionPort, CoreOccupancy, Count, GraphError, NativeThreads,
    OsThreadId, PerfHintSink, PerfHintState, PortId, RunInput, RunOutcome, RunReport, Scheduler,
    SchedulerConfig, TaskContext, TaskError, TaskKind, TaskPayload, TaskTraits, ThreadProvider,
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

/// The settings of a test: `frame` workers of frame and `service` of service, the probe off.
fn workers(frame: u32, service: u32) -> SchedulerConfig {
    let mut config = quiet_config();
    config.frame_workers = Count::Set(frame);
    config.service_workers = Count::Set(service);
    config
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
        let ended = Arc::clone(&self.0.ended);
        self.0.started.fetch_add(1, Ordering::AcqRel);
        NativeThreads.spawn(
            name,
            stack_bytes,
            Box::new(move || {
                let _end = EndOf(ended);
                body();
            }),
        )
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
    journal_lines("stops from one of its threads or from a task")
}

/// The messages of the journal that hold a text, counted.
struct Counting<'a> {
    text: &'a str,
    count: usize,
}

impl t3dd_journal::JournalSink for Counting<'_> {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
            self.count += 1;
        }
    }

    fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
}

/// The messages of the journal that hold `text`, once the records written so far are drained
/// into its history.
fn journal_lines(text: &str) -> usize {
    let _ = t3dd_journal::drain();
    let mut counting = Counting { text, count: 0 };
    let _ = t3dd_journal::read_after(0, &t3dd_journal::JournalFilter::ALL, &mut counting);
    counting.count
}

/// A task that does nothing.
fn nothing(_ctx: &TaskContext<'_>, _payload: TaskPayload) {}

static NOTHING: TaskKind = TaskKind {
    name: "test.nothing",
    run: nothing,
};

/// CR1: the last handle of the scheduler dropped by a task on one of its workers — the stop
/// runs on that worker, waits for no worker, and returns; each thread of the scheduler then
/// ends, the worker that stopped it included.
#[test]
fn last_scheduler_dropped_on_a_worker_returns() {
    within(|| {
        let _alone = alone();
        let (scheduler, bodies) = counted(&workers(1, 0))?;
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
        let (scheduler, bodies) = counted(&workers(1, 0))?;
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
        let read = || left.lock().ok().and_then(|left| *left);
        assert!(until(|| read().is_some()), "the stop never returned");
        assert!(read().is_some_and(|left| left >= 1), "{:?}", read());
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
        let mut config = workers(1, 1);
        config.perf_hint = true;
        config.initial_frame_period = Some(NanoDuration(16_666_667));
        let (scheduler, bodies) = counted(&config)?;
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
        let (scheduler, bodies) = counted(&workers(1, 0))?;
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
        let _ = until(|| {
            let _ = me.pump(NanoDuration(u64::MAX));
            passed.load(Ordering::Acquire)
        });
        assert!(passed.load(Ordering::Acquire), "the stop never returned");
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
        ctx.spawn_fixed(&NOTHING, TaskPayload::default(), Band::Frame) == Err(TaskError::Stopping)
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
        let (scheduler, bodies) = counted(&workers(1, 0))?;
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
        let (scheduler, bodies) = counted(&workers(1, 0))?;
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
        let id = self.id.lock().ok().and_then(|id| *id);
        if let (Some(scheduler), Some(id)) = (self.scheduler.upgrade(), id) {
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
        let (scheduler, _bodies) = counted(&workers(1, 0))?;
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
        let answer = answer.lock().ok().and_then(|answer| *answer);
        assert_eq!(answer, Some(Err(GraphError::UnknownPort)));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The lines of the journal a start without a wait wrote so far.
fn start_lines() -> usize {
    journal_lines("starts from a task or on a worker")
}

/// The start of a scheduler inside a task of another waits for none of its workers and says it
/// once in the journal, at the level `info`.
#[test]
fn a_start_without_wait_says_it_once() {
    within(|| {
        let _alone = alone();
        let before = start_lines();
        let (first, bodies) = counted(&workers(1, 0))?;
        let started = Arc::new(Mutex::new(None));
        let noted = Arc::clone(&started);
        first.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                let second = Scheduler::start(&workers(2, 0), &one_level(8));
                if let Ok(mut started) = noted.lock() {
                    *started = Some(second.map(|second| second.worker_counts().frame));
                }
            }),
        )?;
        let read = || started.lock().ok().and_then(|started| *started);
        assert!(until(|| read().is_some()), "the start never returned");
        assert_eq!(read(), Some(Ok(2)));
        assert_eq!(start_lines(), before + 1);
        drop(first);
        assert!(bodies.all_ended(), "a thread of the scheduler never ended");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
