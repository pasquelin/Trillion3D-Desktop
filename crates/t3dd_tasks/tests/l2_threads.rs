//! Where threads come from and what is known of them (docs/design/ordonnanceur.md §3.11,
//! §3.19, §3.23 points 3 and 6, §3.24 point 6): zero worker threads run everything on the
//! caller, a caller that may not block never waits, a thread of a device is declared and
//! listed, the performance hint receives the period and the durations and costs
//! nothing empty, a value per participant reduces exactly; with zero worker, an attached
//! participant that waits sees the work another posts; two threads that wait for one task
//! never hang. Every test ends within a bound of time, or fails.

mod image_period;
mod l2_common;
mod poll;
mod released;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Barrier, Mutex};
use std::thread::ThreadId;
use std::time::Instant;

use l2_common::{LIMIT, levels, one_level, quiet_config, until, within};
use released::Released;
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CoreOccupancy, Count, Counter, DedicatedRole,
    DedicatedSpec, Family, NativeThreads, NoPerfHint, NoThreads, OsThreadId, PerfHintSink,
    PerfHintState, Scheduler, TaskContext, TaskError, TaskHandle, TaskKind, TaskPayload,
    TaskTraits, ThreadKind, ThreadProvider, WaitReport, WorkerLocal,
};
use t3dd_topology::ThreadClass;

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
        assert_eq!(
            report.map(|report| (report.idle, report.ran)),
            Ok((true, 81))
        );
        assert_eq!(me.wait_task(boxed)?, WaitReport::Done);
        let caller = std::thread::current().id();
        let ran = RAN_ON.lock().map(|ran| ran.clone()).unwrap_or_default();
        assert_eq!(ran.len(), 81);
        assert!(ran.iter().all(|thread| *thread == caller));
        // Not one blocking wait.
        assert_eq!(scheduler.status().counter(Counter::BlockingWaits), 0);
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
        assert_eq!(scheduler.status().counter(Counter::BlockingWaits), 0);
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
    opens: AtomicU64,
    closes: AtomicU64,
}

/// A sink of a test that records.
struct RecordingSink(Arc<Received>);

impl PerfHintSink for RecordingSink {
    fn open(&mut self, threads: &[OsThreadId], target_ns: u64) -> PerfHintState {
        self.0.opens.fetch_add(1, Ordering::AcqRel);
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

fn note_nothing(_ctx: &TaskContext<'_>, _payload: TaskPayload) {}

static NOTE_NOTHING: TaskKind = TaskKind {
    name: "test.nothing",
    run: note_nothing,
};

/// Lots reported by the tests of the performance hint.
const LOTS: u64 = 10_000;

/// The places of the queue of the reports in the tests.
const QUEUE_SLOTS: u32 = 64;
/// Lots reported between two waits for the owner of the session: fewer than half its queue,
/// so that none is dropped.
const LOTS_PER_BURST: u64 = 16;
/// The period of the image the facade gives at start in the test of the performance hint.
const INITIAL_PERIOD: NanoDuration = image_period::IMAGE_PERIOD;

#[test]
fn perf_hint_receives_targets_and_actuals() {
    within(|| {
        let mut config = quiet_config();
        config.perf_hint_queue_slots = QUEUE_SLOTS;
        // The period the facade gives from the rate of the main track.
        config.initial_frame_period = Some(INITIAL_PERIOD);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let received = Arc::new(Received::default());
        let second = Arc::new(Received::default());
        scheduler.set_perf_hint(Box::new(RecordingSink(Arc::clone(&received))));
        // The owner of the session, a worker of service, opens it at its rest.
        assert!(until(
            || scheduler.status().perf_hint == PerfHintState::Active
        ));
        assert_eq!(received.threads.load(Ordering::Acquire), 3);
        assert_eq!(received.target.load(Ordering::Acquire), INITIAL_PERIOD.0);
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
        scheduler.set_perf_hint(Box::new(RecordingSink(Arc::clone(&second))));
        assert!(until(|| received.closes.load(Ordering::Acquire) == 1));
        assert_eq!(second.closes.load(Ordering::Acquire), 0);
        assert!(until(
            || scheduler.status().perf_hint == PerfHintState::Active
        ));
        // Turned off by the setting: the session in force is closed at once, without a new
        // sink; turned on again, it reopens.
        config.perf_hint = false;
        scheduler.apply(&config, &one_level(4))?;
        assert!(until(|| second.closes.load(Ordering::Acquire) == 1
            && scheduler.status().perf_hint == PerfHintState::Absent));
        config.perf_hint = true;
        scheduler.apply(&config, &one_level(4))?;
        assert!(until(
            || scheduler.status().perf_hint == PerfHintState::Active
        ));
        assert_eq!(second.opens.load(Ordering::Acquire), 2);
        // Off, a new sink is not opened, and the one in force is closed.
        config.perf_hint = false;
        scheduler.apply(&config, &one_level(4))?;
        scheduler.set_perf_hint(Box::new(RecordingSink(Arc::clone(&received))));
        assert!(until(|| second.closes.load(Ordering::Acquire) == 2
            && scheduler.status().perf_hint == PerfHintState::Absent));
        scheduler.report_lot_duration(NanoDuration(1));
        assert_eq!(received.actuals.load(Ordering::Acquire), LOTS);
        assert_eq!(received.opens.load(Ordering::Acquire), 1);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn perf_hint_empty_costs_nothing() {
    within(|| {
        // A period known: a session opens only with its target.
        let mut config = quiet_config();
        config.initial_frame_period = Some(INITIAL_PERIOD);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let before = Arc::new(Received::default());
        scheduler.set_perf_hint(Box::new(RecordingSink(Arc::clone(&before))));
        assert!(until(
            || scheduler.status().perf_hint == PerfHintState::Active
        ));
        // Posted once: the owner takes the empty sink, which closes the one before.
        scheduler.set_perf_hint(Box::new(NoPerfHint));
        assert!(until(|| before.closes.load(Ordering::Acquire) == 1
            && scheduler.status().perf_hint == PerfHintState::Absent));
        let info = allocation_counter::measure(|| {
            for lot in 0..LOTS {
                scheduler.report_lot_duration(NanoDuration(lot));
            }
            scheduler.set_target_frame_period(image_period::IMAGE_PERIOD);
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
            assert!(me.pump(NanoDuration(1_000_000)).is_ok());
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
            // One waits, asleep; the other was told at once that the task has its waiter.
            let waited = until(|| {
                scheduler.status().counter(Counter::BlockingWaits) >= 1
                    && waiters.iter().any(|waiter| waiter.is_finished())
            });
            release.store(true, Ordering::Release);
            assert!(waited, "nobody waits, or nobody was told");
            waiters
                .into_iter()
                .map(|waiter| waiter.join().unwrap_or(Err(TaskError::Stopping)))
                .collect::<Vec<_>>()
        });
        // One is served, the other told at once that another waits: one waiter per task.
        assert!(answers.contains(&Ok(WaitReport::Done)), "{answers:?}");
        assert!(answers.contains(&Err(TaskError::WaitTaken)), "{answers:?}");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Rounds of the test of the main thread that leaves.
const LEAVE_ROUNDS: u32 = 200;

#[test]
fn the_main_thread_leaves_without_losing_a_task() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        for round in 0..LEAVE_ROUNDS {
            let (id_sender, id_receiver) = std::sync::mpsc::channel();
            let gone = AtomicBool::new(false);
            std::thread::scope(|scope| {
                let (scheduler, gone) = (&scheduler, &gone);
                let main = scope.spawn(move || {
                    let main = scheduler
                        .attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping);
                    let _ = id_sender.send(main.as_ref().ok().and_then(AttachedThread::id));
                    // It leaves while the poster posts to it.
                    std::thread::yield_now();
                    drop(main);
                    gone.store(true, Ordering::Release);
                });
                let id = id_receiver.recv_timeout(LIMIT / 2).ok().flatten();
                assert!(
                    id.is_some(),
                    "round {round}: the main thread did not attach"
                );
                // Posts until the thread is gone, and a few after: each is run, refused, or
                // left with the thread, finished.
                let mut after = 0;
                while let Some(id) = id
                    && after < 8
                {
                    let _ = scheduler.spawn_fixed_to(
                        id,
                        &NOTE_NOTHING,
                        TaskPayload::default(),
                        Band::Frame,
                    );
                    if gone.load(Ordering::Acquire) {
                        after += 1;
                    }
                }
                assert!(main.join().is_ok());
            });
            // Not one task of the reserve is left behind.
            assert_eq!(scheduler.status().pool_in_use, 0, "round {round}");
        }
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Tasks of a burst run on a frame worker.
static ON_FRAME_WORKER: AtomicU64 = AtomicU64::new(0);
static BURST_RAN: AtomicU64 = AtomicU64::new(0);

fn note_frame_worker(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let on_worker = std::thread::current()
        .name()
        .is_some_and(|name| name.contains("frame"));
    if on_worker {
        ON_FRAME_WORKER.fetch_add(1, Ordering::AcqRel);
    }
    BURST_RAN.fetch_add(1, Ordering::AcqRel);
}

static NOTE_FRAME_WORKER: TaskKind = TaskKind {
    name: "test.note_frame_worker",
    run: note_frame_worker,
};

/// Tasks of the burst.
const BURST: u64 = 256;

#[test]
fn a_burst_posted_while_an_attached_thread_waits_wakes_the_workers() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(2);
        config.service_workers = Count::Set(1);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let release = Arc::new(AtomicBool::new(false));
        let held = Arc::clone(&release);
        let task = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| {
                while !held.load(Ordering::Acquire) {
                    std::thread::yield_now();
                }
            }),
        )?;
        std::thread::scope(|scope| {
            let waiter = scope.spawn(|| {
                let mut me = scheduler.attach_current_thread(
                    AttachedRole::Participant("waiter"),
                    CoreOccupancy::Sleeping,
                )?;
                me.wait_task(task)
            });
            // The waiter asleep among the sleepers of the frame, a burst of frame tasks.
            let asleep = until(|| scheduler.status().counter(Counter::BlockingWaits) >= 1);
            for _ in 0..BURST {
                if scheduler
                    .spawn_fixed(&NOTE_FRAME_WORKER, TaskPayload::default(), Band::Frame)
                    .is_err()
                {
                    break;
                }
            }
            let ran = until(|| BURST_RAN.load(Ordering::Acquire) == BURST);
            release.store(true, Ordering::Release);
            assert!(asleep && ran, "asleep {asleep}, ran {ran}");
            assert_eq!(waiter.join().ok(), Some(Ok(WaitReport::Done)));
        });
        // The workers of the frame were woken: the burst is not left to the waiter alone.
        assert!(ON_FRAME_WORKER.load(Ordering::Acquire) > 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

static TIMER_STARTED: AtomicBool = AtomicBool::new(false);
static TIMER_FIRED: AtomicBool = AtomicBool::new(false);

fn fire(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    TIMER_FIRED.store(true, Ordering::Release);
}

static FIRE: TaskKind = TaskKind {
    name: "test.fire",
    run: fire,
};

#[test]
fn an_attached_waiter_keeps_time_without_service_workers() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(0);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        // A task of a frame, on the frame worker, that waits for a timer.
        let task = scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(|_| {
                TIMER_STARTED.store(true, Ordering::Release);
                let started = Instant::now();
                while !TIMER_FIRED.load(Ordering::Acquire) && started.elapsed() < LIMIT {
                    std::thread::yield_now();
                }
            }),
        )?;
        assert!(until(|| TIMER_STARTED.load(Ordering::Acquire)));
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("waiter"), CoreOccupancy::Sleeping)?;
        let at = t3dd_base::Nanos(scheduler.clock().now().0 + 20_000_000);
        scheduler.wake_service_at(at, &FIRE, TaskPayload::default());
        // Without a worker of service, the waiter is the keeper of time: it wakes at the
        // deadline, runs what is due, and the task it waits for ends.
        assert_eq!(me.wait_task(task)?, WaitReport::Done);
        assert!(TIMER_FIRED.load(Ordering::Acquire));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The thread the timer of a hand-over fired on, by attempt.
static HANDED_FIRED_ON: Mutex<Option<String>> = Mutex::new(None);

fn fire_handed(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    let name = std::thread::current()
        .name()
        .map(str::to_owned)
        .unwrap_or_default();
    if let Ok(mut fired) = HANDED_FIRED_ON.lock() {
        *fired = Some(name);
    }
}

/// The name of the thread the timer fired on, once it fired.
fn handed_fired_on() -> Option<String> {
    HANDED_FIRED_ON.lock().ok().and_then(|fired| fired.clone())
}

static FIRE_HANDED: TaskKind = TaskKind {
    name: "test.fire_handed",
    run: fire_handed,
};

/// Fixed (structure): the name the scheduler gives the thread of the timekeeper.
const TIMEKEEPER_THREAD: &str = "t3dd-timekeeper";

/// The threads of the system, but never the thread of the timekeeper: the keepers of time hand
/// a deadline over among themselves, as where the provider refuses that thread.
struct WithoutTimekeeper;

impl ThreadProvider for WithoutTimekeeper {
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        if name == TIMEKEEPER_THREAD {
            return Err(TaskError::ThreadSpawnFailed {
                reason: "the test refuses the thread of the timekeeper",
            });
        }
        NativeThreads.spawn(name, stack_bytes, body)
    }

    fn max_threads(&self) -> u32 {
        NativeThreads.max_threads()
    }

    fn caller_may_block(&self) -> bool {
        NativeThreads.caller_may_block()
    }
}

/// One play of the hand-over with a timer `deadline_ns` away: the thread it fired on.
fn hand_over_once(deadline_ns: u64) -> Result<String, TaskError> {
    if let Ok(mut fired) = HANDED_FIRED_ON.lock() {
        *fired = None;
    }
    let mut config = quiet_config();
    let topology = one_level(4);
    config.frame_workers = Count::Set(1);
    config.service_workers = Count::Set(0);
    // No thread of the timekeeper fires the timer: the keepers of time hand it over among
    // themselves.
    let scheduler = Scheduler::start_with(&config, &topology, Box::new(WithoutTimekeeper))?;
    // A task of a frame, on the frame worker, held until the test lets it go.
    let (started, release) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let (running, held) = (Arc::clone(&started), Arc::clone(&release));
    let task = scheduler.spawn_boxed(
        Band::Frame,
        TaskTraits::default(),
        Box::new(move |_| {
            running.store(true, Ordering::Release);
            let since = Instant::now();
            while !held.load(Ordering::Acquire) && since.elapsed() < LIMIT {
                std::thread::yield_now();
            }
        }),
    )?;
    assert!(until(|| started.load(Ordering::Acquire)));
    std::thread::scope(|scope| {
        let (scheduler, config, topology) = (&scheduler, &mut config, &topology);
        let waiter = scope.spawn(move || {
            let mut me = scheduler.attach_current_thread(
                AttachedRole::Participant("waiter"),
                CoreOccupancy::Sleeping,
            )?;
            let at = t3dd_base::Nanos(scheduler.clock().now().0 + deadline_ns);
            scheduler.wake_service_at(at, &FIRE_HANDED, TaskPayload::default());
            me.wait_task(task)
        });
        // The waiter asleep as the keeper, a worker of service comes and sleeps too: the
        // role is the waiter's, the worker keeps nothing.
        let asleep = until(|| scheduler.status().counter(Counter::BlockingWaits) >= 1);
        config.service_workers = Count::Set(1);
        let applied = scheduler.apply(config, topology).map(drop);
        let service = Family::ALL
            .iter()
            .position(|family| *family == Family::Service)
            .unwrap_or(1);
        let both_asleep = until(|| scheduler.status().asleep[service] >= 2);
        // The wait ends: the waiter gives the role back, and wakes the worker of service.
        release.store(true, Ordering::Release);
        assert!(asleep && both_asleep && applied.is_ok());
        assert_eq!(waiter.join().ok(), Some(Ok(WaitReport::Done)));
    });
    // The role, not the hour: the timer fires.
    assert!(until(|| handed_fired_on().is_some()), "the timer was lost");
    Ok(handed_fired_on().unwrap_or_default())
}

/// Timers of the plays, in nanoseconds: a machine that stalls past one gets a longer one.
const HAND_OVER_DEADLINES: [u64; 3] = [1_000_000_000, 5_000_000_000, 20_000_000_000];

#[test]
fn an_attached_keeper_hands_its_timer_to_the_service_when_its_wait_ends_early() {
    within(|| {
        // The timer fires on the worker of service when the waiter's wait ends first. Had
        // the machine stalled past the deadline, the waiter fired it itself, rightly: that
        // play says nothing of the hand-over, and the next one waits longer.
        let mut fired_on = Vec::new();
        for deadline in HAND_OVER_DEADLINES {
            let on = hand_over_once(deadline)?;
            if on.contains("service") {
                return Ok(());
            }
            fired_on.push(on);
        }
        panic!("never fired on the service: {fired_on:?}");
    })
    .unwrap_or_else(|error: TaskError| panic!("{error}"));
}

/// Steps of the frame family posted while a run is closed and an attached thread waits.
const SHELF_STEPS: usize = 200;

#[test]
fn a_frame_shelf_post_while_an_attached_thread_waits_reaches_the_frame_worker() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let release = Arc::new(AtomicBool::new(false));
        let held = Arc::clone(&release);
        let task = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| {
                while !held.load(Ordering::Acquire) {
                    std::thread::yield_now();
                }
            }),
        )?;
        let frame_family = TaskTraits {
            blocking: false,
            family: Some(Family::Frame),
        };
        std::thread::scope(|scope| {
            let scheduler = &scheduler;
            let waiter = scope.spawn(move || {
                let mut me = scheduler.attach_current_thread(
                    AttachedRole::Participant("waiter"),
                    CoreOccupancy::Sleeping,
                )?;
                me.wait_task(task)
            });
            let asleep = until(|| scheduler.status().counter(Counter::BlockingWaits) >= 1);
            // Each step goes to the shelf of steps: the worker of service is busy, so the post
            // wakes a worker of frame between two runs (amendment 21 point 7); a wake that
            // reaches the waiter, which does not take it, is passed on.
            let mut all_ran = asleep;
            for _ in 0..SHELF_STEPS {
                let Ok(step) =
                    scheduler.spawn_boxed(Band::Deferred, frame_family, Box::new(|_| {}))
                else {
                    all_ran = false;
                    break;
                };
                if !until(|| scheduler.is_finished(step)) {
                    all_ran = false;
                    break;
                }
            }
            release.store(true, Ordering::Release);
            assert!(asleep && all_ran, "asleep {asleep}, all ran {all_ran}");
            assert_eq!(waiter.join().ok(), Some(Ok(WaitReport::Done)));
        });
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Posts on the shelf of steps, and the wakes two waiting attached threads may
/// take between them for each: a handful.
const SHELF_POSTS: u64 = 50;
const FEW_WAKES_PER_POST: u64 = 3;

#[test]
fn two_attached_waiters_never_pass_a_wake_back_and_forth() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        // The service never takes a task of a frame: each worker holds its own.
        config.service_helps_frame = t3dd_tasks::Choice::Off;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let release = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicU64::new(0));
        let held = |release: &Arc<AtomicBool>, band| {
            let (release, running) = (Arc::clone(release), Arc::clone(&running));
            scheduler.spawn_boxed(
                band,
                TaskTraits::default(),
                Box::new(move |_| {
                    running.fetch_add(1, Ordering::AcqRel);
                    while !release.load(Ordering::Acquire) {
                        std::thread::yield_now();
                    }
                }),
            )
        };
        // The frame worker busy; two tasks of service the attached threads wait for (the
        // worker of service runs one, the other waits on its shelf).
        let busy = held(&release, Band::Frame)?;
        let first = held(&release, Band::Service)?;
        // Both workers busy before any attached thread comes: none of these is theirs.
        assert!(until(|| running.load(Ordering::Acquire) == 2));
        let second = held(&release, Band::Service)?;
        let frame_family = TaskTraits {
            blocking: false,
            family: Some(Family::Frame),
        };
        let outcome = std::thread::scope(|scope| {
            let scheduler = &scheduler;
            let waiters: Vec<_> = [("first", first), ("second", second)]
                .into_iter()
                .map(|(name, task)| {
                    scope.spawn(move || {
                        let mut me = scheduler.attach_current_thread(
                            AttachedRole::Participant(name),
                            CoreOccupancy::Sleeping,
                        )?;
                        me.wait_task(task)
                    })
                })
                .collect();
            let asleep = until(|| scheduler.status().counter(Counter::BlockingWaits) >= 2);
            let before = scheduler.status().counter(Counter::BlockingWaits);
            // Posts on the shelf of steps, which the attached threads do not take while workers
            // of service exist; the frame worker and the worker of service are busy.
            let mut posted = true;
            for _ in 0..SHELF_POSTS {
                posted &= scheduler
                    .spawn_boxed(Band::Deferred, frame_family, Box::new(|_| {}))
                    .is_ok();
                std::thread::sleep(Duration::from_millis(10));
            }
            let wakes = scheduler.status().counter(Counter::BlockingWaits) - before;
            release.store(true, Ordering::Release);
            let answers: Vec<_> = waiters
                .into_iter()
                .map(|waiter| waiter.join().unwrap_or(Err(TaskError::Stopping)))
                .collect();
            (asleep, posted, wakes, answers)
        });
        let (asleep, posted, wakes, answers) = outcome;
        assert!(asleep && posted, "asleep {asleep}, posted {posted}");
        assert!(
            wakes <= SHELF_POSTS * FEW_WAKES_PER_POST,
            "{wakes} sleeps for {SHELF_POSTS} posts: a wake passed back and forth"
        );
        assert!(
            answers.iter().all(|answer| *answer == Ok(WaitReport::Done)),
            "{answers:?}"
        );
        assert!(until(|| scheduler.is_finished(busy)));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

fn never_due(_ctx: &TaskContext<'_>, _payload: TaskPayload) {}

static NEVER_DUE: TaskKind = TaskKind {
    name: "test.never_due",
    run: never_due,
};

/// Deadlines set again while a worker of service keeps time.
const REARMS: u64 = 20;

#[test]
fn a_deadline_set_again_wakes_no_second_worker_of_service() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(2);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let far = || t3dd_base::Nanos(scheduler.clock().now().0 + 60_000_000_000);
        // A worker of service becomes the keeper of a far deadline; the other sleeps.
        scheduler.wake_service_at(far(), &NEVER_DUE, TaskPayload::default());
        std::thread::sleep(Duration::from_millis(50));
        let before = scheduler.status().counter(Counter::WakesReceived);
        // Set again and again: only the keeper is told; it keeps the role.
        for _ in 0..REARMS {
            scheduler.wake_service_at(far(), &NEVER_DUE, TaskPayload::default());
            std::thread::sleep(Duration::from_millis(2));
        }
        std::thread::sleep(Duration::from_millis(50));
        let woken = scheduler.status().counter(Counter::WakesReceived) - before;
        assert!(
            woken < REARMS / 2,
            "{woken} workers woken for {REARMS} deadlines set again"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Posts a task of `band` on `scheduler` that holds its worker until `release`, and waits
/// until it runs.
fn hold(
    scheduler: &Scheduler,
    band: Band,
    release: &Arc<AtomicBool>,
) -> Result<TaskHandle, TaskError> {
    hold_with(scheduler, band, TaskTraits::default(), release)
}

/// `hold`, for a task of `traits`.
fn hold_with(
    scheduler: &Scheduler,
    band: Band,
    traits: TaskTraits,
    release: &Arc<AtomicBool>,
) -> Result<TaskHandle, TaskError> {
    let started = Arc::new(AtomicBool::new(false));
    let (running, held) = (Arc::clone(&started), Arc::clone(release));
    let handle = scheduler.spawn_boxed(
        band,
        traits,
        Box::new(move |_| {
            running.store(true, Ordering::Release);
            let since = Instant::now();
            while !held.load(Ordering::Acquire) && since.elapsed() < LIMIT {
                std::thread::yield_now();
            }
        }),
    )?;
    assert!(until(|| started.load(Ordering::Acquire)));
    Ok(handle)
}

/// Waits until `count` of `scheduler` rests for a whole window: nobody turns idle.
fn settles(scheduler: &Scheduler, count: Counter) -> bool {
    until(|| {
        let before = scheduler.status().counter(count);
        std::thread::sleep(Duration::from_millis(200));
        scheduler.status().counter(count) == before
    })
}

/// The machine of a test of the tail rule: two levels, where the rule is on by itself — a
/// configuration may not force it, `task.tail_fast_only` offers `auto` and `off` only. The
/// service of the standard class: these tests watch the slow helper sleep and run, which the
/// lowest class may keep off the cores of a loaded machine.
fn tail_machine() -> t3dd_topology::CpuTopology {
    levels(&[("Performance", 2), ("Efficiency", 2)])
}

#[test]
fn a_slow_worker_does_not_turn_before_a_single_frame_task() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        config.service_helps_frame = t3dd_tasks::Choice::On;
        config.service_class = Some(t3dd_topology::ThreadClass::Standard);
        let scheduler = Scheduler::start(&config, &tail_machine())?;
        let release = Arc::new(AtomicBool::new(false));
        // The frame worker busy; one task of a frame waits: the slow worker of service leaves
        // the last task to the fast family, so it does not take it — nor turns before it.
        let busy = hold(&scheduler, Band::Frame, &release)?;
        scheduler.spawn_fixed(&NOTE_NOTHING, TaskPayload::default(), Band::Frame)?;
        let rested = settles(&scheduler, Counter::EmptySearches);
        release.store(true, Ordering::Release);
        assert!(
            rested,
            "the slow worker turns before a task it does not take"
        );
        assert!(until(|| scheduler.is_finished(busy)));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn an_attached_thread_sleeps_before_blocking_tasks_it_does_not_take() {
    within(|| {
        let mut config = quiet_config();
        let topology = one_level(4);
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        config.max_blocking = Count::Set(2);
        let scheduler = Scheduler::start(&config, &topology)?;
        let release = Arc::new(AtomicBool::new(false));
        // The worker of service busy; blocking tasks wait on their shelf; then the service
        // goes to zero: an attached thread does not take blocking tasks, and sleeps.
        let long = hold(&scheduler, Band::Service, &release)?;
        let blocking = TaskTraits {
            blocking: true,
            family: None,
        };
        for _ in 0..2 {
            scheduler.spawn_boxed(Band::Deferred, blocking, Box::new(|_| {}))?;
        }
        config.service_workers = Count::Set(0);
        scheduler.apply(&config, &topology)?;
        let slept = std::thread::scope(|scope| {
            let scheduler = &scheduler;
            let waiter = scope.spawn(move || {
                let mut me = scheduler.attach_current_thread(
                    AttachedRole::Participant("waiter"),
                    CoreOccupancy::Sleeping,
                )?;
                me.wait_task(long)
            });
            let slept = until(|| scheduler.status().counter(Counter::BlockingWaits) >= 1);
            release.store(true, Ordering::Release);
            assert_eq!(waiter.join().ok(), Some(Ok(WaitReport::Done)));
            slept
        });
        assert!(slept, "the attached thread turns before blocking tasks");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A step waits on the shelf of steps — a run open, so the frame does not take it; the worker
/// of service held — when the frame family goes to zero: the shelf stays the service's, and
/// the step runs once the service is free, never waiting for a frame worker that is gone
/// (amendment 21 point 7).
#[test]
fn a_frame_family_gone_never_leaves_a_step_waiting() {
    within(|| {
        let mut config = quiet_config();
        let topology = one_level(4);
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        let scheduler = Scheduler::start(&config, &topology)?;
        scheduler.open_frame_run();
        let release = Arc::new(AtomicBool::new(false));
        let busy = hold(&scheduler, Band::Service, &release)?;
        let frame_family = TaskTraits {
            blocking: false,
            family: Some(Family::Frame),
        };
        let step = scheduler.spawn_boxed(Band::Deferred, frame_family, Box::new(|_| {}))?;
        std::thread::sleep(Duration::from_millis(50));
        let waited = !scheduler.is_finished(step);
        config.frame_workers = Count::Set(0);
        let applied = scheduler.apply(&config, &topology).map(drop);
        release.store(true, Ordering::Release);
        let ran = until(|| scheduler.is_finished(step));
        assert!(until(|| scheduler.is_finished(busy)));
        scheduler.close_frame_run();
        assert!(waited, "the step did not wait: nothing was proved");
        assert!(applied.is_ok());
        assert!(ran, "the shelf waited for a frame worker that is gone");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The wakes of workers of service for one task posted, a deadline set or not.
fn wakes_for_one_task(deadline: bool) -> Result<u64, TaskError> {
    let mut config = quiet_config();
    config.frame_workers = Count::Set(1);
    config.service_workers = Count::Set(2);
    let scheduler = Scheduler::start(&config, &one_level(4))?;
    let service = Family::ALL
        .iter()
        .position(|family| *family == Family::Service)
        .unwrap_or(1);
    assert!(until(|| scheduler.status().asleep[service] >= 2));
    if deadline {
        let at = t3dd_base::Nanos(scheduler.clock().now().0 + 60_000_000_000);
        scheduler.wake_service_at(at, &NOTE_NOTHING, TaskPayload::default());
        assert!(until(|| scheduler.status().asleep[service] >= 2));
    }
    let before = scheduler.status().counter(Counter::WakesReceived);
    scheduler.spawn_fixed(&NOTE_NOTHING, TaskPayload::default(), Band::Service)?;
    assert!(until(|| scheduler.status().pool_in_use == 0));
    assert!(until(|| scheduler.status().asleep[service] >= 2));
    Ok(scheduler.status().counter(Counter::WakesReceived) - before)
}

#[test]
fn a_keeper_costs_no_wake_for_a_task() {
    within(|| {
        // The same task, a keeper of time or not: the keeper adds no wake of its own.
        let without = wakes_for_one_task(false)?;
        let with = wakes_for_one_task(true)?;
        assert_eq!(with, without, "the keeper added wakes for one task");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn more_blocking_places_wake_the_workers_for_the_tasks_waiting() {
    within(|| {
        let mut config = quiet_config();
        let topology = one_level(6);
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(3);
        config.max_blocking = Count::Set(1);
        let scheduler = Scheduler::start(&config, &topology)?;
        let release = Arc::new(AtomicBool::new(false));
        let started = Arc::new(AtomicU64::new(0));
        let blocking = TaskTraits {
            blocking: true,
            family: None,
        };
        // Three blocking tasks, held: one place of blocking task, so one runs, two wait.
        for _ in 0..3 {
            let (release, started) = (Arc::clone(&release), Arc::clone(&started));
            scheduler.spawn_boxed(
                Band::Deferred,
                blocking,
                Box::new(move |_| {
                    started.fetch_add(1, Ordering::AcqRel);
                    let since = Instant::now();
                    while !release.load(Ordering::Acquire) && since.elapsed() < LIMIT {
                        std::thread::yield_now();
                    }
                }),
            )?;
        }
        let one = until(|| started.load(Ordering::Acquire) == 1);
        // Whoever was woken has gone back to sleep: two tasks wait, nobody looks at them.
        std::thread::sleep(Duration::from_millis(100));
        let waiting = started.load(Ordering::Acquire) == 1;
        // Three places now: the workers are told, and the two tasks run without another post.
        config.max_blocking = Count::Set(3);
        let applied = scheduler.apply(&config, &topology).map(drop);
        let all = until(|| started.load(Ordering::Acquire) == 3);
        release.store(true, Ordering::Release);
        assert!(
            one && waiting && applied.is_ok(),
            "one {one}, waiting {waiting}"
        );
        assert!(all, "the tasks waiting were not told of the new places");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_single_frame_task_wakes_no_slow_helper() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        config.service_helps_frame = t3dd_tasks::Choice::On;
        config.service_class = Some(t3dd_topology::ThreadClass::Standard);
        let scheduler = Scheduler::start(&config, &tail_machine())?;
        let release = Arc::new(AtomicBool::new(false));
        // The frame worker busy, the worker of service asleep.
        let busy = hold(&scheduler, Band::Frame, &release)?;
        let service = Family::ALL
            .iter()
            .position(|family| *family == Family::Service)
            .unwrap_or(1);
        let asleep = until(|| scheduler.status().asleep[service] >= 1);
        let before = scheduler.status().counter(Counter::WakesReceived);
        // One task of a frame: the slow helper leaves the last task to the fast family, so
        // the post does not wake it.
        scheduler.spawn_fixed(&NOTE_NOTHING, TaskPayload::default(), Band::Frame)?;
        std::thread::sleep(Duration::from_millis(100));
        let woken = scheduler.status().counter(Counter::WakesReceived) - before;
        release.store(true, Ordering::Release);
        assert!(asleep, "the worker of service never slept");
        assert_eq!(woken, 0, "a slow helper woken for a task it leaves");
        assert!(until(|| scheduler.is_finished(busy)));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The tasks of a frame a slow helper ran, by test: from outside, from a participant's queue.
static HELPED: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

fn helped(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    if let Some(count) = usize::try_from(payload.0[0])
        .ok()
        .and_then(|at| HELPED.get(at))
    {
        count.fetch_add(1, Ordering::AcqRel);
    }
}

static HELPED_TASK: TaskKind = TaskKind {
    name: "test.helped",
    run: helped,
};

/// Two tasks of a frame posted while the frame worker is busy, from outside (`own_queue`
/// false) or by an attached participant in its own queue: the slow helper takes one of two
/// under the tail rule, so the post wakes it, and a task runs before the frame worker is let
/// go (amendment 11 point 3).
fn two_frame_tasks_wake_the_helper(own_queue: bool) -> Result<(), TaskError> {
    let at = usize::from(own_queue);
    let mut config = quiet_config();
    config.frame_workers = Count::Set(1);
    config.service_workers = Count::Set(1);
    config.service_helps_frame = t3dd_tasks::Choice::On;
    config.service_class = Some(t3dd_topology::ThreadClass::Standard);
    let scheduler = Scheduler::start(&config, &tail_machine())?;
    let release = Arc::new(AtomicBool::new(false));
    let busy = hold(&scheduler, Band::Frame, &release)?;
    let service = Family::ALL
        .iter()
        .position(|family| *family == Family::Service)
        .unwrap_or(1);
    let asleep = until(|| scheduler.status().asleep[service] >= 1);
    let before = scheduler.status().counter(Counter::WakesReceived);
    let payload = TaskPayload([u64::from(own_queue), 0, 0, 0]);
    let ran = std::thread::scope(|scope| {
        let scheduler = &scheduler;
        let poster = scope.spawn(move || {
            if own_queue {
                let mut me = scheduler.attach_current_thread(
                    AttachedRole::Participant("poster"),
                    CoreOccupancy::Sleeping,
                )?;
                me.spawn_fixed(&HELPED_TASK, payload, Band::Frame)?;
                me.spawn_fixed(&HELPED_TASK, payload, Band::Frame)?;
                // It does not run them: it waits until the helper took one, then leaves its
                // queue to the frame worker.
                let ran = until(|| HELPED[at].load(Ordering::Acquire) >= 1);
                drop(me);
                Ok::<bool, TaskError>(ran)
            } else {
                scheduler.spawn_fixed(&HELPED_TASK, payload, Band::Frame)?;
                scheduler.spawn_fixed(&HELPED_TASK, payload, Band::Frame)?;
                Ok(until(|| HELPED[at].load(Ordering::Acquire) >= 1))
            }
        });
        poster.join().unwrap_or(Err(TaskError::Stopping))
    })?;
    let woken = scheduler.status().counter(Counter::WakesReceived) - before;
    release.store(true, Ordering::Release);
    assert!(asleep, "the worker of service never slept");
    assert!(ran, "no task ran while the frame worker was busy");
    assert!(woken >= 1, "the slow helper was not woken");
    assert!(until(|| HELPED[at].load(Ordering::Acquire) == 2));
    assert!(until(|| scheduler.is_finished(busy)));
    Ok(())
}

#[test]
fn two_frame_tasks_from_outside_wake_the_slow_helper() {
    within(|| two_frame_tasks_wake_the_helper(false)).unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn two_frame_tasks_in_a_participants_queue_wake_the_slow_helper() {
    within(|| two_frame_tasks_wake_the_helper(true)).unwrap_or_else(|error| panic!("{error}"));
}

/// The timer of the reduction test ran.
static REDUCED_FIRED: AtomicBool = AtomicBool::new(false);

fn reduced_fired(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    REDUCED_FIRED.store(true, Ordering::Release);
}

static REDUCED_TIMER: TaskKind = TaskKind {
    name: "test.reduced_timer",
    run: reduced_fired,
};

/// The time between arming the timer of the reduction test and its hour.
const REDUCED_TIMER_NS: u64 = 1_000_000_000;

/// What the timer of the reduction test may be late by before the test fails.
const REDUCED_LATE: Duration = Duration::from_secs(5);

/// A keeper of time that leaves on a reduction gives its role back: the worker of service
/// that stays keeps the timer, which goes off at its hour (amendment 11 point 1).
#[test]
fn a_keeper_that_leaves_on_a_reduction_gives_its_timer_back() {
    within(|| {
        let mut config = quiet_config();
        let topology = one_level(4);
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        let scheduler = Scheduler::start(&config, &topology)?;
        let service = Family::ALL
            .iter()
            .position(|family| *family == Family::Service)
            .unwrap_or(1);
        // The first worker of service busy; a second comes, at the higher place, and sleeps.
        let release = Arc::new(AtomicBool::new(false));
        let busy = hold(&scheduler, Band::Service, &release)?;
        config.service_workers = Count::Set(2);
        let grown = scheduler.apply(&config, &topology).map(drop);
        let second_asleep = until(|| scheduler.status().asleep[service] >= 1);
        // The timer armed: the second, the only one asleep, becomes its keeper.
        let armed = Instant::now();
        let at = t3dd_base::Nanos(scheduler.clock().now().0 + REDUCED_TIMER_NS);
        scheduler.wake_service_at(at, &REDUCED_TIMER, TaskPayload::default());
        std::thread::sleep(Duration::from_millis(50));
        let keeper_asleep = until(|| scheduler.status().asleep[service] >= 1);
        // The first ends its task and sleeps too, the role taken.
        release.store(true, Ordering::Release);
        let both_asleep = until(|| scheduler.status().asleep[service] >= 2);
        // The reduction takes the higher place: the keeper leaves; the timer goes on.
        config.service_workers = Count::Set(1);
        let reduced = scheduler.apply(&config, &topology).map(drop);
        let mut fired = false;
        while armed.elapsed() < Duration::from_nanos(REDUCED_TIMER_NS) + REDUCED_LATE {
            if REDUCED_FIRED.load(Ordering::Acquire) {
                fired = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            grown.is_ok() && reduced.is_ok() && second_asleep && keeper_asleep && both_asleep,
            "grown {grown:?}, reduced {reduced:?}, asleep {second_asleep} {keeper_asleep} {both_asleep}"
        );
        assert!(scheduler.is_finished(busy));
        assert!(fired, "the keeper left on a reduction and the timer was lost");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// While the period of the image is unknown, the session of the performance hint does not
/// open; the first period given opens it, with that period as its target (amendment 26 point
/// 16 (h)).
#[test]
fn perf_hint_opens_with_the_first_period() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let received = Arc::new(Received::default());
        scheduler.set_perf_hint(Box::new(RecordingSink(Arc::clone(&received))));
        // The owner at rest a few times: the session stays closed.
        for _ in 0..LOTS_PER_BURST {
            let _ = scheduler.spawn_fixed(&NOTE_NOTHING, TaskPayload::default(), Band::Service);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(received.opens.load(Ordering::Acquire), 0);
        assert_ne!(scheduler.status().perf_hint, PerfHintState::Active);
        scheduler.set_target_frame_period(INITIAL_PERIOD);
        assert!(until(
            || scheduler.status().perf_hint == PerfHintState::Active
        ));
        assert_eq!(received.target.load(Ordering::Acquire), INITIAL_PERIOD.0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// What a thread was answered when it asked to be attached.
type AttachAnswer = Arc<Mutex<Option<Result<(), TaskError>>>>;

/// Asks `scheduler` to attach the calling thread in `role`: what it answered, an attachment
/// given let go at once.
fn attach_answer(scheduler: &Scheduler, role: AttachedRole) -> Result<(), TaskError> {
    scheduler
        .attach_current_thread(role, CoreOccupancy::Sleeping)
        .map(drop)
}

/// Every role an attachment may ask for.
const EVERY_ROLE: [AttachedRole; 3] = [
    AttachedRole::Conductor,
    AttachedRole::Main,
    AttachedRole::Participant("asking"),
];

/// Notes `given` in `answer`.
fn note_answer(answer: &Mutex<Option<Result<(), TaskError>>>, given: Result<(), TaskError>) {
    if let Ok(mut noted) = answer.lock() {
        *noted = Some(given);
    }
}

/// The answer noted in `answer`, if any.
fn answer_of(answer: &Mutex<Option<Result<(), TaskError>>>) -> Option<Result<(), TaskError>> {
    answer.lock().ok().and_then(|noted| *noted)
}

thread_local! {
    /// A second attachment of the test thread, with the task it is asked to wait for, taken by
    /// a task that thread runs for its first attachment.
    static SECOND: core::cell::RefCell<Option<(AttachedThread, TaskHandle)>> =
        const { core::cell::RefCell::new(None) };
    /// What that wait gave.
    static WAITED: core::cell::Cell<Option<Result<WaitReport, TaskError>>> =
        const { core::cell::Cell::new(None) };
}

/// Asks the second attachment of this thread, if it has one, to wait, and notes what it gave.
fn wait_from_second() {
    let waited = SECOND.with(|second| {
        second
            .borrow_mut()
            .as_mut()
            .map(|(second, held)| second.wait_task(*held))
    });
    if waited.is_some() {
        WAITED.set(waited);
    }
}

/// A task run by the first attachment of the test thread — bound to it, or a timer it runs as
/// the keeper of time: it asks the second one to wait.
fn wait_from_task(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    wait_from_second();
}

static WAIT_FROM_TASK: TaskKind = TaskKind {
    name: "test.wait_from_task",
    run: wait_from_task,
};

/// EX-9, §3.10: a task never waits nor attaches its thread — refused at once by
/// `task.wait_inside_task`, nothing taken, no thread asleep: an attach in every role, on a
/// worker of each family; and, on an attached thread, a task that asks another attachment of
/// the same thread to wait for a task still held. Outside the task, that attachment waits as
/// ever.
#[test]
fn wait_inside_task_refused() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(2);
        config.service_workers = Count::Set(2);
        // Each family takes its own band: the service takes no task of a frame.
        config.service_helps_frame = t3dd_tasks::Choice::Off;
        let scheduler = Arc::new(Scheduler::start(&config, &one_level(4))?);
        let release = Arc::new(AtomicBool::new(false));
        let released = Released(Arc::clone(&release));
        // The task the wait below would wait for: held on a worker of service.
        let held = hold(&scheduler, Band::Deferred, &release)?;
        let threads = scheduler.thread_list().len();
        let bands = [(Band::Frame, "t3dd-frame"), (Band::Service, "t3dd-service")];
        for ((band, family), role) in bands
            .into_iter()
            .flat_map(|band| EVERY_ROLE.map(|role| (band, role)))
        {
            let answer = AttachAnswer::default();
            let ran_on = Arc::new(Mutex::new(None));
            let (owned, noted, noted_on) = (
                Arc::clone(&scheduler),
                Arc::clone(&answer),
                Arc::clone(&ran_on),
            );
            let asking = scheduler.spawn_boxed(
                band,
                TaskTraits::default(),
                Box::new(move |_| {
                    if let Ok(mut ran_on) = noted_on.lock() {
                        *ran_on = std::thread::current().name().map(str::to_owned);
                    }
                    note_answer(&noted, attach_answer(&owned, role));
                }),
            )?;
            assert!(until(|| scheduler.is_finished(asking)));
            let ran_on: Option<String> = ran_on.lock().ok().and_then(|name| name.clone());
            assert!(
                ran_on
                    .as_deref()
                    .is_some_and(|name| name.starts_with(family)),
                "the task of the band {band:?} ran on {ran_on:?}"
            );
            assert_eq!(
                answer_of(&answer),
                Some(Err(TaskError::WaitInsideTask)),
                "a task of the band {band:?} attached its worker as {role:?}"
            );
        }
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let second = scheduler
            .attach_current_thread(AttachedRole::Participant("second"), CoreOccupancy::Sleeping)?;
        SECOND.set(Some((second, held)));
        let Some(id) = me.id() else {
            panic!("the test thread runs tasks");
        };
        scheduler.spawn_fixed_to(id, &WAIT_FROM_TASK, TaskPayload::default(), Band::Frame)?;
        // The task runs here, and gives the hand back while the task waited for is still held.
        let ran = me.pump(NanoDuration(u64::MAX)).map(|report| report.ran);
        assert_eq!(ran, Ok(1));
        assert_eq!(WAITED.take(), Some(Err(TaskError::WaitInsideTask)));
        assert!(!scheduler.is_finished(held));
        // No thread slept, none was attached by a task: the two attachments of the test only.
        assert_eq!(scheduler.status().counter(Counter::BlockingWaits), 0);
        assert_eq!(scheduler.thread_list().len(), threads + 2);
        drop(released);
        let Some((mut second, held)) = SECOND.take() else {
            panic!("the second attachment is kept");
        };
        assert_eq!(second.wait_task(held)?, WaitReport::Done);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A sink of the performance hint that asks to attach the thread that serves it.
struct AttachingSink {
    scheduler: std::sync::Weak<Scheduler>,
    answer: AttachAnswer,
    /// The name of the thread that served it.
    served_on: Arc<Mutex<Option<String>>>,
}

impl PerfHintSink for AttachingSink {
    fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
        if let Ok(mut served_on) = self.served_on.lock() {
            *served_on = std::thread::current().name().map(str::to_owned);
        }
        // The scheduler is let go before the answer is noted: the test, which ends once it reads
        // the answer, holds the last one, never this worker.
        let given = self
            .scheduler
            .upgrade()
            .map(|scheduler| attach_answer(&scheduler, AttachedRole::Participant("asking")));
        if let Some(given) = given {
            note_answer(&self.answer, given);
        }
        PerfHintState::Absent
    }

    fn report_actual(&mut self, _work_ns: u64) {}

    fn set_target(&mut self, _target_ns: u64) {}

    fn close(&mut self) {}
}

/// EX-9, §3.10: a worker never waits nor is attached — outside a task, where it calls the sink
/// of the performance hint, the attach is refused at once by `task.wait_on_worker`, nothing
/// taken; the worker goes on serving tasks.
#[test]
fn wait_on_worker_refused() {
    within(|| {
        let mut config = quiet_config();
        config.perf_hint = true;
        config.initial_frame_period = Some(INITIAL_PERIOD);
        let scheduler = Arc::new(Scheduler::start(&config, &one_level(4))?);
        let threads = scheduler.thread_list().len();
        let answer = AttachAnswer::default();
        let served_on = Arc::new(Mutex::new(None));
        scheduler.set_perf_hint(Box::new(AttachingSink {
            scheduler: Arc::downgrade(&scheduler),
            answer: Arc::clone(&answer),
            served_on: Arc::clone(&served_on),
        }));
        assert!(until(|| answer_of(&answer).is_some()));
        assert_eq!(answer_of(&answer), Some(Err(TaskError::WaitOnWorker)));
        let served_on = served_on.lock().ok().and_then(|name| name.clone());
        assert!(
            served_on
                .as_deref()
                .is_some_and(|name| name.starts_with("t3dd-service")),
            "the sink was served on {served_on:?}"
        );
        assert_eq!(scheduler.thread_list().len(), threads);
        // The worker that served it goes on: a task of service runs.
        let after =
            scheduler.spawn_boxed(Band::Service, TaskTraits::default(), Box::new(|_| {}))?;
        assert!(until(|| scheduler.is_finished(after)));
        assert_eq!(scheduler.status().counter(Counter::BlockingWaits), 0);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// EX-9, §3.10: a timer is a task — run by an attached thread as the keeper of time (no worker
/// of service), the timer asks another attachment of the same thread to wait for a task still
/// held: refused at once by `task.wait_inside_task`, no thread asleep.
#[test]
fn wait_inside_timer_task_refused() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(0);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let release = Arc::new(AtomicBool::new(false));
        let released = Released(Arc::clone(&release));
        // The task the wait would wait for: held on the worker of frame.
        let held = hold(&scheduler, Band::Frame, &release)?;
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("keeper"), CoreOccupancy::Sleeping)?;
        let second = scheduler
            .attach_current_thread(AttachedRole::Participant("second"), CoreOccupancy::Sleeping)?;
        SECOND.set(Some((second, held)));
        // Due now: the next pump of this thread runs it, as the keeper of time.
        scheduler.wake_service_at(
            scheduler.clock().now(),
            &WAIT_FROM_TASK,
            TaskPayload::default(),
        );
        assert!(
            me.pump(NanoDuration(u64::MAX))
                .is_ok_and(|report| report.ran >= 1)
        );
        assert_eq!(WAITED.take(), Some(Err(TaskError::WaitInsideTask)));
        assert!(!scheduler.is_finished(held));
        assert_eq!(scheduler.status().counter(Counter::BlockingWaits), 0);
        drop(released);
        let Some((mut second, held)) = SECOND.take() else {
            panic!("the second attachment is kept");
        };
        assert_eq!(second.wait_task(held)?, WaitReport::Done);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A priming task that asks the second attachment of the thread that plays it to wait.
fn wait_from_priming(_payload: TaskPayload) -> Result<(), t3dd_base::ErrorCode> {
    wait_from_second();
    Ok(())
}

static WAIT_FROM_PRIMING: t3dd_tasks::PrimingKind = t3dd_tasks::PrimingKind {
    name: "test.wait_from_priming",
    run: wait_from_priming,
};

/// EX-9, §3.10, §3.11: a priming task is a task — played by a thread at its attach, it asks
/// another attachment of the same thread to wait for a task still held: refused at once by
/// `task.wait_inside_task`, no thread asleep.
#[test]
fn wait_inside_priming_task_refused() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(2);
        config.service_workers = Count::Set(2);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let release = Arc::new(AtomicBool::new(false));
        let released = Released(Arc::clone(&release));
        let held = hold(&scheduler, Band::Deferred, &release)?;
        let _enlisted = scheduler.enlist_priming(t3dd_tasks::PrimingSpec {
            kind: &WAIT_FROM_PRIMING,
            payload: TaskPayload::default(),
            module: t3dd_base::ModuleName("test"),
        })?;
        // Attached first, it plays the priming task with no second attachment: nothing waits.
        let second = scheduler
            .attach_current_thread(AttachedRole::Participant("second"), CoreOccupancy::Sleeping)?;
        assert_eq!(WAITED.take(), None);
        SECOND.set(Some((second, held)));
        // Attached next, this place plays it at its attach, and the second attachment is asked.
        let _me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        assert_eq!(WAITED.take(), Some(Err(TaskError::WaitInsideTask)));
        assert!(!scheduler.is_finished(held));
        assert_eq!(scheduler.status().counter(Counter::BlockingWaits), 0);
        drop(released);
        let Some((mut second, held)) = SECOND.take() else {
            panic!("the second attachment is kept");
        };
        assert_eq!(second.wait_task(held)?, WaitReport::Done);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

fn panic_here(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    panic!("a task of the test panics on purpose");
}

static PANIC_HERE: TaskKind = TaskKind {
    name: "test.panic_here",
    run: panic_here,
};

/// A task that panics out of the pump of an attached thread, the panic caught by the caller,
/// leaves no mark of a task running: a later wait of another attachment of the same thread is
/// a wait as ever, never refused as one from inside a task.
#[test]
fn a_caught_panic_leaves_no_task_running() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let mut second = scheduler
            .attach_current_thread(AttachedRole::Participant("second"), CoreOccupancy::Sleeping)?;
        let Some(id) = me.id() else {
            panic!("the test thread runs tasks");
        };
        scheduler.spawn_fixed_to(id, &PANIC_HERE, TaskPayload::default(), Band::Frame)?;
        let pumped = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            me.pump(NanoDuration(u64::MAX))
        }));
        assert!(pumped.is_err(), "the task did not panic");
        let after = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_| {}))?;
        assert_eq!(second.wait_task(after), Ok(WaitReport::Done));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The threads of `scheduler`, as `task.status` and `task.thread.list` give them: the workers
/// alive, the workers listed, every thread listed.
fn threads_of(scheduler: &Scheduler) -> (u32, usize, usize) {
    let list = scheduler.thread_list();
    let workers = list
        .iter()
        .filter(|record| matches!(record.kind, ThreadKind::Worker(_)))
        .count();
    (scheduler.status().live_workers, workers, list.len())
}

/// TSK-F5 (§3.10): no thread is made to stand for one that waits. Under a load that makes
/// everyone wait — every worker held, one by a blocking task, blocking tasks past their places
/// and tasks of the service bands queued behind them, two attached threads asleep in a wait —
/// the threads are those of the start, plus the two the test attached; and so after the load.
#[test]
fn thread_count_constant_under_load() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(2);
        config.service_workers = Count::Set(2);
        config.max_blocking = Count::Set(1);
        // Each family holds its own: the service takes no task of a frame.
        config.service_helps_frame = t3dd_tasks::Choice::Off;
        let scheduler = Scheduler::start(&config, &one_level(8))?;
        let (live, workers, threads) = threads_of(&scheduler);
        assert_eq!((live, workers), (4, 4));
        let release = Arc::new(AtomicBool::new(false));
        let released = Released(Arc::clone(&release));
        let blocking = TaskTraits {
            blocking: true,
            family: None,
        };
        // The one place of blocking task taken, held, by a worker of service.
        let mut posted = vec![hold_with(&scheduler, Band::Service, blocking, &release)?];
        // Every other worker held.
        for band in [Band::Frame, Band::Frame, Band::Service] {
            posted.push(hold(&scheduler, band, &release)?);
        }
        // Blocking tasks wait for their place; tasks of the service bands wait for a worker.
        // None of a frame: the attached threads below would run them, not sleep.
        for _ in 0..4 {
            posted.push(scheduler.spawn_boxed(Band::Service, blocking, Box::new(|_| {}))?);
        }
        for band in [Band::Service, Band::Deferred] {
            for _ in 0..16 {
                posted.push(scheduler.spawn_boxed(
                    band,
                    TaskTraits::default(),
                    Box::new(|_| {}),
                )?);
            }
        }
        // One waiter per task: each waits for a task of its own, still held.
        let awaited = [posted[0], posted[1]];
        let (slept, during) = std::thread::scope(|scope| {
            let scheduler = &scheduler;
            let waiters: Vec<_> = awaited
                .into_iter()
                .map(|awaited| {
                    scope.spawn(move || {
                        let mut me = scheduler.attach_current_thread(
                            AttachedRole::Participant("waiter"),
                            CoreOccupancy::Sleeping,
                        )?;
                        me.wait_task(awaited)
                    })
                })
                .collect();
            let slept = until(|| scheduler.status().counter(Counter::BlockingWaits) >= 2);
            let during = threads_of(scheduler);
            drop(released);
            for waiter in waiters {
                assert_eq!(waiter.join().ok(), Some(Ok(WaitReport::Done)));
            }
            (slept, during)
        });
        assert!(slept, "the attached threads never slept in their wait");
        assert_eq!(
            during,
            (live, workers, threads + 2),
            "a thread was made under the load"
        );
        assert!(until(|| posted
            .iter()
            .all(|handle| scheduler.is_finished(*handle))));
        assert_eq!(threads_of(&scheduler), (live, workers, threads));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
