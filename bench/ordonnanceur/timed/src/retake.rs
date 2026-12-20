//! The part `retake` (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/, amendment 34 point 10 (2), amendment 43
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
//! what the posters sharing the scheduler cost a task, not the global queue of the free places
//! alone: (a) a poster whose own queue is empty steals from the others' (the thieves' turn), and
//! the links each runs out of its own chain are written per poster (`foreign_links`); (b) each
//! post and take writes the mask of the band every participant shares (`insert_owned`,
//! `remove_owned`); (c) the posters are not pinned and may run on cores of different levels,
//! which a level of one machine excludes and which is said otherwise (`posters_on_one_level`).
//!
//! The posters meet at a barrier that spins, its wait bounded by the wait limit: a barrier that
//! slept would start each poster after its own wake, and the chains would overlap less.

use crate::fields::{self, RETAKE_PREFIX};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::time::Instant;

use serde_json::json;
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, Band, CoreOccupancy, Scheduler, SchedulerConfig, TaskContext, TaskKind,
    TaskPayload, TaskSettings,
};
use t3dd_topology::CpuTopology;

use bench_runner::ParamsReader;

use crate::common::{
    self, Lots, Played, count, count_foreign, counted, foreign_at, per_unit, refused_lot,
    spin_until,
};
use crate::pump::PumpOutcome as _;

/// The name of a poster, as the list of threads shows it.
const POSTER: &str = "bench.ordonnanceur.poster";

/// Whether a poster met an error: every poster leaves its lots at its next turn; the barrier
/// waits no longer than the wait limit, so that none is left waiting.
static STOPPED: AtomicBool = AtomicBool::new(false);
/// The first error a poster met.
static FIRST_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// The follow-ups a task could not post: its chain ends short, and the lot is refused.
static CUT: AtomicU64 = AtomicU64::new(0);

/// A link of a chain: it counts itself — and, run by another participant than the poster whose
/// chain it is (the second word of the payload), counts itself as foreign there — then posts the
/// next in its own queue while links are left (the first word of the payload).
fn link(ctx: &TaskContext<'_>, payload: TaskPayload) {
    count(ctx, 1);
    let [left, owner, _, _] = payload.0;
    if usize::try_from(owner).ok() != Some(ctx.participant().0) {
        count_foreign(ctx);
    }
    if left > 0 {
        let next = TaskPayload([left - 1, owner, 0, 0]);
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
    format!("{RETAKE_PREFIX}{posters}")
}

/// The posters of the path `name`.
fn posters_of(name: &str) -> Option<u32> {
    name.strip_prefix(fields::RETAKE_PREFIX)?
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

/// What a poster gives.
#[derive(Default)]
struct PosterLots {
    /// Its time of each lot.
    times: Vec<Duration>,
    /// For poster 0, what each lot counted.
    counts: Vec<u64>,
    /// The links it ran of another poster's chain, over the lots kept.
    foreign: u64,
}

/// A barrier of `parties` threads that spins, its wait bounded by `limit`: the k-th wait of each
/// thread ends once k × `parties` arrivals were counted, or as soon as a poster stopped
/// (`STOPPED`), which will not come.
struct SpinBarrier {
    arrived: AtomicU64,
    parties: u64,
    limit: Duration,
}

impl SpinBarrier {
    /// The `round`-th wait of the calling thread (from 1): whether every party came within the
    /// limit, no poster having stopped.
    fn wait(&self, round: u64) -> bool {
        self.arrived.fetch_add(1, Ordering::AcqRel);
        let all = round.saturating_mul(self.parties);
        let came = spin_until(self.limit, || {
            self.arrived.load(Ordering::Acquire) >= all || STOPPED.load(Ordering::Acquire)
        });
        came && !STOPPED.load(Ordering::Acquire)
    }
}

/// One poster, on its own thread: each lot, its first link put in its own inbox, then the
/// barrier, then its chain played by one call of `pump`, timed; then the barrier again, after
/// which poster 0 reads what the lot counted. It gives its time of each lot, and poster 0 what
/// each lot counted.
fn poster(scheduler: &Scheduler, rank: u32, retake: &Retake, barrier: &SpinBarrier) -> PosterLots {
    let mut lots = PosterLots::default();
    let mut round = 0;
    let meet = |round: &mut u64| {
        *round += 1;
        if !barrier.wait(*round) && !STOPPED.load(Ordering::Acquire) {
            stop_on("a poster did not come to the barrier within the wait limit".to_owned());
        }
    };
    let mut attached = scheduler
        .attach_current_thread(
            AttachedRole::Participant(POSTER),
            CoreOccupancy::DuringFrame,
        )
        .map_err(|e| stop_on(format!("attaching a poster: {e}")))
        .ok();
    let budget = NanoDuration(retake.pump_budget_ns);
    let places = scheduler.participant_slots();
    let place = attached
        .as_ref()
        .and_then(|a| a.id())
        .map(|id| id.participant().0);
    let owner = place
        .and_then(|p| u64::try_from(p).ok())
        .unwrap_or(u64::MAX);
    let first = TaskPayload([retake.chain.saturating_sub(1), owner, 0, 0]);
    for lot in 0..retake.lots.all() {
        if STOPPED.load(Ordering::Acquire) {
            break;
        }
        // Read by poster 0 alone, which alone reads the count after.
        let before = (rank == 0).then(|| counted(places).0);
        let foreign_before = place.map_or(0, foreign_at);
        if let Some(me) = attached.as_ref().and_then(|a| a.id())
            && !STOPPED.load(Ordering::Acquire)
            && let Err(e) = scheduler.spawn_fixed_to(me, &LINK, first, Band::Frame)
        {
            stop_on(format!("the first link of a chain: {e}"));
        }
        meet(&mut round);
        let start = Instant::now();
        if let Some(me) = attached.as_mut()
            && !STOPPED.load(Ordering::Acquire)
            && let Err(e) = me.pump(budget).checked()
        {
            stop_on(format!("pump: {e}"));
        }
        lots.times.push(start.elapsed());
        meet(&mut round);
        if let Some(before) = before {
            lots.counts.push(counted(places).0.wrapping_sub(before));
        }
        // The links it ran of another chain in this lot, every poster past the barrier.
        if retake.lots.keeps(lot) {
            lots.foreign += place.map_or(0, foreign_at).wrapping_sub(foreign_before);
        }
    }
    drop(attached);
    lots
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
    let levels = topology.levels().len();
    let scheduler = common::started(&config, topology, 0, &path)?;
    let scheduler_config = common::settings_in_force(&config, &scheduler);
    STOPPED.store(false, Ordering::Release);
    CUT.store(0, Ordering::Release);
    if let Ok(mut first) = FIRST_ERROR.lock() {
        *first = None;
    }
    let barrier = SpinBarrier {
        arrived: AtomicU64::new(0),
        parties: u64::from(posters),
        limit: retake.lots.wait_limit,
    };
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
    let counts = threads.first().map_or(&[][..], |t| t.counts.as_slice());
    let mut values = Vec::new();
    let mut refused = None;
    for (lot, counted) in (0_u64..).zip(counts) {
        if let Some(lot) = refused_lot(lot, units, *counted) {
            refused = Some(lot);
            break;
        }
        if retake.lots.keeps(lot) {
            let index = usize::try_from(lot).unwrap_or(usize::MAX);
            let sum: Duration = threads.iter().filter_map(|t| t.times.get(index)).sum();
            values.push(per_unit(sum, units));
        }
    }
    Ok(Played {
        // The divisor of the step of the clock: each poster's time is one difference of two
        // reads, divided by N in the mean of the P posters.
        units: retake.chain,
        values,
        refused,
        table: json!({
            "posters": posters,
            fields::CHAIN: retake.chain,
            "tasks_per_lot": units,
            "links_cut": CUT.load(Ordering::Acquire),
            "foreign_links": threads.iter().map(|t| t.foreign).collect::<Vec<_>>(),
            "foreign_links_over": "the lots kept, the warm-up left out",
            "levels_of_the_machine": levels,
            "posters_on_one_level": (levels <= 1).then_some(true),
            "posters_level_why": if levels <= 1 {
                "the machine has one level of cores"
            } else {
                "not read: the system gives the core of a thread only by a call this bench may \
                 not make, and the posters are not pinned; they may run on cores of different \
                 levels"
            },
        }),
        scheduler_config,
    })
}

/// The part: the paths named in `params`, by their posters, in the order given.
pub fn run(params: &ParamsReader) -> Result<serde_json::Value, String> {
    let mut posters = Vec::new();
    for name in params.texts(fields::PATHS)? {
        posters.push(posters_of(&name).ok_or_else(|| bench_runner::unknown(fields::PATH, &name))?);
    }
    let retake = Retake {
        chain: params.whole(fields::CHAIN)?,
        lots: Lots::read(params)?,
        pump_budget_ns: params.whole(fields::PUMP_BUDGET_NS)?,
    };
    let changes = common::clock_step_changes(params)?;
    let topology = common::machine()?;
    let mut played = Vec::new();
    for p in posters {
        played.push(play(p, &retake, &topology)?.written(&name(p)));
    }
    common::result(changes, played)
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
            // The links run out of its own chain are written for each poster; alone, none.
            let foreign = played.table["foreign_links"].as_array().map(Vec::len);
            assert_eq!(foreign, Some(posters as usize), "{}", played.table);
            if posters == 1 {
                assert_eq!(played.table["foreign_links"], json!([0]));
            }
            assert!(played.table["posters_level_why"].is_string());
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
