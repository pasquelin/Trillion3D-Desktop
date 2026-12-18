//! The part `steal` (audit of 2026-12-05, finding C1; docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/, amendment 43
//! point 3): a burst of tasks taken from a global shelf by the workers, their own queues empty.
//! A worker of frame looks for a task band by band, from the highest: its own queue, then the
//! global shelf of the band, then the thieves' turn. A take from an empty shelf pays a full
//! barrier today; C1 looks first (`is_empty`, two reads in the total order) and pays the barrier
//! only on a shelf that holds something — at the price of that look on a shelf that does.
//!
//! Three paths, each on a scheduler of its own, `workers` workers of frame, none of service:
//!
//! - `burst-urgent`: the K tasks on the shelf of the band `Urgent`, the highest: each take finds
//!   its task at the first shelf it looks at. The full case alone: what the look costs C1 there.
//! - `burst-frame`: the K tasks on the shelf of the band `Frame`: each take first looks at the
//!   shelf `Urgent`, empty, then takes from `Frame`. The empty case and the full case together.
//! - `burst-stolen`: the K tasks in the own queue of one worker, posted by it from inside a gate,
//!   every global shelf empty; the W − 1 other workers steal them, while that worker stays held.
//!   Each thief looks at the empty shelves `Urgent` and `Frame` before the thieves' turn: the main
//!   case of C1, the empty case alone, paid on the way to a steal. One worker fewer takes the
//!   burst, and by steals: its value per task does not compare with that of `burst-frame`.
//!
//! A lot: the workers each held in a task of the bench (a gate) until every worker holds one;
//! the K tasks posted — on the shelf from the thread of the program, which does not take part,
//! or, for `burst-stolen`, by the worker of the first gate in its own queue; the
//! gates opened, timed from there until the K tasks are counted, by a sweep of the counters once
//! every `sweep_ns` (`burst_end`). The posts are outside the time:
//! a single poster would set the pace of the burst. Its value is its time divided by N = K.

use crate::fields;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::time::Instant;

use serde_json::json;
use t3dd_tasks::{
    Band, Count, Family, SchedulerConfig, TaskContext, TaskKind, TaskPayload, TaskSettings,
};
use t3dd_topology::CpuTopology;

use bench_runner::ParamsReader;

use crate::common::{self, Lots, Played, RefusedLot, counted, per_unit, refused_lot, spin_until};

/// The lots whose gates are open: the gates of lot L open when it passes L. It only grows within
/// a path, so a worker slow to see its gate open is never shut in again by the next lot.
static OPENED: AtomicU64 = AtomicU64::new(0);
/// Every gate opened, at the end of a path.
const ALL_OPEN: u64 = u64::MAX;
/// The gates entered, in this lot: outside the time of the lot only.
static GATES_IN: AtomicU64 = AtomicU64::new(0);
/// The lots whose tasks the filler of `burst-stolen` has posted in its own queue.
static FILLED: AtomicU64 = AtomicU64::new(0);
/// The posts the filler saw refused: the lot is refused.
static FILL_REFUSED: AtomicU64 = AtomicU64::new(0);
/// The lots whose filler may leave its gate: it stays held while the others steal its queue.
static FILLER_FREE: AtomicU64 = AtomicU64::new(0);

/// Spins until `workers` gates are held (`gates_in`) — whether they were — or until the filler of
/// lot `lot` is freed (`free` past `lot`): the path gave the lot up, and never waits for it.
fn every_gate_held(gates_in: &AtomicU64, free: &AtomicU64, lot: u64, workers: u64) -> bool {
    loop {
        if gates_in.load(Ordering::Acquire) >= workers {
            return true;
        }
        if free.load(Ordering::Acquire) > lot {
            return false;
        }
        core::hint::spin_loop();
    }
}

/// A gate of the lot the first word of its payload names: it holds its worker until the gates
/// of that lot open. For `burst-stolen` (the second word, K, not zero), the first worker to enter
/// is the filler: once every gate is held (the third word, the workers), it posts the K tasks in
/// its own queue, then stays held until the burst is over, so that the others steal them all.
fn gate(ctx: &TaskContext<'_>, payload: TaskPayload) {
    let [lot, fill, workers, _] = payload.0;
    let rank = GATES_IN.fetch_add(1, Ordering::AcqRel);
    if fill > 0 && rank == 0 {
        // A lot given up (a gate not taken in time, the path over) frees the filler: it gives
        // its gate back without posting, so that the stop never waits for it.
        if !every_gate_held(&GATES_IN, &FILLER_FREE, lot, workers) {
            return;
        }
        for _ in 0..fill {
            if ctx
                .spawn_fixed(&COUNT_TAKEN, TaskPayload::default(), Band::Frame)
                .is_err()
            {
                FILL_REFUSED.fetch_add(1, Ordering::AcqRel);
            }
        }
        FILLED.store(lot + 1, Ordering::Release);
        while FILLER_FREE.load(Ordering::Acquire) <= lot {
            core::hint::spin_loop();
        }
        return;
    }
    while OPENED.load(Ordering::Acquire) <= lot {
        core::hint::spin_loop();
    }
}

/// The task of a gate.
static GATE: TaskKind = TaskKind {
    name: "bench.ordonnanceur.gate",
    run: gate,
};

/// The task of the burst: it counts itself.
static COUNT_TAKEN: TaskKind = TaskKind {
    name: "bench.ordonnanceur.count_taken",
    run: common::count_task,
};

/// A path of the part.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Path {
    /// The burst on the shelf of the highest band.
    OnUrgent,
    /// The burst on the shelf of the band of a frame, below an empty one.
    OnFrame,
    /// The burst in the own queue of one worker, stolen by the others, every shelf empty.
    Stolen,
}

impl Path {
    /// Every path, in the order a launch plays them.
    pub const ALL: &[Path] = &[Path::OnUrgent, Path::OnFrame, Path::Stolen];

    /// Its name, in the settings and the result.
    pub fn name(self) -> &'static str {
        match self {
            Path::OnUrgent => fields::BURST_URGENT,
            Path::OnFrame => fields::BURST_FRAME,
            Path::Stolen => fields::BURST_STOLEN,
        }
    }

    /// The band of the shelf the burst is posted on.
    fn band(self) -> Band {
        match self {
            Path::OnUrgent => Band::Urgent,
            Path::OnFrame | Path::Stolen => Band::Frame,
        }
    }
}

/// The settings of the part.
#[derive(Clone, Copy, Debug)]
pub struct Steal {
    /// The workers of frame.
    pub workers: u32,
    /// K: the tasks of a burst.
    pub tasks: u32,
    /// The lots.
    pub lots: Lots,
    /// The time between two sweeps of the counters while a burst runs.
    pub sweep: Duration,
}

/// The time of a burst opened at `start`, its end seen by a sweep of the counters (`all_taken`)
/// once every `steal.sweep` only: between two sweeps the thread reads its clock alone, so that
/// the lines the workers count on are read at most once a sweep, not without pause while they
/// write them; the end is seen within a sweep. The wait limit is checked at each turn: past it,
/// none, and the caller refuses the lot.
fn burst_end(
    start: Instant,
    steal: &Steal,
    mut all_taken: impl FnMut() -> bool,
) -> Option<Duration> {
    let mut next = start + steal.sweep;
    loop {
        let now = Instant::now();
        let took = now.duration_since(start);
        if took > steal.lots.wait_limit {
            return None;
        }
        if now >= next && all_taken() {
            return Some(took);
        }
        if now >= next {
            next = now + steal.sweep;
        }
        core::hint::spin_loop();
    }
}

/// The settings of the scheduler of `path`: `workers` workers of frame, none of service, the
/// probe off; the global shelves and the reserve of tasks of fixed payload room for the burst and
/// the gates; for `burst-stolen`, the own queue of a participant room for the burst (a power of
/// two, within the bounds of `task.local_queue_slots`), so that none of it spills on a shelf.
fn config(path: Path, steal: &Steal) -> Result<SchedulerConfig, String> {
    let mut config = common::config(steal.workers);
    let room = steal.tasks.saturating_add(steal.workers);
    let shelves = TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE;
    let fixed = TaskSettings::FIXED_TASK_SLOTS_RANGE;
    if room > *shelves.end() || room > *fixed.end() {
        return Err(format!(
            "steal: {room} tasks a lot, past the global shelves ({shelves:?}) or the reserve \
             ({fixed:?})"
        ));
    }
    config.global_queue_slots = Count::Set(room.max(*shelves.start()));
    config.fixed_task_slots = Count::Set(room.max(*fixed.start()));
    if path == Path::Stolen {
        let local = TaskSettings::LOCAL_QUEUE_SLOTS_RANGE;
        let slots = steal.tasks.checked_next_power_of_two().unwrap_or(u32::MAX);
        if slots > *local.end() {
            return Err(format!(
                "{}: {} tasks a lot, past the own queue of a participant ({local:?})",
                path.name(),
                steal.tasks
            ));
        }
        config.local_queue_slots = slots.max(*local.start());
    }
    Ok(config)
}

/// Plays `path` on a scheduler of its own, started on `topology` and stopped after.
pub fn play(path: Path, steal: &Steal, topology: &CpuTopology) -> Result<Played, String> {
    // The workers and the poster.
    common::fits(u64::from(steal.workers) + 1, topology, path.name())?;
    if steal.workers == 0 {
        return Err(format!("{}: no worker takes the burst", path.name()));
    }
    let stolen = path == Path::Stolen;
    // One worker fills its queue, another at least steals it.
    if stolen && steal.workers <= 1 {
        return Err(format!(
            "{}: one worker fills its queue, another at least steals it",
            path.name()
        ));
    }
    let config = config(path, steal)?;
    let scheduler = common::started(&config, topology, steal.workers, path.name())?;
    let scheduler_config = format!("{config:?}");
    let units = u64::from(steal.tasks);
    let places = scheduler.participant_slots();
    OPENED.store(0, Ordering::Release);
    FILLED.store(0, Ordering::Release);
    FILLER_FREE.store(0, Ordering::Release);
    FILL_REFUSED.store(0, Ordering::Release);
    // For `burst-stolen`, the gates carry the burst their filler posts, and the workers it waits
    // for.
    let (fill, workers) = if stolen {
        (units, u64::from(steal.workers))
    } else {
        (0, 0)
    };
    let played = (|| {
        if units == 0 {
            return Err(format!(
                "{}: a lot of no task measures nothing",
                path.name()
            ));
        }
        let mut values = Vec::new();
        let mut refused = None;
        for lot in 0..steal.lots.all() {
            GATES_IN.store(0, Ordering::Release);
            for _ in 0..steal.workers {
                scheduler
                    .spawn_fixed(&GATE, TaskPayload([lot, fill, workers, 0]), Band::Frame)
                    .map_err(|e| format!("a gate: {e}"))?;
            }
            // A post wakes a worker only when the wake seems worth it: a worker held by a gate
            // never wakes another, so the sleepers are woken here until every gate is held.
            let held = spin_until(steal.lots.wait_limit, || {
                let all_in = GATES_IN.load(Ordering::Acquire) >= u64::from(steal.workers);
                if !all_in {
                    scheduler.prewake(Family::Frame, steal.workers);
                }
                all_in
            });
            if !held {
                let status = scheduler.status();
                return Err(format!(
                    "{}, lot {lot}: {} of the {} workers took a gate within the wait limit \
                     (asleep {:?}, searching {:?}, tasks of the reserve in use {})",
                    path.name(),
                    GATES_IN.load(Ordering::Acquire),
                    steal.workers,
                    status.asleep,
                    status.searching,
                    status.pool_in_use
                ));
            }
            let before = counted(places).0;
            if stolen {
                // Posted by the filler in its own queue, outside the time.
                let filled = spin_until(steal.lots.wait_limit, || {
                    FILLED.load(Ordering::Acquire) > lot
                });
                let cut = FILL_REFUSED.load(Ordering::Acquire);
                if !filled || cut > 0 {
                    return Err(format!(
                        "{}, lot {lot}: the filler did not post its burst ({cut} posts refused)",
                        path.name()
                    ));
                }
            } else {
                for _ in 0..steal.tasks {
                    scheduler
                        .spawn_fixed(&COUNT_TAKEN, TaskPayload::default(), path.band())
                        .map_err(|e| format!("a task of the burst: {e}"))?;
                }
            }
            let start = Instant::now();
            OPENED.store(lot + 1, Ordering::Release);
            let took = burst_end(start, steal, || {
                counted(places).0.wrapping_sub(before) >= units
            });
            let ran = counted(places).0.wrapping_sub(before);
            FILLER_FREE.store(lot + 1, Ordering::Release);
            // Past the wait limit, the lot is refused whatever a later count reads.
            let Some(took) = took else {
                refused = Some(RefusedLot {
                    lot,
                    expected: units,
                    counted: ran,
                });
                break;
            };
            if let Some(lot) = refused_lot(lot, units, ran) {
                refused = Some(lot);
                break;
            }
            if steal.lots.keeps(lot) {
                values.push(per_unit(took, units));
            }
        }
        Ok(Played {
            units,
            values,
            refused,
            table: json!({
                "tasks_per_lot": steal.tasks,
                fields::WORKERS: steal.workers,
                "band": format!("{:?}", path.band()),
                "posted": if stolen { "in the own queue of one worker, stolen by the others" } else { "on the global shelf of the band" },
            }),
            scheduler_config,
        })
    })();
    // Every gate open before the stop, which waits for its workers.
    OPENED.store(ALL_OPEN, Ordering::Release);
    FILLER_FREE.store(ALL_OPEN, Ordering::Release);
    scheduler.stop();
    played
}

/// The part: the paths named in `params`, in the order of [`Path::ALL`].
pub fn run(params: &ParamsReader) -> Result<serde_json::Value, String> {
    let paths = common::paths_of(params, Path::ALL, Path::name)?;
    let steal = Steal {
        workers: params.whole_u32(fields::WORKERS)?,
        tasks: params.whole_u32(fields::TASKS)?,
        sweep: Duration::from_nanos(params.whole(fields::SWEEP_NS)?),
        lots: Lots::read(params)?,
    };
    let changes = common::clock_step_changes(params)?;
    let topology = common::machine()?;
    let mut played = Vec::new();
    for path in paths {
        let mut one = play(path, &steal, &topology)?.written(path.name());
        // The time of a burst is read within a sweep: the resolution of the path.
        one[common::READ_WITHIN_NS] =
            json!(u64::try_from(steal.sweep.as_nanos()).unwrap_or(u64::MAX));
        played.push(one);
    }
    common::result(changes, played)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every path plays its lots whole: K tasks each, counted by the tasks.
    #[test]
    fn every_path_plays_its_lots_whole() {
        let _turn = crate::one_at_a_time();
        let topology = common::machine().unwrap_or_else(|e| panic!("{e}"));
        let small = Steal {
            workers: 2,
            tasks: 256,
            lots: Lots {
                kept: 3,
                warmup: 1,
                wait_limit: Duration::from_secs(10),
            },
            sweep: Duration::from_micros(1),
        };
        for &path in Path::ALL {
            let played = play(path, &small, &topology).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(played.refused, None, "{}", path.name());
            assert_eq!(played.values.len(), 3, "{}", path.name());
        }
    }

    /// The filler of a lot given up never waits for gates that will not come: freed, it gives its
    /// gate back without posting; every gate held, it posts.
    #[test]
    fn a_filler_freed_never_waits_for_the_gates() {
        let (gates_in, free) = (AtomicU64::new(1), AtomicU64::new(0));
        free.store(ALL_OPEN, Ordering::Release);
        assert!(!every_gate_held(&gates_in, &free, 3, 4));
        free.store(0, Ordering::Release);
        gates_in.store(4, Ordering::Release);
        assert!(every_gate_held(&gates_in, &free, 3, 4));
    }

    #[test]
    fn a_path_is_read_by_its_name() {
        for &path in Path::ALL {
            assert_eq!(
                common::named(Path::ALL, Path::name, path.name()),
                Some(path)
            );
        }
        assert_eq!(common::named(Path::ALL, Path::name, "burst"), None);
    }
}
