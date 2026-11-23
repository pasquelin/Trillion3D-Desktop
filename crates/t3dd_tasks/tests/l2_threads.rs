//! Where threads come from and what is known of them (docs/design/ordonnanceur.md §3.11,
//! §3.19, §3.23 points 3 and 6, §3.24 point 6): zero worker threads run everything on the
//! caller, a caller that may not block never waits, a thread of a device is declared and
//! listed, the conseil de performance receives the period and the durations and costs
//! nothing empty, a value per participant reduces exactly. Every test ends within a bound
//! of time, or fails.

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::ThreadId;
use std::time::Instant;

use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Counter, DedicatedRole, DedicatedSpec, NativeThreads,
    NoPerfHint, NoThreads, OsThreadId, PerfHintSink, PerfHintState, Scheduler, SchedulerConfig,
    TaskContext, TaskError, TaskKind, TaskPayload, TaskTraits, ThreadKind, ThreadProvider,
    WaitReport, WorkerLocal,
};
use t3dd_topology::{CpuTopology, LevelDescription, ThreadClass, TopologyDescription};

/// The bound of time of a test.
const LIMIT: Duration = Duration::from_secs(60);

fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(body());
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(value) => value,
        Err(_) => panic!("the test did not end within {LIMIT:?}"),
    }
}

fn one_level(cores: u16) -> CpuTopology {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", cores)],
        128,
        16_384,
    );
    match CpuTopology::from_description(&description) {
        Ok(topology) => topology,
        Err(error) => panic!("a test topology: {error}"),
    }
}

fn quiet_config() -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config
}

fn until(mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > LIMIT {
            return false;
        }
        std::thread::yield_now();
    }
    true
}

fn counter(status: &t3dd_tasks::SchedulerStatus, which: Counter) -> u64 {
    Counter::ALL
        .iter()
        .position(|counter| *counter == which)
        .map_or(0, |at| status.counters[at])
}

/// The threads the tasks of a test ran on.
static RAN_ON: Mutex<Vec<ThreadId>> = Mutex::new(Vec::new());

fn note_thread(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    if let Ok(mut ran) = RAN_ON.lock() {
        ran.push(std::thread::current().id());
    }
}

static NOTE_THREAD: TaskKind = TaskKind {
    name: "test.note_thread",
    run: note_thread,
};

#[test]
fn zero_worker_threads_run_everything_on_caller() {
    within(|| {
        let scheduler = Scheduler::start_with(&quiet_config(), &one_level(8), Box::new(NoThreads))?;
        let counts = scheduler.worker_counts();
        assert_eq!((counts.frame, counts.service), (0, 0));
        assert_eq!(scheduler.status().live_workers, 0);
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("caller"), CoreOccupancy::Sleeping)?;
        for band in Band::ALL {
            for _ in 0..10 {
                scheduler.spawn_fixed(&NOTE_THREAD, TaskPayload::default(), band)?;
                me.spawn_fixed(&NOTE_THREAD, TaskPayload::default(), band)?;
            }
        }
        let boxed = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(|ctx: &TaskContext<'_>| note_thread(ctx, TaskPayload::default())),
        )?;
        // Where there is no thread, there is no synchronous input or output either.
        let blocking = TaskTraits {
            blocking: true,
            family: None,
        };
        assert_eq!(
            scheduler
                .spawn_boxed(Band::Service, blocking, Box::new(|_| {}))
                .err(),
            Some(TaskError::BlockingWithoutWorker)
        );
        let report = me.pump(NanoDuration(u64::MAX));
        assert!(report.idle);
        assert_eq!(report.ran, 81);
        assert_eq!(me.wait_task(boxed)?, WaitReport::Done);
        let caller = std::thread::current().id();
        let ran = RAN_ON.lock().map(|ran| ran.clone()).unwrap_or_default();
        assert_eq!(ran.len(), 81);
        assert!(ran.iter().all(|thread| *thread == caller));
        // Not one blocking wait.
        assert_eq!(counter(&scheduler.status(), Counter::BlockingWaits), 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The threads of the system, given to a caller that may not block (the main thread of
/// the browser, here played by a test).
struct CallerMayNotBlock;

impl ThreadProvider for CallerMayNotBlock {
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        NativeThreads.spawn(name, stack_bytes, body)
    }

    fn max_threads(&self) -> u32 {
        NativeThreads.max_threads()
    }

    fn caller_may_block(&self) -> bool {
        false
    }
}

#[test]
fn caller_that_may_not_block_never_waits() {
    within(|| {
        let scheduler =
            Scheduler::start_with(&quiet_config(), &one_level(4), Box::new(CallerMayNotBlock))?;
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("page"), CoreOccupancy::Sleeping)?;
        let release = Arc::new(AtomicU64::new(0));
        let held = Arc::clone(&release);
        // A task of service the caller never takes, held until the test lets it go.
        let handle = scheduler.spawn_boxed(
            Band::Deferred,
            TaskTraits::default(),
            Box::new(move |_| {
                while held.load(Ordering::Acquire) == 0 {
                    std::thread::yield_now();
                }
            }),
        )?;
        for _ in 0..1_000 {
            assert_eq!(me.wait_task(handle)?, WaitReport::NotYet);
        }
        release.store(1, Ordering::Release);
        let started = Instant::now();
        loop {
            match me.wait_task(handle)? {
                WaitReport::Done => break,
                WaitReport::NotYet => {
                    assert!(started.elapsed() < LIMIT);
                    std::thread::yield_now();
                }
            }
        }
        assert_eq!(counter(&scheduler.status(), Counter::BlockingWaits), 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn peripheral_thread_declared_and_listed() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let spec = |name, clock, occupancy| DedicatedSpec {
            name,
            role: DedicatedRole::Peripheral { clock },
            class: None,
            stack_bytes: None,
            occupancy,
        };
        let body = || {
            Box::new(|ctx: &t3dd_tasks::DedicatedContext| {
                while !ctx.should_stop() {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }) as Box<dyn FnOnce(&t3dd_tasks::DedicatedContext) + Send>
        };
        let clock = scheduler.spawn_dedicated(
            spec("t3dd-test-clock", true, CoreOccupancy::DuringFrame),
            body(),
        )?;
        let device = scheduler.spawn_dedicated(
            spec("t3dd-test-device", false, CoreOccupancy::Sleeping),
            body(),
        )?;
        assert!(until(|| scheduler.thread_list().iter().any(|record| {
            record.name == "t3dd-test-clock"
                && record.read_back != t3dd_topology::ReadBack::NotReadable
        }) || !cfg!(target_vendor = "apple")));
        let list = scheduler.thread_list();
        let find = |name: &str| list.iter().find(|record| record.name == name).cloned();
        let clock_record = find("t3dd-test-clock").ok_or(TaskError::Stopping)?;
        let device_record = find("t3dd-test-device").ok_or(TaskError::Stopping)?;
        assert_eq!(
            clock_record.kind,
            ThreadKind::Dedicated(DedicatedRole::Peripheral { clock: true })
        );
        assert_eq!(clock_record.requested, ThreadClass::Critical);
        assert_eq!(clock_record.occupancy, CoreOccupancy::DuringFrame);
        assert_eq!(device_record.requested, ThreadClass::Prompt);
        assert_eq!(device_record.occupancy, CoreOccupancy::Sleeping);
        // A dedicated thread takes no task: it has no place of participant.
        assert!(clock_record.participant.is_none() && device_record.participant.is_none());
        assert_eq!(scheduler.status().occupied_units, 1);
        clock.request_stop();
        device.request_stop();
        assert!(until(|| clock.is_finished() && device.is_finished()));
        assert!(
            scheduler
                .thread_list()
                .iter()
                .all(|record| !record.name.starts_with("t3dd-test"))
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// What a sink of a test received.
#[derive(Default)]
struct Received {
    threads: AtomicU64,
    target: AtomicU64,
    actuals: AtomicU64,
    actual_sum: AtomicU64,
}

/// A sink of a test that records.
struct RecordingSink(Arc<Received>);

impl PerfHintSink for RecordingSink {
    fn open(&mut self, threads: &[OsThreadId], target_ns: u64) -> PerfHintState {
        let count = u64::try_from(threads.len()).unwrap_or(u64::MAX);
        self.0.threads.store(count, Ordering::Release);
        self.0.target.store(target_ns, Ordering::Release);
        PerfHintState::Active
    }

    fn report_actual(&mut self, work_ns: u64) {
        self.0.actuals.fetch_add(1, Ordering::AcqRel);
        self.0.actual_sum.fetch_add(work_ns, Ordering::AcqRel);
    }

    fn set_target(&mut self, target_ns: u64) {
        self.0.target.store(target_ns, Ordering::Release);
    }

    fn close(&mut self) {}
}

/// Lots reported by the tests of the conseil.
const LOTS: u64 = 10_000;

#[test]
fn perf_hint_receives_targets_and_actuals() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let received = Arc::new(Received::default());
        scheduler.set_perf_hint(Box::new(RecordingSink(Arc::clone(&received))));
        assert_eq!(scheduler.status().perf_hint, PerfHintState::Active);
        assert_eq!(received.threads.load(Ordering::Acquire), 3);
        assert_eq!(
            received.target.load(Ordering::Acquire),
            t3dd_tasks::DEFAULT_FRAME_PERIOD.0
        );
        scheduler.set_target_frame_period(NanoDuration(16_666_667));
        assert_eq!(received.target.load(Ordering::Acquire), 16_666_667);
        for lot in 0..LOTS {
            scheduler.report_lot_duration(NanoDuration(lot));
        }
        assert_eq!(received.actuals.load(Ordering::Acquire), LOTS);
        assert_eq!(
            received.actual_sum.load(Ordering::Acquire),
            LOTS * (LOTS - 1) / 2
        );
        // Off by the setting: no session.
        let mut config = quiet_config();
        config.perf_hint = false;
        scheduler.apply(&config, &one_level(4))?;
        scheduler.set_perf_hint(Box::new(RecordingSink(Arc::clone(&received))));
        assert_eq!(scheduler.status().perf_hint, PerfHintState::Absent);
        scheduler.report_lot_duration(NanoDuration(1));
        assert_eq!(received.actuals.load(Ordering::Acquire), LOTS);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn perf_hint_empty_costs_nothing() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        scheduler.set_perf_hint(Box::new(NoPerfHint));
        assert_eq!(scheduler.status().perf_hint, PerfHintState::Absent);
        let info = allocation_counter::measure(|| {
            for lot in 0..LOTS {
                scheduler.report_lot_duration(NanoDuration(lot));
            }
            scheduler.set_target_frame_period(NanoDuration(8_333_333));
        });
        assert_eq!(info.count_total, 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

static ADD_ONE_LOCAL: Mutex<Option<Arc<WorkerLocal<u64>>>> = Mutex::new(None);

fn add_one(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let local = ADD_ONE_LOCAL.lock().ok().and_then(|local| local.clone());
    if let Some(local) = local {
        let _ = local.with_mut(ctx, |cell| *cell += 1);
    }
}

static ADD_ONE: TaskKind = TaskKind {
    name: "test.add_one",
    run: add_one,
};

#[test]
fn a_value_per_participant_reduces_exactly() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let local = Arc::new(WorkerLocal::new(&scheduler, || 0_u64));
        assert_eq!(local.len(), scheduler.participant_slots());
        if let Ok(mut slot) = ADD_ONE_LOCAL.lock() {
            *slot = Some(Arc::clone(&local));
        }
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        for _ in 0..1_000 {
            me.spawn_fixed(&ADD_ONE, TaskPayload::default(), Band::Frame)?;
        }
        assert!(until(|| {
            me.pump(NanoDuration(1_000_000));
            scheduler.status().pool_in_use == 0
        }));
        if let Ok(mut slot) = ADD_ONE_LOCAL.lock() {
            *slot = None;
        }
        let mut local = Arc::try_unwrap(local).map_err(|_| TaskError::Stopping)?;
        assert_eq!(local.iter_mut().map(|cell| *cell).sum::<u64>(), 1_000);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
