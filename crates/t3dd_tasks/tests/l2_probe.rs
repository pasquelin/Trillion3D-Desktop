//! The speed probe and the measure of the ratio of the levels of cores, as the workers run
//! them (docs/design/ordonnanceur.md §3.25 point 3): never in flight, absent when too old,
//! nothing when off, the class of the main thread reread at its service point at the rhythm
//! of the probe; the ratio measured after the calibration of the spinning and never with it,
//! measured again only when nothing is in flight, cut by a run opened, and tried again; a
//! measure of no length ends at once and leaves no worker turning idle; neither the start nor
//! the stop waits for workers of service a loaded machine keeps off the cores. Every test
//! ends within a bound of time, or fails.

mod l2_common;
mod poll;
mod probe_nudge;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;
use t3dd_base::test_support::{Lift, TEST_INNER_WAIT_LIMIT, TEST_WAIT_LIMIT, held_until};

use l2_common::{one_level, quiet_config, until, within};
use t3dd_base::{NS_PER_MS, NanoDuration};
use t3dd_tasks::test_support::{TEST_POLL, WorkerRole, worker_role_of};
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Count, Counter, Family, NativeThreads, Scheduler,
    SchedulerConfig, SchedulerStatus, TaskContext, TaskError, TaskKind, TaskPayload,
    TaskThrottleSettings, TaskTraits, ThreadProvider, ThrottleConfig,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// The shared nudge (`probe_nudge`), waiting under the bound of this file.
fn nudge(scheduler: &Scheduler) -> bool {
    probe_nudge::nudge(scheduler, |done| until(done))
}

fn probes(status: &SchedulerStatus) -> u64 {
    status.counter(Counter::ProbesRun)
}

/// The settings of a probe that runs at the shortest interval its setting admits.
fn probing() -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.interval = ThrottleConfig::SHORTEST_INTERVAL;
    config
}

/// A boxed task of a frame that runs until `release` rises: work in flight. The test lets it go
/// by a guard (`Lift`), whatever way it ends; the bound of last resort is the bound of a
/// whole test, above every wait of the test, so the hold never lets go by itself before the test
/// saw what it must.
fn hold(
    scheduler: &Scheduler,
    started: &Arc<AtomicU64>,
    release: &Arc<AtomicBool>,
) -> Result<(), TaskError> {
    let (started, release) = (Arc::clone(started), Arc::clone(release));
    scheduler
        .spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_| {
                started.store(1, Ordering::Release);
                held_until(&release);
            }),
        )
        .map(drop)
}

#[test]
fn throttle_probe_never_runs_in_flight() {
    within(|| {
        let scheduler = Scheduler::start(&probing(), &one_level(4))?;
        assert!(until(
            || nudge(&scheduler) && probes(&scheduler.status()) > 0
        ));
        let (started, release) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let released = Lift::releasing(&release);
        hold(&scheduler, &started, &release)?;
        assert!(until(|| started.load(Ordering::Acquire) == 1));
        let before = probes(&scheduler.status());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            probes(&scheduler.status()),
            before,
            "a probe ran while a lot was in flight"
        );
        drop(released);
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
        let mut config = probing();
        // The least age past which the fact is absent its setting admits.
        let max_age = NanoDuration(
            u64::from(*TaskThrottleSettings::MAX_PROBE_AGE_MS_RANGE.start()) * NS_PER_MS,
        );
        config.throttle.max_probe_age = Some(max_age);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        assert!(until(
            || nudge(&scheduler) && scheduler.throttle_reading().throttled.is_some()
        ));
        scheduler.open_frame_run();
        std::thread::sleep(Duration::from_nanos(max_age.0) + Duration::from_millis(50));
        let reading = scheduler.throttle_reading();
        assert_eq!(reading.throttled, None, "{reading:?}");
        assert!(reading.age.is_some_and(|age| age > max_age));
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
                let mut config = quiet_config();
                config.throttle.interval = ThrottleConfig::SHORTEST_INTERVAL;
                config
            },
            {
                let mut config = probing();
                config.throttle.interval = NanoDuration(0);
                config
            },
        ] {
            let scheduler = Scheduler::start(&config, &one_level(4))?;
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

/// Fixed (test): the least the main thread of `main_thread_class_reread_at_probe_rhythm` pumps
/// before the test reads its rereads: many turns of its service point, each nudged, so that the
/// rereads counted are those of several probes rather than of the first alone. Not a bound: the
/// wait goes on past it until a reread came.
const PUMPED_AT_LEAST: Duration = Duration::from_millis(200);

/// Fixed (test): the budget of one turn of the service point of the main thread between two looks
/// of that test: as long as the pause between them, so that the thread serves while the test
/// waits.
const PUMP_TURN: NanoDuration = NanoDuration::from_millis(1);

#[test]
fn main_thread_class_reread_at_probe_rhythm() {
    within(|| {
        let scheduler = Scheduler::start(&probing(), &one_level(4))?;
        let mut main =
            scheduler.attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)?;
        let started = Instant::now();
        // `PUMPED_AT_LEAST` at least, and until a reread came, at most `TEST_WAIT_LIMIT`: on a
        // loaded machine the first probe may come late. A nudge and a pump between two looks,
        // kept in the fact waited for.
        let reread = t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, TEST_POLL, &mut || {
            let done = started.elapsed() >= PUMPED_AT_LEAST
                && scheduler.throttle_reading().main_thread_rereads > 0;
            if !done {
                nudge(&scheduler);
                assert!(main.pump(PUMP_TURN).is_ok());
            }
            done
        });
        assert!(reread, "the main thread never reread its class");
        assert!(main.pump(NanoDuration(u64::MAX)).is_ok());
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
            &t3dd_topology::test_support::levels_machine(&[("Performance", 2), ("Efficiency", 2)]),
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

/// Whether a measure of the ratio of the levels is in flight: launched, not ended yet.
fn measuring(scheduler: &Scheduler) -> bool {
    let level = scheduler.status().calibration.level;
    level.started.is_some() && level.ended.is_none()
}

/// The measures `level_remeasure_waits_for_nothing_in_flight` tries to cut by a run.
const TRIES: u32 = 8;

/// The tasks of `rest_once` run.
static RESTED: AtomicU64 = AtomicU64::new(0);

fn counted(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    RESTED.fetch_add(1, Ordering::AcqRel);
}

static COUNTED: TaskKind = TaskKind {
    name: "test.counted",
    run: counted,
};

/// Posts one task of a frame, then waits until it ran and every worker of frame rests again —
/// or a measure was launched meanwhile: the worker that ran it went to rest with nothing
/// queued, where it launches a measure asked once its time came (D16). A task posted while
/// another waits would keep a frame in flight at every rest of a loaded machine, and no
/// measure would ever be launched. The workers of service launch nothing, and in the lowest
/// class, the default on two levels, a loaded machine may keep them awake off the cores long
/// after a wake: they are not waited for.
fn rest_once(scheduler: &Scheduler) -> bool {
    let Some(frame) = Family::ALL
        .iter()
        .position(|family| *family == Family::Frame)
    else {
        panic!("no family of frame");
    };
    let (ran, launched) = (
        RESTED.load(Ordering::Acquire),
        scheduler.status().calibration.level.launched,
    );
    let _ = scheduler.spawn_fixed(&COUNTED, TaskPayload::default(), Band::Frame);
    poll::until_within(REST_LIMIT, || {
        let status = scheduler.status();
        status.calibration.level.launched != launched
            || (RESTED.load(Ordering::Acquire) > ran
                && status.searching[frame] == 0
                && status.asleep[frame] >= status.counts.frame)
    })
}

/// How long `rest_once` waits for the workers to rest: half the bound of the wait for a fact
/// (`TEST_WAIT_LIMIT`) that `rested` runs inside, so that a test that waits for them fails with
/// its own message, not the one of the wait around it.
const REST_LIMIT: Duration = TEST_INNER_WAIT_LIMIT;

/// `rest_once`, for an `until` that waits for something else: never what it waits for, and
/// failed at once, with its own message, when the workers never came back to rest.
fn rested(scheduler: &Scheduler) -> bool {
    assert!(rest_once(scheduler), "the workers never came back to rest");
    false
}

#[test]
fn level_remeasure_waits_for_nothing_in_flight() {
    within(|| {
        let mut config = probing();
        // The longest window its setting admits, so that the run opened below falls in it, even
        // on a busy machine that stalls the test between the launch and the opening.
        config.throttle.level_calibration = NanoDuration(
            u64::from(*TaskThrottleSettings::LEVEL_CALIBRATION_MS_RANGE.end()) * NS_PER_MS,
        );
        config.frame_workers = Count::Set(2);
        config.service_workers = Count::Set(2);
        let scheduler = Scheduler::start(
            &config,
            &t3dd_topology::test_support::levels_machine(&[("Performance", 2), ("Efficiency", 2)]),
        )?;
        let launched = |scheduler: &Scheduler| scheduler.status().calibration.level.launched;
        assert_eq!(launched(&scheduler), 1);
        // A reread that changes a fact while a run is open: no measure.
        scheduler.open_frame_run();
        let changed =
            t3dd_topology::test_support::levels_machine(&[("Performance", 3), ("Efficiency", 1)]);
        assert!(scheduler.apply(&config, &changed)?.topology_changed);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            launched(&scheduler),
            1,
            "a measure ran while a run was open"
        );
        scheduler.close_frame_run();
        // A run opened while it measures cuts it: the fact is unchanged, and it is tried
        // again at the next interval. A loaded machine may hold the test past a whole window:
        // the measure is awaited in flight, and the run opened again on the next one until it
        // cuts one.
        let cut = |scheduler: &Scheduler| scheduler.status().calibration.level.cut;
        let mut cut_by_the_run = None;
        for _ in 0..TRIES {
            assert!(
                until(|| measuring(&scheduler) || rested(&scheduler)),
                "no measure launched once nothing was in flight"
            );
            let (cuts, ratio_at_open) = (cut(&scheduler), scheduler.throttle_reading().level_ratio);
            scheduler.open_frame_run();
            assert!(until(|| !measuring(&scheduler)));
            if cut(&scheduler) > cuts {
                cut_by_the_run = Some(ratio_at_open);
                break;
            }
            scheduler.close_frame_run();
        }
        let Some(ratio_at_open) = cut_by_the_run else {
            panic!("no measure was cut by a run opened during it");
        };
        assert_eq!(scheduler.throttle_reading().level_ratio, ratio_at_open);
        // While the run is open, none is launched again.
        let after_cut = launched(&scheduler);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            launched(&scheduler),
            after_cut,
            "a measure ran while a run was open"
        );
        scheduler.close_frame_run();
        assert!(
            until(|| launched(&scheduler) > after_cut || rested(&scheduler)),
            "no measure launched again once the run was closed"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A provider of threads whose workers of the service family — the workers of service and the
/// waited workers (amendment 42 point 5 (b)) — begin only once the test lets them go, as a
/// loaded machine keeps a thread off the cores (amendment 53 point 3, amendment 26 point 17): the
/// start waits for them its bound at most, the stop never. Let go by a guard of the test
/// (`KeptOff::releasing`) as it falls, whatever way the test ends; kept off at most the bound of a
/// whole test, as a last resort (`held_until`), so that none is left hanging.
#[derive(Clone, Default)]
struct KeptOff(Arc<Held>);

/// What the test and the provider share.
#[derive(Default)]
struct Held {
    /// The workers of the service family kept off.
    kept: AtomicU64,
    /// Among them, the workers of service proper, not the waited workers.
    kept_of_service: AtomicU64,
    /// Whether they may begin.
    released: AtomicBool,
    /// Those that began and ended.
    left: AtomicU64,
}

impl KeptOff {
    /// The guard that lets the workers of the service family begin as it falls.
    fn releasing(&self) -> Lift<'_> {
        Lift::releasing(&self.0.released)
    }

    /// The workers of the service family kept off so far.
    fn kept(&self) -> u64 {
        self.0.kept.load(Ordering::Acquire)
    }

    /// The workers of service proper kept off so far, the waited workers left out.
    fn kept_of_service(&self) -> u64 {
        self.0.kept_of_service.load(Ordering::Acquire)
    }

    /// The workers of the service family that began and ended.
    fn left(&self) -> u64 {
        self.0.left.load(Ordering::Acquire)
    }
}

impl ThreadProvider for KeptOff {
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        let role = worker_role_of(name);
        let held = role
            .is_some_and(WorkerRole::of_service_family)
            .then(|| Arc::clone(&self.0));
        if let Some(held) = &held {
            held.kept.fetch_add(1, Ordering::AcqRel);
            if role == Some(WorkerRole::Service) {
                held.kept_of_service.fetch_add(1, Ordering::AcqRel);
            }
        }
        NativeThreads.spawn(
            name,
            stack_bytes,
            Box::new(move || {
                if let Some(held) = &held {
                    held_until(&held.released);
                }
                body();
                if let Some(held) = held {
                    held.left.fetch_add(1, Ordering::AcqRel);
                }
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

/// Fixed (test): the bound of the wait of the start for its workers of service
/// (`task.service.start_wait_ms`) in the tests whose workers of service are kept off: short,
/// so that the start goes on at once.
const KEPT_OFF_START_WAIT: NanoDuration = NanoDuration::from_millis(1);

/// Amendment 53 point 3: the start waits for its workers of service `task.service.start_wait_ms`
/// at most; with workers kept off the cores past it, it returns all the same and says so to the
/// journal.
#[test]
fn a_start_waits_for_workers_of_service_kept_off_the_cores_its_bound_at_most() {
    within(|| {
        let mut config = SchedulerConfig {
            frame_workers: Count::Set(2),
            service_workers: Count::Set(2),
            service_start_wait: KEPT_OFF_START_WAIT,
            ..SchedulerConfig::default()
        };
        config.throttle.level_calibration = NanoDuration(100_000_000);
        let kept_off = KeptOff::default();
        // Only the records written from here: the history is a ring that overwrites its oldest.
        t3dd_journal::test_support::settle();
        let after = t3dd_journal::newest_sequence();
        // The workers of service are let go only once the start returned: a start that waited
        // for them past its bound would never return.
        let released = kept_off.releasing();
        let scheduler = Scheduler::start_with(
            &config,
            &t3dd_topology::test_support::levels_machine(&[("Performance", 2), ("Efficiency", 2)]),
            Box::new(kept_off.clone()),
        );
        drop(released);
        let scheduler = scheduler?;
        assert!(
            kept_off.kept_of_service() >= 1,
            "no worker of service, beside the waited workers, was kept off the cores"
        );
        assert!(
            until(|| {
                t3dd_journal::test_support::settle();
                t3dd_journal::test_support::count_after(
                    after,
                    Some("task"),
                    "did not wait longer for its workers of service",
                )
                .0 >= 1
            }),
            "the start did not say that it went on"
        );
        // The measure at start is read all the same, by the starting thread.
        assert!(scheduler.status().calibration.level.ended.is_some());
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Amendment 26 point 17: the stop waits for the tasks under way and the workers of frame,
/// never for the workers of service a loaded machine keeps off the cores; it counts them, and
/// each leaves on its own at the first core it gets. The waited workers are of the service
/// family and rest as its workers do (amendment 42 point 5 (b)): kept off with them, so that
/// the count is the same whatever the load — one left free could leave before the count, or
/// not.
#[test]
fn stop_never_waits_for_workers_of_service_kept_off_the_cores() {
    within(|| {
        let config = SchedulerConfig {
            frame_workers: Count::Set(2),
            service_workers: Count::Set(2),
            service_start_wait: KEPT_OFF_START_WAIT,
            ..quiet_config()
        };
        let kept_off = KeptOff::default();
        let released = kept_off.releasing();
        // One level: the service of the standard class, so that once let go, each leaves at
        // once even on a loaded machine.
        let scheduler = Scheduler::start_with(&config, &one_level(4), Box::new(kept_off.clone()))?;
        let counts = scheduler.worker_counts();
        let service_family = counts.service + counts.waited;
        // The workers of the service family are let go only once the stop returned: a stop
        // that waited for them would never return.
        let report = scheduler.stop();
        drop(released);
        assert_eq!(kept_off.kept(), u64::from(service_family));
        assert_eq!(
            report.workers_left, service_family,
            "the workers of the service family kept off are counted, and only they"
        );
        assert!(
            until(|| kept_off.left() == kept_off.kept()),
            "a worker of the service family let go after the stop never left"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Amendment 26 point 8: a ratio of the levels, or a factor, that the rule gives past the
/// most its setting declares is brought to that most, and the reading says so.
#[test]
fn a_rule_past_the_bounds_of_its_setting_is_brought_to_them() {
    within(|| {
        let mut description = TopologyDescription::of_levels(
            vec![
                LevelDescription::cores("performance", 2),
                LevelDescription::cores("efficiency", 2),
            ],
            0,
            0,
        );
        // Capacities a hundred times apart: past the most ratio of the levels.
        if let [fast, slow] = &mut description.levels[..] {
            fast.capacity = Some(1_000.0);
            slow.capacity = Some(10.0);
        }
        let topology = match CpuTopology::from_description(&description) {
            Ok(topology) => topology,
            Err(error) => panic!("{error}"),
        };
        let mut config = quiet_config();
        let margin = config.throttle.factor_margin;
        // The widest margin: the factor of the ratio brought back passes its most too.
        config.throttle.factor_margin = *TaskThrottleSettings::FACTOR_MARGIN_RANGE.end();
        let scheduler = Scheduler::start(&config, &topology)?;
        let reading = scheduler.throttle_reading();
        assert_eq!(
            reading.level_ratio,
            Some(*TaskThrottleSettings::LEVEL_RATIO_RANGE.end()),
            "{reading:?}"
        );
        assert!(reading.level_ratio_capped);
        assert_eq!(
            reading.slowdown_factor,
            Some(*TaskThrottleSettings::SLOWDOWN_FACTOR_RANGE.end()),
            "{reading:?}"
        );
        assert!(reading.slowdown_factor_capped);
        // Within the bounds, at the default margin, neither is brought back: the first
        // scheduler stopped before the second starts.
        drop(scheduler);
        config.throttle.factor_margin = margin;
        if let [fast, slow] = &mut description.levels[..] {
            fast.capacity = Some(1_000.0);
            slow.capacity = Some(500.0);
        }
        let near = match CpuTopology::from_description(&description) {
            Ok(topology) => topology,
            Err(error) => panic!("{error}"),
        };
        let scheduler = Scheduler::start(&config, &near)?;
        let reading = scheduler.throttle_reading();
        assert!(!reading.level_ratio_capped && !reading.slowdown_factor_capped);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
