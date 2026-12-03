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
use t3dd_base::{ModuleName, NanoDuration};
use t3dd_tasks::{
    AttachedRole, CoreOccupancy, Count, Scheduler, SchedulerConfig, TaskContext, TaskKind,
    TaskPayload, ThrottleConfig, TimerConfig, TimerHandle, TimerSpec,
};
use t3dd_topology::CpuTopology;

use bench_runner::ParamsReader;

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

/// The module the bench's timers belong to.
const MODULE: ModuleName = ModuleName("bench.ordonnanceur");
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

/// A lot whose fires were not all there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RefusedLot {
    /// Its rank among the lots of the path, the warm-up first.
    pub lot: u64,
    /// The fires it should have played.
    pub expected: u64,
    /// The fires its timers counted.
    pub fired: u64,
}

/// What a path gave.
#[derive(Clone, Debug)]
pub struct Played {
    /// N: the fires of a lot.
    pub fires_per_lot: u64,
    /// The value of each lot kept, in its order: its time in ns divided by N.
    pub values: Vec<f64>,
    /// The lot refused, when one was: the path stopped on it.
    pub refused: Option<RefusedLot>,
    /// What the table counted, read after the path: its rounds, its fires and the periods it
    /// skipped.
    pub table: Value,
    /// The settings in force of the scheduler the path ran on, every one, those the bench
    /// changes and those at the default of the crate built: its `Debug` form.
    pub scheduler_config: String,
}

/// The lot of rank `lot` refused when its timers counted `fired` fires and not `expected`.
fn refused_lot(lot: u64, expected: u64, fired: u64) -> Option<RefusedLot> {
    (fired != expected).then_some(RefusedLot {
        lot,
        expected,
        fired,
    })
}

/// The settings of the bench's scheduler: no worker of frame nor of service, so that the
/// attached thread keeps the time; the probe off; a table of `timers` cases. The rest at the
/// declared defaults.
fn config(timers: u32) -> SchedulerConfig {
    let defaults = SchedulerConfig::default();
    SchedulerConfig {
        frame_workers: Count::Set(0),
        service_workers: Count::Set(0),
        throttle: ThrottleConfig {
            probe: false,
            ..defaults.throttle
        },
        timers: TimerConfig {
            max_timers: timers,
            ..defaults.timers
        },
        ..defaults
    }
}

/// The topology of the machine, read on it (DEC-148), with the line and the page the memory of
/// the engine reads: the line read, else the alignment the engine is compiled with.
pub fn machine() -> Result<CpuTopology, String> {
    let memory =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let line = memory
        .cache_line_bytes
        .unwrap_or(t3dd_alloc::CACHE_ALIGNMENT_BYTES);
    t3dd_topology::read_topology(
        line,
        memory.page_bytes,
        SchedulerConfig::default().same_level_ratio,
    )
    .map_err(|e| format!("the topology of the machine: {e}"))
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
            // Exact as long as a lot lasts under 2⁵³ ns, about 104 days.
            values.push(elapsed.as_nanos() as f64 / fires_per_lot as f64);
        }
    }
    // A timer of one due that fired is free already: its disarm refuses its old generation.
    for handle in handles {
        scheduler.disarm_timer(handle);
    }
    drop(keeper);
    let table = scheduler.status().timers;
    Ok(Played {
        fires_per_lot,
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
    let names = params.texts("paths")?;
    let mut paths = Vec::new();
    for name in &names {
        paths.push(Path::named(name).ok_or_else(|| format!("unknown path '{name}'"))?);
    }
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
    let topology = machine()?;
    let mut played = Vec::new();
    for &path in Path::ALL.iter().filter(|p| paths.contains(p)) {
        let one = play(path, &fire, &topology)?;
        played.push(json!({
            "path": path.name(),
            "rounds": path.rounds(fire.rounds),
            "timers": fire.timers,
            "fires_per_lot": one.fires_per_lot,
            "values": one.values,
            "refused": one.refused.map(|r| json!({
                "lot": r.lot,
                "expected": r.expected,
                "fired": r.fired,
            })),
            "table": one.table,
            "scheduler_config": one.scheduler_config,
        }));
    }
    let step = bench_runner::clock_step_ns(clock_step_changes)
        .ok_or("the step of the clock was not read: no change asked")?;
    Ok(json!({ "paths": played, "clock_step_ns": step }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, PoisonError};

    /// The fires are counted in one place for the process: the tests that play a path take
    /// turns.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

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
        machine().unwrap_or_else(|e| panic!("{e}"))
    }

    /// Every path plays its lots whole: N fires each, counted by the timers.
    #[test]
    fn every_path_plays_its_lots_whole() {
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let topology = topology();
        for &path in Path::ALL {
            let played = play(path, &small(1), &topology).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(played.refused, None, "{}", path.name());
            assert_eq!(played.values.len(), 3, "{}", path.name());
            assert_eq!(played.fires_per_lot, path.rounds(4) * 16);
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
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let topology = topology();
        let long = small(60_000_000_000);
        let played = play(Path::PeriodicGiven, &long, &topology).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            played.refused,
            Some(RefusedLot {
                lot: 0,
                expected: 4 * 16,
                fired: 16,
            })
        );
        assert!(played.values.is_empty());
    }

    #[test]
    fn a_lot_is_refused_unless_every_fire_is_counted() {
        assert_eq!(refused_lot(2, 8, 8), None);
        assert_eq!(
            refused_lot(2, 8, 7),
            Some(RefusedLot {
                lot: 2,
                expected: 8,
                fired: 7
            })
        );
        assert!(refused_lot(0, 8, 9).is_some());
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
