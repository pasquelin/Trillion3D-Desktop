//! The part « fire » (docs/design/ordonnanceur.md, amendment 34, point 30 (a) and (b)): the round
//! of the table of the timers — `fire`, its departures, the end of the round — on the return,
//! no timer panicking. It is played by `pump` on an attached thread of role `Participant` of a
//! scheduler without workers of frame nor of service, its probe off: that thread keeps the time,
//! and a call of `pump` plays one round at most (the keeper's deadline, then a search that finds
//! nothing). Each round fires K timers due, K the setting `timers`, the table made of K cases.
//!
//! Three paths, each played and judged on its own: a periodic timer with a tolerance given, a
//! timer of one due, and a periodic timer whose tolerance the table derives from its period. A
//! periodic timer, armed once due at once, finds itself due again at the next round as soon as
//! the clock moved by one step (its period is the setting `period_ns`); a timer of one due is
//! armed before each lot, due at once, outside the time taken.
//!
//! A lot is R rounds played in a row (R calls of `pump`; R the setting `rounds`, 1 for the
//! timers of one due, which fire once), timed in one block: one read of the clock before, one
//! after, nothing between them but the calls. Its value is its time divided by its N = R × K
//! fires. The fires are counted by the timers themselves, never by what `pump` reports, and a
//! lot whose fires are not all there is refused: the path stops on it.

use core::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use serde_json::{Value, json};
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, CoreOccupancy, Scheduler, SchedulerConfig, TaskContext, TaskKind, TaskPayload,
    TimerHandle, TimerSpec,
};
use t3dd_topology::CpuTopology;

use bench_runner::ParamsReader;

use crate::common::{self, MODULE, Played, per_unit, refused_lot};
use crate::pump::PumpOutcome as _;

/// The fires of the bench's timers, each counted by its timer: one relaxed atomic addition, the
/// same in both builds.
static FIRES: AtomicU64 = AtomicU64::new(0);

/// What every timer of the bench runs: it counts itself, and nothing more.
fn count_fire(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    FIRES.fetch_add(1, Ordering::Relaxed);
}

/// The task of the bench's timers.
static COUNT_FIRE: TaskKind = TaskKind {
    name: "bench.ordonnanceur.count_fire",
    run: count_fire,
};

/// The name of the bench's timers, as `task.timer.list` would show them.
const TIMER_NAME: &str = "bench.ordonnanceur.fire";
/// The name of the attached thread that keeps the time.
const THREAD_NAME: &str = "bench.ordonnanceur";

/// A path of the round, as the lecture of the machine code counted it (point 30 (a)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Path {
    /// A periodic timer that gives its tolerance (`tolerance_ns` set).
    PeriodicGiven,
    /// A timer of one due.
    OneShot,
    /// A periodic timer that gives none: the table derives it from its period
    /// (`task.timer.tolerance_fraction`).
    PeriodicDerived,
}

impl Path {
    /// Every path, in the order a launch plays them.
    pub const ALL: &[Path] = &[Path::PeriodicGiven, Path::OneShot, Path::PeriodicDerived];

    /// Its name, in the settings and the result.
    pub fn name(self) -> &'static str {
        match self {
            Path::PeriodicGiven => "periodic-given",
            Path::OneShot => "one-shot",
            Path::PeriodicDerived => "periodic-derived",
        }
    }

    /// The path of `name`.
    fn named(name: &str) -> Option<Path> {
        Path::ALL.iter().copied().find(|path| path.name() == name)
    }

    fn periodic(self) -> bool {
        self != Path::OneShot
    }

    /// The rounds of a lot: `rounds`, but one for a timer of one due, which fires once.
    fn rounds(self, rounds: u64) -> u64 {
        if self.periodic() { rounds } else { 1 }
    }
}

/// What a path is played with: the settings of the part.
#[derive(Clone, Copy, Debug)]
pub struct Fire {
    /// K: the timers due at each round, and the cases of the table.
    pub timers: u32,
    /// R: the rounds of a lot of a periodic path.
    pub rounds: u64,
    /// The period of a periodic timer.
    pub period_ns: u64,
    /// The tolerance of the path that gives one.
    pub tolerance_ns: u64,
    /// The lots kept.
    pub lots: u64,
    /// The lots played first and set aside.
    pub warmup_lots: u64,
    /// The budget of a call of `pump`.
    pub pump_budget_ns: u64,
}

/// The settings of the bench's scheduler: no worker of frame nor of service, so that the
/// attached thread keeps the time; the probe off; a table of `timers` cases. The rest at the
/// declared defaults.
fn config(timers: u32) -> SchedulerConfig {
    let mut config = common::config(0);
    config.timers.max_timers = timers;
    config
}

/// Arms the `timers` timers of `path`, due now, their handles put in `handles` in place of those
/// it held: its room made once, no allocation from one lot to the next.
fn arm(
    scheduler: &Scheduler,
    path: Path,
    fire: &Fire,
    handles: &mut Vec<TimerHandle>,
) -> Result<(), String> {
    handles.clear();
    for _ in 0..fire.timers {
        let handle = scheduler
            .arm_timer(TimerSpec {
                name: TIMER_NAME,
                module: MODULE,
                kind: &COUNT_FIRE,
                payload: TaskPayload::default(),
                first_due: scheduler.clock().now(),
                period: path.periodic().then_some(NanoDuration(fire.period_ns)),
                tolerance_ns: (path == Path::PeriodicGiven).then_some(fire.tolerance_ns),
            })
            .map_err(|e| format!("arming a timer of {}: {e}", path.name()))?;
        handles.push(handle);
    }
    Ok(())
}

/// Plays `path` on a scheduler of its own, started on `topology` and stopped after.
pub fn play(path: Path, fire: &Fire, topology: &CpuTopology) -> Result<Played, String> {
    let config = config(fire.timers);
    let scheduler = Scheduler::start(&config, topology)
        .map_err(|e| format!("the scheduler of {}: {e}", path.name()))?;
    let played = play_on(&scheduler, path, fire, format!("{config:?}"));
    scheduler.stop();
    played
}

/// Plays the lots of `path` on `scheduler`, from the thread that calls; `scheduler_config` the
/// settings it was started with, as written.
fn play_on(
    scheduler: &Scheduler,
    path: Path,
    fire: &Fire,
    scheduler_config: String,
) -> Result<Played, String> {
    let mut keeper = scheduler
        .attach_current_thread(
            AttachedRole::Participant(THREAD_NAME),
            CoreOccupancy::DuringFrame,
        )
        .map_err(|e| format!("attaching the keeper of time: {e}"))?;
    let rounds = path.rounds(fire.rounds);
    let fires_per_lot = rounds.saturating_mul(u64::from(fire.timers));
    if fires_per_lot == 0 {
        return Err(format!(
            "{}: a lot of no fire measures nothing",
            path.name()
        ));
    }
    let budget = NanoDuration(fire.pump_budget_ns);
    let mut handles = Vec::with_capacity(usize::try_from(fire.timers).unwrap_or(0));
    if path.periodic() {
        arm(scheduler, path, fire, &mut handles)?;
    }
    let mut values = Vec::with_capacity(usize::try_from(fire.lots).unwrap_or(0));
    let mut refused = None;
    for lot in 0..fire.warmup_lots.saturating_add(fire.lots) {
        if !path.periodic() {
            arm(scheduler, path, fire, &mut handles)?;
        }
        let before = FIRES.load(Ordering::Relaxed);
        let start = Instant::now();
        for _ in 0..rounds {
            keeper
                .pump(budget)
                .checked()
                .map_err(|e| format!("pump, {}: {e}", path.name()))?;
        }
        let elapsed = start.elapsed();
        let fired = FIRES.load(Ordering::Relaxed).wrapping_sub(before);
        if let Some(lot) = refused_lot(lot, fires_per_lot, fired) {
            refused = Some(lot);
            break;
        }
        if lot >= fire.warmup_lots {
            values.push(per_unit(elapsed, fires_per_lot));
        }
    }
    // A timer of one due that fired is free already: its disarm refuses its old generation.
    for handle in handles {
        scheduler.disarm_timer(handle);
    }
    drop(keeper);
    let table = scheduler.status().timers;
    Ok(Played {
        units: fires_per_lot,
        values,
        refused,
        table: json!({
            "rounds": table.rounds,
            "fired": table.fired,
            "skipped_periods": table.skipped_periods,
        }),
        scheduler_config,
    })
}

/// The part: the paths named in `params`, in the order of [`Path::ALL`], then the step of the
/// clock read once, outside any lot.
pub fn run(params: &ParamsReader) -> Result<Value, String> {
    let paths = common::paths_of(params, Path::ALL, Path::named)?;
    let fire = Fire {
        timers: u32::try_from(params.whole("timers")?)
            .map_err(|_| "--params: 'timers' is past 32 bits".to_owned())?,
        rounds: params.whole("rounds")?,
        period_ns: params.whole("period_ns")?,
        tolerance_ns: params.whole("tolerance_ns")?,
        lots: params.whole("lots")?,
        warmup_lots: params.whole("warmup_lots")?,
        pump_budget_ns: params.whole("pump_budget_ns")?,
    };
    // Read with the others: a malformed field stops the launch before any lot.
    let clock_step_changes = params.whole("clock_step_changes")?;
    let topology = common::machine()?;
    let mut played = Vec::new();
    for path in paths {
        let mut one = play(path, &fire, &topology)?.written(path.name());
        one["rounds"] = json!(path.rounds(fire.rounds));
        one["timers"] = json!(fire.timers);
        played.push(one);
    }
    let step = bench_runner::clock_step_ns(clock_step_changes)
        .ok_or("the step of the clock was not read: no change asked")?;
    Ok(json!({ "paths": played, "clock_step_ns": step }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small(period_ns: u64) -> Fire {
        Fire {
            timers: 16,
            rounds: 4,
            period_ns,
            tolerance_ns: 0,
            lots: 3,
            warmup_lots: 1,
            pump_budget_ns: 1_000_000_000,
        }
    }

    fn topology() -> CpuTopology {
        common::machine().unwrap_or_else(|e| panic!("{e}"))
    }

    /// Every path plays its lots whole: N fires each, counted by the timers.
    #[test]
    fn every_path_plays_its_lots_whole() {
        let _turn = crate::one_at_a_time();
        let topology = topology();
        for &path in Path::ALL {
            let played = play(path, &small(1), &topology).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(played.refused, None, "{}", path.name());
            assert_eq!(played.values.len(), 3, "{}", path.name());
            assert_eq!(played.units, path.rounds(4) * 16);
            assert!(played.values.iter().all(|v| *v > 0.0), "{played:?}");
            // The settings in force are written, those the bench changes among them.
            let written = &played.scheduler_config;
            for set in [
                "frame_workers: Set(0)",
                "service_workers: Set(0)",
                "probe: false",
                "max_timers: 16",
                "tolerance_fraction:",
            ] {
                assert!(written.contains(set), "{set} in {written}");
            }
        }
    }

    /// A lot a fire is missing from is refused: periodic timers whose period is far longer than
    /// a lot fire at the first round of the lot only, and the lot stops the path.
    #[test]
    fn a_lot_a_fire_is_missing_from_is_refused() {
        let _turn = crate::one_at_a_time();
        let topology = topology();
        let long = small(60_000_000_000);
        let played = play(Path::PeriodicGiven, &long, &topology).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            played.refused,
            Some(common::RefusedLot {
                lot: 0,
                expected: 4 * 16,
                counted: 16,
            })
        );
        assert!(played.values.is_empty());
    }

    #[test]
    fn a_path_is_read_by_its_name() {
        for &path in Path::ALL {
            assert_eq!(Path::named(path.name()), Some(path));
        }
        assert_eq!(Path::named("periodic"), None);
        assert_eq!(Path::OneShot.rounds(16), 1);
        assert_eq!(Path::PeriodicDerived.rounds(16), 16);
    }
}
