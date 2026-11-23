//! The speed probe and the measure of the ratio of the levels of cores, as the workers run
//! them (docs/design/ordonnanceur.md §3.25 point 3): never in flight, absent when too old,
//! nothing when off, the class of the main thread reread at its service point at the rhythm
//! of the probe; the ratio measured after the calibration of the spinning and never with it,
//! measured again only when nothing is in flight, cut by a run opened, and tried again.
//! Every test ends within a bound of time, or fails.

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Count, Counter, Scheduler, SchedulerConfig, SchedulerStatus,
    TaskContext, TaskError, TaskKind, TaskPayload, TaskTraits,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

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

fn topology(levels: &[(&str, u16)]) -> CpuTopology {
    let levels = levels
        .iter()
        .map(|(name, cores)| LevelDescription::cores(name, *cores))
        .collect();
    let description = TopologyDescription::of_levels(levels, 128, 16_384);
    match CpuTopology::from_description(&description) {
        Ok(topology) => topology,
        Err(error) => panic!("a test topology: {error}"),
    }
}

fn until(mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > LIMIT {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

fn nothing(_ctx: &TaskContext<'_>, _payload: TaskPayload) {}

static NOTHING: TaskKind = TaskKind {
    name: "test.nothing",
    run: nothing,
};

/// Posts a task of a frame: a worker runs it, then goes to rest, where the probe and the
/// measure take their turn. At rest with nothing to do, no worker wakes for them (D16).
fn nudge(scheduler: &Scheduler) -> bool {
    let _ = scheduler.spawn_fixed(&NOTHING, TaskPayload::default(), Band::Frame);
    true
}

fn probes(status: &SchedulerStatus) -> u64 {
    Counter::ALL
        .iter()
        .position(|counter| *counter == Counter::ProbesRun)
        .map_or(0, |at| status.counters[at])
}

/// The settings of a probe that runs every `interval_ms`.
fn probing(interval_ms: u64) -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.interval = NanoDuration(interval_ms * 1_000_000);
    config
}

/// A boxed task of a frame that runs until `release` moves: work in flight.
fn hold(
    scheduler: &Scheduler,
    started: &Arc<AtomicU64>,
    release: &Arc<AtomicU64>,
) -> Result<(), TaskError> {
    let (started, release) = (Arc::clone(started), Arc::clone(release));
    scheduler
        .spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                started.store(1, Ordering::Release);
                while release.load(Ordering::Acquire) == 0 {
                    std::thread::yield_now();
                }
            }),
        )
        .map(drop)
}

#[test]
fn throttle_probe_never_runs_in_flight() {
    within(|| {
        let scheduler = Scheduler::start(&probing(1), &topology(&[("Performance", 4)]))?;
        assert!(until(
            || nudge(&scheduler) && probes(&scheduler.status()) > 0
        ));
        let (started, release) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        hold(&scheduler, &started, &release)?;
        assert!(until(|| started.load(Ordering::Acquire) == 1));
        let before = probes(&scheduler.status());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            probes(&scheduler.status()),
            before,
            "a probe ran while a lot was in flight"
        );
        release.store(1, Ordering::Release);
        assert!(until(
            || nudge(&scheduler) && probes(&scheduler.status()) > before
        ));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn stale_probe_makes_fact_absent() {
    within(|| {
        let mut config = probing(1);
        config.throttle.max_probe_age = Some(NanoDuration(30_000_000));
        let scheduler = Scheduler::start(&config, &topology(&[("Performance", 4)]))?;
        assert!(until(
            || nudge(&scheduler) && scheduler.throttle_reading().throttled.is_some()
        ));
        scheduler.open_frame_run();
        std::thread::sleep(Duration::from_millis(80));
        let reading = scheduler.throttle_reading();
        assert_eq!(reading.throttled, None, "{reading:?}");
        assert!(reading.age.is_some_and(|age| age.0 > 30_000_000));
        scheduler.close_frame_run();
        assert!(until(
            || nudge(&scheduler) && scheduler.throttle_reading().throttled.is_some()
        ));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn throttle_probe_off_costs_nothing() {
    within(|| {
        for config in [
            {
                let mut config = probing(1);
                config.throttle.probe = false;
                config
            },
            probing(0),
        ] {
            let scheduler = Scheduler::start(&config, &topology(&[("Performance", 4)]))?;
            std::thread::sleep(Duration::from_millis(50));
            let status = scheduler.status();
            assert_eq!(probes(&status), 0);
            assert_eq!(status.throttle.throttled, None);
            assert_eq!(status.throttle.blocked, None);
            assert_eq!(status.calibration.level.launched, 0);
        }
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn main_thread_class_reread_at_probe_rhythm() {
    within(|| {
        let scheduler = Scheduler::start(&probing(5), &topology(&[("Performance", 4)]))?;
        let mut main =
            scheduler.attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)?;
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(200) {
            nudge(&scheduler);
            main.pump(NanoDuration(1_000_000));
            std::thread::sleep(Duration::from_millis(1));
        }
        main.pump(NanoDuration(u64::MAX));
        let reading = scheduler.throttle_reading();
        let probes_run = probes(&scheduler.status());
        assert!(reading.main_thread_rereads > 0, "{reading:?}");
        assert!(reading.main_thread_rereads <= probes_run);
        if cfg!(target_vendor = "apple") {
            assert!(reading.main_thread_says.is_some());
        }
        // Without its service point, the main thread rereads nothing.
        let before = scheduler.throttle_reading().main_thread_rereads;
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(scheduler.throttle_reading().main_thread_rereads, before);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn level_calibration_after_spin_calibration_never_together() {
    within(|| {
        let scheduler = Scheduler::start(
            &SchedulerConfig::default(),
            &topology(&[("Performance", 2), ("Efficiency", 2)]),
        )?;
        let calibration = scheduler.status().calibration;
        let spin = calibration.spin.ok_or(TaskError::Stopping)?;
        let level_started = calibration.level.started.ok_or(TaskError::Stopping)?;
        let level_ended = calibration.level.ended.ok_or(TaskError::Stopping)?;
        assert_eq!(calibration.level.launched, 1);
        assert!(spin.ended <= level_started, "{spin:?} {calibration:?}");
        assert!(level_started <= level_ended);
        assert!(calibration.level.last.is_some());
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn level_remeasure_waits_for_nothing_in_flight() {
    within(|| {
        let mut config = probing(10);
        config.throttle.level_calibration = NanoDuration(300_000_000);
        config.frame_workers = Count::Set(2);
        config.service_workers = Count::Set(2);
        let scheduler =
            Scheduler::start(&config, &topology(&[("Performance", 2), ("Efficiency", 2)]))?;
        let launched = |scheduler: &Scheduler| scheduler.status().calibration.level.launched;
        assert_eq!(launched(&scheduler), 1);
        let ratio_before = scheduler.throttle_reading().level_ratio;
        // A reread that changes a fact while a run is open: no measure.
        scheduler.open_frame_run();
        let changed = topology(&[("Performance", 3), ("Efficiency", 1)]);
        assert!(scheduler.apply(&config, &changed)?.topology_changed);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            launched(&scheduler),
            1,
            "a measure ran while a run was open"
        );
        scheduler.close_frame_run();
        assert!(until(|| nudge(&scheduler) && launched(&scheduler) == 2));
        // A run opened while it measures cuts it: the fact is unchanged, and it is tried
        // again at the next interval.
        scheduler.open_frame_run();
        assert!(until(|| scheduler.status().calibration.level.cut == 1));
        assert_eq!(scheduler.throttle_reading().level_ratio, ratio_before);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(launched(&scheduler), 2);
        scheduler.close_frame_run();
        assert!(until(|| nudge(&scheduler) && launched(&scheduler) == 3));
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
