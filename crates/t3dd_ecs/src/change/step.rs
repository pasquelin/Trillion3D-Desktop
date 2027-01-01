//! The step of a world, seen from its versions (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6, §3.9): open at the
//! base of its versions by node 1, with the step of its track and the anchor of its rate,
//! closed by the node that reads the step's write summary (`written_in`), or left by a run
//! that fails; the versions of the nodes that make changes at once; the version of the
//! boundary between two steps, which no step holds; the window of the readers of the
//! structure log; the deadlines of the systems of each graph, and the nodes that wrote.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use atomic_refcell::AtomicRefCell;

use t3dd_base::{AtomicRate, RateAnchor, SimInstant, TickIndex, tick_start};
use t3dd_collections::BitSet;
use t3dd_tasks::{MOST_NODES, NodeRank};

use crate::change::log::{LogMark, LogPosition, LogRead, LogReaderId, Ring};
use crate::change::{VersionRange, WorldVersion};
use crate::entity::observer::StructureRecord;
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::event::EventCells;
use crate::registry::ComponentKey;
use crate::registry::error::{BorrowNow, EcsError, codes};
use crate::stage::GraphSlot;
use crate::stage::KeptReader;
use crate::stage::{DeadlineCell, DeadlineWords, StepMode};
use crate::storage::Stores;

/// The time of the step a world plays, given by its track when the step opens
/// (`World::open_step`): the number of the step, of which the track is the one source, and the
/// anchor of the rate in force. A step the track skipped while it slept is never opened: the
/// next one opened carries its own number; a step played again carries its own too.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StepTime {
    /// The step of the track.
    pub tick: TickIndex,
    /// The anchor the instants of the track's steps come from.
    pub anchor: RateAnchor,
    /// Whether the step is of variable length, its duration known only as it comes: a
    /// deadline in simulated time is then reached by the instant of each step, never by a count
    /// of steps.
    pub variable_step: bool,
}

/// What wrote in a step without naming a node, by cause (`World::unnamed_writes_in`): what
/// `frame.idle.verify` says of a step that wrote when `World::writers_in` names no system.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct UnnamedWrites {
    /// The structure changed: a record of the structure log in the step (an entity made or
    /// removed, a component added or taken away), or the log held elsewhere, by an exclusive
    /// node.
    pub structure: bool,
    /// An event was ranged in the step: its readers have something to read.
    pub event: bool,
    /// A resource was written outside the nodes that declare it: by an exclusive node, a
    /// command at node 1, an insertion or a removal.
    pub exclusive_resource: bool,
}

/// The rank of `node` in the tables of a graph, which hold a place per rank: `Full` for a rank
/// no graph compiles (`MOST_NODES`), never a table made for it.
pub(crate) fn graph_rank(node: NodeRank) -> Result<usize, EcsError> {
    if node.0 >= MOST_NODES {
        return Err(EcsError::Full);
    }
    usize::try_from(node.0).map_err(|_| EcsError::Full)
}

/// The nodes of a graph that ran in a step, by rank, and the graph they are of: what the end
/// of the step gives `written_in`. A world plays several graphs whose ranks overlap (the step,
/// the service, the resimulation): the types each node writes are kept per graph
/// (`World::prepare_systems`, lot L6a).
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct NodeSet {
    pub(crate) ranks: BitSet,
    pub(crate) graph: GraphSlot,
}

impl NodeSet {
    /// An empty set of the graph 0 (the one of the low-level declarations,
    /// `declare_node_writes`) with room for the ranks of a graph of `nodes` nodes, reserved
    /// now: adding a rank under it never allocates.
    pub fn with_capacity(nodes: u32) -> Self {
        Self::for_graph(GraphSlot::default(), nodes)
    }

    /// An empty set of the graph `graph` with room for the ranks of `nodes` nodes, reserved
    /// now: what the conductor fills for the graph it plays.
    pub fn for_graph(graph: GraphSlot, nodes: u32) -> Self {
        Self {
            ranks: BitSet::with_capacity(
                usize::try_from(nodes.min(MOST_NODES)).unwrap_or(usize::MAX),
            ),
            graph,
        }
    }

    /// The graph the set is of.
    pub fn graph(&self) -> GraphSlot {
        self.graph
    }

    /// Adds the node of rank `node`; whether it was absent. A rank no graph compiles
    /// (`MOST_NODES`) is not added.
    pub fn insert(&mut self, node: NodeRank) -> bool {
        graph_rank(node).is_ok_and(|rank| self.ranks.insert(rank))
    }

    /// Whether the node of rank `node` is in the set.
    pub fn contains(&self, node: NodeRank) -> bool {
        self.ranks
            .contains(usize::try_from(node.0).unwrap_or(usize::MAX))
    }

    /// Empties the set, its room kept.
    pub fn clear(&mut self) {
        self.ranks.clear();
    }

    /// The count of nodes in the set.
    pub fn len(&self) -> usize {
        self.ranks.len()
    }

    /// Whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.ranks.is_empty()
    }
}

/// One table per graph prepared, found by its slot among the few a world has: a world pays
/// only for the graphs it prepared (the types and the resources each node writes).
#[derive(Debug)]
pub(crate) struct PerGraph<T> {
    graphs: Vec<(GraphSlot, T)>,
}

impl<T> Default for PerGraph<T> {
    fn default() -> Self {
        Self { graphs: Vec::new() }
    }
}

impl<T> PerGraph<T> {
    /// The table of `graph`, if the world has one.
    pub(crate) fn get(&self, graph: GraphSlot) -> Option<&T> {
        self.graphs
            .iter()
            .find(|(slot, _)| *slot == graph)
            .map(|(_, table)| table)
    }
}

impl<T: Default> PerGraph<T> {
    /// The table of `graph`, made empty when the world has none yet.
    pub(crate) fn get_mut(&mut self, graph: GraphSlot) -> &mut T {
        let at = match self.graphs.iter().position(|(slot, _)| *slot == graph) {
            Some(at) => at,
            None => {
                self.graphs.push((graph, T::default()));
                self.graphs.len() - 1
            }
        };
        // Found, or pushed just above.
        &mut self.graphs[at].1
    }
}

/// What a node of a graph brings to the tables of its world when the graph is prepared: its
/// rank, the types it writes, and the cell of its deadline if it asks to be called back.
pub(crate) type PreparedNode<'a> = (NodeRank, &'a [ComponentKey], Option<&'a Arc<DeadlineCell>>);

/// The types each node of each graph of the world writes, and the cells of the deadlines of
/// its systems: one table per graph prepared.
#[derive(Default, Debug)]
pub(crate) struct NodeWrites {
    graphs: PerGraph<GraphWrites>,
}

impl NodeWrites {
    /// Replaces the table of `graph`: the types each of `nodes` writes, and their deadlines.
    pub(crate) fn replace_graph<'a>(
        &mut self,
        graph: GraphSlot,
        nodes: impl Iterator<Item = PreparedNode<'a>>,
    ) -> Result<(), EcsError> {
        let table = self.graphs.get_mut(graph);
        table.clear();
        Self::declare_all(table, nodes, false)
    }

    /// Declares in the table of `graph` the types each of `nodes` writes and their deadlines,
    /// the other ranks kept: a system run alone adds its own.
    pub(crate) fn add_to_graph<'a>(
        &mut self,
        graph: GraphSlot,
        nodes: impl Iterator<Item = PreparedNode<'a>>,
    ) -> Result<(), EcsError> {
        Self::declare_all(self.graphs.get_mut(graph), nodes, true)
    }

    /// Finds again, for the step mode `mode`, the due step of each deadline of every graph
    /// that keeps an instant or the step a gate shut by a cadence reopens at: after a change of
    /// the anchor or of the step mode. Up to three reads per deadline (its flag of reopening,
    /// its instant, its step asked), and the writes of each that keeps one.
    fn settle_deadlines(&self, mode: StepMode) {
        for (_, table) in &self.graphs.graphs {
            for (_, cell) in &table.deadlines {
                cell.settle(mode);
            }
        }
    }

    /// Declares the types and the deadline of each of `nodes` in `table`; `kept`: the table
    /// keeps the ranks declared before, whose deadlines a node of the same rank replaces.
    fn declare_all<'a>(
        table: &mut GraphWrites,
        nodes: impl Iterator<Item = PreparedNode<'a>>,
        kept: bool,
    ) -> Result<(), EcsError> {
        for (rank, keys, deadline) in nodes {
            let rank = graph_rank(rank)?;
            table.declare(rank, keys)?;
            if kept {
                table.deadlines.retain(|&(held, _)| held != rank);
            }
            if let Some(cell) = deadline {
                table.deadlines.push((rank, Arc::clone(cell)));
            }
        }
        Ok(())
    }
}

/// The types each node of one graph writes, by rank, in one flat table: what `written_in`
/// reads for the nodes that ran; and the cells of the deadlines of its systems, what
/// `next_deadline` reads. Filled when a graph is prepared, out of a step.
#[derive(Default, Debug)]
struct GraphWrites {
    /// For each rank, where its types start in `keys` and how many they are.
    spans: Vec<(u32, u32)>,
    keys: Vec<ComponentKey>,
    /// The cell of the deadline of each system of the graph that asks to be called back, with
    /// its rank: the queue of the deadlines, one cell per such system, shared with its node.
    deadlines: Vec<(usize, Arc<DeadlineCell>)>,
}

impl GraphWrites {
    /// The types the node of rank `rank` writes.
    fn of(&self, rank: usize) -> &[ComponentKey] {
        let Some(&(start, len)) = self.spans.get(rank) else {
            return &[];
        };
        let start = usize::try_from(start).unwrap_or(usize::MAX);
        let end = start.saturating_add(usize::try_from(len).unwrap_or(0));
        self.keys.get(start..end).unwrap_or(&[])
    }

    /// Declares the types of `rank`, replacing those it had: the old ones leave the table,
    /// the spans after them move back. Out of a step, when a graph is bound.
    fn declare(&mut self, rank: usize, keys: &[ComponentKey]) -> Result<(), EcsError> {
        if self.spans.len() <= rank {
            self.spans.resize(rank.saturating_add(1), (0, 0));
        }
        let (old_start, old_len) = self.spans.get(rank).copied().unwrap_or((0, 0));
        if old_len > 0 {
            let start = usize::try_from(old_start).map_err(|_| EcsError::Full)?;
            let end = start.saturating_add(usize::try_from(old_len).map_err(|_| EcsError::Full)?);
            self.keys.drain(start..end.min(self.keys.len()));
            for span in &mut self.spans {
                if span.0 > old_start {
                    span.0 -= old_len;
                }
            }
        }
        let start = u32::try_from(self.keys.len()).map_err(|_| EcsError::Full)?;
        let len = u32::try_from(keys.len()).map_err(|_| EcsError::Full)?;
        self.keys.extend_from_slice(keys);
        if let Some(span) = self.spans.get_mut(rank) {
            *span = (start, len);
        }
        Ok(())
    }

    /// Whether a type the node of rank `rank` writes was marked in `step`: one read per type.
    fn wrote(&self, step: VersionRange, rank: usize, stores: &Stores) -> bool {
        self.of(rank).iter().any(|&key| {
            let version = stores.type_version(key).unwrap_or(0);
            step.contains(WorldVersion(version))
        })
    }

    /// Forgets every declaration.
    fn clear(&mut self) {
        self.spans.clear();
        self.keys.clear();
        self.deadlines.clear();
    }
}

/// What the world tells a node of a system of the versions dropped of the steps abandoned
/// (those after the last point of application applied in each), and the node itself of a run
/// left by a panic (`run_panicked`), so that the node takes back, at its next plan, the state it
/// had before a plan made in them; and what the world gives back at once, at the abandon: the
/// deadline of the node and the cursors of the readers of its inboxes (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 24 points 14 to 18). Nothing is
/// written in it at a plan, but for a node that asks to be called back; the readers are kept
/// by the runs.
#[derive(Debug)]
pub(crate) struct NodeRewind {
    /// A step was abandoned, or a run of the node panicked, since the node last read it.
    pending: AtomicBool,
    /// The first version of the steps abandoned since the node last read the mark: those of
    /// several steps in a row, no plan of the node between them, or it would have read it.
    start: AtomicU64,
    /// The version after the last of those steps.
    end: AtomicU64,
    /// Registered with its world, once.
    registered: AtomicBool,
    /// The cell of the deadline, for a node that asks to be called back.
    deadline: Option<Arc<DeadlineCell>>,
    /// The version of the last plan of the node; `u64::MAX` before the first. Written at every
    /// plan that runs the node: in `Release` with the deadline before it for a node with a
    /// deadline, relaxed otherwise (`note_planned`); read by the view of the systems
    /// (`SystemView::last_plan_version`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 5). An abandoned
    /// step keeps it, the node with a deadline as the node without: the version of the plan
    /// undone, until the next plan.
    planned: AtomicU64,
    /// Whether the deadline before the last plan is still to give back: set by a plan of a
    /// node with a deadline, cleared once it is given back.
    deadline_held: AtomicBool,
    /// The deadline before that plan: the one copy, given back by the world or by the node.
    deadline_before: DeadlineCell,
    /// What each inbox of the node keeps of its reader at a run.
    readers: Box<[Arc<KeptReader>]>,
}

impl NodeRewind {
    /// The rewind of a node, with the cell of its deadline if it has one and what its
    /// inboxes keep of their readers.
    pub(crate) fn new(
        deadline: Option<Arc<DeadlineCell>>,
        readers: Box<[Arc<KeptReader>]>,
    ) -> Self {
        Self {
            pending: AtomicBool::new(false),
            start: AtomicU64::new(0),
            end: AtomicU64::new(0),
            registered: AtomicBool::new(false),
            deadline,
            planned: AtomicU64::new(u64::MAX),
            deadline_held: AtomicBool::new(false),
            deadline_before: DeadlineCell::new(),
            readers,
        }
    }

    /// Whether a step was abandoned, or a run left by a panic, since the last call that holds the
    /// version `last`: one plain read when none was (the exchange only when the mark is set).
    pub(crate) fn abandoned(&self, last: Option<u64>) -> bool {
        if !self.pending.load(Ordering::Acquire) || !self.pending.swap(false, Ordering::AcqRel) {
            return false;
        }
        let abandoned = VersionRange {
            start: WorldVersion(self.start.load(Ordering::Acquire)),
            end: WorldVersion(self.end.load(Ordering::Acquire)),
        };
        last.is_some_and(|last| abandoned.contains(WorldVersion(last)))
    }

    /// A plan of a node with a deadline at `version`, the deadline before it `before`, and
    /// whether it was the step a gate shut by a cadence reopens at (`reopen`): what the world
    /// takes back at once if the step is abandoned. Only for such a node.
    pub(crate) fn planned_with_deadline(&self, version: u64, before: DeadlineWords, reopen: bool) {
        self.deadline_before.store(before);
        self.deadline_before.set_reopen(reopen);
        self.deadline_held.store(true, Ordering::Relaxed);
        self.planned.store(version, Ordering::Release);
    }

    /// A plan of a node without a deadline at `version`: one relaxed write on the line of the
    /// rewind, which the node reads at each plan already; nothing is given back for it.
    pub(crate) fn note_planned(&self, version: u64) {
        self.planned.store(version, Ordering::Relaxed);
    }

    /// The version of the last plan of the node, `None` before the first. After an abandoned
    /// step it may name the plan undone until the next plan of the node.
    pub(crate) fn last_planned(&self) -> Option<u64> {
        let planned = self.planned.load(Ordering::Relaxed);
        (planned != u64::MAX).then_some(planned)
    }

    /// The run of the last plan of the node was left by a panic, its step going on: the deadline
    /// before that plan is back at once, beside what the run asked before it panicked, the
    /// earliest of each kept, so that a task of the same run that still goes on loses nothing it
    /// asks; and the node takes back, at its next plan, what it compared with.
    /// Its readers keep their cursors: a read of the events that came to its end
    /// is not made again, one the panic cut is made again whole. Called by each task that
    /// panics, whatever their order: the same words written, the deadline given back once.
    /// Nothing allocated.
    pub(crate) fn run_panicked(&self) {
        self.mark(one_version(self.planned.load(Ordering::Acquire)));
        if let Some(cell) = &self.deadline
            && self.deadline_held.swap(false, Ordering::Relaxed)
        {
            cell.keep_earliest(self.deadline_before.load());
            if self.deadline_before.reopens() {
                cell.set_reopen(true);
            }
        }
    }

    /// Marks the versions `step` as dropped, widening those marked since the node last read the
    /// mark.
    fn mark(&self, step: VersionRange) {
        if !self.pending.load(Ordering::Acquire) {
            self.start.store(step.start.0, Ordering::Release);
        }
        self.end.store(step.end.0, Ordering::Release);
        self.pending.store(true, Ordering::Release);
    }

    /// Gives back, out of a run, what a run of the node in `step` changed outside it: the
    /// deadline it had before, its due step found again for the step mode of the world `mode`
    /// (`RunVersions::mode`: never behind a change of the anchor or of the mode), and the cursor
    /// of each reader it took (its losses stay counted). Once: what is given back is forgotten.
    pub(crate) fn give_back(
        &self,
        step: VersionRange,
        events: &EventCells,
        mode: Option<StepMode>,
    ) {
        if let Some(cell) = &self.deadline
            && step.contains(WorldVersion(self.planned.load(Ordering::Acquire)))
            && self.deadline_held.swap(false, Ordering::Relaxed)
        {
            cell.store(self.deadline_before.load());
            cell.set_reopen(self.deadline_before.reopens());
            if let Some(mode) = mode {
                cell.settle(mode);
            }
        }
        for reader in &self.readers {
            reader.give_back(step, events);
        }
    }

    /// The step `step` is abandoned: marked, the versions widened to it, and what a run in it
    /// changed outside the node given back, for the step mode of the world `mode`.
    fn abandon(&self, step: VersionRange, events: &EventCells, mode: Option<StepMode>) {
        self.mark(step);
        self.give_back(step, events, mode);
    }
}

/// The versions a run may mark at and compare with, read by a share without the world: those
/// of the step open, or the version of the boundary alone out of a step. Written by the world
/// when a step opens or closes, at points where no task of a step runs.
#[derive(Debug)]
pub(crate) struct RunVersions {
    start: AtomicU64,
    end: AtomicU64,
    /// The step of the track (`StepTime::tick`): what a deadline compares with. 0 before the
    /// first step; a system run alone reads the one of the last step opened.
    tick: AtomicU64,
    /// The anchor of the rate of a fixed step of the track (`StepTime::anchor`), in three words:
    /// its step, its instant, and its rate (empty before the first fixed step and under a
    /// variable step, whose steps no anchor gives, so that the step mode is in the words
    /// compared). Written only when it changes; read by `WakeAt::after_duration` and to find
    /// the due steps again.
    anchor_tick: AtomicU64,
    anchor_instant: AtomicU64,
    anchor_rate: AtomicRate,
    /// The last step of variable length the track opened (`StepTime::variable_step`), and the
    /// instant it starts at: written at such a step only, nothing at a fixed step.
    /// `NO_VARIABLE_STEP` before the first, and from the first fixed step after one.
    variable_tick: AtomicU64,
    variable_start: AtomicU64,
    /// The first version of the last step a track opened (`set_time`): what tells two openings of
    /// one step of the track apart, the second a resimulation. The boundary after the step and
    /// a system run alone keep it.
    #[cfg(feature = "rollback")]
    track_opening: AtomicU64,
    /// The nodes of systems bound to the world, told when the step of their plan is abandoned.
    /// Written when a node is bound, out of a frame; read by `abandon_step`.
    rewinds: AtomicRefCell<Vec<Weak<NodeRewind>>>,
}

impl RunVersions {
    /// The versions of a new world: the boundary at 0.
    pub(crate) fn new() -> Self {
        Self {
            start: AtomicU64::new(0),
            end: AtomicU64::new(1),
            tick: AtomicU64::new(0),
            anchor_tick: AtomicU64::new(0),
            anchor_instant: AtomicU64::new(0),
            anchor_rate: AtomicRate::empty(),
            variable_tick: AtomicU64::new(NO_VARIABLE_STEP),
            variable_start: AtomicU64::new(0),
            #[cfg(feature = "rollback")]
            track_opening: AtomicU64::new(0),
            rewinds: AtomicRefCell::new(Vec::new()),
        }
    }

    /// Registers the node of `rewind`, once (a node binds to its world alone): at its
    /// binding, out of a frame. The nodes gone are forgotten only when the list is full, and
    /// the list then keeps room for as many again as it holds: one registration costs O(1),
    /// amortised, however few were gone. `Busy` while the list is read.
    pub(crate) fn register(&self, rewind: &Arc<NodeRewind>) -> Result<(), EcsError> {
        if rewind.registered.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut rewinds = self.rewinds.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        if rewinds.len() == rewinds.capacity() {
            rewinds.retain(|kept| kept.strong_count() > 0);
            let kept = rewinds.len();
            rewinds.reserve(kept.max(1));
        }
        rewinds.push(Arc::downgrade(rewind));
        rewind.registered.store(true, Ordering::Release);
        Ok(())
    }

    /// Tells every node bound that the versions `step` of the step abandoned are dropped
    /// (from its last point of application applied to its end): each compares its last plan
    /// with them at its next one; its deadline and its readers are given back now, the step
    /// mode of the world read once for them all. Nothing allocated.
    fn rewind_in(&self, step: VersionRange, events: &EventCells) {
        let Ok(rewinds) = self.rewinds.try_borrow() else {
            return;
        };
        let mode = self.mode();
        for rewind in rewinds.iter().filter_map(Weak::upgrade) {
            rewind.abandon(step, events, mode);
        }
    }

    /// Forgets every node registered: the types of the world were given new keys
    /// (`World::rekey`), and a node built for the old ones is refused at its binding
    /// (`ecs.types_changed`), so that none is told of a step it will never run. The room of
    /// the list stays.
    pub(crate) fn forget_nodes(&mut self) {
        self.rewinds.get_mut().clear();
    }

    /// The step of the track: one read.
    pub(crate) fn tick(&self) -> TickIndex {
        TickIndex(self.tick.load(Ordering::Acquire))
    }

    /// The world went back to the end of the step `tick`: the next one it opens follows it.
    #[cfg(feature = "rollback")]
    pub(crate) fn go_back(&self, tick: TickIndex) {
        self.tick.store(tick.0, Ordering::Release);
    }

    /// The step the track opens next, after the last it opened: the first of all while it
    /// opened none.
    pub(crate) fn next_tick(&self) -> TickIndex {
        let none_opened = self.anchor_rate.load().is_none()
            && self.variable_tick.load(Ordering::Acquire) == NO_VARIABLE_STEP;
        let tick = self.tick();
        if none_opened {
            tick
        } else {
            TickIndex(tick.0.saturating_add(1))
        }
    }

    /// The anchor of the rate of the track; `None` before the first fixed step opened by a
    /// track, and under a variable step.
    pub(crate) fn anchor(&self) -> Option<RateAnchor> {
        let rate = self.anchor_rate.load()?;
        Some(RateAnchor {
            tick: TickIndex(self.anchor_tick.load(Ordering::Acquire)),
            instant: SimInstant(self.anchor_instant.load(Ordering::Acquire)),
            rate,
        })
    }

    /// The step mode the deadlines are reached in now: by the anchor of a fixed step, or by the
    /// instant of each step under a variable one; `None` for a world no track ever stepped.
    /// Read when a deadline is given back.
    pub(crate) fn mode(&self) -> Option<StepMode> {
        match self.anchor() {
            Some(anchor) => Some(StepMode::Fixed(anchor)),
            None => (self.variable_tick.load(Ordering::Acquire) != NO_VARIABLE_STEP)
                .then_some(StepMode::Variable),
        }
    }

    /// The instant the step `tick` starts at, if it is the last step of variable length the
    /// track opened: what a deadline in simulated time is kept from under a variable step.
    /// Two reads.
    pub(crate) fn variable_start(&self, tick: TickIndex) -> Option<SimInstant> {
        (self.variable_tick.load(Ordering::Acquire) == tick.0)
            .then(|| SimInstant(self.variable_start.load(Ordering::Acquire)))
    }

    /// The instant the step `tick` starts at: kept at a variable step, from the anchor
    /// otherwise; `None` for a world no track ever stepped. Read for a deadline kept as an
    /// instant, and by `WakeAt::start`.
    pub(crate) fn instant_of(&self, tick: TickIndex) -> Option<SimInstant> {
        self.variable_start(tick)
            .or_else(|| self.anchor().map(|anchor| tick_start(anchor, tick)))
    }

    /// The time of the step that opens is `time`: its step stored; at a fixed step, its anchor
    /// compared with three plain reads, and written only when it changed (a change of rate, or
    /// the first fixed step after a variable one, whose rate word was emptied); at a variable
    /// step, the instant it starts at, and the rate word read once, emptied at the first such
    /// step. Written only by the world, as a step opens, when no task of it runs. The step mode
    /// the due steps of the deadlines are to be found again in, when the anchor or the mode
    /// changed.
    fn set_time(&self, time: StepTime) -> Option<StepMode> {
        self.tick.store(time.tick.0, Ordering::Release);
        #[cfg(feature = "rollback")]
        self.track_opening
            .store(self.start.load(Ordering::Relaxed), Ordering::Release);
        let anchor = time.anchor;
        if time.variable_step {
            let start = tick_start(anchor, time.tick);
            self.variable_start.store(start.0, Ordering::Release);
            self.variable_tick.store(time.tick.0, Ordering::Release);
            if self.anchor_rate.is_empty() {
                return None;
            }
            self.anchor_rate.clear();
            return Some(StepMode::Variable);
        }
        if self.anchor_rate.holds(anchor.rate)
            && self.anchor_tick.load(Ordering::Relaxed) == anchor.tick.0
            && self.anchor_instant.load(Ordering::Relaxed) == anchor.instant.0
        {
            return None;
        }
        self.anchor_tick.store(anchor.tick.0, Ordering::Release);
        self.anchor_instant
            .store(anchor.instant.0, Ordering::Release);
        self.anchor_rate.store(anchor.rate);
        self.variable_tick
            .store(NO_VARIABLE_STEP, Ordering::Release);
        Some(StepMode::Fixed(anchor))
    }

    /// The versions are now `range`.
    fn set(&self, range: VersionRange) {
        self.start.store(range.start.0, Ordering::Release);
        self.end.store(range.end.0, Ordering::Release);
    }

    /// The opening of the last step of the track (`track_opening`): no other opening shares it.
    #[cfg(feature = "rollback")]
    pub(crate) fn track_opening(&self) -> u64 {
        self.track_opening.load(Ordering::Acquire)
    }

    /// The first version of the step open: what every node of the step shares, whatever its
    /// own version.
    pub(crate) fn step_start(&self) -> u64 {
        self.start.load(Ordering::Acquire)
    }

    /// Checks a run marked at `version` comparing with `since`: `VersionOutOfStep` for a
    /// version out of the versions of the step (or past the boundary out of a step), or a
    /// `since` after `version`. Two reads, once per run.
    pub(crate) fn check(&self, version: WorldVersion, since: WorldVersion) -> Result<(), EcsError> {
        let start = self.start.load(Ordering::Acquire);
        let end = self.end.load(Ordering::Acquire);
        if version.0 < start || version.0 >= end || since.0 > version.0 {
            return Err(EcsError::VersionOutOfStep);
        }
        Ok(())
    }
}

/// The earlier of two values that may be missing.
fn earlier_of<T: Ord>(a: Option<T>, b: Option<T>) -> Option<T> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Fixed (structure): no step of variable length opened yet: a step no track reaches.
const NO_VARIABLE_STEP: u64 = u64::MAX;

/// The version `version` alone: the boundary out of a step, or the step of a run alone.
pub(crate) fn one_version(version: u64) -> VersionRange {
    VersionRange::starting(WorldVersion(version), 1)
}

impl World {
    /// The current version of the world: the version at which a change made at once is
    /// marked. In a step, the version of the node that runs (`enter_node`); out of a step, the
    /// end of the last step, the version of the boundary, which no step holds: a reader
    /// outside the game reads after the commands of the boundary and keeps it as its version,
    /// so that it neither misses nor reads twice a change of a world that steps. A world that
    /// never steps stays at 0, every change marked at it: a tool that reads its own changes
    /// moves the boundary on by a step of one node (`open_step`, then `written_in`).
    pub fn version(&self) -> WorldVersion {
        WorldVersion(self.version)
    }

    /// The least step a system of the graph `graph` asked to be called back at (`WakeAt`), in
    /// the steps of the track, if one asked: what the end of the last step of a lot reads to
    /// put its track to sleep. Four reads per system of the graph that asks to be called back
    /// (its due step and three flags), none for the others; nothing allocated. A system switched
    /// off (`GraphSystems::switch_deadline`) or suspended (`suspend_deadlines`) gives nothing. A
    /// deadline whose gate a cadence shut when it came gives the step the gate reopens at, the
    /// first step that ends at or after the instant the cadence opens again: the track sleeps
    /// until it, and the system is called back there, as by a track that never sleeps. A deadline whose
    /// gate shut for another reason (a quota of zero, a module off) gives nothing: it waits in its
    /// node for the gate to open, and the family keeps its track awake meanwhile. The next step only
    /// in a world no track stepped yet, which has no anchor to make a step of the reopening
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6, precision 77 point 1). A deadline in simulated time is the
    /// step it falls on at a fixed step; under a variable step it gives the next step while it
    /// waits, the step it falls on known only when that step comes.
    pub fn next_deadline(&self, graph: GraphSlot) -> Option<TickIndex> {
        let next = TickIndex(self.cells.run_versions.tick().0.saturating_add(1));
        self.node_writes
            .graphs
            .get(graph)?
            .deadlines
            .iter()
            .filter(|(_, cell)| !cell.is_stopped())
            .filter_map(|(_, cell)| cell.earliest_call(next))
            .min()
    }

    /// The systems of the graph `graph` suspended after a panic, as `suspended` says it of the rank
    /// of a node: none of their deadlines is one the world waits for (`next_deadline`,
    /// `next_deadlines`); resumed, a system finds the deadline it asked before, due at once when
    /// its step has passed. It stops no system: the scheduler does. At the last node of a step,
    /// when what is suspended changed. One call and one store per system that asks to be called
    /// back; nothing allocated.
    pub fn suspend_deadlines(&self, graph: GraphSlot, suspended: &dyn Fn(NodeRank) -> bool) {
        let Some(slot) = self.node_writes.graphs.get(graph) else {
            return;
        };
        for (rank, cell) in &slot.deadlines {
            cell.set_suspended(suspended(NodeRank(t3dd_base::saturated_u32(*rank))));
        }
    }

    /// The deadlines of the systems of the graph `graph`, by their kind: the least step asked
    /// (`at`, `after`, the step a gate shut by a cadence reopens at at a fixed step, or the
    /// next step in a world without an anchor) and the least instant of simulated time asked
    /// (`after_duration`, or the instant a gate shut by a cadence reopens at, at a variable
    /// step); a gate shut for another reason gives nothing (`004-detection-de-changement-et-requetes.md` precision 77 point 1). What a track at a variable step
    /// reads at the end of its step: a step is reached only by playing the steps before it, an
    /// instant by one step that covers the time up to it. A system switched off or suspended gives
    /// nothing. Five reads per system that asks to be called back, none for the others; nothing
    /// allocated.
    pub fn next_deadlines(&self, graph: GraphSlot) -> (Option<TickIndex>, Option<SimInstant>) {
        let next = TickIndex(self.cells.run_versions.tick().0.saturating_add(1));
        let Some(slot) = self.node_writes.graphs.get(graph) else {
            return (None, None);
        };
        slot.deadlines
            .iter()
            .filter(|(_, cell)| !cell.is_stopped())
            .fold((None, None), |(step, instant), (_, cell)| {
                (
                    earlier_of(step, cell.asked_step(next)),
                    earlier_of(instant, cell.asked_instant()),
                )
            })
    }

    /// The versions of the step open, if one is.
    pub fn step(&self) -> Option<VersionRange> {
        self.step
    }

    /// The version of the last change of the type of `key` in the world: a value written, a
    /// row created, moved or dropped. A system whose types all stay at or below its last
    /// version has nothing to read.
    pub fn type_version(&self, key: ComponentKey) -> Result<WorldVersion, EcsError> {
        self.cells.type_version(key)
    }

    /// Opens a step whose versions are `step` (node 1 of the step, at its step (f)), at the
    /// time `time` its track gives: the step of the track, its one source, and the anchor of its
    /// rate, kept for the deadlines of the systems (`WakeAt`) and read by no resource, so that
    /// they wake no system. The world is in a step until `written_in` or `abandon_step`; no
    /// share of the storage is taken inside it. The segment of the step starts in the structure
    /// log, and the oldest segments past the window go. Refused, the time not taken:
    /// `BindingOpen` while a binding of the storage lives (the step is neither played nor
    /// opened); `StepOpen` inside a step; `VersionOutOfStep` for versions that do not start
    /// after the version of the boundary, or that hold none. Nothing allocated: the step of the
    /// track stored, its anchor compared and written only when it changed; then, and when the
    /// step mode changed, the due step of each deadline kept as an instant or as the step a gate
    /// shut by a cadence reopens at found again.
    pub fn open_step(&mut self, step: VersionRange, time: StepTime) -> Result<(), EcsError> {
        self.open_step_untimed(step)?;
        if let Some(mode) = self.cells.run_versions.set_time(time) {
            self.node_writes.settle_deadlines(mode);
        }
        #[cfg(feature = "rollback")]
        self.cells
            .events
            .key_boundary(crate::event::presentation::RangedAt::of(
                &self.cells.run_versions,
                true,
            ));
        Ok(())
    }

    /// `open_step` without a time, for a step no track plays: a step of a system run alone,
    /// which keeps the time of the last step its track opened, or of the world that measures
    /// the forms of the propagation.
    pub(crate) fn open_step_untimed(&mut self, step: VersionRange) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        if self.cells.bindings.load(Ordering::Acquire) > 0 {
            return Err(EcsError::BindingOpen);
        }
        if step.start.0 <= self.version || step.end.0 <= step.start.0 {
            return Err(EcsError::VersionOutOfStep);
        }
        self.take_abandoned();
        self.cells.log.exclusive()?.open_step(
            step.start.0,
            self.log_window,
            self.rules.log_max_bytes,
        );
        self.take_batch_bounds();
        self.step = Some(step);
        self.version = step.start.0;
        self.cells.run_versions.set(step);
        Ok(())
    }

    /// An exclusive node of the step starts, at `version` (its base plus its rank): what it
    /// changes at once is marked at it. `VersionOutOfStep` out of a step, for a version behind
    /// the current version, or past the step open.
    pub fn enter_node(&mut self, version: WorldVersion) -> Result<(), EcsError> {
        let Some(step) = self.step else {
            return Err(EcsError::VersionOutOfStep);
        };
        if version.0 < self.version || version.0 >= step.end.0 {
            return Err(EcsError::VersionOutOfStep);
        }
        self.version = version.0;
        Ok(())
    }

    /// The step's write summary: whether the step of versions `step` wrote. For each node of
    /// `executed`, the version of each type it writes (one read each), the first in `step`
    /// ending the search; then the resources those nodes write or that were written outside
    /// the nodes, the clock apart; then the events ranged in the step (one read); then the
    /// structure log, from its newest record to the first older than the step. A record the
    /// log could not take during the step counts as written:
    /// never "nothing written" on a real change. O(types written by the nodes that ran), at a
    /// barrier; no write shared by the tasks. A system that writes the same values back by a
    /// tracked slice raises no version: the step stays without writing, and the track may
    /// sleep. Then closes the step open: the world is out of a step, the current version at
    /// its end, the version of the boundary.
    pub fn written_in(&mut self, step: VersionRange, executed: &NodeSet) -> bool {
        let written = self.wrote(step, executed);
        self.close_played_step();
        written
    }

    /// The nodes of `executed` that wrote in the step of versions `step`, written in `out`
    /// (emptied first, of the graph of `executed`): each node one of whose types or resources
    /// (other than one that changes at each step) was marked in `step`. The walk of
    /// `written_in`, which does not stop at the first: one read per type and per resource of
    /// the nodes that ran. What names no node — an event ranged, a record of the structure log,
    /// a resource written outside the nodes, a version of the settings — `written_in` says.
    /// Changes nothing and closes nothing: called before `written_in`, under
    /// `frame.idle.verify` only. Nothing allocated when `out` has room for the ranks of the
    /// graph (`NodeSet::for_graph`).
    pub fn writers_in(&self, step: VersionRange, executed: &NodeSet, out: &mut NodeSet) {
        out.clear();
        out.graph = executed.graph;
        let stores = &self.cells.stores;
        let types = self.node_writes.graphs.get(executed.graph);
        let resources = self.node_resources.get(executed.graph);
        for rank in executed.ranks.iter() {
            let wrote_type = types.is_some_and(|types| types.wrote(step, rank, stores));
            if wrote_type
                || resources.is_some_and(|by_rank| self.rank_wrote_resource(step, by_rank, rank))
            {
                out.ranks.insert(rank);
            }
        }
    }

    /// What wrote in the step of versions `step` that names no node, by cause: the structure,
    /// an event ranged, a resource written outside its nodes (`UnnamedWrites`). The reads of
    /// `written_in` past the nodes, each made: three reads and a fourth for the log. Changes
    /// nothing and closes nothing: called before `written_in`, under `frame.idle.verify` only.
    pub fn unnamed_writes_in(&self, step: VersionRange) -> UnnamedWrites {
        UnnamedWrites {
            structure: self.cells.log_unwritten_until.load(Ordering::Acquire) > step.start.0
                || self.cells.log.shared().map_or(true, |log| log.any_in(step)),
            event: step.contains(WorldVersion(self.cells.events.ranged())),
            exclusive_resource: self.resource_written_out_in(step),
        }
    }

    /// Whether a type or a resource written by a node of `executed`, an event ranged, or a
    /// record of the log, is in `step`.
    fn wrote(&self, step: VersionRange, executed: &NodeSet) -> bool {
        let stores = &self.cells.stores;
        if let Some(graph) = self.node_writes.graphs.get(executed.graph)
            && executed
                .ranks
                .iter()
                .any(|rank| graph.wrote(step, rank, stores))
        {
            return true;
        }
        // The resources the nodes that ran write, other than the clock (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md
        // §3.6).
        if self.resources_written_in(step, executed) {
            return true;
        }
        if self.cells.log_unwritten_until.load(Ordering::Acquire) > step.start.0 {
            return true;
        }
        // An event ranged in the step: its readers have something to read (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md
        // §3.10).
        if step.contains(WorldVersion(self.cells.events.ranged())) {
            return true;
        }
        // A log being read elsewhere cannot be: an exclusive node; said written, so that a
        // track never sleeps on a change it did not see.
        self.cells.log.shared().map_or(true, |log| log.any_in(step))
    }

    /// Leaves the step open without its write summary, after a fault of its run (the port of
    /// end of the run, on the worker): the world is out of a step, a binding can be taken; the
    /// deferred changes and the commands the systems of the step recorded are dropped, their
    /// lanes keep their capacity (lot L5). Each node of a system planned in the step after
    /// its last point of application applied takes back, at its next plan, the state it had
    /// before; its deadline, and the cursor of each reader of its inboxes, are given back at
    /// once (`011-api-publique.md` precision 24 points 14 to 20): a system run again sees the changes and the events
    /// again. A node planned before that point keeps its run: its changes are applied and its
    /// events ranged, never made twice. A point that stopped on its way ends at the first
    /// writer it did not reach: the nodes of the writers left are taken back and play their
    /// changes again, none of them refused. The writer it stopped in keeps what was applied of
    /// it; the rest of its changes are refused and counted (`003-architecture-crates-identites-et-stockage.md` precision 23 point 1), and its node
    /// is not taken back. The losses of a reader are never given back: its cursor
    /// comes back no further than the oldest event kept, and never past where it is. The
    /// queues of the events do not turn (`close_dropped_step`). A deadline given back has its
    /// due step found again for the step mode and the anchor of the world. Called by a command a
    /// system sent, it stops the drain that runs it (`drain_sent_commands`). Out of a step,
    /// nothing changes.
    pub fn abandon_step(&mut self) {
        if let Some(step) = self.step {
            // The point is a version of the step: never before its start.
            let dropped = VersionRange {
                start: WorldVersion(self.apply.point_in_step.unwrap_or(step.start.0)),
                ..step
            };
            self.cells
                .run_versions
                .rewind_in(dropped, &self.cells.events);
            self.drop_deferred();
        }
        // An exclusive system that panicked runs no more.
        self.running = None;
        self.close_dropped_step();
    }

    /// The step played ends: the queues of the events turn, the next step ranges in its own
    /// (lot L5).
    fn close_played_step(&mut self) {
        self.dropped_in_row = 0;
        self.end_step(true);
    }

    /// The step dropped ends (abandoned, or a run alone that failed): the queues of the events
    /// keep what the readers have to read again, but past `ecs.events.retention_steps` steps
    /// dropped in a row they turn all the same, the oldest lost and counted: a queue never
    /// grows without a bound (`011-api-publique.md` precision 24 point 17).
    pub(crate) fn close_dropped_step(&mut self) {
        if self.step.is_none() {
            return;
        }
        self.dropped_in_row = self.dropped_in_row.saturating_add(1);
        let turn = self.dropped_in_row > self.rules.events_retention_steps;
        self.end_step(turn);
    }

    /// The step open ends: the current version is its end, the version of the boundary.
    /// A step that alone passed `ecs.log.max_bytes` is counted here, once (`log_oversized_steps`).
    /// The rows left empty in the last chunks of the archetypes are compared with the chunks
    /// that hold rows, from two sums kept up to date: past `ecs.archetype.warn_tail_fraction`
    /// and at least `ecs.archetype.warn_tail_min_bytes`, and not so at the step before, the
    /// journal says it (`ecs.archetype_tail_fragmented`).
    fn end_step(&mut self, turn_events: bool) {
        self.apply.point_in_step = None;
        if let Some(step) = self.step.take() {
            self.version = self.version.max(step.end.0);
            self.cells.run_versions.set(one_version(self.version));
            // Read shared: only the world writes the log, and it is here.
            if let Ok(log) = self.cells.log.shared() {
                log.end_step(self.rules.log_max_bytes);
            }
            if turn_events {
                self.cells.events.next_step();
            }
            self.compare_tails();
        }
    }

    /// Whether the rows left empty in the last chunks pass the share of the chunks that hold
    /// rows `ecs.archetype.warn_tail_fraction` gives, and weigh at least
    /// `ecs.archetype.warn_tail_min_bytes`: once per step, two reads, a subtraction and the
    /// comparisons; said in one line of the journal when they pass and did not at the step
    /// before, never with a walk of the archetypes (`world.archetype.list` gives each).
    fn compare_tails(&mut self) {
        let tail = self.cells.stores.tail_bytes();
        let empty = tail.empty();
        let fraction = self.rules.archetype_warn_tail_fraction;
        let least = self.rules.archetype_warn_tail_min_bytes;
        let fragmented = empty >= least
            && t3dd_base::noise::real(empty) > fraction * t3dd_base::noise::real(tail.used);
        if fragmented && !self.tail_fragmented {
            crate::entity::world::WorldTally::add(&self.cells.tally.tail_fragmented_warnings, 1);
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                code = codes::ARCHETYPE_TAIL_FRAGMENTED,
                t3dd_base::joined_text!(
                    "the last chunks of the archetypes leave {} of their {} bytes empty, past {} of them and at least {} bytes (",
                    crate::settings::EcsArchetypeSettings::WARN_TAIL_FRACTION_NAME,
                    ", ",
                    crate::settings::EcsArchetypeSettings::WARN_TAIL_MIN_BYTES_NAME,
                    "); world.archetype.list gives each archetype"
                ),
                empty,
                tail.used,
                fraction,
                least
            );
        }
        self.tail_fragmented = fragmented;
    }

    /// Declares the types the node of rank `node` of the graph 0 writes, for `written_in`:
    /// when a graph is bound, out of a step. A second declaration of a rank replaces the
    /// first. `StepOpen` inside a step, `Full` for a rank no graph compiles (`MOST_NODES`). The
    /// API of low level of the graph 0; `prepare_systems` (lot L6a) is the ordinary way, for any
    /// graph.
    pub fn declare_node_writes(
        &mut self,
        node: NodeRank,
        keys: &[ComponentKey],
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let rank = graph_rank(node)?;
        self.node_writes
            .graphs
            .get_mut(GraphSlot::default())
            .declare(rank, keys)
    }

    /// Forgets the types declared by every node of the graph 0: a new graph is bound.
    /// The deadlines its systems asked for, those of the old graph, are forgotten with them.
    /// `StepOpen` inside a step.
    pub fn clear_node_writes(&mut self) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        self.node_writes
            .graphs
            .get_mut(GraphSlot::default())
            .clear();
        Ok(())
    }

    /// A reader of the structure log asks it to keep `ticks` steps finished at least (the
    /// replication, the rollback): the window kept is the greatest of `ecs.log.retained_ticks` and
    /// of the requests, always under `ecs.log.max_bytes`. 0 withdraws the request. A request past
    /// the bound of `ecs.log.retained_ticks` is refused (`WindowOutOfRange`, under
    /// `ecs.rules_out_of_range`: the setting, the value, the range of a request), the request of
    /// the reader before left in place; who wants the longest reads the bound of the declaration. A
    /// call of the boundary: refused inside a step (`StepOpen`), so that the room of the log never
    /// grows in one (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 25 point 34 (a)).
    pub fn require_log_window(&mut self, reader: LogReaderId, ticks: u32) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        self.cells.log.exclusive()?.require_window(
            reader,
            ticks,
            self.log_window,
            self.rules.log_max_bytes,
        )
    }

    /// Makes room in the structure log for `records` records more, so that writing them
    /// allocates nothing: a loader before a batch of changes of structure that `reserve_rows`
    /// does not cover (destructions, components removed), out of a frame, in the ring of every
    /// record and in that of the removals. Never past the records `ecs.log.max_bytes` holds;
    /// `Full` when the memory is refused. Refused inside a step (`StepOpen`): a call of the
    /// boundary (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 25 point 34 (a)).
    pub fn reserve_log(&mut self, records: u32) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let records = usize::try_from(records).map_err(|_| EcsError::Full)?;
        let max_bytes = self.rules.log_max_bytes;
        // The records may all be removals, which the log writes a second time in their ring.
        self.cells
            .log
            .exclusive()?
            .reserve_with_removals(records, max_bytes)
    }

    /// Calls `f` with each record of the structure log made after `since`, in order, with its
    /// version; the gap, when versions after `since` are lost, is returned and counted
    /// (`log_gaps` of `world.status`). Writes nothing else: a reader outside the game reads it
    /// with its own version.
    pub fn log_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        self.cells.log_since(since, f)
    }

    /// Calls `f` with each removal of the structure log made after `since` — an entity
    /// destroyed, a component removed —, in order, with its version; never a creation, an
    /// addition or a link. Without a removal after `since`, one atomic load, and the log is not
    /// borrowed; else a walk of the removals alone. The gap and `Busy` as `log_since`
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md precision 31 point 45).
    pub fn removals_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        self.cells.removals_since(since, f)
    }

    /// At most how many removals the structure log holds after `since`, and whether it keeps
    /// them all (`RemovalsAfter`), without reading a record: one atomic load without a removal
    /// after `since`; else the counts of the segments after it and the bounds of what is lost,
    /// under the shared borrow of the log. `Busy` while the log is being written: never a wait.
    pub fn removals_after(&self, since: WorldVersion) -> Result<RemovalsAfter, EcsError> {
        self.cells.removals_after(since)
    }
}

/// What the structure log holds after a version, read without a record
/// (`World::removals_after`): at most how many removals, and whether it keeps them all.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RemovalsAfter {
    /// At most how many removals it holds after the version: a bound from above, what a
    /// reserve asks.
    pub count: u32,
    /// Whether it keeps every removal after the version: false exactly where a read of the log
    /// after it would say a gap.
    pub kept: bool,
}

impl RemovalsAfter {
    /// No removal after the version, none lost.
    pub(crate) const NONE: Self = Self {
        count: 0,
        kept: true,
    };
}

impl StorageShare {
    /// The version of the last change of the type of `key` in the world.
    pub fn type_version(&self, key: ComponentKey) -> Result<WorldVersion, EcsError> {
        self.cells.type_version(key)
    }

    /// Calls `f` with each record of the structure log made after `since`, as
    /// `World::log_since`: what the reactions of a step and the readers of the boundary read.
    pub fn log_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        self.cells.log_since(since, f)
    }

    /// Calls `f` with each removal of the structure log made after `since`, as
    /// `World::removals_since`: what the publication of the frame reads.
    pub fn removals_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        self.cells.removals_since(since, f)
    }

    /// At most how many removals the structure log holds after `since`, and whether it keeps
    /// them all, as `World::removals_after`: what a parameter reads at its plan to reserve the
    /// room of the removals it will publish.
    pub fn removals_after(&self, since: WorldVersion) -> Result<RemovalsAfter, EcsError> {
        self.cells.removals_after(since)
    }
}

impl WorldCells {
    /// The version of the last change of the type of `key`.
    pub(crate) fn type_version(&self, key: ComponentKey) -> Result<WorldVersion, EcsError> {
        self.stores.type_version(key).map(WorldVersion)
    }

    /// Reads the structure log after `since`; a gap is counted.
    pub(crate) fn log_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        self.read_ring_since(Ring::Changes, since, f)
    }

    /// Reads the removals of the structure log after `since`: nothing, without a borrow of the
    /// log, when the last removal it was given is not after `since` (none lost either: a lost
    /// one moved that version too); else as `log_since`, in the ring of the removals.
    pub(crate) fn removals_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        if !self.last_removal.after(since) {
            return Ok(LogRead::default());
        }
        self.read_ring_since(Ring::Removals, since, f)
    }

    /// At most how many removals the log holds after `since`, and whether it keeps them all:
    /// nothing borrowed when the last removal it was given is not after `since` (none lost
    /// either: a lost one moved that version too); else the counts of its segments, and a gap
    /// exactly where a read would say one: `since + 1` under the versions lost, or under those
    /// the log could not take while it was read elsewhere. No gap is counted: nothing is read.
    pub(crate) fn removals_after(&self, since: WorldVersion) -> Result<RemovalsAfter, EcsError> {
        if !self.last_removal.after(since) {
            return Ok(RemovalsAfter::NONE);
        }
        let (count, kept) = self.log.shared()?.removals_after(since);
        let unwritten = self.log_unwritten_until.load(Ordering::Acquire);
        Ok(RemovalsAfter {
            count: t3dd_base::saturated_u32(count),
            kept: kept && since.next().0 >= unwritten,
        })
    }

    /// Reads `ring` of the structure log after `since` (`StructureLog::read_since`); a gap is
    /// counted.
    fn read_ring_since(
        &self,
        ring: Ring,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        let read = self.log.shared()?.read_since(ring, since, f);
        Ok(self.with_unwritten(since.next(), read))
    }

    /// The structure log from `at` (`StructureLog::read_from_while`), which stops at the first
    /// record `f` answers `false` to: a page of `world.change.list`, resumed at its position.
    pub(crate) fn log_from_while(
        &self,
        at: LogPosition,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord) -> bool,
    ) -> Result<LogRead, EcsError> {
        let read = self.log.shared()?.read_from_while(at, f);
        Ok(self.with_unwritten(at.version, read))
    }

    /// The mark of a reader that read every record of the structure log up to now.
    pub(crate) fn log_mark(&self) -> Result<LogMark, EcsError> {
        let log = self.log.shared()?;
        Ok(log.mark(self.log_refusals.load(Ordering::Acquire)))
    }

    /// The records of the structure log written since `mark` (`StructureLog::read_past`), and
    /// whether some given since were lost, those it could not take included; a loss is counted.
    pub(crate) fn log_past(
        &self,
        mark: LogMark,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord) -> bool,
    ) -> Result<bool, EcsError> {
        let refused = mark.refused < self.log_refusals.load(Ordering::Acquire);
        let lost = self.log.shared()?.read_past(mark, f) || refused;
        if lost {
            self.log_gaps.fetch_add(1, Ordering::Relaxed);
        }
        Ok(lost)
    }

    /// `read`, from the version `from`, with the versions the log could not take while it was
    /// read elsewhere added to its gap; a gap is counted.
    fn with_unwritten(&self, from: WorldVersion, mut read: LogRead) -> LogRead {
        // Records that could not be written while the log was read elsewhere are a gap too.
        let unwritten = self.log_unwritten_until.load(Ordering::Acquire);
        if from.0 < unwritten {
            let end = read.gap.map_or(unwritten, |gap| gap.end.0.max(unwritten));
            read.gap = Some(VersionRange {
                start: from,
                end: WorldVersion(end),
            });
        }
        if read.gap.is_some() {
            self.log_gaps.fetch_add(1, Ordering::Relaxed);
        }
        read
    }
}

/// The rate of the tracks of the tests of the crate, that of the step of the facts of their
/// machines (8 333 333 ns).
#[cfg(test)]
const TEST_RATE: t3dd_base::Rate = t3dd_base::Rate::whole(120);

/// The step `tick` of a track of `TEST_RATE` born at step 0: the time the tests of the crate
/// open a step at.
#[cfg(test)]
pub(crate) fn test_time(tick: u64) -> StepTime {
    StepTime {
        tick: TickIndex(tick),
        anchor: RateAnchor::at_birth(TEST_RATE),
        variable_step: false,
    }
}

/// The time of the next step of `world` in a test that reads no deadline: numbered by the
/// first version past its boundary, a number that only grows, as a track's step does.
#[cfg(test)]
pub(crate) fn next_test_time(world: &World) -> StepTime {
    test_time(world.version().next().0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rank no graph compiles is refused wherever a table holds a place per rank, and makes
    /// none: the types and the resources a node writes, a graph, the nodes that ran.
    #[test]
    fn a_rank_past_every_graph_makes_no_table() -> Result<(), EcsError> {
        let mut world = crate::test_support::empty_world()?;
        let past = NodeRank(u32::MAX - 1);
        let allocated = t3dd_base::test_support::allocations_of!(|| {
            assert_eq!(world.declare_node_writes(past, &[]), Err(EcsError::Full));
            assert_eq!(
                world.declare_node_resource_writes(past, &[]),
                Err(EcsError::Full)
            );
            assert!(!NodeSet::default().insert(past));
        });
        assert_eq!(allocated, 0);
        let mut graph = crate::GraphSystems::new(world.id(), world.types());
        assert_eq!(graph.add_node_writes(past, &[], &[]), Err(EcsError::Full));
        world.declare_node_writes(NodeRank(MOST_NODES - 1), &[])
    }

    fn key(index: u16) -> ComponentKey {
        ComponentKey(index)
    }

    #[test]
    fn a_rank_declared_again_replaces_its_types() -> Result<(), EcsError> {
        let mut writes = GraphWrites::default();
        writes.declare(1, &[key(1), key(2)])?;
        writes.declare(3, &[key(3)])?;
        writes.declare(1, &[key(4)])?;
        assert_eq!(writes.of(1), [key(4)]);
        assert_eq!(writes.of(3), [key(3)]);
        // The table holds the types declared now, no more.
        assert_eq!(writes.keys.len(), 2);
        writes.declare(3, &[])?;
        assert_eq!(writes.of(3), []);
        assert_eq!(writes.of(1), [key(4)]);
        assert_eq!(writes.keys.len(), 1);
        Ok(())
    }

    /// Opens a step of two nodes past the world's version and enters its first node; the step
    /// opened.
    fn open_at_first_node(world: &mut World) -> Result<VersionRange, EcsError> {
        let step = VersionRange::after(world.version(), 2);
        world.open_step(step, next_test_time(world))?;
        world.enter_node(step.start)?;
        Ok(step)
    }

    /// Without a removal after its version, a reader of the removals reads one word and never
    /// borrows the log: it answers while the log is held by a writer, with nothing; past a
    /// removal, it borrows the log, and a log held is refused, `Busy`, as `log_since` is
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md precision 31 point 45).
    #[test]
    fn removals_since_reads_one_word_without_removal() -> Result<(), EcsError> {
        use crate::test_support::{Nothing, close_step, test_world};
        let mut world = test_world(crate::TypeRegistry::new())?;
        let cursor = world.version();
        // A step of births alone.
        let step = open_at_first_node(&mut world)?;
        for _ in 0..100 {
            world.create_now(&mut Nothing)?;
        }
        close_step(&mut world, step);
        let mut called = 0_u32;
        {
            let _writer = world.cells.log.exclusive()?;
            let read = world.removals_since(cursor, &mut |_, _| called += 1)?;
            assert_eq!(read, LogRead::default());
            // The log is held indeed: a reader of every record is refused.
            assert_eq!(
                world.log_since(cursor, &mut |_, _| {}).err(),
                Some(EcsError::Busy)
            );
        }
        assert_eq!(called, 0);
        // A destruction at the boundary: the reader borrows the log, and finds it.
        let entity = world.create_now(&mut Nothing)?;
        world.destroy_now(entity)?;
        {
            let _writer = world.cells.log.exclusive()?;
            assert_eq!(
                world.removals_since(cursor, &mut |_, _| {}).err(),
                Some(EcsError::Busy)
            );
        }
        let read = world.removals_since(cursor, &mut |_, _| called += 1)?;
        assert_eq!((read.records, read.gap, called), (1, None, 1));
        // From the version of the destruction, nothing again, without a borrow.
        let _writer = world.cells.log.exclusive()?;
        let read = world.removals_since(world.version(), &mut |_, _| called += 1)?;
        assert_eq!((read, called), (LogRead::default(), 1));
        Ok(())
    }

    /// Without a removal after its version, the count of the removals reads one word, even
    /// while the log is held; past one, it borrows the log shared (`Busy` while it is written),
    /// and says a gap where records the log could not take come after the version.
    #[test]
    fn removals_after_says_the_gap_of_the_records_unwritten() -> Result<(), EcsError> {
        use crate::test_support::{Nothing, close_step, test_world};
        let mut world = test_world(crate::TypeRegistry::new())?;
        let cursor = world.version();
        let step = open_at_first_node(&mut world)?;
        close_step(&mut world, step);
        let nothing = RemovalsAfter::NONE;
        {
            let _writer = world.cells.log.exclusive()?;
            assert_eq!(world.removals_after(cursor)?, nothing);
        }
        let entity = world.create_now(&mut Nothing)?;
        world.destroy_now(entity)?;
        assert_eq!(
            world.removals_after(cursor)?,
            RemovalsAfter {
                count: 1,
                kept: true
            }
        );
        {
            let _writer = world.cells.log.exclusive()?;
            assert_eq!(world.removals_after(cursor).err(), Some(EcsError::Busy));
        }
        // Records the log could not take, after the version of the removal: a gap for a reader
        // before them, as a read of the log says.
        let now = world.version();
        world
            .cells
            .log_unwritten_until
            .store(now.0.saturating_add(1), Ordering::Release);
        assert!(!world.removals_after(cursor)?.kept);
        let read = world.removals_since(cursor, &mut |_, _| {})?;
        assert!(read.gap.is_some());
        assert_eq!(world.removals_after(now)?, nothing);
        Ok(())
    }

    /// The version of the plan of the test, in the last variable step.
    const PLANNED: u64 = 7;

    /// The duration the node of the test waits: 100 ms, the start of step 12 at the rate of the
    /// tests.
    const WAIT_NS: u64 = 100 * t3dd_base::NS_PER_MS;

    /// The step 100 ms falls on at the rate of the tests.
    const WAIT_STEP: u64 = 12;

    /// A plan made at the last variable step keeps the deadline of its node, an instant
    /// compared with the instant of each step; the first fixed step is abandoned with that plan
    /// in the versions dropped. The deadline given back is the step its instant falls on at
    /// the fixed step, which the next deadline reads, not the next step.
    #[test]
    fn an_abandoned_step_leaves_no_instant_behind_a_conversion() -> Result<(), EcsError> {
        let versions = RunVersions::new();
        let events = EventCells::new(&crate::event::FrozenEvents::new(Vec::new())?, 1);
        let cell = Arc::new(DeadlineCell::new());
        let rewind = Arc::new(NodeRewind::new(Some(Arc::clone(&cell)), Box::new([])));
        versions.register(&rewind)?;
        versions.set_time(StepTime {
            variable_step: true,
            ..test_time(0)
        });
        cell.ask_instant(SimInstant(WAIT_NS), StepMode::Variable);
        rewind.planned_with_deadline(PLANNED, cell.load(), false);
        cell.store(DeadlineWords::NONE);
        versions.set_time(test_time(1));
        versions.rewind_in(one_version(PLANNED), &events);
        assert_eq!(cell.earliest_tick(TickIndex(2)), Some(TickIndex(WAIT_STEP)));
        Ok(())
    }

    /// An abandoned step keeps the version of the plan undone for a node with a deadline as
    /// for one without, until its next plan; its deadline is given back once. Fault caught: the
    /// node with a deadline reading « never planned » after an abandon.
    #[test]
    fn an_abandoned_step_keeps_the_plan_undone_with_or_without_a_deadline() -> Result<(), EcsError>
    {
        let versions = RunVersions::new();
        let events = EventCells::new(&crate::event::FrozenEvents::new(Vec::new())?, 1);
        let cell = Arc::new(DeadlineCell::new());
        let with = Arc::new(NodeRewind::new(Some(Arc::clone(&cell)), Box::new([])));
        let without = Arc::new(NodeRewind::new(None, Box::new([])));
        versions.register(&with)?;
        versions.register(&without)?;
        versions.set_time(test_time(1));
        let before = cell.load();
        with.planned_with_deadline(PLANNED, before, false);
        without.note_planned(PLANNED);
        cell.clear();
        versions.rewind_in(one_version(PLANNED), &events);
        assert_eq!(with.last_planned(), Some(PLANNED));
        assert_eq!(without.last_planned(), Some(PLANNED));
        assert_eq!(cell.load(), before, "the deadline given back");
        // Given back once: a deadline asked since stays.
        cell.clear();
        versions.rewind_in(one_version(PLANNED), &events);
        assert_eq!(cell.load(), DeadlineWords::NONE);
        Ok(())
    }
}
