//! The core of the scheduler, through its interface (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md §3.3 to
//! §3.15, §12): tasks of every band run, a blocking task never runs on a frame worker nor in
//! a frame band, a full global queue refuses an outside poster and runs a frame task on the
//! spot for a participant, no wake is lost when a task is posted as the worker falls asleep,
//! workers come and leave without restarting, each thread is listed with its class asked
//! and read back, a machine of one core runs a frame worker and a service worker, and
//! `task.pin_workers` costs nothing off and keeps a refusal without failing the start;
//! background work of the frame family goes to service when the frame never helps, and waits
//! for the end of the runs when it does; a scheduler stops from any thread. Every test ends
//! within a bound of time, or fails.

mod l2_common;
#[path = "l2_common/one_each.rs"]
mod one_each;
mod poll;

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;
use t3dd_base::test_support::{TEST_INNER_WAIT_LIMIT, TEST_WAIT_LIMIT, until_within};

use l2_common::{one_level, progressed, quiet_config, until, within};
use one_each::one_each_config;
use t3dd_base::NanoDuration;
use t3dd_tasks::test_support::frame_family;
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Count, Family, FrameHelpsBackground, PinState, Scheduler,
    SchedulerConfig, TaskContext, TaskError, TaskKind, TaskPayload, TaskSettings, TaskTraits,
    ThreadKind, WaitReport,
};
use t3dd_topology::{PinRefusal, Placement, ReadBack};

/// The counters a test's tasks move, by their payload's first word.
static COUNTS: [AtomicU64; 12] = [const { AtomicU64::new(0) }; 12];

fn count(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    if let Some(counter) = usize::try_from(payload.0[0])
        .ok()
        .and_then(|at| COUNTS.get(at))
    {
        counter.fetch_add(1, Ordering::AcqRel);
    }
}

static COUNT: TaskKind = TaskKind {
    name: "test.count",
    run: count,
};

#[test]
fn tasks_of_every_band_run_on_the_workers() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let counts = scheduler.worker_counts();
        assert_eq!((counts.frame, counts.service), (3, 1));
        for (at, band) in Band::ALL.iter().enumerate() {
            for _ in 0..100 {
                let at = u64::try_from(at).unwrap_or(u64::MAX);
                scheduler.spawn_fixed(&COUNT, TaskPayload([at, 0, 0, 0]), *band)?;
            }
        }
        for (at, counter) in COUNTS.iter().take(Band::ALL.len()).enumerate() {
            assert!(
                until(|| counter.load(Ordering::Acquire) >= 100),
                "band {at}"
            );
        }
        // The waited workers of the default (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) live beside: the
        // count applied and the threads alive, read until they agree — a waited worker counted
        // before its thread is made, or gone before its count is lowered, reads apart a moment.
        assert!(until(
            || scheduler.status().live_workers == 4 + scheduler.worker_counts().waited
        ));
        let status = scheduler.status();
        assert!(status.counters.iter().sum::<u64>() > 0);
        // At most the workers of service are left, those at rest, which leave on their own.
        // The waited workers rest as those of service do (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
        let now = scheduler.worker_counts();
        assert!(scheduler.stop().workers_left <= now.service + now.waited);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Fixed (test): how long the clock given runs before the scheduler starts on it.
const BEFORE_THE_START: core::time::Duration = core::time::Duration::from_millis(20);

/// A scheduler started on a clock reads it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2): a clock
/// started 20 ms before the start, `Scheduler::clock` at least 20 ms past its origin.
#[test]
fn a_scheduler_started_on_a_clock_reads_it() {
    within(|| {
        let clock = t3dd_base::MonotonicClock::start();
        std::thread::sleep(BEFORE_THE_START);
        let scheduler = Scheduler::start_on(
            &quiet_config(),
            &one_level(4),
            Box::new(t3dd_tasks::NativeThreads),
            clock,
        )?;
        let read = scheduler.clock().now().0;
        assert!(
            read >= NanoDuration::from_duration(BEFORE_THE_START).0,
            "the scheduler reads the clock given: {read} ns"
        );
        let _report = scheduler.stop();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn blocking_tasks_stay_off_the_frame() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let blocking = TaskTraits {
            blocking: true,
            family: None,
            ..TaskTraits::default()
        };
        assert_eq!(
            scheduler
                .spawn_boxed(Band::Frame, blocking, Box::new(|_| {}))
                .err(),
            Some(TaskError::BlockingInFrameBand)
        );
        let seen = Arc::new(AtomicU64::new(0));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let seen = Arc::clone(&seen);
            handles.push(scheduler.spawn_boxed(
                Band::Deferred,
                blocking,
                Box::new(move |ctx: &TaskContext<'_>| {
                    // A blocking task runs on a worker of service, never of a frame.
                    let name = std::thread::current()
                        .name()
                        .map(str::to_owned)
                        .unwrap_or_default();
                    assert!(name.contains("service"), "{name}");
                    assert_eq!(ctx.band(), Band::Deferred);
                    seen.fetch_add(1, Ordering::AcqRel);
                }),
            )?);
        }
        assert!(until(|| handles
            .iter()
            .all(|handle| scheduler.is_finished(*handle))));
        assert_eq!(seen.load(Ordering::Acquire), 8);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_full_global_queue_refuses_outside_and_runs_inline_for_a_participant() {
    within(|| {
        // The fewest places the settings admit, so that the queues fill soon.
        let global = *TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start();
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.global_queue_slots = Count::Set(global);
        config.local_queue_slots = *TaskSettings::LOCAL_QUEUE_SLOTS_RANGE.start();
        let scheduler = Scheduler::start(&config, &one_level(2))?;
        // No worker takes anything: the queues fill.
        for _ in 0..global {
            scheduler.spawn_fixed(&COUNT, TaskPayload([5, 0, 0, 0]), Band::Service)?;
        }
        assert_eq!(
            scheduler.spawn_fixed(&COUNT, TaskPayload([5, 0, 0, 0]), Band::Service),
            Err(TaskError::QueueFull)
        );
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        // A participant's frame tasks, posted outside a task: the global queue, then here —
        // never its own queue, which it may never come back to (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 16).
        for _ in 0..=global {
            me.spawn_fixed(&COUNT, TaskPayload([6, 0, 0, 0]), Band::Frame)?;
        }
        assert_eq!(COUNTS[6].load(Ordering::Acquire), 1);
        let inline = scheduler.status().counters[t3dd_tasks::Counter::OverflowInline.rank()];
        assert_eq!(inline, 1);
        // The caller is the only participant: it runs everything left.
        let report = me.pump(NanoDuration(u64::MAX));
        assert!(report.is_ok_and(|report| report.idle));
        assert_eq!(COUNTS[6].load(Ordering::Acquire), u64::from(global) + 1);
        assert_eq!(COUNTS[5].load(Ordering::Acquire), u64::from(global));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The cycles posted as the worker falls asleep: a million in an optimized build, a hundred
/// thousand in a build of debugging, ten times slower; the bound of time stays.
const WAKE_CYCLES: u64 = if cfg!(debug_assertions) {
    100_000
} else {
    1_000_000
};

#[test]
fn no_wake_is_lost_when_a_task_is_posted_as_the_worker_sleeps() {
    within(|| {
        let mut config = one_each_config();
        // No spinning: each worker falls asleep at once, the race at its worst.
        config.spin_ratio_frame = 0.0;
        config.spin_ratio_service = Some(0.0);
        let scheduler = Scheduler::start(&config, &one_level(2))?;
        for cycle in 1..=WAKE_CYCLES {
            scheduler.spawn_fixed(&COUNT, TaskPayload([7, 0, 0, 0]), Band::Frame)?;
            // A lost wake leaves the task in the queue forever: the bound of the cycle fails
            // the test. Each cycle has its own bound, never the sum of a million: a loaded
            // machine slows every wake, and loses none. Yielding, not pausing: a million cycles.
            let came = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                COUNTS[7].load(Ordering::Acquire) >= cycle
            });
            assert!(came, "a wake was lost at cycle {cycle}");
            progressed();
        }
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn workers_come_and_leave_without_restarting() {
    within(|| {
        let mut config = quiet_config();
        let topology = one_level(8);
        config.frame_workers = Count::Set(2);
        config.service_workers = Count::Set(1);
        let scheduler = Scheduler::start(&config, &topology)?;
        // The waited workers of the default (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) live beside the
        // two families, whatever their count.
        let waited = scheduler.worker_counts().waited;
        assert_eq!(scheduler.status().live_workers, 3 + waited);
        config.frame_workers = Count::Set(5);
        let report = scheduler.apply(&config, &topology)?;
        assert_eq!((report.before.frame, report.after.frame), (2, 5));
        assert!(until(|| scheduler.status().live_workers == 6 + waited));
        config.frame_workers = Count::Set(1);
        scheduler.apply(&config, &topology)?;
        assert!(until(|| scheduler.status().live_workers == 2 + waited));
        // Tasks still run on the workers left.
        for _ in 0..50 {
            scheduler.spawn_fixed(&COUNT, TaskPayload([4, 0, 0, 0]), Band::Frame)?;
        }
        assert!(until(|| COUNTS[4].load(Ordering::Acquire) >= 50));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn every_thread_is_listed_with_its_class_asked_and_read_back() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let list = scheduler.thread_list();
        let workers: Vec<_> = list
            .iter()
            .filter(|record| matches!(record.kind, ThreadKind::Worker(_)))
            .collect();
        assert_eq!(workers.len(), 4);
        for record in &workers {
            assert!(record.participant.is_some());
            assert!(record.stack_bytes.is_some());
            if cfg!(target_vendor = "apple") {
                // Under the Apple systems the class is read back from the system.
                assert_ne!(record.read_back, ReadBack::NotReadable, "{record:?}");
            }
        }
        let frame = workers
            .iter()
            .filter(|record| record.kind == ThreadKind::Worker(Family::Frame))
            .count();
        assert_eq!(frame, 3);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn one_core_runs_a_frame_worker_and_a_service_worker() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(1))?;
        let counts = scheduler.worker_counts();
        assert_eq!((counts.frame, counts.service), (1, 1));
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let handle =
            scheduler.spawn_boxed(Band::Deferred, TaskTraits::default(), Box::new(|_| {}))?;
        for _ in 0..4 {
            scheduler.spawn_fixed(&COUNT, TaskPayload([8, 0, 0, 0]), Band::Frame)?;
        }
        assert_eq!(me.wait_task(handle)?, WaitReport::Done);
        assert!(until(|| COUNTS[8].load(Ordering::Acquire) >= 4));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The pin states of the workers of `scheduler`, of `family` when given.
fn pin_states(scheduler: &Scheduler, family: Option<Family>) -> Vec<PinState> {
    scheduler
        .thread_list()
        .iter()
        .filter(|record| match (record.kind, family) {
            (ThreadKind::Worker(_), None) => true,
            (ThreadKind::Worker(of), Some(wanted)) => of == wanted,
            _ => false,
        })
        .map(|record| record.pinned)
        .collect()
}

#[test]
fn pinning_off_by_default_costs_nothing() {
    within(|| {
        // One level: the rule places nothing, on every system; no call is made.
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let states = pin_states(&scheduler, None);
        assert_eq!(states.len(), 4);
        assert!(states.iter().all(|state| *state == PinState::NotAsked));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn pinning_refused_is_kept_and_the_start_goes_on() {
    within(|| {
        let mut config = quiet_config();
        config.pin_workers = Some(Placement::Core);
        let topology = one_level(2);
        let scheduler = Scheduler::start(&config, &topology)?;
        // Each frame worker records the answer of the system as it starts. On one level,
        // every unit is a unit of the frame: the rule gives the service worker none.
        let frame = || pin_states(&scheduler, Some(Family::Frame));
        assert!(until(|| frame()
            .iter()
            .all(|state| *state != PinState::NotAsked)));
        assert_eq!(frame().len(), 1);
        assert_eq!(
            pin_states(&scheduler, Some(Family::Service)),
            [PinState::NotAsked]
        );
        if cfg!(target_vendor = "apple") {
            // macOS fixes no thread to a unit: refused, said, and kept.
            let refused = PinState::Refused(PinRefusal::UnsupportedOnPlatform);
            assert!(frame().iter().all(|state| *state == refused));
        }
        // The workers run all the same.
        for _ in 0..20 {
            scheduler.spawn_fixed(&COUNT, TaskPayload([9, 0, 0, 0]), Band::Service)?;
        }
        assert!(until(|| COUNTS[9].load(Ordering::Acquire) >= 20));
        // Turned off: at its next rest each worker runs on every unit the process may use,
        // and its record says so.
        config.pin_workers = None;
        scheduler.apply(&config, &topology)?;
        assert!(until(|| {
            let _ = scheduler.spawn_fixed(&COUNT, TaskPayload([9, 0, 0, 0]), Band::Frame);
            frame().iter().all(|state| *state == PinState::NotAsked)
        }));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Posts `count` tasks of the background of the frame family, each noting the name of the thread
/// it ran on, and waits until all finished: the names noted.
fn names_of_frame_family_tasks(
    scheduler: &Scheduler,
    count: usize,
) -> Result<Vec<String>, TaskError> {
    let names = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut handles = Vec::new();
    for _ in 0..count {
        let names = Arc::clone(&names);
        handles.push(scheduler.spawn_boxed(
            Band::Deferred,
            frame_family(),
            Box::new(move |_| {
                if let Ok(mut names) = names.lock() {
                    names.push(
                        std::thread::current()
                            .name()
                            .map(str::to_owned)
                            .unwrap_or_default(),
                    );
                }
            }),
        )?);
    }
    assert!(until(|| handles
        .iter()
        .all(|handle| scheduler.is_finished(*handle))));
    Ok(names.lock().map(|names| names.clone()).unwrap_or_default())
}

#[test]
fn background_of_the_frame_family_goes_to_service_when_the_frame_never_helps() {
    within(|| {
        let mut config = quiet_config();
        config.frame_helps_background = FrameHelpsBackground::Never;
        config.frame_workers = Count::Set(2);
        config.service_workers = Count::Set(1);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let names = names_of_frame_family_tasks(&scheduler, 16)?;
        assert_eq!(names.len(), 16);
        // The frame never helps: every step ran on the worker of service.
        assert!(
            names.iter().all(|name| name.contains("service")),
            "{names:?}"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn background_of_the_frame_family_runs_once_the_last_run_closes() {
    within(|| {
        let mut config = quiet_config();
        // No worker of service: only a frame worker, between two runs, takes it.
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(0);
        let scheduler = Scheduler::start(&config, &one_level(2))?;
        scheduler.open_frame_run();
        let handle = scheduler.spawn_boxed(Band::Deferred, frame_family(), Box::new(|_| {}))?;
        // A run is open: the worker leaves it on its shelf and falls asleep.
        std::thread::sleep(core::time::Duration::from_millis(50));
        assert!(!scheduler.is_finished(handle));
        // The last run closed wakes it: the step runs without any other post.
        scheduler.close_frame_run();
        assert!(until(|| scheduler.is_finished(handle)));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_scheduler_stops_from_another_thread_than_its_start() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        for _ in 0..20 {
            scheduler.spawn_fixed(&COUNT, TaskPayload([10, 0, 0, 0]), Band::Frame)?;
        }
        // Dropped on another thread: the stop is never blocked, every worker leaves. Neither
        // wait below is a step of `within`, whose watch fails a test without a step within
        // `TEST_WAIT_LIMIT`: they follow one another, so they share one deadline, the bound of
        // an inner wait after this point, shorter, so that each says what failed.
        let deadline = Instant::now() + TEST_INNER_WAIT_LIMIT;
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(scheduler);
            let _ = sender.send(0);
        });
        assert_eq!(
            receiver
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .ok(),
            Some(0),
            "the drop did not end"
        );
        // And stopped by `stop`, on yet another thread, with workers of frame only, which the
        // stop always waits for: none is left.
        let frame_only = SchedulerConfig {
            service_workers: Count::Set(0),
            ..quiet_config()
        };
        let scheduler = Scheduler::start(&frame_only, &one_level(4))?;
        assert!(scheduler.worker_counts().frame > 0);
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(scheduler.stop().workers_left);
        });
        let left = receiver
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok();
        assert!(left.is_some(), "the stop did not end");
        assert_eq!(left, Some(0), "a worker of frame was left");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_family_shrunk_then_grown_at_once_keeps_its_workers() {
    within(|| {
        let mut config = quiet_config();
        let topology = one_level(8);
        config.frame_workers = Count::Set(4);
        config.service_workers = Count::Set(1);
        let scheduler = Scheduler::start(&config, &topology)?;
        config.frame_workers = Count::Set(2);
        scheduler.apply(&config, &topology)?;
        // At once, before the two asked to leave have left: they are kept, or replaced.
        config.frame_workers = Count::Set(4);
        let report = scheduler.apply(&config, &topology)?;
        assert_eq!(report.after.frame, 4);
        // The waited workers of the default (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) live beside.
        let waited = scheduler.worker_counts().waited;
        assert!(until(|| scheduler.status().live_workers == 5 + waited));
        assert_eq!(scheduler.worker_counts().frame, 4);
        for _ in 0..40 {
            scheduler.spawn_fixed(&COUNT, TaskPayload([11, 0, 0, 0]), Band::Frame)?;
        }
        assert!(until(|| COUNTS[11].load(Ordering::Acquire) >= 40));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn the_shelf_of_steps_is_taken_by_the_service_while_a_run_is_open() {
    within(|| {
        let mut config = one_each_config();
        let topology = one_level(4);
        let scheduler = Scheduler::start(&config, &topology)?;
        // A run is open: the frame workers leave the shelf of steps, the service takes it at
        // any time (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7), whether the frame helps the background or not.
        scheduler.open_frame_run();
        for helps in [
            FrameHelpsBackground::BetweenRuns,
            FrameHelpsBackground::Never,
        ] {
            config.frame_helps_background = helps;
            scheduler.apply(&config, &topology)?;
            // Who took the shelf: the worker of service, never the frame while the run is open.
            let names = names_of_frame_family_tasks(&scheduler, 8)?;
            assert!(
                names.len() == 8 && names.iter().all(|name| name.contains("service")),
                "{helps:?}: {names:?}"
            );
        }
        scheduler.close_frame_run();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Fixed (test): what a task writes in the arena of its worker, over the first chunk.
const ARENA_WRITE: usize = 1 << 20;
/// Fixed (test): the first chunk of an arena.
const ARENA_START: usize = 64 << 10;

/// The frame workers of the test of the arenas that met, so that each one takes a task.
static MET: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Fixed (test): the workers of the frame a machine of four cores gives.
const FRAME_WORKERS: u64 = 3;

/// Writes `payload[1]` bytes in its arena, then waits until each frame worker does as much.
fn meet_in_the_arena(ctx: &TaskContext<'_>, payload: TaskPayload) {
    let at = usize::try_from(payload.0[0]).unwrap_or(0);
    let bytes = usize::try_from(payload.0[1]).unwrap_or(0);
    let written = ctx.scratch().alloc_slice_fill_copy(bytes, 1_u8);
    assert_eq!(written.len(), bytes);
    MET[at].fetch_add(1, Ordering::AcqRel);
    let _all_met = until(|| MET[at].load(Ordering::Acquire) >= FRAME_WORKERS);
}

static MEET: TaskKind = TaskKind {
    name: "test.meet_in_the_arena",
    run: meet_in_the_arena,
};

/// `memory.arena.list` reads the arena of every worker, and a trim asked is served as each
/// worker goes to rest: no stage is ever advanced here, as in a host that plays no frame.
#[test]
fn arena_list_reads_every_worker() {
    within(|| {
        let mut config = quiet_config();
        config.arena_initial_bytes = Some(ARENA_START);
        config.arena_retention = t3dd_alloc::ArenaRetention::Keep;
        config.arena_high_water_window = NanoDuration::from_millis(1);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let start = u64::try_from(ARENA_START).unwrap_or(u64::MAX);
        let wrote = u64::try_from(ARENA_WRITE).unwrap_or(u64::MAX);
        let counts = scheduler.worker_counts();
        let workers = usize::try_from(counts.frame + counts.service).unwrap_or(0);
        // Every worker shows its arena as soon as it made it, before its first task.
        assert!(until(|| {
            let sized = |arena: &t3dd_tasks::WorkerArenaCounts| arena.capacity_bytes >= start;
            scheduler.arena_list().filter(sized).count() >= workers
        }));

        let meet = |at: u64, bytes: u64| {
            for _ in 0..FRAME_WORKERS {
                scheduler.spawn_fixed(&MEET, TaskPayload([at, bytes, 0, 0]), Band::Frame)?;
            }
            Ok::<(), TaskError>(())
        };
        let frame_arenas = || {
            let mut arenas: Vec<_> = scheduler.arena_list().collect();
            arenas.sort_by_key(|arena| core::cmp::Reverse(arena.capacity_bytes));
            arenas.truncate(usize::try_from(FRAME_WORKERS).unwrap_or(0));
            arenas
        };
        meet(0, wrote)?;
        assert!(
            until(|| frame_arenas().iter().all(|arena| {
                arena.capacity_bytes >= wrote && arena.high_water_bytes >= wrote && arena.resets > 0
            })),
            "each frame worker shows what its task wrote: {:?}",
            frame_arenas()
        );

        // Two windows later the mark is down; the arenas keep their chunks until a trim.
        std::thread::sleep(Duration::from_millis(10));
        let asked = t3dd_alloc::request_trim(
            t3dd_alloc::TrimScope::Arenas,
            t3dd_alloc::ReleaseOn::Never,
            true,
        );
        assert_eq!(asked, Ok(()));
        meet(1, 16)?;
        assert!(
            until(|| scheduler
                .arena_list()
                .all(|arena| arena.capacity_bytes < wrote)),
            "each worker trimmed its arena as it went to rest: {:?}",
            frame_arenas()
        );
        let _report = scheduler.stop();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
