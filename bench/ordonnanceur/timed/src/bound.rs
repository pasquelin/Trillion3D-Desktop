//! The part `bound` (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/, amendment 40 point 5 (d), amendment 43 point
//! 3): what the wait of the conductor costs while tasks are posted to its inbox. The conductor is
//! the thread of the program, attached as `Main`: it runs only what is bound to it, and while it
//! waits it spins on `has_work`, which borrows its inbox at each turn — the word of the borrow
//! that point 5 would take off its wait.
//!
//! Three paths, each on a scheduler of its own, `workers` workers of frame, none of service:
//!
//! - `bound-nodes`: a graph of C pairs, a free node of one block then a node of one block bound
//!   to the conductor, after it; a worker that ends a free node posts its bound node in the
//!   conductor's inbox while the conductor waits for the run. A lot is R runs, each launched and
//!   waited for by the conductor; its value is its time divided by N = R × C bound nodes. This is
//!   the figure point 5 changes, read head against reference once its code exists.
//! - `inbox-waiting`: one thread posts K tasks of fixed payload in the conductor's inbox, one
//!   after the other (`spawn_fixed_to`), while the conductor waits for a run held open by a node
//!   on a worker, spinning; the conductor runs the tasks as they come. Before the time, one task
//!   posted and run makes sure the conductor is awake in its wait. The poster times its K posts.
//! - `inbox-away`: the same K posts while the conductor is attached but away from the scheduler
//!   (waiting for the poster's answer on a condition variable of the system, which the wake each
//!   post sends its thread does not end): nothing reads its inbox during the posts. It runs them
//!   after, outside the time.
//!
//! The gap between `inbox-waiting` and `inbox-away`, in the same build, bounds what the wait of
//! the conductor costs a post: the word of the borrow, but also the lines of the queue the
//! conductor pops from, and the queue of the free places of the reserve its ends of tasks fill
//! while the poster takes from it. Under the noise, point 5 cannot pay at a post; past it, it may, and only
//! the head against the reference, point 5 coded, tells its share.

use crate::fields;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use serde_json::json;
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedId, AttachedRole, AttachedThread, Band, ExclusiveOutcome, ExclusiveTask, FrameTask,
    GraphSlot, NodeKind, NodeSpec, OrderConstraint, PlanInput, RunInput, Scheduler,
    SchedulerConfig, TaskContext, TaskFault, TaskKind, TaskPayload, TaskSettings, WorkPlan,
};
use t3dd_topology::CpuTopology;

use bench_runner::ParamsReader;

use crate::common::{
    self, Lots, Played, count, counted, counted_at, per_unit, refused_lot, spin_until,
};
use crate::pump::PumpOutcome as _;

/// The refusal of a conductor attached without a place among the participants.
const NO_PLACE: &str = "the conductor has no place of participant";

/// The task of the bench's posts: it counts itself.
static COUNT_POSTED: TaskKind = TaskKind {
    name: "bench.ordonnanceur.count_posted",
    run: common::count_task,
};

/// The name of a free node.
const FREE_NODE: &str = "bench.ordonnanceur.free";
/// The name of a node bound to the conductor.
const BOUND_NODE: &str = "bench.ordonnanceur.bound";
/// The name of the node that holds a run open.
const HOLD_NODE: &str = "bench.ordonnanceur.hold";

/// Whether the node that holds the run open runs: the poster starts once it does.
static HOLD_ENTERED: AtomicBool = AtomicBool::new(false);
/// Whether the node that holds the run open may end.
static HOLD_RELEASED: AtomicBool = AtomicBool::new(false);

/// A path of the part.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Path {
    /// Nodes bound to the conductor, posted by the workers while it waits for the run.
    BoundNodes,
    /// Posts to the inbox of a conductor that waits.
    InboxWaiting,
    /// Posts to the inbox of a conductor away from the scheduler.
    InboxAway,
}

impl Path {
    /// Every path, in the order a launch plays them.
    pub const ALL: &[Path] = &[Path::BoundNodes, Path::InboxWaiting, Path::InboxAway];

    /// Its name, in the settings and the result.
    pub fn name(self) -> &'static str {
        match self {
            Path::BoundNodes => fields::BOUND_NODES,
            Path::InboxWaiting => fields::INBOX_WAITING,
            Path::InboxAway => fields::INBOX_AWAY,
        }
    }
}

/// The settings of the part.
#[derive(Clone, Copy, Debug)]
pub struct Bound {
    /// The workers of frame.
    pub workers: u32,
    /// C: the pairs of the graph of `bound-nodes`.
    pub nodes: u32,
    /// R: the runs of a lot of `bound-nodes`.
    pub rounds: u64,
    /// K: the posts of a lot of an inbox path.
    pub posts: u32,
    /// The lots.
    pub lots: Lots,
    /// The budget of a call of `pump` that drains the inbox.
    pub pump_budget_ns: u64,
}

/// A parallel node of one block that counts itself.
struct OneBlock;

impl FrameTask for OneBlock {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: core::ops::Range<u32>) -> Result<(), TaskFault> {
        count(ctx, u64::from(blocks.end - blocks.start));
        Ok(())
    }
}

/// An exclusive node that holds its run open until the poster released it.
struct Hold;

impl ExclusiveTask for Hold {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        HOLD_ENTERED.store(true, Ordering::Release);
        while !HOLD_RELEASED.load(Ordering::Acquire) {
            core::hint::spin_loop();
        }
        Ok(ExclusiveOutcome::Finish)
    }
}

/// The settings of the scheduler of `path`: `workers` workers of frame, none of service, the
/// probe off; an inbox of the conductor that holds every task a lot gives it at once; and for an
/// inbox path, a reserve of tasks of fixed payload that holds the posts of a lot, all in flight
/// while the conductor is away, and the fewest places its setting admits besides.
fn config(path: Path, bound: &Bound) -> SchedulerConfig {
    let mut config = common::config(bound.workers);
    let inbox_least = *TaskSettings::ATTACHED_INBOX_SLOTS_RANGE.start();
    let fixed_least = *TaskSettings::FIXED_TASK_SLOTS_RANGE.start();
    match path {
        Path::BoundNodes => {
            config.attached_inbox_slots = bound.nodes.max(inbox_least);
        }
        Path::InboxWaiting | Path::InboxAway => {
            config.attached_inbox_slots = bound.posts.max(inbox_least);
            config.fixed_task_slots =
                t3dd_tasks::Count::Set(bound.posts.saturating_add(fixed_least));
        }
    }
    config
}

/// Plays `path` on a scheduler of its own, started on `topology` and stopped after.
pub fn play(path: Path, bound: &Bound, topology: &CpuTopology) -> Result<Played, String> {
    if bound.workers == 0 {
        return Err(format!(
            "{}: no worker plays the free nodes nor holds a run open",
            path.name()
        ));
    }
    // The workers, the conductor, and the poster of an inbox path.
    let poster = u64::from(path != Path::BoundNodes);
    common::fits(u64::from(bound.workers) + 1 + poster, topology, path.name())?;
    let config = config(path, bound);
    let scheduler = common::started(&config, topology, bound.workers, path.name())?;
    let written = format!("{config:?}");
    let played =
        common::attach_conductor(&scheduler, AttachedRole::Main).and_then(|conductor| match path {
            Path::BoundNodes => bound_nodes(&scheduler, conductor, bound, written),
            Path::InboxWaiting | Path::InboxAway => {
                inbox_posts(&scheduler, conductor, path, bound, written)
            }
        });
    // A node that holds a run open never outlives the path: the scheduler's stop waits for it.
    HOLD_RELEASED.store(true, Ordering::Release);
    scheduler.stop();
    played
}

/// `bound-nodes`: R runs of the graph of C pairs a lot, launched and waited for by the conductor.
fn bound_nodes(
    scheduler: &Scheduler,
    mut conductor: AttachedThread,
    bound: &Bound,
    scheduler_config: String,
) -> Result<Played, String> {
    let me = conductor.id().ok_or(NO_PLACE)?;
    let mut nodes = Vec::new();
    for _ in 0..bound.nodes {
        // The free node of the pair, at this place of the graph.
        let free = nodes.len();
        nodes.push(NodeSpec::new(
            FREE_NODE,
            common::MODULE,
            NodeKind::Parallel(Box::new(OneBlock)),
        ));
        let mut node = NodeSpec::new(
            BOUND_NODE,
            common::MODULE,
            NodeKind::Parallel(Box::new(OneBlock)),
        );
        node.affinity = Some(me);
        node.order = vec![OrderConstraint::After(free)];
        nodes.push(node);
    }
    let slot = common::install(scheduler, nodes)?;
    let units = bound.rounds.saturating_mul(u64::from(bound.nodes));
    if units == 0 {
        return Err("bound-nodes: a lot of no bound node measures nothing".to_owned());
    }
    let place = me.participant().0;
    let places = scheduler.participant_slots();
    let mut values = Vec::new();
    let mut refused = None;
    for lot in 0..bound.lots.all() {
        let (before, mine) = (counted(places).1, counted_at(place));
        let start = Instant::now();
        for _ in 0..bound.rounds {
            common::run_once(&mut conductor, slot)?;
        }
        let took = start.elapsed();
        // Each run counts C free nodes on the workers and C bound nodes on the conductor.
        let ran = counted(places).1.wrapping_sub(before);
        let bound_ran = counted_at(place).wrapping_sub(mine);
        let all = refused_lot(lot, units.saturating_add(units), ran);
        if let Some(lot) = all.or_else(|| refused_lot(lot, units, bound_ran)) {
            refused = Some(lot);
            break;
        }
        if bound.lots.keeps(lot) {
            values.push(per_unit(took, units));
        }
    }
    Ok(Played {
        units,
        values,
        refused,
        table: json!({
            "pairs": bound.nodes,
            "runs_per_lot": bound.rounds,
            fields::WORKERS: bound.workers,
        }),
        scheduler_config,
    })
}

/// What the poster of a lot did.
struct Posted {
    /// The time of its K posts.
    took: Duration,
    /// The post refused, when one was.
    refused: Option<String>,
}

/// What the poster gives the conductor at the end of a lot, waited for on a condition variable
/// of the system. Not a channel, whose wait parks the thread: each post to the inbox unparks the
/// conductor's thread (`Thread::unpark`), and a conductor away on a channel would be woken by
/// every one of them; a condition variable does not use the parking of the thread.
#[derive(Default)]
struct Mailbox {
    posted: Mutex<Option<Posted>>,
    ready: Condvar,
}

impl Mailbox {
    /// Gives what a lot did.
    fn put(&self, posted: Posted) {
        if let Ok(mut held) = self.posted.lock() {
            *held = Some(posted);
        }
        self.ready.notify_one();
    }

    /// What the lot did, waited for at most `limit`: none past it.
    fn take(&self, limit: Duration) -> Option<Posted> {
        let held = self.posted.lock().ok()?;
        let (mut held, _) = self
            .ready
            .wait_timeout_while(held, limit, |posted| posted.is_none())
            .ok()?;
        held.take()
    }
}

/// Posts K tasks to the inbox of `to`, one after the other, timed in one block.
fn post_all(scheduler: &Scheduler, to: AttachedId, posts: u32) -> Posted {
    let start = Instant::now();
    let mut refused = None;
    for _ in 0..posts {
        if let Err(e) =
            scheduler.spawn_fixed_to(to, &COUNT_POSTED, TaskPayload::default(), Band::Frame)
        {
            refused = Some(format!("a post to the inbox: {e}"));
            break;
        }
    }
    Posted {
        took: start.elapsed(),
        refused,
    }
}

/// For `inbox-waiting`, before the time: the node that holds the run open runs (the conductor
/// has launched it and waits for it); then one task is posted to the conductor and run by it,
/// so that it is awake in its wait and back to spinning when the timed posts begin — had the node
/// been slow to start, the conductor would have gone to sleep, and the first timed post would
/// pay its wake. Why not, when it does not come within `limit`.
fn wake_the_waiting_conductor(
    scheduler: &Scheduler,
    to: AttachedId,
    limit: Duration,
) -> Result<(), String> {
    if !spin_until(limit, || HOLD_ENTERED.load(Ordering::Acquire)) {
        return Err("the run held open never started".to_owned());
    }
    let place = to.participant().0;
    let before = counted_at(place);
    scheduler
        .spawn_fixed_to(to, &COUNT_POSTED, TaskPayload::default(), Band::Frame)
        .map_err(|e| format!("the first post, untimed: {e}"))?;
    if !spin_until(limit, || counted_at(place) != before) {
        return Err("the conductor did not run the first post, untimed".to_owned());
    }
    Ok(())
}

/// The poster of an inbox path, on its own thread: at each start the conductor sends, K posts,
/// timed, then what it did put in the mailbox. For `inbox-waiting`, it first wakes the waiting
/// conductor (`wake_the_waiting_conductor`), and releases the node that holds the run open after
/// its posts. It ends when the conductor stops sending: a conductor that stops never leaves it
/// waiting.
fn poster(
    scheduler: &Scheduler,
    to: AttachedId,
    path: Path,
    bound: &Bound,
    starts: &Receiver<()>,
    mailbox: &Mailbox,
) {
    while starts.recv().is_ok() {
        let woken = match path {
            Path::InboxWaiting => wake_the_waiting_conductor(scheduler, to, bound.lots.wait_limit),
            _ => Ok(()),
        };
        let posted = match woken {
            Ok(()) => post_all(scheduler, to, bound.posts),
            Err(why) => Posted {
                took: Duration::ZERO,
                refused: Some(why),
            },
        };
        HOLD_RELEASED.store(true, Ordering::Release);
        mailbox.put(posted);
    }
}

/// The conductor of an inbox path, lot by lot: it starts the poster; for `inbox-waiting`, it
/// waits for a run held open by a node on a worker, running the posted tasks as they come, then
/// takes what the poster did; for `inbox-away`, it waits for the poster's answer on a condition
/// variable of the system, away from the scheduler, during the posts. Then it runs what is left
/// in its inbox, outside the time, giving back the error of a `pump` refused. It gives what the
/// poster did and what each lot counted, `first_post` the untimed post of a lot included; it stops
/// at the first post refused or drain that does not end.
fn conductor_lots(
    conductor: &mut AttachedThread,
    hold: Option<GraphSlot>,
    bound: &Bound,
    starts: Sender<()>,
    mailbox: &Mailbox,
) -> Result<Vec<(Posted, u64)>, String> {
    let me = conductor
        .id()
        .ok_or("the conductor has no place")?
        .participant()
        .0;
    let budget = NanoDuration(bound.pump_budget_ns);
    let expected = u64::from(bound.posts) + u64::from(hold.is_some());
    let mut lots = Vec::new();
    for _ in 0..bound.lots.all() {
        HOLD_ENTERED.store(false, Ordering::Release);
        HOLD_RELEASED.store(false, Ordering::Release);
        let before = counted_at(me);
        starts
            .send(())
            .map_err(|_| "the poster is gone".to_owned())?;
        if let Some(slot) = hold {
            common::run_once(conductor, slot)?;
        }
        let posted = mailbox
            .take(bound.lots.wait_limit)
            .ok_or("the poster gave nothing within the wait limit")?;
        if posted.refused.is_some() {
            lots.push((posted, counted_at(me).wrapping_sub(before)));
            break;
        }
        // What is left in the inbox, run here; the poster is done.
        let started = Instant::now();
        while counted_at(me).wrapping_sub(before) < expected
            && started.elapsed() <= bound.lots.wait_limit
        {
            conductor
                .pump(budget)
                .checked()
                .map_err(|e| format!("pump, draining the inbox: {e}"))?;
        }
        let counted = counted_at(me).wrapping_sub(before);
        lots.push((posted, counted));
        if counted < expected {
            break;
        }
    }
    // Dropped here: the poster's next wait for a start ends.
    drop(starts);
    Ok(lots)
}

/// `inbox-waiting` and `inbox-away`: K posts a lot from a thread of the bench to the inbox of the
/// conductor; the poster's time divided by K.
fn inbox_posts(
    scheduler: &Scheduler,
    mut conductor: AttachedThread,
    path: Path,
    bound: &Bound,
    scheduler_config: String,
) -> Result<Played, String> {
    let to = conductor.id().ok_or(NO_PLACE)?;
    let hold = match path {
        Path::InboxWaiting => Some(common::install(
            scheduler,
            vec![NodeSpec::new(
                HOLD_NODE,
                common::MODULE,
                NodeKind::Exclusive(Box::new(Hold)),
            )],
        )?),
        _ => None,
    };
    let units = u64::from(bound.posts);
    if units == 0 {
        return Err(format!(
            "{}: a lot of no post measures nothing",
            path.name()
        ));
    }
    // The untimed post of `inbox-waiting` counts with the K timed ones.
    let first_post = u64::from(hold.is_some());
    let (starts, started) = channel();
    let mailbox = Mailbox::default();
    let lots = std::thread::scope(|scope| {
        let mailbox = &mailbox;
        let poster = scope.spawn(move || poster(scheduler, to, path, bound, &started, mailbox));
        let lots = conductor_lots(&mut conductor, hold, bound, starts, mailbox);
        poster
            .join()
            .map_err(|_| "the poster panicked".to_owned())
            .and(lots)
    })?;
    let mut values = Vec::new();
    let mut refused = None;
    for (lot, (one, counted)) in (0_u64..).zip(&lots) {
        if let Some(why) = &one.refused {
            return Err(format!("{}, lot {lot}: {why}", path.name()));
        }
        if let Some(lot) = refused_lot(lot, units + first_post, *counted) {
            refused = Some(lot);
            break;
        }
        if bound.lots.keeps(lot) {
            values.push(per_unit(one.took, units));
        }
    }
    Ok(Played {
        units,
        values,
        refused,
        table: json!({
            "posts_per_lot": bound.posts,
            "untimed_first_post": first_post,
            fields::WORKERS: bound.workers,
            "conductor": match path {
                Path::InboxWaiting => "waits for a run held open, spinning, woken by an untimed first post",
                _ => "away from the scheduler, waiting on a condition variable of the system",
            },
        }),
        scheduler_config,
    })
}

/// The part: the paths named in `params`, in the order of [`Path::ALL`].
pub fn run(params: &ParamsReader) -> Result<serde_json::Value, String> {
    let paths = common::paths_of(params, Path::ALL, Path::name)?;
    let bound = Bound {
        workers: params.whole_u32(fields::WORKERS)?,
        nodes: params.whole_u32(fields::NODES)?,
        rounds: params.whole(fields::ROUNDS)?,
        posts: params.whole_u32(fields::POSTS)?,
        lots: Lots::read(params)?,
        pump_budget_ns: params.whole(fields::PUMP_BUDGET_NS)?,
    };
    let changes = common::clock_step_changes(params)?;
    let topology = common::machine()?;
    let mut played = Vec::new();
    for path in paths {
        played.push(play(path, &bound, &topology)?.written(path.name()));
    }
    common::result(changes, played)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> Bound {
        Bound {
            workers: 2,
            nodes: 8,
            rounds: 2,
            posts: 64,
            lots: Lots {
                kept: 3,
                warmup: 1,
                wait_limit: Duration::from_secs(10),
            },
            pump_budget_ns: 1_000_000_000,
        }
    }

    /// Every path plays its lots whole: N units each, counted by the tasks.
    #[test]
    fn every_path_plays_its_lots_whole() {
        let _turn = crate::one_at_a_time();
        let topology = common::machine().unwrap_or_else(|e| panic!("{e}"));
        for &path in Path::ALL {
            let played = play(path, &small(), &topology).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(played.refused, None, "{}", path.name());
            assert_eq!(played.values.len(), 3, "{}", path.name());
            assert!(played.values.iter().all(|v| *v > 0.0), "{}", path.name());
        }
    }

    #[test]
    fn a_path_is_read_by_its_name() {
        for &path in Path::ALL {
            assert_eq!(
                common::named(Path::ALL, Path::name, path.name()),
                Some(path)
            );
        }
        assert_eq!(common::named(Path::ALL, Path::name, "bound"), None);
    }
}
