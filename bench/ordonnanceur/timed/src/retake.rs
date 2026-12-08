//! The part « retake » (docs/design/ordonnanceur.md, amendment 34 point 10 (2), amendment 43
//! points 1 and 2 (d); audit of 2026-12-05, finding C3): a task of fixed payload posted in the
//! own queue of a participant, taken back and run by it to its end — the reserve's `put`, the
//! take, the run, `finish` — in series, without a wake. Each task of fixed payload passes twice by
//! the global queue of the free places of the reserve, which every participant shares: C3 (a)
//! would keep a few places per participant; C3 (b) would read the word of the waiter before it
//! swaps it.
//!
//! One path per count of posters P (`retake-<P>`), each on a scheduler of its own: no worker of
//! frame nor of service, the probe off; P threads of the bench, each attached as a `Participant`.
//! A lot: each poster puts the first task of its chain in its own inbox, outside the time; then,
//! all together, each plays its chain by one call of `pump`, timed in one block: N tasks, each
//! posting the next in its own queue before it returns. The tasks are counted by themselves; a
//! lot whose P × N tasks are not all there is refused. Its value is the sum of the P times divided
//! by P × N: the time of a task for one poster, with P posting at once. The gap from P = 1 bounds
//! what the posters sharing the reserve cost a task: the global queue of the free places, but
//! also every other line they share.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Barrier;
use std::time::Instant;

use serde_json::json;
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Scheduler, SchedulerConfig, TaskContext, TaskKind,
    TaskPayload, TaskSettings,
};
use t3dd_topology::CpuTopology;

use bench_runner::ParamsReader;

use crate::common::{self, Lots, Played, count, counted, per_unit, refused_lot};
use crate::pump::PumpOutcome as _;

/// The prefix of the name of a path: then the posters.
const PATH_PREFIX: &str = "retake-";
/// The name of a poster, as the list of threads shows it.
const POSTER: &str = "bench.ordonnanceur.poster";

/// Whether a poster met an error: every poster still meets every barrier, and does nothing
/// more, so that none is left waiting.
static STOPPED: AtomicBool = AtomicBool::new(false);
/// The first error a poster met.
static FIRST_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// The follow-ups a task could not post: its chain ends short, and the lot is refused.
static CUT: AtomicU64 = AtomicU64::new(0);

/// A link of a chain: it counts itself, then posts the next in its own queue while links are
/// left (the first word of the payload).
fn link(ctx: &TaskContext<'_>, payload: TaskPayload) {
    count(ctx, 1);
    let left = payload.0[0];
    if left > 0 {
        let next = TaskPayload([left - 1, 0, 0, 0]);
        if ctx.spawn_fixed(&LINK, next, Band::Frame).is_err() {
            CUT.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// The task of a link.
static LINK: TaskKind = TaskKind {
    name: "bench.ordonnanceur.link",
    run: link,
};

/// The name of the path of `posters` posters.
pub fn name(posters: u32) -> String {
    format!("{PATH_PREFIX}{posters}")
}

/// The posters of the path `name`.
fn posters_of(name: &str) -> Option<u32> {
    name.strip_prefix(PATH_PREFIX)?
        .parse()
        .ok()
        .filter(|p| *p > 0)
}

/// The settings of the part.
#[derive(Clone, Copy, Debug)]
pub struct Retake {
    /// N: the tasks of a chain.
    pub chain: u64,
    /// The lots.
    pub lots: Lots,
    /// The budget of a call of `pump`.
    pub pump_budget_ns: u64,
}

/// The settings of the scheduler of `posters` posters: no worker, the probe off, a place for
/// every poster among the attached threads.
fn config(posters: u32) -> SchedulerConfig {
    let mut config = common::config(0);
    config.attached_participants_max = config.attached_participants_max.max(posters);
    config
}

/// Notes the first error met, and stops every poster's work.
fn stop_on(error: String) {
    STOPPED.store(true, Ordering::Release);
    if let Ok(mut first) = FIRST_ERROR.lock()
        && first.is_none()
    {
        *first = Some(error);
    }
}

/// What a poster gives: its time of each lot, and, for poster 0, what each lot counted.
type PosterLots = (Vec<Duration>, Vec<u64>);

/// One poster, on its own thread: each lot, its first link put in its own inbox, then the
/// barrier, then its chain played by one call of `pump`, timed; then the barrier again, after
/// which poster 0 reads what the lot counted. It gives its time of each lot, and poster 0 what
/// each lot counted.
fn poster(scheduler: &Scheduler, rank: u32, retake: &Retake, barrier: &Barrier) -> PosterLots {
    let mut times = Vec::new();
    let mut counts = Vec::new();
    let mut attached = scheduler
        .attach_current_thread(
            AttachedRole::Participant(POSTER),
            CoreOccupancy::DuringFrame,
        )
        .map_err(|e| stop_on(format!("attaching a poster: {e}")))
        .ok();
    let budget = NanoDuration(retake.pump_budget_ns);
    let places = scheduler.participant_slots();
    let first = TaskPayload([retake.chain.saturating_sub(1), 0, 0, 0]);
    for _ in 0..retake.lots.all() {
        // Read by poster 0 alone, which alone reads the count after.
        let before = (rank == 0).then(|| counted(places).0);
        if let Some(me) = attached.as_ref().and_then(|a| a.id())
            && !STOPPED.load(Ordering::Acquire)
            && let Err(e) = scheduler.spawn_fixed_to(me, &LINK, first, Band::Frame)
        {
            stop_on(format!("the first link of a chain: {e}"));
        }
        barrier.wait();
        let start = Instant::now();
        if let Some(me) = attached.as_mut()
            && !STOPPED.load(Ordering::Acquire)
            && let Err(e) = me.pump(budget).checked()
        {
            stop_on(format!("pump: {e}"));
        }
        times.push(start.elapsed());
        barrier.wait();
        if let Some(before) = before {
            counts.push(counted(places).0.wrapping_sub(before));
        }
    }
    (times, counts)
}

/// Plays the path of `posters` posters on a scheduler of its own, started on `topology` and
/// stopped after.
pub fn play(posters: u32, retake: &Retake, topology: &CpuTopology) -> Result<Played, String> {
    let path = name(posters);
    common::fits(u64::from(posters), topology, &path)?;
    let most = *TaskSettings::ATTACHED_PARTICIPANTS_MAX_RANGE.end();
    if posters == 0 || posters > most {
        return Err(format!(
            "{path}: from 1 to {most} posters (task.attached_participants_max)"
        ));
    }
    let units = u64::from(posters).saturating_mul(retake.chain);
    if retake.chain == 0 {
        return Err(format!("{path}: a chain of no task measures nothing"));
    }
    let config = config(posters);
    let scheduler = common::started(&config, topology, 0, &path)?;
    let scheduler_config = format!("{config:?}");
    STOPPED.store(false, Ordering::Release);
    CUT.store(0, Ordering::Release);
    if let Ok(mut first) = FIRST_ERROR.lock() {
        *first = None;
    }
    let barrier = Barrier::new(usize::try_from(posters).unwrap_or(usize::MAX));
    let threads: Result<Vec<PosterLots>, String> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..posters)
            .map(|rank| {
                let (scheduler, barrier) = (&scheduler, &barrier);
                scope.spawn(move || poster(scheduler, rank, retake, barrier))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| format!("{path}: a poster panicked")))
            .collect()
    });
    scheduler.stop();
    if let Some(error) = FIRST_ERROR.lock().ok().and_then(|first| first.clone()) {
        return Err(format!("{path}: {error}"));
    }
    let threads = threads?;
    let counts = threads.first().map_or(&[][..], |t| t.1.as_slice());
    let mut values = Vec::new();
    let mut refused = None;
    for (lot, counted) in (0_u64..).zip(counts) {
        if let Some(lot) = refused_lot(lot, units, *counted) {
            refused = Some(lot);
            break;
        }
        if retake.lots.keeps(lot) {
            let index = usize::try_from(lot).unwrap_or(usize::MAX);
            let sum: Duration = threads.iter().filter_map(|t| t.0.get(index)).sum();
            values.push(per_unit(sum, units));
        }
    }
    if refused.is_none() && (counts.len() as u64) < retake.lots.all() {
        refused = refused_lot(counts.len() as u64, units, 0);
    }
    Ok(Played {
        // The divisor of the step of the clock: each poster's time is one difference of two
        // reads, divided by N in the mean of the P posters.
        units: retake.chain,
        values,
        refused,
        table: json!({
            "posters": posters,
            "chain": retake.chain,
            "tasks_per_lot": units,
            "links_cut": CUT.load(Ordering::Acquire),
        }),
        scheduler_config,
    })
}

/// The part: the paths named in `params`, by their posters, in the order given.
pub fn run(params: &ParamsReader) -> Result<serde_json::Value, String> {
    let mut posters = Vec::new();
    for name in params.texts("paths")? {
        posters.push(posters_of(&name).ok_or_else(|| format!("unknown path '{name}'"))?);
    }
    let retake = Retake {
        chain: params.whole("chain")?,
        lots: Lots::read(params)?,
        pump_budget_ns: params.whole("pump_budget_ns")?,
    };
    let topology = common::machine()?;
    let mut played = Vec::new();
    for p in posters {
        played.push(play(p, &retake, &topology)?.written(&name(p)));
    }
    common::result(params, played)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One poster and two play their lots whole: P × N tasks each, counted by the tasks.
    #[test]
    fn every_count_of_posters_plays_its_lots_whole() {
        let _turn = crate::one_at_a_time();
        let topology = common::machine().unwrap_or_else(|e| panic!("{e}"));
        let small = Retake {
            chain: 256,
            lots: Lots {
                kept: 3,
                warmup: 1,
                wait_limit: Duration::from_secs(10),
            },
            pump_budget_ns: 1_000_000_000,
        };
        for posters in [1, 2] {
            let played = play(posters, &small, &topology).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(played.refused, None, "{posters}");
            assert_eq!(played.values.len(), 3, "{posters}");
        }
    }

    #[test]
    fn a_path_is_read_by_its_posters() {
        assert_eq!(posters_of(&name(4)), Some(4));
        assert_eq!(posters_of("retake-0"), None);
        assert_eq!(posters_of("retake"), None);
        assert_eq!(posters_of("burst-4"), None);
    }
}
