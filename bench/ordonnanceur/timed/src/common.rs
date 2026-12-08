//! What the parts of the bench share (README.md of the bench): the topology of the machine, the
//! lot refused, the path as the command reads it, the base settings of a scheduler of the bench;
//! and, for `bound`, `grain`, `steal` and `retake`, the counters each participant writes
//! alone, the settings of the part read from `--params` and the checks of a scheduler started.
//!
//! A task of the bench counts itself on the counter of the participant that runs it: a line of its
//! own, written by that participant only, one relaxed read and one relaxed write, never a
//! read-modify-write on a line another thread writes. The count of a lot is the sum of every
//! counter, read by the thread that times the lot, outside its time but for `steal`, which sweeps
//! them once a sweep to see the end of a burst: a lot whose units are not all there is refused,
//! and the path stops on it.

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::time::Instant;

use serde_json::{Value, json};
use t3dd_base::ModuleName;
use t3dd_tasks::{
    AttachedThread, Band, Count, GraphSlot, GraphSpec, NodeSpec, RunOutcome, RunWait, Scheduler,
    SchedulerConfig, TaskContext, TaskPayload, ThrottleConfig, VersionBase,
};
use t3dd_topology::CpuTopology;

use bench_runner::ParamsReader;

/// The module the bench's tasks and nodes belong to.
pub const MODULE: ModuleName = ModuleName("bench.ordonnanceur");
/// The name of the bench's graphs.
const GRAPH: &str = "bench.ordonnanceur";

/// Fixed (structure): the places of the counters, one per participant: a scheduler of the bench
/// whose places of participant pass this count is refused at its start (`checked`), never run
/// with two participants on one counter. 1 024 places hold every scheduler the bench starts on
/// a machine of up to a thousand cores; 128 KiB of counters.
pub const COUNT_PLACES: usize = 1 << 10;

/// The counters of one participant, on a line of their own. Fixed (structure): 128 bytes, the
/// widest line of the machines the engine runs on (the line of Apple's chips; a pair of 64-byte
/// lines elsewhere, which their prefetch fetches together), so that no two participants share
/// one.
#[repr(align(128))]
pub struct Lane {
    /// The tasks or the batches run.
    calls: AtomicU64,
    /// The units they ran: the blocks of a batch, one for a task.
    units: AtomicU64,
    /// The tasks of another participant it ran (`retake`: the links of another poster's chain).
    foreign: AtomicU64,
}

/// The counters of every participant.
static LANES: [Lane; COUNT_PLACES] = [const {
    Lane {
        calls: AtomicU64::new(0),
        units: AtomicU64::new(0),
        foreign: AtomicU64::new(0),
    }
}; COUNT_PLACES];

/// Counts `units` units run by the participant of `ctx`, on its own line: written by it alone, a
/// read and a write, no read-modify-write. A participant out of the places counts nothing, and
/// the lot is refused.
#[inline]
pub fn count(ctx: &TaskContext<'_>, units: u64) {
    if let Some(lane) = LANES.get(ctx.participant().0) {
        lane.calls
            .store(lane.calls.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
        lane.units.store(
            lane.units.load(Ordering::Relaxed) + units,
            Ordering::Relaxed,
        );
    }
}

/// What the counters of the first `places` places hold now — every place of participant of the
/// scheduler, `Scheduler::participant_slots`: the calls and the units, summed. One sweep reads
/// those lines only, so that a thread that waits for a count while the lot runs reads no more
/// than it must.
pub fn counted(places: usize) -> (u64, u64) {
    LANES
        .iter()
        .take(places)
        .fold((0, 0), |(calls, units), lane| {
            (
                calls + lane.calls.load(Ordering::Relaxed),
                units + lane.units.load(Ordering::Relaxed),
            )
        })
}

/// Counts a task of another participant run by the participant of `ctx`, on its own line, as
/// `count` does.
#[inline]
pub fn count_foreign(ctx: &TaskContext<'_>) {
    if let Some(lane) = LANES.get(ctx.participant().0) {
        lane.foreign
            .store(lane.foreign.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
    }
}

/// The tasks of another participant the place `place` ran.
pub fn foreign_at(place: usize) -> u64 {
    LANES
        .get(place)
        .map_or(0, |lane| lane.foreign.load(Ordering::Relaxed))
}

/// The calls counted on the place `place` alone.
pub fn counted_at(place: usize) -> u64 {
    LANES
        .get(place)
        .map_or(0, |lane| lane.calls.load(Ordering::Relaxed))
}

/// What every task of fixed payload of the bench runs: it counts itself, and nothing more.
pub fn count_task(ctx: &TaskContext<'_>, _payload: TaskPayload) {
    count(ctx, 1);
}

/// A lot whose units were not all there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RefusedLot {
    /// Its rank among the lots of the path, the warm-up first.
    pub lot: u64,
    /// The units it should have counted.
    pub expected: u64,
    /// The units counted.
    pub counted: u64,
}

/// The lot of rank `lot` refused when `counted` units were counted and not `expected`.
pub fn refused_lot(lot: u64, expected: u64, counted: u64) -> Option<RefusedLot> {
    (counted != expected).then_some(RefusedLot {
        lot,
        expected,
        counted,
    })
}

/// The counts a lot is read with: the lots kept and the lots of warm-up, the same for every part.
#[derive(Clone, Copy, Debug)]
pub struct Lots {
    /// The lots kept.
    pub kept: u64,
    /// The lots played first and set aside.
    pub warmup: u64,
    /// The most a wait of the bench outside the time of a lot lasts (gates taken, a drain), past
    /// which the path stops: never a launch that hangs.
    pub wait_limit: Duration,
}

impl Lots {
    /// Read from `params`.
    pub fn read(params: &ParamsReader) -> Result<Lots, String> {
        Ok(Lots {
            kept: params.whole("lots")?,
            warmup: params.whole("warmup_lots")?,
            wait_limit: Duration::from_millis(params.whole("wait_limit_ms")?),
        })
    }

    /// Every lot, the warm-up first.
    pub fn all(&self) -> u64 {
        self.warmup.saturating_add(self.kept)
    }

    /// Whether the lot of rank `lot` is kept.
    pub fn keeps(&self, lot: u64) -> bool {
        lot >= self.warmup
    }
}

/// What a path gave, as the command reads it (`rules.rs`): `units` is N, the units one lot's time
/// is divided by.
#[derive(Debug)]
pub struct Played {
    /// N.
    pub units: u64,
    /// The value of each lot kept, in its order, in ns per unit.
    pub values: Vec<f64>,
    /// The lot refused, when one was: the path stopped on it.
    pub refused: Option<RefusedLot>,
    /// What the path checked besides its counts: a control, not a measure.
    pub table: Value,
    /// The settings in force of its scheduler: its `Debug` form.
    pub scheduler_config: String,
}

impl Played {
    /// The path `name` as the measured program prints it.
    pub fn written(&self, name: &str) -> Value {
        json!({
            "path": name,
            "units_per_lot": self.units,
            "values": self.values,
            "refused": self.refused.map(|r| json!({
                "lot": r.lot,
                "expected": r.expected,
                "counted": r.counted,
            })),
            "table": self.table,
            "scheduler_config": self.scheduler_config,
        })
    }
}

/// The value of a lot: its time in ns divided by its `units` (exact as long as a lot lasts under
/// 2⁵³ ns, about 104 days).
pub fn per_unit(took: Duration, units: u64) -> f64 {
    took.as_nanos() as f64 / units as f64
}

/// The base settings of a scheduler of the bench: `frame` workers of frame, none of service, the
/// probe off. The rest at the declared defaults of the crate built.
pub fn config(frame: u32) -> SchedulerConfig {
    let defaults = SchedulerConfig::default();
    SchedulerConfig {
        frame_workers: Count::Set(frame),
        service_workers: Count::Set(0),
        throttle: ThrottleConfig {
            probe: false,
            ..defaults.throttle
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

/// The units of the machine `topology` lets the process run on.
pub fn units(topology: &CpuTopology) -> u32 {
    topology.permitted_units().len()
}

/// Refuses `threads` busy threads past the units of the machine: a thread of the bench that waits
/// for a core measures the system, not the scheduler (DEC-148: the units read, never assumed).
pub fn fits(threads: u64, topology: &CpuTopology, what: &str) -> Result<(), String> {
    let units = u64::from(units(topology));
    if threads > units {
        return Err(format!(
            "{what}: {threads} busy threads on a machine of {units} units; lower the workers or the \
             posters"
        ));
    }
    Ok(())
}

/// Starts the scheduler of a path with `config` on `topology`, and checks it: as many workers of
/// frame as asked, and its places of participant within the counters.
pub fn started(
    config: &SchedulerConfig,
    topology: &CpuTopology,
    frame: u32,
    what: &str,
) -> Result<Scheduler, String> {
    let scheduler =
        Scheduler::start(config, topology).map_err(|e| format!("the scheduler of {what}: {e}"))?;
    let counts = scheduler.worker_counts();
    let places = scheduler.participant_slots();
    let refused = if counts.frame != frame || counts.service != 0 {
        Some(format!(
            "{what}: the scheduler runs {} workers of frame and {} of service, not {frame} and 0",
            counts.frame, counts.service
        ))
    } else if places > COUNT_PLACES {
        Some(format!(
            "{what}: {places} places of participant, past the {COUNT_PLACES} counters of the bench"
        ))
    } else {
        None
    };
    match refused {
        Some(why) => {
            scheduler.stop();
            Err(why)
        }
        None => Ok(scheduler),
    }
}

/// Spins until `done` holds, at most `limit`: whether it held. Outside the time of a lot only.
pub fn spin_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > limit {
            return false;
        }
        core::hint::spin_loop();
    }
    true
}

/// The path of `all` whose name, by `name_of`, is `name`.
pub fn named<P: Copy>(all: &[P], name_of: fn(P) -> &'static str, name: &str) -> Option<P> {
    all.iter().copied().find(|path| name_of(*path) == name)
}

/// The part's paths named in `params`, each found by its name (`name_of`), in the order of
/// `all`.
pub fn paths_of<P: Copy + PartialEq>(
    params: &ParamsReader,
    all: &[P],
    name_of: fn(P) -> &'static str,
) -> Result<Vec<P>, String> {
    let mut asked = Vec::new();
    for name in params.texts("paths")? {
        asked.push(named(all, name_of, &name).ok_or_else(|| format!("unknown path '{name}'"))?);
    }
    Ok(all.iter().copied().filter(|p| asked.contains(p)).collect())
}

/// Compiles, binds and installs a graph of `nodes` in a slot of its own.
pub fn install(scheduler: &Scheduler, nodes: Vec<NodeSpec>) -> Result<GraphSlot, String> {
    let compiled = scheduler
        .compile_graph(GraphSpec::new(GRAPH, nodes))
        .map_err(|e| format!("the graph of the bench: {e}"))?;
    let bound = compiled
        .bind(&mut ())
        .map_err(|refused| format!("the graph of the bench, node {}", refused.node))?;
    let slot = scheduler
        .reserve_graph_slot()
        .map_err(|e| format!("a slot of graph: {e}"))?;
    scheduler
        .install_graph(slot, bound)
        .map_err(|refused| format!("installing the graph of the bench: {}", refused.error))?;
    Ok(slot)
}

/// Runs the graph of `slot` once, in the band of a frame, and waits for its end, from the
/// conductor: a run that does not end done stops the path.
pub fn run_once(conductor: &mut AttachedThread, slot: GraphSlot) -> Result<(), String> {
    let ticket = conductor
        .run_graph(slot, Band::Frame, VersionBase(0))
        .map_err(|e| format!("a run of the bench: {e}"))?;
    loop {
        match conductor.wait(ticket) {
            Ok(RunWait::Finished(RunOutcome::Done)) => return Ok(()),
            Ok(RunWait::Finished(other)) => return Err(format!("a run ended so: {other:?}")),
            Ok(RunWait::NotYet) => {}
            Err(e) => return Err(format!("the wait of the conductor: {e}")),
        }
    }
}

/// The whole number `key` of `params`, within 32 bits.
pub fn narrow(params: &ParamsReader, key: &str) -> Result<u32, String> {
    u32::try_from(params.whole(key)?).map_err(|_| format!("--params: '{key}' is past 32 bits"))
}

/// The changes of the clock its step is read over, read from `params` with the other settings of
/// a part, before any lot: a malformed field stops the launch before anything is played.
pub fn clock_step_changes(params: &ParamsReader) -> Result<u64, String> {
    params.whole("clock_step_changes")
}

/// The field of a path whose lot's time is read no finer than this many ns, besides the step of
/// the clock (the sweep of `steal`).
pub const READ_WITHIN_NS: &str = "read_within_ns";

/// The printed result of a part: its paths, each with its resolution (`resolution_ns`: the
/// finest a lot's time is read to, the larger of the step of the clock and the path's own
/// `read_within_ns`, which the rule divides by N — the one source of it), then the step of the
/// clock read once, over `changes` changes, outside any lot.
pub fn result(changes: u64, mut played: Vec<Value>) -> Result<Value, String> {
    let step = bench_runner::clock_step_ns(changes)
        .ok_or("the step of the clock was not read: no change asked")?;
    for path in &mut played {
        let within = path[READ_WITHIN_NS].as_f64().unwrap_or(0.0);
        path["resolution_ns"] = json!(step.max(within));
    }
    Ok(json!({ "paths": played, "clock_step_ns": step }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lot_is_refused_unless_every_unit_is_counted() {
        assert_eq!(refused_lot(2, 8, 8), None);
        assert_eq!(
            refused_lot(2, 8, 7),
            Some(RefusedLot {
                lot: 2,
                expected: 8,
                counted: 7
            })
        );
        assert!(refused_lot(0, 8, 9).is_some());
    }

    #[test]
    fn a_lane_holds_a_line_of_its_own() {
        assert_eq!(core::mem::align_of::<Lane>(), 128);
        assert_eq!(core::mem::size_of::<Lane>(), 128);
    }

    /// A path is read no finer than the step of the clock, nor than its own `read_within_ns`.
    #[test]
    fn a_path_is_read_within_its_coarser_step() {
        let played = vec![
            json!({ "path": "a" }),
            json!({ "path": "b", READ_WITHIN_NS: 1e9 }),
        ];
        let result = result(1, played).unwrap_or_else(|e| panic!("{e}"));
        let step = result["clock_step_ns"].as_f64().unwrap_or(f64::NAN);
        assert_eq!(result["paths"][0]["resolution_ns"].as_f64(), Some(step));
        assert_eq!(result["paths"][1]["resolution_ns"].as_f64(), Some(1e9));
    }

    #[test]
    fn the_lots_kept_follow_the_warm_up() {
        let lots = Lots {
            kept: 3,
            warmup: 2,
            wait_limit: Duration::from_secs(1),
        };
        assert_eq!(lots.all(), 5);
        assert!(!lots.keeps(1));
        assert!(lots.keeps(2));
    }
}
