//! A run of a graph (§3.7, §3.8, §3.20, §3.24): one task of start posted; the worker that ends
//! a node makes its successors ready, in the order of their ranks, and plans them itself — a
//! node of an absent module or a held system (suspended, switched off) ends on the spot,
//! without plan, task nor borrow, as does a plan of nothing; the first node ready with work
//! goes to its own slot of continuation, the others to its queue, waking a sleeper only when
//! their learnt cost is worth a wake; a parallel node is one range of blocks, cut in two on
//! demand; an exclusive node borrows the input in `&mut`; the final node arms the next step on
//! the same worker; the last node that ends gives the input and the report to the port of end.
//! A node counts itself out of the run before it releases its successors. Nothing here
//! allocates.

use core::any::Any;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::Ordering;
use std::backtrace::Backtrace;
use std::sync::Arc;

use t3dd_alloc::TaskScratch;
use t3dd_base::{ErrorCode, HasErrorCode, ModuleName, NanoDuration};
use t3dd_profiling::{CpuZone, ZoneSite};

use super::GraphWork;
use super::body::{
    GraphBody, NO_NODE, NO_PLAN, NOT_TIMED, NodeTask, OUTCOME_CONTINUE, OUTCOME_END,
    OUTCOME_FINISH, OUTCOME_REPEAT, arm_past, end_then_release, mark_of_range, open_step,
    play_signal, rearm_count, release_one,
};
use super::config::GraphTunables;
use super::error::{GraphError, codes};
use super::spec::{ExclusiveOutcome, NoInput, NodeOrigin, PlanInput, RunInput, WorkPlan};
use super::table::{
    CellHeld, GraphCache, GraphSlot, KeptOutcome, NO_PORT, NO_TEXT, OutcomeWords, PortId, RunState,
    SlotState,
};
use crate::atomics::{AtomicWord, Atomics, CountingWord, Hardware};
use crate::fixed::WaitFor;
use crate::participant::{
    AttachedId, Family, Inboxed, NodeRank, Occupant, Poster, Route, Shared, TaskContext,
    close_frame_run, post_ref, push_to_inbox, put_cell, run_pooled, unpark_participant,
};
use crate::queue::{Band, HALF_WORD, Shelf, TaskRef};

/// The most blocks of a node in a plan: the 16 bits of a range of a reference of a task.
pub const MOST_BLOCKS: u32 = (1 << 16) - 1;

/// The most rows a plan gives: one value of 32 bits is kept to say rows not given. A plan
/// past it, as one past `MOST_BLOCKS`, fails the run (`task.graph_too_large`).
pub const MOST_ROWS: u32 = u32::MAX - 1;

/// The site of the zone of a batch of a parallel node.
fn batch_zone_site() -> ZoneSite {
    t3dd_profiling::zone_site!("task.batch")
}

/// The site of the zone of an exclusive node.
fn exclusive_zone_site() -> ZoneSite {
    t3dd_profiling::zone_site!("task.exclusive")
}

/// Builds the sites of the zones of the nodes, for the start of the scheduler
/// (`crate::participant::ready_zone_sites`).
pub(crate) fn ready_zone_sites() {
    let _ = batch_zone_site();
    let _ = exclusive_zone_site();
}

/// The base of versions of a track (§3.7): the version of a node is the base plus its rank;
/// each step adds the number of nodes of the graph.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, Default)]
pub struct VersionBase(pub u64);

/// A run, to wait for it or ask whether it ended: its slot and its generation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RunTicket {
    pub(crate) slot: u32,
    pub(crate) generation: u64,
}

/// The identity of a node in its compiled graph: its rank.
pub type NodeId = NodeRank;

/// A milestone of a graph installed: what `signal_milestone` ends.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MilestoneRef {
    /// The slot of the graph.
    pub slot: GraphSlot,
    /// The milestone, by its rank.
    pub node: NodeId,
}

/// The report of a run: fixed size, no allocation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct RunReport {
    /// The steps played again by `RepeatStep`.
    pub steps: u32,
    /// The nodes that ran: their task played, each time a step reached them.
    pub nodes_run: u32,
    /// The nodes ended on the spot, without having run: a plan of nothing, an absent module,
    /// a system suspended or switched off, its attached thread gone or its task refused before
    /// it ran, its input taken, or the run failed before it.
    pub nodes_skipped: u32,
    /// The batches run.
    pub batches: u32,
    /// The batches past the budget of a batch (counted when timed).
    pub overruns: u32,
    /// The base reached: the base of the next run of the track.
    pub version_base_end: VersionBase,
}

/// How a run ended.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RunOutcome {
    /// Every node ended.
    Done,
    /// An exclusive node gave `EndRun`.
    Ended {
        /// The node.
        node: &'static str,
        /// The steps played before it.
        steps_completed: u32,
    },
    /// A fault: the input came back all the same.
    Failed {
        /// The node.
        node: &'static str,
        /// Where the node comes from, read in its specification at the failure, whatever the
        /// fault (a panic, a fault the node gave back): a system of a module, or a node of the
        /// template of the step. A run that failed without a node — refused at its start —
        /// reads `System`.
        origin: NodeOrigin,
        /// Why.
        code: ErrorCode,
    },
}

/// The port of end of a run (§3.8): called on the worker that ends the run, never on the
/// conductor; it receives the input back, whatever happened.
pub trait CompletionPort: Send + Sync {
    /// The run ended.
    fn finish(&self, input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome);
}

/// A run refused: its input comes back, to be posted again at the next cycle.
pub struct RunRefused {
    /// Why.
    pub error: GraphError,
    /// The input.
    pub input: Box<dyn RunInput>,
}

/// A system suspended after a panic (§3.24 point 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SuspendedSystem {
    /// The slot of its graph.
    pub slot: GraphSlot,
    /// Its node.
    pub node: NodeId,
    /// Its name.
    pub name: &'static str,
    /// Its module.
    pub module: ModuleName,
    /// The mark of the step it panicked at, given by the owner of the input.
    pub step: u64,
}

/// A run started.
pub(crate) struct Started {
    pub(crate) ticket: RunTicket,
    /// The task of start, when every queue was full and the poster serves its band: it runs
    /// it now.
    pub(crate) run_now: Option<TaskRef>,
}

/// Fixed (structure): the bits of the band in the mark of a run armed after another: its slot
/// plus one is in the high half of the word.
const BAND_BITS: u64 = 0xFF;

/// The band at place `at`.
fn band_at(at: u8) -> Band {
    Band::from_byte(at).unwrap_or(Band::Frame)
}

/// What a run starts with.
pub(crate) struct RunStart {
    /// The slot of its graph.
    pub(crate) slot: GraphSlot,
    /// Its band.
    pub(crate) band: Band,
    /// Its base of versions.
    pub(crate) base: VersionBase,
    /// The input moved in, for a run that has one.
    pub(crate) input: Option<Box<dyn RunInput>>,
    /// The port of end, for a run that has one.
    pub(crate) port: Option<PortId>,
    /// Who posts its task of start.
    pub(crate) poster: Poster,
    /// Armed after another run: its slot is taken already.
    pub(crate) armed: bool,
}

/// Starts a run (§3.7, point 1): the count of nodes set, the base written, the input moved in,
/// one task of start posted in its band. No plan evaluated, nothing run.
pub(crate) fn start(
    shared: &Shared,
    what: RunStart,
) -> Result<Started, (GraphError, Option<Box<dyn RunInput>>)> {
    let RunStart {
        slot,
        band,
        base,
        input,
        port,
        poster,
        armed,
    } = what;
    let graphs = &shared.graphs;
    let state = match graphs.reserved(slot) {
        Ok(state) => state,
        Err(error) => return Err((error, input)),
    };
    if let Some(port) = port
        && !graphs.has_port(port)
    {
        return Err((GraphError::UnknownPort, input));
    }
    // The cell of the body held, shared, for the whole start: its milestones are armed for
    // the step it opens, and armed past it again if the start is refused after. A body that
    // cannot be read now (an installation under way, which the contract forbids during a
    // start) refuses the start rather than leave a milestone unarmed.
    let Ok(cell) = state.body.try_borrow() else {
        return Err((GraphError::Busy, input));
    };
    let Some(body) = cell.as_ref() else {
        return Err((GraphError::UnknownGraph, input));
    };
    let (nodes, roots) = (body.len(), body.successors(body.source()).len());
    let run = &state.run;
    if !armed
        && run
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return Err((GraphError::Busy, input));
    }
    // A new mark of step: the milestones are armed for it first, then it is published — a
    // signal of an earlier run never counts, and none finds a milestone half armed.
    let mark = run.step_mark.load(Ordering::Acquire).wrapping_add(1);
    open_step(body.milestone_words(), &run.step_mark, mark);
    // Refused after the step opened: its milestones armed past it before the slot is free, so
    // that a signal then plays nothing out of a run.
    let refused = || arm_past(body.milestone_words(), &run.step_mark);
    run.resumes
        .store(body.resumes.published(), Ordering::Relaxed);
    run.remaining.store(nodes, Ordering::Relaxed);
    run.steps.store(0, Ordering::Relaxed);
    run.version_base.store(base.0, Ordering::Relaxed);
    run.band.store(band.byte(), Ordering::Relaxed);
    run.port.store(
        port.map_or(NO_PORT, |port| u32::from(port.0)),
        Ordering::Relaxed,
    );
    run.failure.store(0, Ordering::Relaxed);
    while state.fault.pop().is_some() {}
    run.ended_by.store(0, Ordering::Relaxed);
    run.nodes_run.store(0, Ordering::Relaxed);
    run.nodes_skipped.store(0, Ordering::Relaxed);
    run.timed.store(
        shared.graphs.tunables.node_timing.load(Ordering::Relaxed),
        Ordering::Relaxed,
    );
    while state.input.pop().is_some() {}
    if let Some(input) = input
        && let Err(input) = state.input.push(input)
    {
        refused();
        // A run armed keeps its slot: whoever armed it closes it.
        if !armed {
            run.busy.store(false, Ordering::Release);
        }
        return Err((GraphError::Busy, Some(input)));
    }
    let ticket = RunTicket {
        slot: slot.index,
        generation: run.generation.load(Ordering::Acquire),
    };
    if band.is_frame() {
        shared.runs_open.fetch_add(1, Ordering::AcqRel);
    }
    let word = TaskRef::graph(GraphWork::Release {
        slot: slot.index,
        node: nodes,
        start: 0,
        end: u32::try_from(roots).unwrap_or(0),
    });
    match post_ref(shared, word, band, poster, true) {
        Route::Queued => Ok(Started {
            ticket,
            run_now: None,
        }),
        Route::RunNow => Ok(Started {
            ticket,
            run_now: Some(word),
        }),
        Route::Refused => {
            let input = state.input.pop();
            if band.is_frame() {
                close_frame_run(shared);
            }
            refused();
            // A run armed keeps its slot until whoever armed it wrote its failure, its
            // generation and its close: a launch meanwhile never finds its run marked failed.
            if !armed {
                run.busy.store(false, Ordering::Release);
            }
            Err((
                GraphError::Task(crate::participant::TaskError::QueueFull),
                input,
            ))
        }
    }
}

/// Arms a run of `slot` in `band` to start at the end of the run of `after` (§3.7): at once
/// when that one ended already.
pub(crate) fn start_after(
    shared: &Shared,
    slot: GraphSlot,
    band: Band,
    after: RunTicket,
    poster: Poster,
) -> Result<Started, GraphError> {
    let graphs = &shared.graphs;
    let target = graphs.reserved(slot)?;
    let first = graphs.slot(after.slot).ok_or(GraphError::UnknownGraph)?;
    if target
        .run
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(GraphError::Busy);
    }
    let ticket = RunTicket {
        slot: slot.index,
        generation: target.run.generation.load(Ordering::Acquire),
    };
    // The base of the run armed: its slot's own, carried from its last run.
    let base = VersionBase(target.run.version_base.load(Ordering::Relaxed));
    let mark = (u64::from(slot.index) + 1) << HALF_WORD | u64::from(band.byte());
    let armed = |poster| RunStart {
        slot,
        band,
        base,
        input: None,
        port: None,
        poster,
        armed: true,
    };
    let start_now = |poster| match start(shared, armed(poster)) {
        Ok(started) => Ok(started),
        Err((error, _)) => {
            target.run.busy.store(false, Ordering::Release);
            Err(error)
        }
    };
    if first.run.generation.load(Ordering::SeqCst) != after.generation {
        return start_now(poster);
    }
    if first
        .run
        .after
        .compare_exchange(0, mark, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        target.run.busy.store(false, Ordering::Release);
        return Err(GraphError::Busy);
    }
    // Ended meanwhile: whoever takes the mark back starts it.
    if first.run.generation.load(Ordering::SeqCst) != after.generation
        && first
            .run
            .after
            .compare_exchange(mark, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    {
        return start_now(poster);
    }
    Ok(Started {
        ticket,
        run_now: None,
    })
}

/// Whether the run of `ticket` ended and its slot is free again.
pub(crate) fn run_closed(shared: &Shared, ticket: RunTicket) -> bool {
    shared
        .graphs
        .slot(ticket.slot)
        .is_none_or(|state| state.closed_past(ticket.generation))
}

/// How the run of `ticket` ended, once it did: `None` while it runs.
pub(crate) fn run_done(shared: &Shared, ticket: RunTicket) -> Option<RunOutcome> {
    match shared.graphs.slot(ticket.slot) {
        Some(state) => state.outcome_of(ticket.generation),
        None => Some(RunOutcome::Done),
    }
}

/// The word of a waiter: the generation of the run it waits for (its low half) in the high
/// half, its place plus one in the low half; 0: none.
fn waiter_word(generation: u64, participant: usize) -> u64 {
    let place = t3dd_base::saturated_u32(participant).min(u32::MAX - 1) + 1;
    t3dd_base::word_of_halves(place, t3dd_base::low_half(generation))
}

/// Whether the word of a waiter waits for the run of generation `generation`.
fn waits_for(word: u64, generation: u64) -> bool {
    word != 0 && t3dd_base::high_half(word) == t3dd_base::low_half(generation)
}

/// Registers `participant` as the one waiting for the run of `ticket`: one waiter per run. An
/// inscription left by an earlier run of the slot — its wake not played yet — is replaced,
/// never taken for a waiter of this run.
pub(crate) fn wait_for_run(shared: &Shared, ticket: RunTicket, participant: usize) -> WaitFor {
    let Some(state) = shared.graphs.slot(ticket.slot) else {
        return WaitFor::Finished;
    };
    let run = &state.run;
    let closed = || state.closed_past(ticket.generation);
    if closed() {
        return WaitFor::Finished;
    }
    let mark = waiter_word(ticket.generation, participant);
    let mut seen = run.waiter.load(Ordering::SeqCst);
    loop {
        if seen == mark {
            break;
        }
        if waits_for(seen, ticket.generation) {
            if closed() {
                return WaitFor::Finished;
            }
            return WaitFor::Taken;
        }
        match run
            .waiter
            .compare_exchange(seen, mark, Ordering::SeqCst, Ordering::SeqCst)
        {
            Ok(_) => break,
            Err(now) => seen = now,
        }
    }
    if closed() {
        let _ = run
            .waiter
            .compare_exchange(mark, 0, Ordering::SeqCst, Ordering::SeqCst);
        return WaitFor::Finished;
    }
    WaitFor::Wait
}

/// Whether the run of slot `slot` failed: what `TaskContext::is_cancelled` tells a node.
pub(crate) fn run_failed(shared: &Shared, slot: u32) -> bool {
    shared
        .graphs
        .slot(slot)
        .is_some_and(|state| state.run.failure.load(Ordering::Relaxed) != 0)
}

/// Runs task `task` of a graph found by participant `place`, with the arena lent as
/// `scratch` and its cache `cache`, then the chain of continuation it leads to.
pub(crate) fn run_task(
    shared: &Shared,
    place: usize,
    scratch: &TaskScratch<'_>,
    cache: &mut GraphCache,
    task: GraphWork,
    band: Band,
) {
    let index = task.slot();
    let Some(state) = shared.graphs.slot(index) else {
        return;
    };
    let GraphCache {
        bodies,
        spill,
        spill_high,
        sampler,
    } = cache;
    let body = loop {
        match shared.graphs.body(bodies, index) {
            Ok(Some(body)) => break body,
            Ok(None) => {
                // Never for a slot in use; a child is run all the same, its slot of the reserve
                // freed.
                if let GraphWork::Child { pooled, .. } = task {
                    let _ = run_pooled(shared, place, band, scratch, pooled, None);
                }
                return;
            }
            Err(CellHeld) => {
                // Held an instant by an installation or a release: the task goes back to the
                // shelf of its band, played a moment later, never dropped — a signal of a
                // milestone always gives its count back. Every queue
                // full, it is played here once the cell is let go, at once.
                if matches!(
                    post_ref(shared, TaskRef::graph(task), band, Poster::Outside, true),
                    Route::Queued
                ) {
                    return;
                }
                core::hint::spin_loop();
            }
        }
    };
    let occupant = shared
        .slots
        .get(place)
        .map(crate::participant::ParticipantSlot::occupant);
    let mut exec = Exec {
        shared,
        tunables: &shared.graphs.tunables,
        place: Some(place),
        chain: matches!(
            occupant,
            Some(Occupant::FrameWorker | Occupant::ServiceWorker | Occupant::AttachedParticipant)
        ) && shared
            .graphs
            .tunables
            .chain_exclusive
            .load(Ordering::Relaxed),
        scratch: Some(scratch),
        index,
        state,
        body,
        top: NO_NODE,
        spill,
        spill_high,
        sampler,
        occupant,
    };
    if let GraphWork::Child { node, pooled, .. } = task {
        // A child runs with its parent's node, at any depth: its own children count there;
        // a panic in it is one of the node's.
        let of_node = exec.node_of(node);
        if let Some(payload) = run_pooled(shared, place, band, scratch, pooled, of_node) {
            exec.caught_panic(node, payload);
        }
    }
    exec.run_chain(task);
}

/// A task of a graph bound to an attached thread that leaves before it ran it:
/// the run fails, the node ends without having run, and the run drains to its port.
pub(crate) fn orphaned(shared: &Shared, word: TaskRef) {
    let Some(task) = word.graph_work() else {
        return;
    };
    let index = task.slot();
    let Some(state) = shared.graphs.slot(index) else {
        return;
    };
    // Held an instant by an installation or a release, the cell is read again: the task is
    // never dropped. Off the frame: the thread leaves.
    let body = loop {
        if let Ok(cell) = state.body.try_borrow() {
            break cell.as_ref().map(Arc::clone);
        }
        core::hint::spin_loop();
    };
    let Some(body) = body else {
        return;
    };
    // A thread that runs nothing: what every queue refuses reaches this list, and is ended
    // there, by `play_spill`.
    let mut spill = Vec::new();
    let mut spill_high = 0;
    let mut sampler = 0;
    let mut exec = Exec {
        shared,
        tunables: &shared.graphs.tunables,
        place: None,
        chain: false,
        scratch: None,
        index,
        state,
        body: &body,
        top: NO_NODE,
        spill: &mut spill,
        spill_high: &mut spill_high,
        sampler: &mut sampler,
        occupant: None,
    };
    if let GraphWork::Node { node, .. } = task {
        // The whole node waited in the inbox, never played: it ends without having run, its
        // units with it.
        if let Some(next) = exec.never_ran(node, codes::BOUND_THREAD_GONE) {
            exec.post_or_spill(next, true);
        }
        exec.play_spill();
    }
}

/// The units of a task of node `start..end`: its blocks, or 1 for the whole node.
#[inline]
fn task_units(start: u32, end: u32) -> u32 {
    if end > start { end - start } else { 1 }
}

/// Wakes the participant that waits for `run`, if any.
fn wake_run_waiter(shared: &Shared, run: &RunState, generation: u64) {
    // Only the waiter of this run: one of a later run, registered meanwhile, is left in place.
    let waiter = run
        .waiter
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |word| {
            waits_for(word, generation).then_some(0)
        });
    if let Ok(word) = waiter
        && let Some(waiter) = t3dd_base::low_half(word)
            .checked_sub(1)
            .and_then(|at| usize::try_from(at).ok())
    {
        unpark_participant(shared, waiter);
    }
}

/// What a release has posted without waking anyone, and whether it woke one (§3.20).
#[derive(Clone, Copy)]
struct Gather {
    spent: f64,
    woken: bool,
    threshold: f64,
}

impl Gather {
    fn new(shared: &Shared, tunables: &GraphTunables) -> Self {
        let cost = shared.sleep.wake_cost().0;
        Self {
            spent: 0.0,
            woken: false,
            threshold: t3dd_base::noise::real(cost)
                * GraphTunables::real(&tunables.wake_worth_ratio),
        }
    }

    /// Whether to wake for a task of estimated cost `estimate` (`None`: unknown, worth one).
    fn wake_for(&mut self, estimate: Option<f64>) -> bool {
        if self.woken {
            return true;
        }
        match estimate {
            Some(cost) => {
                self.spent += cost;
                self.woken = self.spent >= self.threshold;
            }
            None => self.woken = true,
        }
        self.woken
    }
}

/// The engine of one run on one participant.
struct Exec<'a> {
    shared: &'a Shared,
    tunables: &'a GraphTunables,
    /// The participant, `None` for a thread that does not participate.
    place: Option<usize>,
    /// Whether it keeps a continuation and runs it itself.
    chain: bool,
    scratch: Option<&'a TaskScratch<'a>>,
    index: u32,
    state: &'a SlotState,
    body: &'a GraphBody,
    /// The top of the stack of the nodes ended whose successors wait to be released: the stack
    /// lives in the nodes (`NodeState::below`), never grows; `NO_NODE` when empty.
    top: u32,
    /// The tasks every queue refused: played by the loop of `run_chain`, never by a nested
    /// call.
    spill: &'a mut Vec<GraphWork>,
    /// The most tasks the list ever held, for its room grown at rest.
    spill_high: &'a mut usize,
    sampler: &'a mut u32,
    /// Who runs the engine: its family decides the rule of the last batch.
    occupant: Option<Occupant>,
}

impl<'a> Exec<'a> {
    /// Node `node` as the context of its tasks carries it: their children counted in it.
    fn node_of(&self, node: u32) -> Option<super::NodeOfTask<'a>> {
        self.body
            .state
            .get(node as usize)
            .map(|state| super::NodeOfTask {
                slot: self.index,
                node,
                units: &state.units_left,
                body: self.body,
                state: self.state,
            })
    }

    /// The context of a task of node `node`, in `band`, run by participant `place` with the
    /// arena lent as `scratch`: its children are counted in the node.
    fn node_context(
        &self,
        node: u32,
        band: Band,
        place: usize,
        scratch: &'a TaskScratch<'a>,
    ) -> TaskContext<'a> {
        let shared = self.shared;
        TaskContext {
            shared,
            participant: place,
            band,
            scratch,
            pooled: None,
            started: (!band.is_frame()).then(|| shared.clock.now()),
            node_rank: NodeRank(node),
            version: self.version(node),
            node: self.node_of(node),
            job: None,
        }
    }

    /// Runs `first`, then the continuation each task leaves, while no higher band waits; then
    /// what every queue refused meanwhile, by this same loop.
    fn run_chain(&mut self, first: GraphWork) {
        let mut next = Some(first);
        while let Some(task) = next.take().or_else(|| self.spill.pop()) {
            next = self.step(task);
            if let Some(cont) = next
                && self.higher_band_waits(self.band_of(cont))
            {
                next = self.post(cont, true);
            }
        }
    }

    /// Ends what every queue refused, for an engine that runs nothing (a thread that does not
    /// participate): each task counted out.
    fn play_spill(&mut self) {
        while let Some(task) = self.spill.pop() {
            self.refused(task);
        }
    }

    /// The band of a task of this graph.
    fn band_of(&self, task: GraphWork) -> Band {
        let node = match task {
            GraphWork::Node { node, .. } | GraphWork::Child { node, .. } => node,
            GraphWork::Release { .. } => {
                return band_at(self.state.run.band.load(Ordering::Relaxed));
            }
        };
        self.body
            .nodes
            .get(node as usize)
            .map_or(Band::Frame, |body| body.band)
    }

    /// Whether a higher band than `band` has work waiting: the priority before the locality.
    fn higher_band_waits(&self, band: Band) -> bool {
        let shared = self.shared;
        match band {
            Band::Urgent => false,
            Band::Frame => {
                !shared.band_masks[Band::Urgent.rank()].is_empty(Ordering::Relaxed)
                    || !shared.globals.is_empty(Shelf::Band(Band::Urgent))
            }
            Band::Service | Band::Deferred => shared.frame_queued(),
        }
    }

    /// One task; the continuation it leaves.
    fn step(&mut self, task: GraphWork) -> Option<GraphWork> {
        match task {
            GraphWork::Node {
                node, start, end, ..
            } => match self.body.nodes.get(node as usize).map(|body| &body.task) {
                Some(NodeTask::Exclusive(_)) => self.exclusive(node),
                Some(NodeTask::Parallel(_)) => self.blocks(node, start, end),
                Some(NodeTask::Milestone) => {
                    // A signal, played: no longer in flight; its last
                    // unit ends the milestone and releases what follows.
                    let milestone = self
                        .body
                        .state
                        .get(node as usize)
                        .map(|state| &state.milestone);
                    let last = play_signal(
                        &self.state.run.signals,
                        milestone,
                        mark_of_range(start, end),
                    );
                    if last {
                        self.end_and_release(node, true)
                    } else {
                        None
                    }
                }
                None => None,
            },
            GraphWork::Release {
                node, start, end, ..
            } => self.release_range(node, start, end),
            GraphWork::Child { node, .. } => self.units_done(node, 1),
        }
    }

    /// Posts `task` as this participant (or from outside); `wake`: tell a sleeper. The task
    /// back when every queue is full and this participant runs it now.
    fn post(&mut self, task: GraphWork, wake: bool) -> Option<GraphWork> {
        let band = self.band_of(task);
        let poster = match self.place {
            Some(place) if self.scratch.is_some() => Poster::Participant(place),
            _ => Poster::Outside,
        };
        match post_ref(self.shared, TaskRef::graph(task), band, poster, wake) {
            Route::Queued => None,
            Route::RunNow => Some(task),
            Route::Refused => {
                self.refused(task);
                None
            }
        }
    }

    /// A task no queue took: the run fails, and the task's work is counted out so that the
    /// run drains. A task that holds every unit of its node — an exclusive node, or a parallel
    /// node whole, never begun — ends the node without its having run.
    fn refused(&mut self, task: GraphWork) {
        let full = crate::participant::codes::QUEUE_FULL;
        let next = match task {
            GraphWork::Node {
                node, start, end, ..
            } => {
                if self.holds_the_whole_node(node, start, end) {
                    self.never_ran(node, full)
                } else {
                    self.fail(node, full);
                    self.units_done(node, task_units(start, end))
                }
            }
            GraphWork::Release {
                node, start, end, ..
            } => {
                // Named by the first successor it did not release (never the virtual source).
                let first = self
                    .body
                    .successors(node)
                    .get(start as usize)
                    .copied()
                    .unwrap_or(node);
                self.fail(first, full);
                self.release_range(node, start, end)
            }
            GraphWork::Child { node, .. } => {
                self.fail(node, full);
                self.units_done(node, 1)
            }
        };
        if let Some(next) = next {
            self.spill(next);
        }
    }

    /// Whether the task of node `node` over `start..end` holds every unit of the node, none
    /// begun: an exclusive node's one task, or the whole range of a parallel node's plan — a
    /// half never covers it. A milestone's task is a signal, never the whole node.
    fn holds_the_whole_node(&self, node: u32, start: u32, end: u32) -> bool {
        let (Some(spec), Some(state)) = (
            self.body.nodes.get(node as usize),
            self.body.state.get(node as usize),
        ) else {
            return false;
        };
        match spec.task {
            NodeTask::Exclusive(_) => true,
            NodeTask::Parallel(_) => start == 0 && end == state.plan().0.blocks,
            NodeTask::Milestone => false,
        }
    }

    /// Posts `task`; when every queue is full, it is played later by the loop of
    /// `run_chain`.
    fn post_or_spill(&mut self, task: GraphWork, wake: bool) {
        if let Some(now) = self.post(task, wake) {
            self.spill(now);
        }
    }

    /// Keeps `task` for the loop of `run_chain`, in the room reserved at rest.
    /// Full — every queue and the room with it — the list grows rather than lose
    /// the task or run it by a nested call: counted, and its room kept for every later run.
    fn spill(&mut self, task: GraphWork) {
        if self.spill.len() == self.spill.capacity() {
            self.shared
                .graphs
                .spill_growths
                .fetch_add(1, Ordering::Relaxed);
        }
        self.spill.push(task);
        *self.spill_high = (*self.spill_high).max(self.spill.len());
    }

    /// Records the first fault of the run: the node and its code.
    fn fail(&mut self, node: u32, code: ErrorCode) {
        let run = &self.state.run;
        let mark = (u64::from(node) + 1) << HALF_WORD;
        if run
            .failure
            .compare_exchange(0, mark, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            self.shared.graphs.set_failure_code(self.index, code);
            self.shared
                .signals
                .raise(crate::diagnostics::Signal::RunFailed, self.node_word(node));
        }
    }

    /// Node `node` of the body this run plays, as a signal names it.
    fn node_word(&self, node: u32) -> u64 {
        crate::diagnostics::node_word(self.index, self.state.version.load(Ordering::Acquire), node)
    }

    /// Whether the run failed.
    #[inline]
    fn failed(&self) -> bool {
        self.state.run.failure.load(Ordering::Relaxed) != 0
    }

    /// The version of node `node` in this step.
    #[inline]
    fn version(&self, node: u32) -> u64 {
        self.state.run.version_base.load(Ordering::Relaxed) + u64::from(node)
    }

    /// The participants that may take batches now.
    fn participants(&self) -> u32 {
        let shared = self.shared;
        let helps = shared.tunables.service_helps.load(Ordering::Relaxed);
        let service = if helps {
            shared.family_size(Family::Service)
        } else {
            0
        };
        (shared.family_size(Family::Frame) + service).max(1)
    }

    /// The estimated cost of `blocks` blocks of node `node` under `plan`, the plan of this
    /// run given by the caller, when its rows and the cost per row are known.
    fn estimate(&self, node: u32, blocks: u32, plan: WorkPlan) -> Option<f64> {
        let state = &self.body.state.get(node as usize)?.0;
        let cost = GraphTunables::real(&state.cost_per_row);
        let rows = plan.rows?;
        if plan.blocks == 0 || cost <= 0.0 {
            return None;
        }
        Some(cost * f64::from(rows) * f64::from(blocks) / f64::from(plan.blocks))
    }

    /// A node ended: its parallel `finish` if it ran, its counters set back, the run counted
    /// down, then — once counted — its successors to release, on the stack.
    fn end_node(&mut self, node: u32, ran: bool) {
        let body = self.body;
        if ran
            && let Some(NodeTask::Parallel(task)) =
                body.nodes.get(node as usize).map(|body| &body.task)
            && let Err(payload) = std::panic::catch_unwind(AssertUnwindSafe(|| task.finish()))
        {
            self.caught_panic(node, payload);
        }
        body.reset(node);
        let run = &self.state.run;
        if let Some(state) = body.state.get(node as usize)
            && matches!(
                body.nodes.get(node as usize).map(|spec| &spec.task),
                Some(NodeTask::Milestone)
            )
        {
            // Ended in this step, by its signal or on the spot: armed past it in one exchange,
            // so that a late signal of this step no longer finds it.
            arm_past(core::iter::once(&state.milestone), &run.step_mark);
        }
        if ran {
            self.count_ran(node);
        } else {
            run.nodes_skipped.fetch_add(1, Ordering::Relaxed);
        }
        // Counted out of its step, then put on the stack whose nodes release their successors
        // (`drain`); the last ends the run, and releases nothing.
        let below = self.top;
        let mut pushed = false;
        let last = end_then_release::<Hardware>(&run.remaining, || {
            if let Some(state) = body.state.get(node as usize) {
                state.set_below(below);
                pushed = true;
            }
        });
        if last {
            self.end_run();
            return;
        }
        if pushed {
            self.top = node;
        }
    }

    /// Node `node` ran in this step: counted in the report of the run and in its own runs.
    /// The three places that end a node that ran call it.
    #[inline]
    fn count_ran(&self, node: u32) {
        self.state.run.nodes_run.fetch_add(1, Ordering::Relaxed);
        if let Some(state) = self.body.state.get(node as usize) {
            state.count_ran();
        }
    }

    /// The node on top of the stack of the nodes ended, taken off.
    fn pop_ended(&mut self) -> Option<u32> {
        let node = self.top;
        let state = self.body.state.get(node as usize)?;
        self.top = state.below();
        Some(node)
    }

    /// `units` units of node `node` done; the last ends it and releases its successors — for
    /// an exclusive node, what it gave applies then, once its children ended.
    fn units_done(&mut self, node: u32, units: u32) -> Option<GraphWork> {
        let body = self.body;
        let state = &body.state.get(node as usize)?.0;
        if state.units_left.fetch_sub(units, Ordering::AcqRel) != units {
            return None;
        }
        // Only an exclusive node stores an outcome; any other node keeps `OUTCOME_CONTINUE`.
        match state.outcome.load(Ordering::Acquire) {
            OUTCOME_REPEAT if !self.failed() => self.rearm(node),
            OUTCOME_END => {
                body.reset(node);
                self.count_ran(node);
                self.state.run.ended_by.store(node + 1, Ordering::Release);
                self.end_run();
                None
            }
            _ => self.end_and_release(node, true),
        }
    }

    /// Node `node` never ran, every unit of it held by its task: the run fails with `code`, and
    /// the node ends without having run — no `finish`, a skip, not a run;
    /// the continuation.
    fn never_ran(&mut self, node: u32, code: ErrorCode) -> Option<GraphWork> {
        self.fail(node, code);
        self.end_and_release(node, false)
    }

    /// Ends node `node` and releases what follows; the continuation.
    fn end_and_release(&mut self, node: u32, ran: bool) -> Option<GraphWork> {
        let base = self.top;
        self.end_node(node, ran);
        let mut cont = None;
        let mut gather = Gather::new(self.shared, self.tunables);
        self.drain(base, &mut cont, &mut gather);
        cont
    }

    /// Releases the successors of the nodes ended on the stack above `base`.
    fn drain(&mut self, base: u32, cont: &mut Option<GraphWork>, gather: &mut Gather) {
        let inline = self.tunables.inline_plans_max.load(Ordering::Relaxed);
        while self.top != base {
            let Some(done) = self.pop_ended() else {
                break;
            };
            let count = t3dd_base::saturated_u32(self.body.successors(done).len());
            let end = count.min(inline);
            if count > end {
                self.post_or_spill(
                    GraphWork::Release {
                        slot: self.index,
                        node: done,
                        start: end,
                        end: count,
                    },
                    true,
                );
            }
            self.release_succs(done, 0, end, cont, gather);
        }
    }

    /// A range of successors of `node` to release, cut in two past `task.inline_plans_max`.
    fn release_range(&mut self, node: u32, start: u32, mut end: u32) -> Option<GraphWork> {
        if node == self.body.source() && self.body.nodes.is_empty() {
            self.end_run();
            return None;
        }
        let inline = self.tunables.inline_plans_max.load(Ordering::Relaxed);
        while end - start > inline {
            let mid = start.midpoint(end);
            self.post_or_spill(
                GraphWork::Release {
                    slot: self.index,
                    node,
                    start: mid,
                    end,
                },
                true,
            );
            end = mid;
        }
        let base = self.top;
        let mut cont = None;
        let mut gather = Gather::new(self.shared, self.tunables);
        self.release_succs(node, start, end, &mut cont, &mut gather);
        self.drain(base, &mut cont, &mut gather);
        cont
    }

    /// Releases successors `start..end` of `node`: each whose last predecessor this is
    /// becomes ready, in the order of the ranks — or, under `task.test.shuffle_seed`, from a
    /// start drawn by the seed.
    fn release_succs(
        &mut self,
        node: u32,
        start: u32,
        end: u32,
        cont: &mut Option<GraphWork>,
        gather: &mut Gather,
    ) {
        let succs = self.body.successors(node);
        let Some(range) = succs.get(start as usize..end as usize) else {
            return;
        };
        let count = range.len();
        let offset = match self.tunables.shuffle() {
            Some(seed) if count > 1 => {
                let mixed = t3dd_base::mix::split_mix(seed ^ self.version(node));
                usize::try_from(mixed % count as u64).unwrap_or(0)
            }
            _ => 0,
        };
        for at in 0..count {
            let Some(&next) = range.get((at + offset) % count) else {
                continue;
            };
            let Some(state) = self.body.state.get(next as usize) else {
                continue;
            };
            if release_one::<Hardware>(&state.preds_left) {
                self.ready(next, cont, gather);
            }
        }
    }

    /// Node `node` is ready (§3.7, point 2): ended on the spot when its run failed, its module
    /// is absent or it is held (suspended, switched off) — no plan, no task, no borrow, and
    /// nothing counted: a skip is read off the steps; planned otherwise.
    /// A step counts as one it ran only at its end, when it ran.
    fn ready(&mut self, node: u32, cont: &mut Option<GraphWork>, gather: &mut Gather) {
        let body = self.body;
        let (Some(spec), Some(state)) =
            (body.nodes.get(node as usize), body.state.get(node as usize))
        else {
            return;
        };
        let absent = spec
            .presence
            .as_ref()
            .is_some_and(|presence| !presence.is_present());
        if self.failed() || absent || body.holds(node, state, &self.state.run.resumes) {
            // No plan in this run (the rule: `NO_PLAN`).
            state.set_plan(NO_PLAN, 0);
            self.end_node(node, false);
            return;
        }
        let (task, posed) = match &spec.task {
            NodeTask::Milestone => {
                let mark = self.state.run.step_mark.load(Ordering::Acquire);
                if state.milestone.take_unit(mark) {
                    self.end_node(node, true);
                }
                return;
            }
            NodeTask::Exclusive(_) => (
                GraphWork::Node {
                    slot: self.index,
                    node,
                    start: 0,
                    end: 0,
                },
                NO_PLAN,
            ),
            NodeTask::Parallel(task) => {
                let participants = self.participants();
                let input = PlanInput {
                    participants,
                    version: self.version(node),
                };
                // A panic in a plan is one of the node's: it ends on
                // the spot, the run goes on or fails by the origin of the node.
                let planned = match std::panic::catch_unwind(AssertUnwindSafe(|| task.plan(&input)))
                {
                    // Past the bounds of the word of a plan: refused, the run fails.
                    Ok(plan)
                        if plan.blocks > MOST_BLOCKS
                            || plan.rows.is_some_and(|rows| rows > MOST_ROWS) =>
                    {
                        self.fail(node, codes::GRAPH_TOO_LARGE);
                        None
                    }
                    Ok(plan) => Some(plan).filter(|plan| plan.blocks > 0),
                    Err(payload) => {
                        self.caught_panic(node, payload);
                        None
                    }
                };
                let Some(plan) = planned else {
                    // No plan in this run (the rule: `NO_PLAN`).
                    state.set_plan(NO_PLAN, 0);
                    self.end_node(node, false);
                    return;
                };
                // The plan and its batch in one word, written once: a reading never mixes a
                // plan with another, nor with the batch of another.
                state.set_plan(plan, self.batch_size(node, plan, participants));
                state.set_unclaimed(plan.blocks);
                state.units_left.store(plan.blocks, Ordering::Release);
                (
                    GraphWork::Node {
                        slot: self.index,
                        node,
                        start: 0,
                        end: plan.blocks,
                    },
                    plan,
                )
            }
        };
        if let Some(thread) = spec.affinity {
            self.post_bound(node, thread, task, spec.band);
            return;
        }
        if cont.is_none() && self.chain {
            *cont = Some(task);
            return;
        }
        let blocks = match task {
            GraphWork::Node { start, end, .. } => end - start,
            _ => 1,
        };
        let wake = gather.wake_for(self.estimate(node, blocks, posed));
        self.post_or_spill(task, wake);
    }

    /// The blocks of a batch of node `node` under `plan`, its plan in this run (§3.7, §3.20):
    /// `max(1, min(k, participants × task.batches_per_participant))` batches of at least
    /// `task.min_blocks_per_batch` blocks, fewer blocks when the learnt cost would pass the
    /// budget of a batch.
    fn batch_size(&self, node: u32, plan: WorkPlan, participants: u32) -> u32 {
        let blocks = plan.blocks;
        let per = self
            .tunables
            .batches_per_participant
            .load(Ordering::Relaxed);
        let least = self.tunables.min_blocks_per_batch.load(Ordering::Relaxed);
        let batches = blocks.min(participants.saturating_mul(per)).max(1);
        let mut size = blocks.div_ceil(batches).max(least);
        let budget = self.shared.tunables.batch_budget_ns.load(Ordering::Relaxed);
        if let Some(cost) = self.estimate(node, 1, plan)
            && budget > 0
            && cost > 0.0
        {
            let fit = (t3dd_base::noise::real(budget) / cost).floor();
            if fit < f64::from(size) {
                size = fit_to_blocks(fit);
            }
        }
        size.clamp(1, blocks.max(1))
    }

    /// Posts the task of a node bound to the attached thread `thread`, in its inbox, where its
    /// place was kept at the installation; a thread attached to the place after it left never
    /// gets it.
    fn post_bound(&mut self, node: u32, thread: AttachedId, task: GraphWork, band: Band) {
        let bits = TaskRef::graph(task).to_bits();
        let code = match push_to_inbox(
            self.shared,
            thread.place,
            Some(thread.attachment.get()),
            bits,
            band,
        ) {
            Inboxed::Pushed => {
                unpark_participant(self.shared, thread.place);
                return;
            }
            Inboxed::Full => crate::participant::codes::INBOX_FULL,
            // The thread left: its inbox went with it.
            Inboxed::Gone => codes::BOUND_THREAD_GONE,
        };
        // Never played: the node ends without having run, its units with it — it held no
        // batch nor child.
        if let Some(next) = self.never_ran(node, code) {
            self.spill(next);
        }
    }

    /// Blocks `start..end` of parallel node `node`: the upper half posted while the range is
    /// past the size of a batch, then the batch run.
    fn blocks(&mut self, node: u32, mut start: u32, mut end: u32) -> Option<GraphWork> {
        let body = self.body;
        let (Some(spec), Some(state)) =
            (body.nodes.get(node as usize), body.state.get(node as usize))
        else {
            return None;
        };
        let NodeTask::Parallel(task) = &spec.task else {
            return None;
        };
        if spec.affinity.is_none() {
            // The plan of this run and its batch, one read of their word.
            let (plan, batch) = state.plan();
            // Keeps the halving loop finite even on a word with no batch.
            let batch = batch.max(1);
            let seed = self.tunables.shuffle();
            // Each half given away decides its wake alone: a fresh gather per half, its
            // threshold read once, and only when the range is cut.
            let mut fresh: Option<Gather> = None;
            while end - start > batch {
                // The middle rounded up: `start < end`, so `start + 1` never overflows.
                let mid = (start + 1).midpoint(end);
                let upper_kept = seed.is_some_and(|seed| {
                    t3dd_base::mix::split_mix(seed ^ u64::from(start)) & 1 == 1
                });
                let (kept, given) = if upper_kept {
                    ((mid, end), (start, mid))
                } else {
                    ((start, mid), (mid, end))
                };
                let mut gather =
                    *fresh.get_or_insert_with(|| Gather::new(self.shared, self.tunables));
                let wake = gather.wake_for(self.estimate(node, given.1 - given.0, plan));
                self.post_or_spill(
                    GraphWork::Node {
                        slot: self.index,
                        node,
                        start: given.0,
                        end: given.1,
                    },
                    wake,
                );
                (start, end) = kept;
            }
        }
        let blocks = end - start;
        // The last batch of a node goes to the fast family: a slow
        // helper gives it back to the global shelf, where it leaves a lone task — only when a
        // worker of frame sleeps or searches to take it at once; otherwise, or refused there,
        // it runs it: never a back and forth.
        if spec.band.is_frame()
            && spec.affinity.is_none()
            && self.occupant == Some(Occupant::ServiceWorker)
            && state.unclaimed() <= blocks
            // Given back once in this step: whoever takes it again runs it.
            && !state.handed_back.swap(false, Ordering::AcqRel)
            && self.slow_helper()
            && {
                state.handed_back.store(true, Ordering::Release);
                true
            }
            && self.hand_back(
                GraphWork::Node {
                    slot: self.index,
                    node,
                    start,
                    end,
                },
                spec.band,
            )
        {
            return None;
        }
        // Written only when set: no write to the line of the node per batch in steady state.
        if state.handed_back.load(Ordering::Relaxed) {
            state.handed_back.store(false, Ordering::Relaxed);
        }
        state.claim(blocks);
        if !state.panicked.load(Ordering::Relaxed) {
            self.run_batch(node, task.as_ref(), start, end);
        }
        self.units_done(node, blocks)
    }

    /// Gives the last batch `work` of `band` back to the fast family, on the global shelf: whether
    /// it took it. Counted before the post: the fast worker may run the batch, and end the run,
    /// before this thread goes on, and who sees the run ended sees the batch counted. The count is
    /// taken back when the shelf is full.
    fn hand_back(&self, work: GraphWork, band: Band) -> bool {
        let graphs = &self.shared.graphs;
        graphs.tail_handoffs.fetch_add(1, Ordering::Relaxed);
        let task = TaskRef::graph(work);
        if post_ref(self.shared, task, band, Poster::Outside, true) != Route::Queued {
            graphs.tail_handoffs.fetch_sub(1, Ordering::Relaxed);
            return false;
        }
        #[cfg(test)]
        crate::participant::hold_at_point(&graphs.hold_handed_back, &graphs.held_handed_back);
        true
    }

    /// Whether this worker of service is a slow helper that leaves a last batch to the fast
    /// family now: the rule on, and a worker of frame asleep or searching.
    fn slow_helper(&self) -> bool {
        let shared = self.shared;
        shared.tunables.tail_fast_only.load(Ordering::Relaxed)
            && shared.tunables.service_helps.load(Ordering::Relaxed)
            && shared.family_size(Family::Frame) > 0
            && (shared.sleep.searching(Family::Frame) > 0
                || !shared.sleep.sleepers[Family::Frame.rank()].is_empty(Ordering::Relaxed))
    }

    /// Runs one batch of a parallel node, under the catch of a panic (§3.24), timed when the
    /// run is (`task.node_timing` as the run read it at its start), or one batch in
    /// `task.cost_sample_period`; the time covers the batch alone, not its zone of the
    /// profiler nor the measures of the probe.
    fn run_batch(&mut self, node: u32, task: &dyn super::spec::FrameTask, start: u32, end: u32) {
        let (Some(place), Some(scratch)) = (self.place, self.scratch) else {
            return;
        };
        let Some(spec) = self.body.nodes.get(node as usize) else {
            return;
        };
        let shared = self.shared;
        let ctx = self.node_context(node, spec.band, place, scratch);
        // `task.node_timing` as the run read it at its start.
        let every = self.state.run.timed.load(Ordering::Relaxed);
        let timed = every || {
            *self.sampler = self.sampler.wrapping_add(1);
            // `task.cost_sample_period` as it is: 0 is refused at start and at `apply`.
            self.sampler
                .is_multiple_of(self.tunables.cost_sample_period.load(Ordering::Relaxed))
        };
        // A zone per batch, named after its node (§3.17): nothing without instrumentation.
        // What it allocates is the scheduler's, outside every measure of the probe.
        let zone = crate::probe::outside(|| {
            let zone = CpuZone::enter(batch_zone_site());
            zone.attach_text(spec.name);
            zone
        });
        let (result, took) = crate::probe::probed(spec.name, || {
            let began = timed.then(|| shared.clock.now());
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| task.run(&ctx, start..end)));
            let took = began.map(|began| shared.clock.now().saturating_since(began));
            (result, took)
        });
        crate::probe::outside(|| drop(zone));
        if let Some(state) = self.body.state.get(node as usize) {
            state.batches.fetch_add(1, Ordering::Relaxed);
            if let Some(took) = took {
                if every {
                    state.run_ns.fetch_add(took.0, Ordering::Relaxed);
                }
                self.learn(node, took, end - start);
            }
        }
        match result {
            Ok(Ok(())) => {}
            Ok(Err(fault)) => self.fail(node, fault.code),
            Err(payload) => self.caught_panic(node, payload),
        }
    }

    /// Learns the cost per row of node `node` from a batch of `blocks` blocks that took
    /// `took` (§3.20), and counts an overrun of the budget of a batch. A batch shorter than a
    /// step of the clock may be read as nothing: it is learnt as the least cost there is, never
    /// left at the zero that says "not learnt", which would be worth a wake.
    fn learn(&self, node: u32, took: NanoDuration, blocks: u32) {
        let Some(state) = self.body.state.get(node as usize) else {
            return;
        };
        let budget = self.shared.tunables.batch_budget_ns.load(Ordering::Relaxed);
        if budget > 0 && took.0 > budget {
            state.overruns.fetch_add(1, Ordering::Relaxed);
            state.longest_ns.fetch_max(took.0, Ordering::Relaxed);
            // Told once per node and per run, at its first overrun: the batches after it
            // touch no line of the signals.
            if state.overruns_run.fetch_add(1, Ordering::Relaxed) == 0 {
                self.shared.signals.raise(
                    crate::diagnostics::Signal::BatchOverran,
                    self.node_word(node),
                );
            }
        }
        let (
            WorkPlan {
                blocks: total,
                rows: Some(rows),
            },
            _,
        ) = state.plan()
        else {
            return;
        };
        if rows == 0 || total == 0 {
            return;
        }
        let rows_here = f64::from(rows) * f64::from(blocks) / f64::from(total);
        if rows_here <= 0.0 {
            return;
        }
        let reading = t3dd_base::noise::real(took.0) / rows_here;
        let old = GraphTunables::real(&state.cost_per_row);
        let weight = GraphTunables::real(&self.tunables.cost_learning_weight);
        let learnt = if old > 0.0 {
            old + weight * (reading - old)
        } else {
            reading
        };
        let learnt = learnt.max(f64::MIN_POSITIVE);
        state
            .cost_per_row
            .store(learnt.to_bits(), Ordering::Relaxed);
    }

    /// Node `node` panicked with `payload`: its stack taken first — nothing that runs after
    /// can put another in its place — then the panic handled and, the first time, written.
    /// The payload is let go last, a panic of its destructor caught: the node still ends.
    fn caught_panic(&mut self, node: u32, payload: Box<dyn Any + Send>) {
        let stack = crate::diagnostics::take_panic_stack();
        if self.panicked(node) {
            self.report_panic(node, t3dd_base::panic_text(payload.as_ref()), stack);
        }
        crate::diagnostics::let_go_caught(payload);
    }

    /// A node panicked (§3.24 point 1): a node of the template, or any system under
    /// `task.panic.on_system = stop`, fails the run in order; a system is otherwise suspended
    /// from the next step, the batches not begun are not taken, once per node and per step.
    fn panicked(&mut self, node: u32) -> bool {
        let Some(spec) = self.body.nodes.get(node as usize) else {
            return false;
        };
        if spec.origin == NodeOrigin::Template || self.tunables.panic_stop.load(Ordering::Relaxed) {
            self.fail(node, codes::NODE_PANICKED);
            return true;
        }
        let Some(state) = self.body.state.get(node as usize) else {
            return false;
        };
        let first = !state.panicked.swap(true, Ordering::AcqRel);
        if first {
            let step = step_of_the_input(self.state);
            state.suspended_step.store(step, Ordering::Relaxed);
            self.body.suspend(node, state);
            self.state.suspensions_changed();
            self.shared.signals.raise(
                crate::diagnostics::Signal::SystemSuspended,
                self.node_word(node),
            );
        }
        first
    }

    /// Writes the panic of node `node` to the journal, at the level `error`: once per node and
    /// per step for a system suspended (its flag was set by the batch that reports). Its
    /// stack, captured by the hook of panics without its symbols (`task.panic.capture_backtrace`,
    /// §3.24 point 1, question 5), is kept in the node: the pump of the topics resolves and
    /// writes it at a service point, off the frame.
    fn report_panic(&self, node: u32, message: &str, stack: Option<Backtrace>) {
        let (Some(spec), Some(state)) = (
            self.body.nodes.get(node as usize),
            self.body.state.get(node as usize),
        ) else {
            return;
        };
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            "the node `{}` of the module `{}` panicked: {}",
            spec.name,
            spec.module,
            message
        );
        if let Some(stack) = stack {
            drop(put_cell(&state.stack, Some(Box::new(stack))));
            self.shared.signals.stack_kept();
        }
    }

    /// Exclusive node `node`: the input borrowed in `&mut`, under the catch of a panic; then
    /// what its outcome asks.
    fn exclusive(&mut self, node: u32) -> Option<GraphWork> {
        let body = self.body;
        let spec = body.nodes.get(node as usize)?;
        let NodeTask::Exclusive(task) = &spec.task else {
            return None;
        };
        let (Some(place), Some(scratch)) = (self.place, self.scratch) else {
            return None;
        };
        let ctx = self.node_context(node, spec.band, place, scratch);
        // A zone per exclusive node, named after it (§3.17): nothing without instrumentation.
        // What it allocates is the scheduler's, outside every measure of the probe.
        let zone = crate::probe::outside(|| {
            let zone = CpuZone::enter(exclusive_zone_site());
            zone.attach_text(spec.name);
            zone
        });
        let has_input = self.state.run.port.load(Ordering::Relaxed) != NO_PORT;
        let result = crate::probe::probed(spec.name, || {
            // Timed only while `task.node_timing` is on, as the run read it at its start: two
            // reads of the clock, none otherwise, inside the zone and the measure of the probe.
            let began = self
                .state
                .run
                .timed
                .load(Ordering::Relaxed)
                .then(|| self.shared.clock.now());
            let result = if has_input {
                // One take and one return: the input comes back whatever the node did.
                self.state.input.pop().map(|mut input| {
                    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                        task.run(&ctx, input.as_mut())
                    }));
                    if let Err(back) = self.state.input.push(input) {
                        drop(back);
                    }
                    result
                })
            } else {
                let mut none = NoInput;
                Some(std::panic::catch_unwind(AssertUnwindSafe(|| {
                    task.run(&ctx, &mut none)
                })))
            };
            // The time, then the measure and the zone, cover the task alone, not what its outcome
            // asks: the time counts neither the zone nor the measure. A node that found its input
            // taken never ran: it keeps no time.
            if result.is_some()
                && let (Some(began), Some(state)) = (began, body.state.get(node as usize))
            {
                let took = self.shared.clock.now().saturating_since(began);
                state.run_ns.fetch_add(took.0, Ordering::Relaxed);
            }
            result
        });
        crate::probe::outside(|| drop(zone));
        let is_final = body.final_node == Some(node);
        let outcome = match result {
            None => {
                // The input taken: the node never ran — it ends without having run, its unit
                // with it, and it posted no child.
                return self.never_ran(node, codes::INPUT_BUSY);
            }
            Some(Err(payload)) => {
                self.caught_panic(node, payload);
                OUTCOME_CONTINUE
            }
            Some(Ok(Err(fault))) => {
                self.fail(node, fault.code);
                OUTCOME_CONTINUE
            }
            Some(Ok(Ok(ExclusiveOutcome::Continue))) => OUTCOME_CONTINUE,
            Some(Ok(Ok(ExclusiveOutcome::RepeatStep))) if is_final => OUTCOME_REPEAT,
            Some(Ok(Ok(ExclusiveOutcome::Finish))) if is_final => OUTCOME_FINISH,
            Some(Ok(Ok(ExclusiveOutcome::RepeatStep | ExclusiveOutcome::Finish))) => {
                self.fail(node, codes::REPEAT_NOT_FINAL);
                OUTCOME_CONTINUE
            }
            Some(Ok(Ok(ExclusiveOutcome::EndRun))) => OUTCOME_END,
        };
        // Applied at its last unit: now, or when its last child ends.
        if let Some(state) = body.state.get(node as usize) {
            state.outcome.store(outcome, Ordering::Release);
        }
        self.units_done(node, 1)
    }

    /// The final node arms the next step (§3.7, point 5): its counter set back, the base of
    /// versions moved by the number of nodes, the count of nodes set again, the roots
    /// released on this same worker — no allocation, no queue, no conductor.
    fn rearm(&mut self, node: u32) -> Option<GraphWork> {
        let body = self.body;
        body.reset(node);
        let run = &self.state.run;
        run.step_mark.fetch_add(1, Ordering::AcqRel);
        run.resumes
            .store(body.resumes.published(), Ordering::Relaxed);
        self.count_ran(node);
        run.steps.fetch_add(1, Ordering::Relaxed);
        run.version_base
            .fetch_add(u64::from(body.len()), Ordering::Relaxed);
        // Every node of the step counted itself out before: the swap acquires their writes.
        rearm_count::<Hardware>(&run.remaining, body.len());
        let roots = u32::try_from(body.successors(body.source()).len()).unwrap_or(0);
        self.release_range(body.source(), 0, roots)
    }

    /// The run ends (§3.8): its outcome and report made, the slot free again, the waiter
    /// woken, the run armed after it started, then the input given to the port of end, on
    /// this worker.
    fn end_run(&mut self) {
        let shared = self.shared;
        let graphs = &shared.graphs;
        let body = self.body;
        let run = &self.state.run;
        let failure = run.failure.load(Ordering::Acquire);
        let ended_by = run.ended_by.load(Ordering::Acquire);
        let node_at = |node: u64| body.nodes.get(usize::try_from(node).unwrap_or(usize::MAX));
        let steps = run.steps.load(Ordering::Relaxed);
        let outcome = if failure != 0 {
            let failing = node_at((failure >> HALF_WORD) - 1);
            RunOutcome::Failed {
                node: failing.map_or("", |spec| spec.name),
                origin: failing.map_or(NodeOrigin::System, |spec| spec.origin),
                code: graphs
                    .take_failure_code(self.index)
                    .unwrap_or(codes::NODE_PANICKED),
            }
        } else if ended_by != 0 {
            RunOutcome::Ended {
                node: node_at(u64::from(ended_by - 1)).map_or("", |spec| spec.name),
                steps_completed: steps,
            }
        } else {
            RunOutcome::Done
        };
        if ended_by != 0 {
            // Ended early: the nodes that did not end are set back too, so that the next run
            // finds every counter at its start. No node runs now: those
            // before the barrier that ended the run ended, those after it never began. Its
            // milestones armed past its mark: a signal that comes after plays nothing of it.
            for node in 0..body.len() {
                body.reset(node);
            }
            arm_past(body.milestone_words(), &run.step_mark);
        }
        let mut batches = 0_u32;
        let mut overruns = 0_u32;
        // The plan and the time of each node in this run, kept for `task.graph.get`: written
        // here, once per node and per run, read off the frame.
        // Timed or not as the run read `task.node_timing` at its start, for all of it.
        let timed = run.timed.load(Ordering::Relaxed);
        // The steps this run played — its first, and those `RepeatStep` played again — counted
        // before the runs of its nodes, behind a fence that a reading of a `runs` acquires: a
        // reading that takes `runs`, then `steps_total`, never finds more runs than steps.
        // One writer: the end of the one run of the body in flight.
        body.steps_total
            .fetch_add(u64::from(steps) + 1, Ordering::Relaxed);
        core::sync::atomic::fence(Ordering::Release);
        for state in body.state.iter() {
            let ran = state.batches.swap(0, Ordering::Relaxed);
            batches = batches.saturating_add(ran);
            overruns = overruns.saturating_add(state.overruns_run.swap(0, Ordering::Relaxed));
            state.last_batches.store(ran, Ordering::Relaxed);
            if ran == 0 {
                // No batch in this run: no plan of it (the rule: `NO_PLAN`).
                state.set_plan(NO_PLAN, 0);
            }
            // Only a timed run adds to the sum, and its end takes it back to zero: a run not
            // timed finds it at zero and leaves it there.
            let took = timed.then(|| state.run_ns.swap(0, Ordering::Relaxed).min(NOT_TIMED - 1));
            state
                .last_ns
                .store(took.unwrap_or(NOT_TIMED), Ordering::Relaxed);
            // A node that ran in no step of the run writes nothing more: its skips are read off
            // the steps. One writer of each, this end: a read and a write.
            let ran_steps = state.ran_in_run.load(Ordering::Relaxed);
            if ran_steps != 0 {
                state.ran_in_run.store(0, Ordering::Relaxed);
                let runs = state.runs.load(Ordering::Relaxed);
                state
                    .runs
                    .store(runs.saturating_add(u64::from(ran_steps)), Ordering::Relaxed);
                if let Some(took) = took {
                    let total = state.total_ns.load(Ordering::Relaxed);
                    state.total_ns.store(
                        if total == NOT_TIMED {
                            took
                        } else {
                            total.saturating_add(took).min(NOT_TIMED - 1)
                        },
                        Ordering::Relaxed,
                    );
                }
            }
        }
        let report = RunReport {
            steps,
            nodes_run: run.nodes_run.load(Ordering::Relaxed),
            nodes_skipped: run.nodes_skipped.load(Ordering::Relaxed),
            batches,
            overruns,
            version_base_end: VersionBase(
                run.version_base.load(Ordering::Relaxed) + u64::from(body.len()),
            ),
        };
        let input = self.state.input.pop();
        let port = run.port.load(Ordering::Relaxed);
        let band = band_at(run.band.load(Ordering::Relaxed));
        // The base the slot keeps, for a run armed after this one.
        run.version_base
            .store(report.version_base_end.0, Ordering::Relaxed);
        let node_text = |node: u64| {
            body.state
                .get(usize::try_from(node).unwrap_or(usize::MAX))
                .map_or(NO_TEXT, |state| state.name.load(Ordering::Relaxed))
        };
        let words = match outcome {
            RunOutcome::Done => OutcomeWords::DONE,
            RunOutcome::Ended {
                steps_completed, ..
            } => OutcomeWords::ended(node_text(u64::from(ended_by - 1)), steps_completed),
            RunOutcome::Failed { code, origin, .. } => OutcomeWords::failed_at(
                node_text((failure >> HALF_WORD) - 1),
                graphs.code_text(code),
                origin,
            ),
        };
        let generation = run.generation.load(Ordering::Acquire);
        self.state.outcome.write(generation, words);
        let after = close_run(&RunWords::of(run));
        wake_run_waiter(shared, run, generation);
        // A lane stopped on this run goes on: one read when none waits.
        crate::lane::runs_closed(shared);
        if band.is_frame() {
            close_frame_run(shared);
        }
        if after != 0 {
            start_armed(shared, after);
        }
        if port != NO_PORT
            && let Some(input) = input
            && let Some(cell) = graphs.port(port)
            && let Some(port) = cell.as_ref()
            && let Err(payload) = std::panic::catch_unwind(AssertUnwindSafe(|| {
                port.finish(input, &report, outcome);
            }))
        {
            // The port panicked: the worker lives on; the input went with the port's call. Its
            // stack is not reported: dropped here rather than kept until the next panic.
            drop(crate::diagnostics::take_panic_stack());
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "a port of end panicked: {}",
                t3dd_base::panic_text(payload.as_ref())
            );
        }
    }
}

/// The words of the run of a slot its close moves. Over the atomics `A`: the hardware's in the
/// engine, the model checker's in its model.
pub(super) struct RunWords<'a, A: Atomics = Hardware> {
    pub(super) generation: &'a A::U64,
    pub(super) after: &'a A::U64,
    pub(super) busy: &'a A::Bool,
    pub(super) closed: &'a A::U64,
    pub(super) failure: &'a A::U64,
}

impl<'a> RunWords<'a> {
    /// The words of `run`.
    fn of(run: &'a RunState) -> Self {
        Self {
            generation: &run.generation,
            after: &run.after,
            busy: &run.busy,
            closed: &run.closed,
            failure: &run.failure,
        }
    }
}

/// Closes the run in flight of a slot: its generation moved, the run armed after it taken,
/// the slot freed, then the count of closed runs moved to it — read done only once the slot
/// is free, so that whoever waited may start the next run at once; never backwards, since the
/// end of the next run may pass this one. The run armed after it, by
/// its mark; 0: none.
pub(super) fn close_run<A: Atomics>(run: &RunWords<'_, A>) -> u64 {
    let closing = run.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let after = run.after.swap(0, Ordering::SeqCst);
    run.busy.store(false, Ordering::Release);
    run.closed.fetch_max(closing, Ordering::SeqCst);
    after
}

/// A run armed after another and refused at its start, failed at once without a node: its
/// fault, how it ended (`words`), then its close — the slot freed only once all is written, so
/// that a run launched on it meanwhile never finds this one's fault. The
/// run armed after it, by its mark; 0: none.
pub(super) fn fail_refused<A: Atomics>(
    run: &RunWords<'_, A>,
    outcome: &KeptOutcome<A>,
    words: OutcomeWords,
) -> u64 {
    run.failure.store(1 << HALF_WORD, Ordering::Release);
    outcome.write(run.generation.load(Ordering::Acquire), words);
    close_run(run)
}

/// Starts the run armed after another, by its mark: on the global shelf of its band. Refused,
/// it ends at once, failed, so that its waiter is never left waiting — and the run armed
/// after it in turn, by this same loop: no run armed is ever left busy.
fn start_armed(shared: &Shared, first: u64) {
    let mut mark = first;
    while mark != 0 {
        let index = t3dd_base::saturated_u32_of((mark >> HALF_WORD).saturating_sub(1));
        let band = band_at(u8::try_from(mark & BAND_BITS).unwrap_or(0));
        let Some(state) = shared.graphs.slot(index) else {
            return;
        };
        let slot = GraphSlot {
            index,
            generation: state.reservation.load(Ordering::Acquire),
        };
        let base = VersionBase(state.run.version_base.load(Ordering::Relaxed));
        let armed = RunStart {
            slot,
            band,
            base,
            input: None,
            port: None,
            poster: Poster::Outside,
            armed: true,
        };
        // Refused: its outcome names why — a queue full, a body held, a graph gone.
        let Err((error, _)) = start(shared, armed) else {
            return;
        };
        let code = error.code();
        let run = &state.run;
        shared.graphs.set_failure_code(index, code);
        let words = OutcomeWords::failed(NO_TEXT, shared.graphs.code_text(code));
        let generation = run.generation.load(Ordering::Acquire);
        mark = fail_refused(&RunWords::of(run), &state.outcome, words);
        wake_run_waiter(shared, run, generation);
        crate::lane::runs_closed(shared);
    }
}

/// A whole number of blocks from a count that fits the budget: at least one, at most
/// `MOST_BLOCKS`.
fn fit_to_blocks(fit: f64) -> u32 {
    // Clamped to the range of a count of blocks first: the conversion only drops the fraction.
    fit.clamp(1.0, f64::from(MOST_BLOCKS)) as u32
}

/// The mark of step of the input of the run of `state`, 0 for a run without input or a mark that
/// panics. Read while no exclusive node runs (a parallel node, or the exclusive one that
/// panicked, its input back): taken out and put back, by one node at a time. Another that
/// panicked at the same moment waits for its turn, never reads 0 for an input held.
/// On the way of a panic only.
fn step_of_the_input(state: &SlotState) -> u64 {
    let run = &state.run;
    if run.port.load(Ordering::Relaxed) == NO_PORT {
        return 0;
    }
    let input = &state.input;
    // One reader at a time: an input not found during its turn is not there.
    let mut wait = crate::atomics::Backoff::default();
    while run.input_read.swap(true, Ordering::Acquire) {
        wait.snooze();
    }
    let marked = input.pop().map(|taken| {
        let marked = std::panic::catch_unwind(AssertUnwindSafe(|| taken.step_mark()));
        if let Err(back) = input.push(taken) {
            drop(back);
        }
        marked
    });
    run.input_read.store(false, Ordering::Release);
    match marked {
        None => 0,
        Some(Ok(step)) => step,
        Some(Err(payload)) => {
            // A mark that panics reads 0; its stack, not reported, is let go. The input is
            // back and the turn given: the destructor of the payload holds neither.
            drop(crate::diagnostics::take_panic_stack());
            crate::diagnostics::let_go_caught(payload);
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use core::ops::Range;
    use core::sync::atomic::Ordering;

    use super::{Exec, GraphWork, NO_NODE, RunOutcome};
    use crate::fixed::TaskPayload;
    use crate::graph::{
        FrameTask, GraphSpec, NodeKind, NodeSpec, PlanInput, TaskFault, VersionBase, WorkPlan,
    };
    use crate::participant::{
        AttachedRole, Count, Scheduler, SchedulerConfig, TaskContext, TaskError,
    };
    use crate::queue::Band;
    use crate::test_support::{AlwaysPanics, IdleBlocks, threadless_on_one_core};
    use crate::threads::CoreOccupancy;

    /// The fewest places of a global shelf its setting admits: the tests fill it soon.
    const FEWEST_GLOBAL: u32 = *crate::commands::TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start();

    /// A range of successors no queue took is named by the first successor it did not
    /// release, never by the virtual source.
    #[test]
    fn a_release_refused_names_its_first_successor() {
        let node = |name| {
            NodeSpec::new(
                name,
                t3dd_base::test_support::TEST_MODULE,
                NodeKind::Parallel(Box::new(IdleBlocks::new(1))),
            )
        };
        on_a_full_shelf(
            vec![node("first"), node("second")],
            |_, me, slot, ticket, exec| {
                let body = exec.body;
                let roots = u32::try_from(body.successors(body.source()).len()).unwrap_or(0);
                exec.refused(GraphWork::Release {
                    slot: slot.index,
                    node: body.source(),
                    start: 0,
                    end: roots,
                });
                assert_eq!(
                    me.is_done(ticket),
                    Some(RunOutcome::Failed {
                        node: "first",
                        origin: crate::graph::NodeOrigin::System,
                        code: crate::participant::codes::QUEUE_FULL,
                    })
                );
                assert!(exec.state.run.closed.load(Ordering::Acquire) > 0);
            },
        );
    }

    /// The batches of a node follow `task.batches_per_participant`: 64 blocks for two participants
    /// make twice as many batches, each half as large, with four batches each as with two. Fault to
    /// see failing: the count of batches of the declaration kept.
    #[test]
    fn a_node_is_cut_in_the_batches_a_participant_asked() {
        const PLAN: WorkPlan = WorkPlan {
            blocks: 64,
            rows: None,
        };
        let node = NodeSpec::new(
            "cut",
            t3dd_base::test_support::TEST_MODULE,
            NodeKind::Parallel(Box::new(IdleBlocks::new(1))),
        );
        on_a_full_shelf(vec![node], |_, _, _, _, exec| {
            let sizes = [2, 4].map(|per| {
                let mut config = SchedulerConfig::for_tests(0, 0).graph;
                config.batches_per_participant = per;
                config.min_blocks_per_batch = 1;
                exec.tunables.apply(&config);
                exec.batch_size(0, PLAN, 2)
            });
            assert_eq!(sizes, [16, 8]);
        });
    }

    /// A batch the clock read as nothing teaches a cost, next to nothing, and the readings after
    /// it are averaged with it. Fault seen failing: the zero stored as read, which says "not
    /// learnt" — a node lighter than a step of the clock was worth a wake.
    #[test]
    fn a_batch_read_as_nothing_teaches_a_cost() {
        const ROW: WorkPlan = WorkPlan {
            blocks: 1,
            rows: Some(1),
        };
        let light = NodeSpec::new(
            "light",
            t3dd_base::test_support::TEST_MODULE,
            NodeKind::Parallel(Box::new(IdleBlocks::new(1))),
        );
        on_a_full_shelf(vec![light], |_, _, _, _, exec| {
            let Some(state) = exec.body.state.first() else {
                panic!("no node");
            };
            state.set_plan(ROW, 1);
            assert_eq!(exec.estimate(0, 1, ROW), None, "nothing learnt yet");
            exec.learn(0, t3dd_base::NanoDuration(0), 1);
            let nothing = exec.estimate(0, 1, ROW);
            assert!(
                nothing.is_some_and(|cost| cost < 1.0),
                "a reading of nothing left the cost at {nothing:?}"
            );
            exec.learn(0, t3dd_base::NanoDuration(100), 1);
            let averaged = exec.estimate(0, 1, ROW);
            assert!(
                averaged.is_some_and(|cost| cost > 1.0 && cost < 100.0),
                "a reading of 100 ns after one of nothing gave {averaged:?}"
            );
        });
    }

    /// The last batch a slow helper gives back is counted before the fast worker can run it: the
    /// helper held right after its post, the fast worker runs the batch and ends the run, and who
    /// sees the run ended reads the batch counted. Fault seen failing: the count after the post.
    #[test]
    fn a_batch_given_back_is_counted_before_its_run_ends() {
        use std::sync::Arc;
        use t3dd_base::test_support::{Lift, TEST_MODULE};

        use crate::graph::ExclusiveOutcome;
        use crate::participant::{Occupant, hold_at_point, staying_parked, until};
        use crate::test_support::{exclusive_node, installed, reserved_slot};

        let mut config = SchedulerConfig::for_tests(1, 1);
        config.service_helps_frame = crate::Choice::On;
        // The class of the helper never keeps it off the cores of a loaded machine.
        config.service_class = Some(t3dd_topology::ThreadClass::Standard);
        let machine =
            t3dd_topology::CpuTopology::given_levels(&[("Performance", 2), ("Efficiency", 2)])
                .unwrap_or_else(|error| panic!("a machine of two levels: {error}"));
        let scheduler = Scheduler::start(&config, &machine)
            .unwrap_or_else(|error| panic!("no scheduler: {error}"));
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("not attached: {error}"));
        let flag = || Arc::new(core::sync::atomic::AtomicBool::new(false));
        let raised = |flag: &core::sync::atomic::AtomicBool| until(|| flag.load(Ordering::Acquire));

        // The fast worker held: the slow helper takes the first of the two runs, up to its gate.
        let (busy, busy_begun) = (flag(), flag());
        let busy_held = Lift::holding(&busy);
        let (hold, begun) = (Arc::clone(&busy), Arc::clone(&busy_begun));
        let posted = scheduler.spawn_boxed(
            Band::Frame,
            crate::fixed::TaskTraits::default(),
            Box::new(move |_| {
                hold_at_point(&hold, &begun);
            }),
        );
        assert!(posted.is_ok() && raised(&busy_begun));
        let (gate, gate_reached) = (flag(), flag());
        let gate_shut = Lift::holding(&gate);
        let (shut, reached) = (Arc::clone(&gate), Arc::clone(&gate_reached));
        let gate_node = exclusive_node("gate", TEST_MODULE, move |_, _| {
            hold_at_point(&shut, &reached);
            Ok(ExclusiveOutcome::Continue)
        });
        let last = NodeSpec::new(
            "last",
            TEST_MODULE,
            NodeKind::Parallel(Box::new(IdleBlocks::new(1))),
        );
        let nothing = exclusive_node("nothing", TEST_MODULE, |_, _| Ok(ExclusiveOutcome::Finish));
        let [ticket, _] = [vec![gate_node, last], vec![nothing]].map(|nodes| {
            let slot = reserved_slot(&scheduler);
            installed(&scheduler, slot, GraphSpec::new("test", nodes));
            me.run_graph(slot, Band::Frame, VersionBase(0))
                .unwrap_or_else(|error| panic!("refused: {error}"))
        });
        assert!(raised(&gate_reached), "the slow helper never took the run");

        // The fast worker plays the other run and sleeps: the last batch goes back to it.
        let graphs = &scheduler.shared.graphs;
        let handed_back = Lift::holding(&graphs.hold_handed_back);
        drop(busy_held);
        assert!(until(|| staying_parked(&scheduler, Occupant::FrameWorker)));
        drop(gate_shut);
        assert!(until(|| me.is_done(ticket).is_some()));
        assert_eq!(me.is_done(ticket), Some(RunOutcome::Done));
        assert!(raised(&graphs.held_handed_back), "no batch was given back");
        assert_eq!(scheduler.status().graph_tail_handoffs, 1);
        drop(handed_back);
    }

    /// A run of a graph of `nodes` in flight on a scheduler without threads, its start left in
    /// the queue of the test thread, never played, and the global shelf full: `check` is given
    /// the scheduler, the test thread, the slot, the ticket of the run and an `Exec` of it,
    /// played from outside.
    fn on_a_full_shelf(
        nodes: Vec<NodeSpec>,
        check: impl FnOnce(
            &Scheduler,
            &mut crate::participant::AttachedThread,
            crate::graph::GraphSlot,
            super::RunTicket,
            &mut Exec<'_>,
        ),
    ) {
        let (scheduler, mut me) =
            attached_alone(|config| config.global_queue_slots = Count::Set(FEWEST_GLOBAL));
        let slot = crate::test_support::reserved_slot(&scheduler);
        crate::test_support::installed(&scheduler, slot, GraphSpec::new("test", nodes));
        let Ok(ticket) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        // The global shelf full: a task posted from outside is refused.
        while scheduler
            .spawn_fixed(
                &crate::test_support::DOES_NOTHING,
                TaskPayload::default(),
                Band::Frame,
            )
            .is_ok()
        {}
        assert_eq!(
            scheduler.spawn_fixed(
                &crate::test_support::DOES_NOTHING,
                TaskPayload::default(),
                Band::Frame
            ),
            Err(TaskError::QueueFull)
        );
        let shared = &scheduler.shared;
        let Some(state) = shared.graphs.slot(slot.index) else {
            panic!("no state");
        };
        let Some(body) = state.body.try_borrow().ok().and_then(|body| body.clone()) else {
            panic!("no body");
        };
        let (mut spill, mut spill_high, mut sampler) = (Vec::new(), 0, 0);
        let mut exec = Exec {
            shared,
            tunables: &shared.graphs.tunables,
            place: None,
            chain: false,
            scratch: None,
            index: slot.index,
            state,
            body: &body,
            top: NO_NODE,
            spill: &mut spill,
            spill_high: &mut spill_high,
            sampler: &mut sampler,
            occupant: None,
        };
        check(&scheduler, &mut me, slot, ticket, &mut exec);
    }

    /// A scheduler without threads, with a global shelf of `FEWEST_GLOBAL` places, the calling
    /// thread attached, and a graph of a milestone installed.
    fn with_milestone() -> (
        Scheduler,
        crate::participant::AttachedThread,
        crate::graph::GraphSlot,
    ) {
        with_graph(Vec::new())
    }

    /// A scheduler without workers, with a global shelf of `FEWEST_GLOBAL` places, the test
    /// thread attached, and a graph of `before`, then a milestone named `loaded`, installed.
    fn with_graph(
        before: Vec<NodeSpec>,
    ) -> (
        Scheduler,
        crate::participant::AttachedThread,
        crate::graph::GraphSlot,
    ) {
        with_config(
            |config| config.global_queue_slots = Count::Set(FEWEST_GLOBAL),
            before,
        )
    }

    /// A scheduler without workers nor threads, on `SchedulerConfig::for_tests(0, 0)` changed by
    /// `change`, on a machine of one core, and the test thread attached to it.
    fn attached_alone(
        change: impl FnOnce(&mut SchedulerConfig),
    ) -> (Scheduler, crate::participant::AttachedThread) {
        let mut config = SchedulerConfig::for_tests(0, 0);
        change(&mut config);
        let scheduler = threadless_on_one_core(&config);
        let Ok(me) = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        else {
            panic!("not attached");
        };
        (scheduler, me)
    }

    /// `with_graph` with the global shelf by default, and the settings `change` makes: the
    /// scheduler of `attached_alone`, a graph of `before` then the milestone `loaded`, installed.
    fn with_config(
        change: impl FnOnce(&mut SchedulerConfig),
        before: Vec<NodeSpec>,
    ) -> (
        Scheduler,
        crate::participant::AttachedThread,
        crate::graph::GraphSlot,
    ) {
        let (scheduler, me) = attached_alone(change);
        let mut nodes = before;
        nodes.push(NodeSpec::new(
            "loaded",
            t3dd_base::test_support::TEST_MODULE,
            NodeKind::Milestone,
        ));
        let slot = crate::test_support::reserved_slot(&scheduler);
        crate::test_support::installed(&scheduler, slot, GraphSpec::new("test", nodes));
        (scheduler, me, slot)
    }

    /// A start armed after another run, refused by a full shelf, keeps its slot busy: whoever
    /// armed it writes its failure, its generation and its close before it frees it;
    /// a launch meanwhile is refused, never marked failed.
    #[test]
    fn an_armed_start_refused_keeps_its_slot() {
        let (scheduler, _me, slot) = with_milestone();
        let shared = &scheduler.shared;
        while scheduler
            .spawn_fixed(
                &crate::test_support::DOES_NOTHING,
                TaskPayload::default(),
                Band::Frame,
            )
            .is_ok()
        {}
        let Some(state) = shared.graphs.slot(slot.index) else {
            panic!("no state");
        };
        // Armed: its slot taken by whoever armed it.
        state.run.busy.store(true, Ordering::Release);
        let armed = super::RunStart {
            slot,
            band: Band::Frame,
            base: crate::graph::VersionBase(0),
            input: None,
            port: None,
            poster: crate::participant::Poster::Outside,
            armed: true,
        };
        assert!(super::start(shared, armed).is_err());
        assert!(
            state.run.busy.load(Ordering::Acquire),
            "a refused armed start freed its slot before its failure was written"
        );
    }

    /// The milestone of the graph of `with_graph`, after `before` nodes.
    fn loaded(slot: crate::graph::GraphSlot, before: u32) -> super::MilestoneRef {
        super::MilestoneRef {
            slot,
            node: crate::participant::NodeRank(before),
        }
    }

    /// Pumps the test thread until the run of `ticket` ended, a bounded number of times: how
    /// it ended, if it did.
    fn pumped(
        me: &mut crate::participant::AttachedThread,
        ticket: super::RunTicket,
    ) -> Option<RunOutcome> {
        for _ in 0..1_000 {
            if let Some(outcome) = me.is_done(ticket) {
                return Some(outcome);
            }
            let _ = me.pump(t3dd_base::NanoDuration(1_000_000));
        }
        me.is_done(ticket)
    }

    /// A participant that meets the cell of the body held an instant — an installation or a
    /// release about to be refused — plays its tasks a moment later, never drops them: the
    /// signal of the milestone gives its count back, and the run ends.
    #[test]
    fn a_task_met_by_a_held_cell_is_played_later() {
        let (scheduler, mut me, slot) = with_milestone();
        let shared = &scheduler.shared;
        let Some(state) = shared.graphs.slot(slot.index) else {
            panic!("no state");
        };
        // The run in flight, its start not played yet: no participant keeps the body.
        let Ok(ticket) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        assert_eq!(scheduler.signal_milestone(loaded(slot, 0)), Ok(()));
        assert_eq!(state.run.signals.load(Ordering::Acquire), 1);
        // The cell held while the test thread meets the start and the signal.
        let Ok(held) = state.body.try_borrow_mut() else {
            panic!("the cell is taken");
        };
        let _ = me.pump(t3dd_base::NanoDuration(1_000_000));
        drop(held);
        assert_eq!(pumped(&mut me, ticket), Some(RunOutcome::Done));
        assert_eq!(
            state.run.signals.load(Ordering::Acquire),
            0,
            "a signal dropped on a held cell stays counted for ever"
        );
    }

    /// An exclusive node that ends the run.
    struct Ends;

    impl crate::graph::ExclusiveTask for Ends {
        fn run(
            &self,
            _: &TaskContext<'_>,
            _: &mut dyn crate::graph::RunInput,
        ) -> Result<crate::graph::ExclusiveOutcome, TaskFault> {
            Ok(crate::graph::ExclusiveOutcome::EndRun)
        }
    }

    /// A run ended early (`EndRun`) by a barrier before its milestone, left armed in the step of
    /// the run; the slot taken again as a release takes it: a signal that comes then is
    /// refused, and plays nothing of the run ended — never a second close.
    #[test]
    fn a_signal_after_an_early_end_plays_nothing() {
        let (scheduler, mut me, slot) = with_graph(vec![NodeSpec::new(
            "ends",
            t3dd_base::test_support::TEST_MODULE,
            NodeKind::Exclusive(Box::new(Ends)),
        )]);
        let shared = &scheduler.shared;
        let Some(state) = shared.graphs.slot(slot.index) else {
            panic!("no state");
        };
        let Ok(ticket) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        let ended = pumped(&mut me, ticket);
        assert!(
            matches!(ended, Some(RunOutcome::Ended { node: "ends", .. })),
            "{ended:?}"
        );
        let generation = state.run.generation.load(Ordering::Acquire);
        // The slot taken, as a release takes it, while the host signals.
        state.run.busy.store(true, Ordering::Release);
        let signal = scheduler.signal_milestone(loaded(slot, 1));
        let _ = me.pump(t3dd_base::NanoDuration(1_000_000));
        state.run.busy.store(false, Ordering::Release);
        assert_eq!(
            state.run.generation.load(Ordering::Acquire),
            generation,
            "a signal after an early end closed the run again"
        );
        assert_refused_uncounted(signal, state);
    }

    /// A body installed is armed past the mark of its slot: a signal before its first run is
    /// refused, even while a release holds the slot.
    #[test]
    fn a_signal_before_the_first_run_is_refused() {
        let (scheduler, _me, slot) = with_milestone();
        let Some(state) = scheduler.shared.graphs.slot(slot.index) else {
            panic!("no state");
        };
        assert_refused_in_a_release(&scheduler, state, slot);
    }

    /// A start refused after it opened its step (every queue full) arms its milestones past
    /// that step before it frees its slot: a signal while a release takes the slot is
    /// refused, counts nothing, and the release that follows is not refused for it.
    #[test]
    fn a_signal_after_a_refused_start_plays_nothing() {
        let (scheduler, mut me, slot) = with_milestone();
        let shared = &scheduler.shared;
        let Some(state) = shared.graphs.slot(slot.index) else {
            panic!("no state");
        };
        while scheduler
            .spawn_fixed(
                &crate::test_support::DOES_NOTHING,
                TaskPayload::default(),
                Band::Frame,
            )
            .is_ok()
        {}
        let start = super::RunStart {
            slot,
            band: Band::Frame,
            base: VersionBase(0),
            input: None,
            port: None,
            poster: crate::participant::Poster::Outside,
            armed: false,
        };
        assert!(matches!(
            super::start(shared, start),
            Err((crate::graph::GraphError::Task(TaskError::QueueFull), _))
        ));
        // The queues emptied, then the slot taken as a release takes it, while the host
        // signals.
        let _ = me.pump(t3dd_base::NanoDuration(1_000_000));
        assert_refused_in_a_release(&scheduler, state, slot);
        assert_eq!(scheduler.release_graph_slot(slot), Ok(()));
    }

    /// The signal of a milestone `signal` was refused, and the run of `state` counted none.
    fn assert_refused_uncounted(
        signal: Result<(), crate::graph::GraphError>,
        state: &crate::graph::table::SlotState,
    ) {
        assert_eq!(
            signal,
            Err(crate::graph::GraphError::MilestoneRefused),
            "a signal was taken out of a run"
        );
        assert_eq!(state.run.signals.load(Ordering::Acquire), 0);
    }

    /// The slot `slot` of `state` taken, as a release takes it, while the host signals its first
    /// milestone: the signal is refused and counts nothing.
    fn assert_refused_in_a_release(
        scheduler: &Scheduler,
        state: &crate::graph::table::SlotState,
        slot: crate::graph::GraphSlot,
    ) {
        state.run.busy.store(true, Ordering::Release);
        let signal = scheduler.signal_milestone(loaded(slot, 0));
        state.run.busy.store(false, Ordering::Release);
        assert_refused_uncounted(signal, state);
    }

    /// A port of end that counts the inputs that came back.
    struct Counts(std::sync::Arc<core::sync::atomic::AtomicU32>);

    /// A port that counts the inputs that came back, registered on `scheduler`: their count, and
    /// the port.
    fn counting_port(
        scheduler: &Scheduler,
    ) -> (
        std::sync::Arc<core::sync::atomic::AtomicU32>,
        crate::graph::PortId,
    ) {
        let back = std::sync::Arc::new(core::sync::atomic::AtomicU32::new(0));
        let Ok(port) =
            scheduler.register_port(std::sync::Arc::new(Counts(std::sync::Arc::clone(&back))))
        else {
            panic!("no port");
        };
        (back, port)
    }

    impl super::CompletionPort for Counts {
        fn finish(&self, _: Box<dyn crate::graph::RunInput>, _: &super::RunReport, _: RunOutcome) {
            self.0.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Holds the cell of a port from another thread an instant — 20 ms — then lets it go; back
    /// once it is held.
    fn hold_port<'s, 'e>(
        scope: &'s std::thread::Scope<'s, 'e>,
        cell: &'e atomic_refcell::AtomicRefCell<Option<std::sync::Arc<dyn super::CompletionPort>>>,
        held: &'e std::sync::atomic::AtomicBool,
    ) {
        held.store(false, Ordering::Release);
        scope.spawn(move || {
            let Ok(_place) = cell.try_borrow_mut() else {
                panic!("the place is taken");
            };
            held.store(true, Ordering::Release);
            std::thread::sleep(core::time::Duration::from_millis(20));
        });
        assert!(
            t3dd_base::test_support::until_within(
                t3dd_base::test_support::TEST_WAIT_LIMIT,
                core::time::Duration::ZERO,
                &mut || held.load(Ordering::Acquire)
            ),
            "the cell of the port never held"
        );
    }

    /// The cell of a port held an instant — as a registration or an unregistration holds it —
    /// while a run starts through it and while it ends through it: the start never takes it
    /// for a port absent, and the end gives it its input all the same.
    #[test]
    fn a_port_held_an_instant_still_gets_its_input() {
        let (scheduler, mut me, slot) = with_milestone();
        let shared = &scheduler.shared;
        let (back, port) = counting_port(&scheduler);
        let Some(cell) = shared.graphs.ports.get(usize::from(port.0)) else {
            panic!("no place");
        };
        let held = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            // Held while the run starts through it.
            hold_port(scope, cell, &held);
            let Ok(ticket) = me.run_graph_owned(
                slot,
                Band::Frame,
                VersionBase(0),
                Box::new(crate::graph::NoInput),
                port,
            ) else {
                panic!("a port held an instant was taken for one absent");
            };
            assert_eq!(scheduler.signal_milestone(loaded(slot, 0)), Ok(()));
            // Held while the run ends through it.
            hold_port(scope, cell, &held);
            assert_eq!(pumped(&mut me, ticket), Some(RunOutcome::Done));
        });
        assert_eq!(
            back.load(Ordering::Acquire),
            1,
            "the input of a run was dropped for a port held an instant"
        );
    }

    /// A run armed after another, refused at its start because its body is held, names that
    /// cause in its outcome — not a queue full.
    #[test]
    fn an_armed_start_refused_names_its_cause() {
        let (scheduler, mut me, first) = with_milestone();
        let second = crate::test_support::reserved_slot(&scheduler);
        crate::test_support::installed(
            &scheduler,
            second,
            GraphSpec::new(
                "test",
                vec![NodeSpec::new(
                    "after",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Parallel(Box::new(IdleBlocks::new(1))),
                )],
            ),
        );
        let Ok(ticket) = me.run_graph(first, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        let Ok(after) = me.run_graph_after(second, Band::Frame, ticket) else {
            panic!("not armed");
        };
        let Some(state) = scheduler.shared.graphs.slot(second.index) else {
            panic!("no state");
        };
        // The body of the second held while the first ends and starts it.
        let Ok(held) = state.body.try_borrow_mut() else {
            panic!("the cell is taken");
        };
        assert_eq!(scheduler.signal_milestone(loaded(first, 0)), Ok(()));
        assert_eq!(pumped(&mut me, ticket), Some(RunOutcome::Done));
        drop(held);
        assert_eq!(
            pumped(&mut me, after),
            Some(RunOutcome::Failed {
                node: "",
                origin: crate::graph::NodeOrigin::System,
                code: crate::graph::codes::GRAPH_BUSY,
            }),
            "an armed start refused does not name its cause"
        );
    }

    /// An inscription of a waiter left by an earlier run of the slot, its wake not played yet,
    /// never makes the wait of the next run refused; the end of that run wakes its own waiter
    /// only.
    #[test]
    fn a_waiter_left_by_the_run_before_never_refuses_the_next_wait() {
        let (scheduler, mut me, slot) = with_milestone();
        let shared = &scheduler.shared;
        let Some(state) = shared.graphs.slot(slot.index) else {
            panic!("no state");
        };
        let Ok(first) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        assert_eq!(scheduler.signal_milestone(loaded(slot, 0)), Ok(()));
        assert_eq!(pumped(&mut me, first), Some(RunOutcome::Done));
        // Another participant, at place 7, registered for the run before; its wake not played.
        state
            .run
            .waiter
            .store(super::waiter_word(first.generation, 7), Ordering::Release);
        let Ok(second) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        assert_eq!(
            super::wait_for_run(shared, second, 3),
            crate::fixed::WaitFor::Wait,
            "a waiter of the run before refused the wait of this one"
        );
        // A late wake of the run before leaves the waiter of this one in place.
        super::wake_run_waiter(shared, &state.run, first.generation);
        assert_eq!(
            state.run.waiter.load(Ordering::Acquire),
            super::waiter_word(second.generation, 3)
        );
        assert_eq!(scheduler.signal_milestone(loaded(slot, 0)), Ok(()));
        assert_eq!(pumped(&mut me, second), Some(RunOutcome::Done));
        assert_eq!(state.run.waiter.load(Ordering::Acquire), 0);
    }

    /// The list of the bodies replaced and not freed yet full — `task.graphs.limit` lowered,
    /// no task of service to free them — an installation that would replace one more is
    /// refused with `task.graph_retired_full`, its graph given back, and no body is dropped.
    #[test]
    fn an_installation_past_the_retired_ones_is_refused() {
        let (scheduler, _me, slot) =
            with_config(|config| config.graph.graphs_limit = 2, Vec::new());
        let graph = || {
            crate::test_support::bound(
                &scheduler,
                GraphSpec::new(
                    "test",
                    vec![NodeSpec::new(
                        "again",
                        t3dd_base::test_support::TEST_MODULE,
                        NodeKind::Parallel(Box::new(IdleBlocks::new(1))),
                    )],
                ),
            )
        };
        // Two bodies replaced fill the list; the third replacement is refused.
        for _ in 0..2 {
            assert!(scheduler.install_graph(slot, graph()).is_ok());
        }
        let refused = scheduler.install_graph(slot, graph());
        assert!(
            matches!(
                refused,
                Err(crate::graph::InstallRefused {
                    error: crate::graph::GraphError::RetiredFull,
                    ..
                })
            ),
            "a body replaced was dropped, the list of the retired ones full"
        );
    }

    /// An input whose mark of step panics.
    struct Brittle;

    impl crate::graph::RunInput for Brittle {
        fn as_any_mut(&mut self) -> &mut dyn core::any::Any {
            self
        }

        fn step_mark(&self) -> u64 {
            panic!("a mark of step of the test panics");
        }
    }

    /// A system that panics, then the mark of step of the input that panics as it is read: the
    /// system is suspended at the mark 0, and the stack of the panic of the mark, not
    /// reported, is let go on the thread that read it — the stack of the system is the node's.
    #[test]
    fn a_panicking_step_mark_lets_its_stack_go() {
        // The capture turned on, whatever its default: with it off, no stack is kept and the
        // test proves nothing.
        let (scheduler, mut me, slot) = with_config(
            |config| config.graph.capture_backtrace = true,
            vec![
                NodeSpec::new(
                    "failing",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Parallel(Box::new(AlwaysPanics)),
                ),
                NodeSpec::new(
                    "ends",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Exclusive(Box::new(Ends)),
                ),
            ],
        );
        // A run of an owned input needs a port to give it back to; what comes back is not read.
        let (_back, port) = counting_port(&scheduler);
        let Ok(ticket) =
            me.run_graph_owned(slot, Band::Frame, VersionBase(0), Box::new(Brittle), port)
        else {
            panic!("refused");
        };
        let ended = pumped(&mut me, ticket);
        // Read while the test thread is attached: its detachment lets a stack go too.
        let left = crate::diagnostics::take_panic_stack();
        assert!(
            matches!(ended, Some(RunOutcome::Ended { node: "ends", .. })),
            "{ended:?}"
        );
        let suspended = scheduler.suspended_systems();
        assert_eq!(
            suspended
                .iter()
                .map(|system| (system.name, system.step))
                .collect::<Vec<_>>(),
            [("failing", 0)]
        );
        assert!(
            left.is_none(),
            "the stack of a mark of step that panicked outlives it"
        );
    }

    /// Several nodes that panicked at once, the input of their run not there: each reads 0, none
    /// waits for the others. Fault posed: a reader that waits while others read too → they never
    /// answer.
    #[test]
    fn readers_of_an_absent_input_never_wait_for_each_other() {
        const READERS: usize = 3;
        const READINGS: u32 = 20_000;
        let (scheduler, _me, slot) = with_milestone();
        let ended = std::sync::Arc::new(core::sync::atomic::AtomicUsize::new(0));
        let begin = std::sync::Arc::new(std::sync::Barrier::new(READERS));
        // Never joined before they ended: readers stuck fail the test, they do not hold it.
        for _ in 0..READERS {
            let shared = std::sync::Arc::clone(&scheduler.shared);
            let (ended, begin) = (std::sync::Arc::clone(&ended), std::sync::Arc::clone(&begin));
            let _detached = std::thread::spawn(move || {
                let Some(state) = shared.graphs.slot(slot.index) else {
                    panic!("no state");
                };
                state.run.port.store(0, Ordering::Relaxed);
                begin.wait();
                if (0..READINGS).all(|_| super::step_of_the_input(state) == 0) {
                    ended.fetch_add(1, Ordering::AcqRel);
                }
            });
        }
        assert!(
            crate::participant::until(|| ended.load(Ordering::Acquire) == READERS),
            "the readers wait for each other"
        );
    }

    /// The payload of a panic whose destructor panics with another of its kind.
    struct PanicsAsItFalls(u32);

    impl Drop for PanicsAsItFalls {
        fn drop(&mut self) {
            if self.0 > 0 {
                std::panic::panic_any(Self(self.0 - 1));
            }
        }
    }

    /// An input whose mark of step panics with a payload that panics as it falls.
    struct BrittleTwice;

    impl crate::graph::RunInput for BrittleTwice {
        fn as_any_mut(&mut self) -> &mut dyn core::any::Any {
            self
        }

        fn step_mark(&self) -> u64 {
            std::panic::panic_any(PanicsAsItFalls(2));
        }
    }

    /// A system that panics with a payload that panics as it falls.
    struct PanicsTwice;

    impl FrameTask for PanicsTwice {
        fn plan(&self, _: &PlanInput) -> WorkPlan {
            WorkPlan {
                blocks: 1,
                rows: None,
            }
        }

        fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
            std::panic::panic_any(PanicsAsItFalls(2));
        }
    }

    /// `ends_and_gives_its_input_back` on a thread of its own, its end waited for within the limit
    /// of the tests: a payload that escapes is left in memory there — falling, it would end the
    /// thread of the test without a word —, and a run stuck fails the test, never holds it.
    fn ends_in_time(failing: Box<dyn FrameTask>, input: Box<dyn crate::graph::RunInput>) {
        let (says, ended) = std::sync::mpsc::channel();
        let _detached = std::thread::spawn(move || {
            let run = core::panic::AssertUnwindSafe(|| {
                ends_and_gives_its_input_back(failing, input);
            });
            let passed = std::panic::catch_unwind(run)
                .map_err(|payload| {
                    let _left = Box::leak(payload);
                })
                .is_ok();
            let _said = says.send(passed);
        });
        assert_eq!(
            ended.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT),
            Ok(true),
            "the run does not end, or a payload escapes"
        );
    }

    /// `failing`, then the end of the step, on the input `input`: the run ends, the input comes
    /// back to its port, the turn of the readers is given.
    fn ends_and_gives_its_input_back(
        failing: Box<dyn FrameTask>,
        input: Box<dyn crate::graph::RunInput>,
    ) {
        let test = t3dd_base::test_support::TEST_MODULE;
        let (scheduler, mut me, slot) = with_config(
            |_| {},
            vec![
                NodeSpec::new("failing", test, NodeKind::Parallel(failing)),
                NodeSpec::new("ends", test, NodeKind::Exclusive(Box::new(Ends))),
            ],
        );
        let (back, port) = counting_port(&scheduler);
        let Ok(ticket) = me.run_graph_owned(slot, Band::Frame, VersionBase(0), input, port) else {
            panic!("refused");
        };
        let ended = pumped(&mut me, ticket);
        assert!(
            matches!(ended, Some(RunOutcome::Ended { node: "ends", .. })),
            "{ended:?}"
        );
        assert_eq!(back.load(Ordering::Acquire), 1, "the input is lost");
        let Some(state) = scheduler.shared.graphs.slot(slot.index) else {
            panic!("no state");
        };
        assert!(!state.run.input_read.load(Ordering::Acquire), "a turn kept");
    }

    /// The mark of step panics with a payload whose destructor panics: the input is back in its
    /// place first. Fault posed: the payload let go before → the input lost, the run stuck.
    #[test]
    fn a_step_mark_that_panics_twice_keeps_the_input() {
        ends_in_time(Box::new(AlwaysPanics), Box::new(BrittleTwice));
    }

    /// A system panics with a payload whose destructor panics: its node still ends, and its run.
    /// Fault posed: the payload let go without a catch → the node never ends.
    #[test]
    fn a_system_that_panics_twice_still_ends() {
        ends_in_time(Box::new(PanicsTwice), Box::new(crate::graph::NoInput));
    }

    /// A stack that leaves the body replaced for the table is counted again: a pump that read the
    /// table before the move and the body after it comes back for it.
    #[test]
    fn a_stack_moved_to_the_table_is_counted_again() {
        let panics = || {
            NodeSpec::new(
                "failing",
                t3dd_base::test_support::TEST_MODULE,
                NodeKind::Parallel(Box::new(AlwaysPanics)),
            )
        };
        let (scheduler, mut me) = attached_alone(|config| config.graph.capture_backtrace = true);
        let slot = crate::test_support::reserved_slot(&scheduler);
        crate::test_support::installed(&scheduler, slot, GraphSpec::new("test", vec![panics()]));
        let Ok(ticket) = me.run_graph(slot, Band::Frame, VersionBase(0)) else {
            panic!("refused");
        };
        assert_eq!(pumped(&mut me, ticket), Some(RunOutcome::Done));
        let shared = &scheduler.shared;
        let seen = shared.signals.stacks_kept();
        assert_eq!(shared.graphs.kept_stacks_left(), 0, "still in the body");
        crate::test_support::installed(&scheduler, slot, GraphSpec::new("after", vec![panics()]));
        assert_eq!(shared.graphs.kept_stacks_left(), 1);
        assert!(shared.signals.stacks_kept() > seen, "a pump never sees it");
    }

    /// What two systems that panic at once and the input of their run share.
    #[derive(Default)]
    struct Crossing {
        /// The first system reads the mark of step now, the input taken out.
        marking: core::sync::atomic::AtomicBool,
        /// The second system panics now.
        second_panics: core::sync::atomic::AtomicBool,
        /// The second system panicked while the first held the input: the two crossed.
        crossed: core::sync::atomic::AtomicBool,
    }

    /// Fixed (test): the mark of step of the input of the crossing.
    const CROSSING_STEP: u64 = 7;

    /// Fixed (test): how long the mark of step holds the input once the second system panics,
    /// so that the second reads it while it is out.
    const CROSSING_HOLD: core::time::Duration = core::time::Duration::from_millis(20);

    /// An input whose mark of step, read, waits for the second system to panic, then holds a
    /// while.
    struct HeldMark(std::sync::Arc<Crossing>);

    impl crate::graph::RunInput for HeldMark {
        fn as_any_mut(&mut self) -> &mut dyn core::any::Any {
            self
        }

        fn step_mark(&self) -> u64 {
            // The first reading alone waits and holds: the second finds the input in its place.
            let first = !self.0.marking.swap(true, Ordering::AcqRel);
            if first && crate::participant::until(|| self.0.second_panics.load(Ordering::Acquire)) {
                self.0.crossed.store(true, Ordering::Release);
                std::thread::sleep(CROSSING_HOLD);
            }
            CROSSING_STEP
        }
    }

    /// A system of one block that panics once the first one reads the mark of step.
    struct PanicsWhileMarking(std::sync::Arc<Crossing>);

    impl FrameTask for PanicsWhileMarking {
        fn plan(&self, _: &PlanInput) -> WorkPlan {
            WorkPlan {
                blocks: 1,
                rows: None,
            }
        }

        fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
            let _ = crate::participant::until(|| self.0.marking.load(Ordering::Acquire));
            self.0.second_panics.store(true, Ordering::Release);
            panic!("the second system fails");
        }
    }

    /// Two systems panic at once, on two threads: the second meets the input out of its place,
    /// taken by the first for its mark of step, and waits for it — both are suspended at the
    /// mark of the input, never the second at 0.
    #[test]
    fn two_systems_that_panic_at_once_read_the_same_step() {
        let crossing = std::sync::Arc::new(Crossing::default());
        let (scheduler, mut me, slot) = with_config(
            |_| {},
            vec![
                NodeSpec::new(
                    "first",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Parallel(Box::new(AlwaysPanics)),
                ),
                NodeSpec::new(
                    "second",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Parallel(Box::new(PanicsWhileMarking(std::sync::Arc::clone(
                        &crossing,
                    )))),
                ),
                NodeSpec::new(
                    "ends",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Exclusive(Box::new(Ends)),
                ),
            ],
        );
        let (_back, port) = counting_port(&scheduler);
        let stop = core::sync::atomic::AtomicBool::new(false);
        let ended = std::thread::scope(|scope| {
            // A second participant, so that the two systems run on two threads.
            scope.spawn(|| {
                let Ok(mut other) = scheduler.attach_current_thread(
                    AttachedRole::Participant("other"),
                    CoreOccupancy::Sleeping,
                ) else {
                    panic!("not attached");
                };
                while !stop.load(Ordering::Acquire) {
                    let _ = other.pump(t3dd_base::NanoDuration(1_000_000));
                }
            });
            let input = Box::new(HeldMark(std::sync::Arc::clone(&crossing)));
            let Ok(ticket) = me.run_graph_owned(slot, Band::Frame, VersionBase(0), input, port)
            else {
                panic!("refused");
            };
            // The first holds the input a while: pumped until the run ends, not a count of turns.
            let mut ended = None;
            let _ = crate::participant::until(|| {
                let _ = me.pump(t3dd_base::NanoDuration(1_000_000));
                ended = me.is_done(ticket);
                ended.is_some()
            });
            stop.store(true, Ordering::Release);
            ended
        });
        drop(crate::diagnostics::take_panic_stack());
        assert!(
            matches!(ended, Some(RunOutcome::Ended { node: "ends", .. })),
            "{ended:?}"
        );
        let mut suspended: Vec<_> = scheduler
            .suspended_systems()
            .iter()
            .map(|system| (system.name, system.step))
            .collect();
        suspended.sort_unstable();
        assert!(
            crossing.crossed.load(Ordering::Acquire),
            "the second system never panicked while the first held the input"
        );
        assert_eq!(
            suspended,
            [("first", CROSSING_STEP), ("second", CROSSING_STEP)]
        );
    }

    /// The reading of node `name` of the graph of `slot`.
    fn node_named(
        scheduler: &Scheduler,
        slot: crate::graph::GraphSlot,
        name: &str,
    ) -> crate::graph::NodeReading {
        let Ok(nodes) = scheduler.graph_nodes(slot) else {
            panic!("the graph is read");
        };
        let Some(node) = nodes.into_iter().find(|node| node.name == name) else {
            panic!("no node `{name}`");
        };
        node
    }

    /// The runs and the skips of node `name` of the graph of `slot`.
    fn counts(scheduler: &Scheduler, slot: crate::graph::GraphSlot, name: &str) -> (u64, u64) {
        let node = node_named(scheduler, slot, name);
        (node.activity.runs, node.activity.skips)
    }

    /// A node of one block that takes the input of its run away, so that the exclusive node
    /// after it finds it taken.
    struct TakesTheInput;

    impl FrameTask for TakesTheInput {
        fn plan(&self, _: &PlanInput) -> WorkPlan {
            WorkPlan {
                blocks: 1,
                rows: None,
            }
        }

        fn run(&self, ctx: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
            if let Some(node) = ctx.node
                && let Some(state) = ctx.shared.graphs.slot(node.slot)
            {
                drop(state.input.pop());
            }
            Ok(())
        }
    }

    /// An exclusive node that finds the input of its run taken never ran: the run fails with
    /// `task.input_busy`, and the node counts a skip, not a run.
    #[test]
    fn an_exclusive_node_without_its_input_is_not_counted_as_run() {
        // Timed: a node that never ran keeps no time.
        let (scheduler, mut me, slot) = with_config(
            |config| config.graph.node_timing = true,
            vec![
                NodeSpec::new(
                    "takes",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Parallel(Box::new(TakesTheInput)),
                ),
                crate::test_support::exclusive_node(
                    "whole",
                    t3dd_base::test_support::TEST_MODULE,
                    |_, _| Ok(crate::graph::ExclusiveOutcome::Continue),
                ),
            ],
        );
        // A run of an owned input needs a port to give it back to; what comes back is not read.
        let (_back, port) = counting_port(&scheduler);
        let Ok(ticket) = me.run_graph_owned(
            slot,
            Band::Frame,
            VersionBase(0),
            Box::new(crate::graph::NoInput),
            port,
        ) else {
            panic!("refused");
        };
        assert_eq!(
            pumped(&mut me, ticket),
            Some(RunOutcome::Failed {
                node: "whole",
                origin: crate::graph::NodeOrigin::System,
                code: super::codes::INPUT_BUSY,
            })
        );
        assert_eq!(counts(&scheduler, slot, "takes"), (1, 0));
        assert_eq!(counts(&scheduler, slot, "whole"), (0, 1));
        let whole = node_named(&scheduler, slot, "whole");
        assert_eq!(
            (whole.activity.last_run_ns, whole.activity.total_ns),
            (Some(0), None),
            "a node that found its input taken keeps no time"
        );
    }

    /// A node whose whole task no queue took never ran: the run fails with `task.queue_full`,
    /// and the node counts a skip, not a run — an exclusive node, and a parallel node whose
    /// `finish` is never called.
    #[test]
    fn a_node_refused_whole_is_not_counted_as_run() {
        let finished = std::sync::Arc::new(core::sync::atomic::AtomicU32::new(0));
        let parallel = NodeKind::Parallel(Box::new(CountsFinish(std::sync::Arc::clone(&finished))));
        let exclusive = NodeKind::Exclusive(crate::test_support::exclusive_task(|_, _| {
            Ok(crate::graph::ExclusiveOutcome::Continue)
        }));
        for kind in [exclusive, parallel] {
            let node = NodeSpec::new("node", t3dd_base::test_support::TEST_MODULE, kind);
            // Its roots released from outside, the global shelf full.
            on_a_full_shelf(vec![node], |scheduler, me, slot, ticket, exec| {
                let body = exec.body;
                let roots = u32::try_from(body.successors(body.source()).len()).unwrap_or(0);
                assert!(exec.release_range(body.source(), 0, roots).is_none());
                assert_eq!(
                    me.is_done(ticket),
                    Some(RunOutcome::Failed {
                        node: "node",
                        origin: crate::graph::NodeOrigin::System,
                        code: crate::participant::codes::QUEUE_FULL,
                    })
                );
                assert_eq!(counts(scheduler, slot, "node"), (0, 1));
            });
        }
        assert_eq!(
            finished.load(Ordering::Acquire),
            0,
            "a parallel node that never ran is never finished"
        );
    }

    /// A node of one block that counts its `finish`.
    struct CountsFinish(std::sync::Arc<core::sync::atomic::AtomicU32>);

    impl FrameTask for CountsFinish {
        fn plan(&self, _: &PlanInput) -> WorkPlan {
            WorkPlan {
                blocks: 1,
                rows: None,
            }
        }

        fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
            Ok(())
        }

        fn finish(&self) {
            self.0.fetch_add(1, Ordering::AcqRel);
        }
    }
}
