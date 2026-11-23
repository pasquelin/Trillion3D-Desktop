//! Where threads come from and what is known of them (docs/design/ordonnanceur.md §3.11,
//! §3.19, §3.23 points 3 and 6, §3.24 point 6): zero worker threads run everything on the
//! caller, a caller that may not block never waits, a thread of a device is declared and
//! listed, the performance hint receives the period and the durations and costs
//! nothing empty, a value per participant reduces exactly; with zero worker, an attached
//! participant that waits sees the work another posts; two threads that wait for one task
//! never hang. Every test ends within a bound of time, or fails.

mod l2_common;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Barrier, Mutex};
use std::thread::ThreadId;
use std::time::Instant;

use l2_common::{LIMIT, one_level, quiet_config, until, within};
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Count, Counter, DedicatedRole, DedicatedSpec, NativeThreads,
    NoPerfHint, NoThreads, OsThreadId, PerfHintSink, PerfHintState, Scheduler, TaskContext,
    TaskError, TaskHandle, TaskKind, TaskPayload, TaskTraits, ThreadKind, ThreadProvider,
    WaitReport, WorkerLocal,
};
use t3dd_topology::ThreadClass;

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
    closes: AtomicU64,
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

    fn close(&mut self) {
        self.0.closes.fetch_add(1, Ordering::AcqRel);
    }
}

/// A sink of a test that only counts its closes.
struct ClosingSink(Arc<AtomicU64>);

impl PerfHintSink for ClosingSink {
    fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
        PerfHintState::Active
    }

    fn report_actual(&mut self, _work_ns: u64) {}

    fn set_target(&mut self, _target_ns: u64) {}

    fn close(&mut self) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}

fn note_nothing(_ctx: &TaskContext<'_>, _payload: TaskPayload) {}

static NOTE_NOTHING: TaskKind = TaskKind {
    name: "test.nothing",
    run: note_nothing,
};

/// Lots reported by the tests of the performance hint.
const LOTS: u64 = 10_000;

/// Lots reported between two waits for the owner of the session: fewer than its queue holds.
const LOTS_PER_BURST: u64 = 100;

#[test]
fn perf_hint_receives_targets_and_actuals() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let received = Arc::new(Received::default());
        let closed = Arc::new(AtomicU64::new(0));
        scheduler.set_perf_hint(Box::new(RecordingSink(Arc::clone(&received))));
        // The owner of the session, a worker of service, opens it at its rest.
        assert!(until(
            || scheduler.status().perf_hint == PerfHintState::Active
        ));
        assert_eq!(received.threads.load(Ordering::Acquire), 3);
        assert_eq!(
            received.target.load(Ordering::Acquire),
            t3dd_tasks::DEFAULT_FRAME_PERIOD.0
        );
        scheduler.set_target_frame_period(NanoDuration(16_666_667));
        assert!(until(
            || received.target.load(Ordering::Acquire) == 16_666_667
        ));
        // Reported in bursts the queue holds: none is dropped, the owner passes each on.
        let mut lot = 0;
        while lot < LOTS {
            for _ in 0..LOTS_PER_BURST {
                scheduler.report_lot_duration(NanoDuration(lot));
                lot += 1;
            }
            assert!(until(|| {
                // A task of service brings the owner to its rest.
                let _ = scheduler.spawn_fixed(&NOTE_NOTHING, TaskPayload::default(), Band::Service);
                received.actuals.load(Ordering::Acquire) == lot
            }));
        }
        assert_eq!(
            received.actual_sum.load(Ordering::Acquire),
            LOTS * (LOTS - 1) / 2
        );
        // A new sink closes the old one.
        scheduler.set_perf_hint(Box::new(ClosingSink(Arc::clone(&closed))));
        assert!(until(|| received.closes.load(Ordering::Acquire) == 1));
        assert_eq!(closed.load(Ordering::Acquire), 0);
        // Off by the setting: no session, and the sink in force is closed.
        let mut config = quiet_config();
        config.perf_hint = false;
        scheduler.apply(&config, &one_level(4))?;
        scheduler.set_perf_hint(Box::new(RecordingSink(Arc::clone(&received))));
        assert!(until(
            || scheduler.status().perf_hint == PerfHintState::Absent
        ));
        assert_eq!(closed.load(Ordering::Acquire), 1);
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
        // The owner of the session takes the empty sink at its rest.
        assert!(until(|| {
            let _ = scheduler.spawn_fixed(&NOTE_NOTHING, TaskPayload::default(), Band::Service);
            scheduler.status().pool_in_use == 0
        }));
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

/// The round a step of the test below reached.
static STEP_DONE: AtomicU64 = AtomicU64::new(0);

fn mark_step(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    STEP_DONE.store(payload.0[0], Ordering::Release);
}

static MARK_STEP: TaskKind = TaskKind {
    name: "test.mark_step",
    run: mark_step,
};

/// Rounds of the test of two attached participants.
const WAIT_ROUNDS: u64 = 2_000;
/// The delays before the post of the next step, in microseconds: 0 to 199.
const DELAY_STEPS: u64 = 200;

#[test]
fn an_attached_participant_that_waits_sees_what_another_posts() {
    within(|| {
        // Zero worker, and callers that may block: the two attached threads run everything.
        let mut config = quiet_config();
        config.frame_workers = Count::Set(0);
        config.service_workers = Count::Set(0);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let handle: Mutex<Option<TaskHandle>> = Mutex::new(None);
        let missed = AtomicU64::new(0);
        let posted = Barrier::new(3);
        let done = Barrier::new(3);
        std::thread::scope(|scope| {
            for name in ["first", "second"] {
                let (scheduler, handle, posted, done, missed) =
                    (&scheduler, &handle, &posted, &done, &missed);
                scope.spawn(move || {
                    let attached = scheduler.attach_current_thread(
                        AttachedRole::Participant(name),
                        CoreOccupancy::Sleeping,
                    );
                    let Ok(mut me) = attached else {
                        panic!("attached: {:?}", attached.err());
                    };
                    for _ in 0..WAIT_ROUNDS {
                        posted.wait();
                        let waited = handle.lock().ok().and_then(|handle| *handle);
                        if let Some(waited) = waited {
                            // One of the two runs the task, which posts the next step in its
                            // own queue and waits for it: the other, waiting, takes it.
                            if me.wait_task(waited) != Ok(WaitReport::Done) {
                                missed.fetch_add(1, Ordering::AcqRel);
                            }
                        }
                        done.wait();
                    }
                });
            }
            for round in 1..=WAIT_ROUNDS {
                let task = scheduler.spawn_boxed(
                    Band::Service,
                    TaskTraits::default(),
                    Box::new(move |ctx: &TaskContext<'_>| {
                        // A delay that moves from round to round, so that the post falls in
                        // every moment of the other's wait: its search, its spin, its sleep.
                        let delay = Instant::now();
                        while delay.elapsed() < Duration::from_micros(round % DELAY_STEPS) {
                            std::hint::spin_loop();
                        }
                        let posted =
                            ctx.spawn_fixed(&MARK_STEP, TaskPayload([round, 0, 0, 0]), Band::Frame);
                        let started = Instant::now();
                        while posted.is_ok()
                            && STEP_DONE.load(Ordering::Acquire) < round
                            && started.elapsed() < LIMIT
                        {
                            std::hint::spin_loop();
                        }
                    }),
                );
                if let Ok(mut slot) = handle.lock() {
                    *slot = task.ok();
                }
                posted.wait();
                done.wait();
                assert_eq!(STEP_DONE.load(Ordering::Acquire), round, "round {round}");
                assert_eq!(missed.load(Ordering::Acquire), 0, "round {round}");
            }
        });
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn two_threads_that_wait_for_one_task_never_hang() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let release = Arc::new(AtomicBool::new(false));
        let held = Arc::clone(&release);
        // A task of service no attached participant takes, held until the test lets it go.
        let task = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| {
                while !held.load(Ordering::Acquire) {
                    std::thread::yield_now();
                }
            }),
        )?;
        let answers = std::thread::scope(|scope| {
            let waiters: Vec<_> = ["first", "second"]
                .into_iter()
                .map(|name| {
                    let scheduler = &scheduler;
                    scope.spawn(move || {
                        let mut me = scheduler.attach_current_thread(
                            AttachedRole::Participant(name),
                            CoreOccupancy::Sleeping,
                        )?;
                        me.wait_task(task)
                    })
                })
                .collect();
            std::thread::sleep(Duration::from_millis(50));
            release.store(true, Ordering::Release);
            waiters
                .into_iter()
                .map(|waiter| waiter.join().unwrap_or(Err(TaskError::Stopping)))
                .collect::<Vec<_>>()
        });
        // Each is served, or told at once that another waits: one waiter per task.
        assert!(
            answers
                .iter()
                .all(|answer| matches!(answer, Ok(WaitReport::Done) | Err(TaskError::WaitTaken))),
            "{answers:?}"
        );
        assert!(answers.contains(&Ok(WaitReport::Done)), "{answers:?}");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
