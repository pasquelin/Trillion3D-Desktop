//! The step of a world, seen from its versions (docs/design/ecs.md §3.6, §3.9): open at the
//! base of its versions by node 1, closed by the node that reads the step's write summary
//! (`written_in`), or left by a run that fails; the versions of the nodes that make changes
//! at once; the version of the boundary between two steps, which no step holds; the window of
//! the readers of the structure log.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use atomic_refcell::AtomicRefCell;

use t3dd_collections::BitSet;
use t3dd_tasks::NodeRank;

use crate::change::log::{LogRead, LogReaderId};
use crate::change::{VersionRange, WorldVersion};
use crate::entity::observer::StructureRecord;
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::event::EventCells;
use crate::registry::ComponentKey;
use crate::registry::error::{BorrowNow, EcsError, codes};
use crate::stage::GraphSlot;
use crate::stage::KeptReader;
use crate::storage::Tail;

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
            ranks: BitSet::with_capacity(usize::try_from(nodes).unwrap_or(usize::MAX)),
            graph,
        }
    }

    /// The graph the set is of.
    pub fn graph(&self) -> GraphSlot {
        self.graph
    }

    /// Adds the node of rank `node`; whether it was absent.
    pub fn insert(&mut self, node: NodeRank) -> bool {
        self.ranks
            .insert(usize::try_from(node.0).unwrap_or(usize::MAX))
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

/// The types each node of each graph of the world writes: one table per graph prepared.
#[derive(Default, Debug)]
pub(crate) struct NodeWrites {
    graphs: PerGraph<GraphWrites>,
}

impl NodeWrites {
    /// Replaces the table of `graph`: the types each of `nodes` writes.
    pub(crate) fn replace_graph<'a>(
        &mut self,
        graph: GraphSlot,
        nodes: impl Iterator<Item = (NodeRank, &'a [ComponentKey])>,
    ) -> Result<(), EcsError> {
        let table = self.graphs.get_mut(graph);
        table.clear();
        Self::declare_all(table, nodes)
    }

    /// Declares in the table of `graph` the types each of `nodes` writes, the other ranks
    /// kept: a system run alone adds its own.
    pub(crate) fn add_to_graph<'a>(
        &mut self,
        graph: GraphSlot,
        nodes: impl Iterator<Item = (NodeRank, &'a [ComponentKey])>,
    ) -> Result<(), EcsError> {
        Self::declare_all(self.graphs.get_mut(graph), nodes)
    }

    /// Declares the types of each of `nodes` in `table`.
    fn declare_all<'a>(
        table: &mut GraphWrites,
        nodes: impl Iterator<Item = (NodeRank, &'a [ComponentKey])>,
    ) -> Result<(), EcsError> {
        for (rank, keys) in nodes {
            table.declare(usize::try_from(rank.0).map_err(|_| EcsError::Full)?, keys)?;
        }
        Ok(())
    }
}

/// The types each node of one graph writes, by rank, in one flat table: what `written_in`
/// reads for the nodes that ran. Filled when a graph is prepared, out of a step.
#[derive(Default, Debug)]
struct GraphWrites {
    /// For each rank, where its types start in `keys` and how many they are.
    spans: Vec<(u32, u32)>,
    keys: Vec<ComponentKey>,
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

    /// Forgets every declaration.
    fn clear(&mut self) {
        self.spans.clear();
        self.keys.clear();
    }
}

/// What the world tells a node of a system of the versions dropped of the steps abandoned
/// (those after the last point of application applied in each), so that the node takes
/// back, at its next plan, the state it had before a plan made in them; and what the world
/// gives back at once, at the abandon: the deadline of the node and the cursors of the
/// readers of its inboxes (docs/design/ecs.md amendment 24 points 14 to 18). Nothing is
/// written in it at a plan, but for a node that asks to be called back; the readers are kept
/// by the runs.
#[derive(Debug)]
pub(crate) struct NodeRewind {
    /// A step was abandoned since the node last read it.
    pending: AtomicBool,
    /// The first version of the steps abandoned since the node last read the mark: those of
    /// several steps in a row, no plan of the node between them, or it would have read it.
    start: AtomicU64,
    /// The version after the last of those steps.
    end: AtomicU64,
    /// Registered with its world, once.
    registered: AtomicBool,
    /// The cell of the deadline, for a node that asks to be called back.
    deadline: Option<Arc<AtomicU64>>,
    /// The version of the last plan of a node with a deadline; `u64::MAX` before the first.
    planned: AtomicU64,
    /// The deadline before that plan: the one copy, given back by the world or by the node.
    deadline_before: AtomicU64,
    /// What each inbox of the node keeps of its reader at a run.
    readers: Box<[Arc<KeptReader>]>,
}

impl NodeRewind {
    /// The rewind of a node, with the cell of its deadline if it has one and what its
    /// inboxes keep of their readers.
    pub(crate) fn new(deadline: Option<Arc<AtomicU64>>, readers: Box<[Arc<KeptReader>]>) -> Self {
        Self {
            pending: AtomicBool::new(false),
            start: AtomicU64::new(0),
            end: AtomicU64::new(0),
            registered: AtomicBool::new(false),
            deadline,
            planned: AtomicU64::new(u64::MAX),
            deadline_before: AtomicU64::new(0),
            readers,
        }
    }

    /// Whether a step was abandoned since the last call that holds the version `last`: one
    /// plain read when none was (the exchange only when the mark is set).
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

    /// A plan of a node with a deadline at `version`, the deadline before it `before`: what
    /// the world takes back at once if the step is abandoned. Only for such a node.
    pub(crate) fn planned_with_deadline(&self, version: u64, before: u64) {
        self.deadline_before.store(before, Ordering::Release);
        self.planned.store(version, Ordering::Release);
    }

    /// Gives back, out of a run, what a run of the node in `step` changed outside it: the
    /// deadline it had before, and the cursor of each reader it took (its losses stay
    /// counted). Once: what is given back is forgotten.
    pub(crate) fn give_back(&self, step: VersionRange, events: &EventCells) {
        if let Some(cell) = &self.deadline
            && step.contains(WorldVersion(self.planned.load(Ordering::Acquire)))
        {
            self.planned.store(u64::MAX, Ordering::Release);
            cell.store(
                self.deadline_before.load(Ordering::Acquire),
                Ordering::Release,
            );
        }
        for reader in &self.readers {
            reader.give_back(step, events);
        }
    }

    /// The step `step` is abandoned: marked, the versions widened to it, and what a run in it
    /// changed outside the node given back.
    fn abandon(&self, step: VersionRange, events: &EventCells) {
        if !self.pending.load(Ordering::Acquire) {
            self.start.store(step.start.0, Ordering::Release);
        }
        self.end.store(step.end.0, Ordering::Release);
        self.pending.store(true, Ordering::Release);
        self.give_back(step, events);
    }
}

/// The versions a run may mark at and compare with, read by a share without the world: those
/// of the step open, or the version of the boundary alone out of a step. Written by the world
/// when a step opens or closes, at points where no task of a step runs.
#[derive(Debug)]
pub(crate) struct RunVersions {
    start: AtomicU64,
    end: AtomicU64,
    /// The steps of the world: the number of its step, what a system called back at a step
    /// compares with (`WakeAt`, lot L6a). A step of a system run alone is not one of them.
    steps: AtomicU64,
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
            steps: AtomicU64::new(0),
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
    /// with them at its next one; its deadline and its readers are given back now. Nothing
    /// allocated.
    fn rewind_in(&self, step: VersionRange, events: &EventCells) {
        let Ok(rewinds) = self.rewinds.try_borrow() else {
            return;
        };
        for rewind in rewinds.iter().filter_map(Weak::upgrade) {
            rewind.abandon(step, events);
        }
    }

    /// The steps the world opened.
    pub(crate) fn steps(&self) -> u64 {
        self.steps.load(Ordering::Acquire)
    }

    /// The versions are now `range`.
    fn set(&self, range: VersionRange) {
        self.start.store(range.start.0, Ordering::Release);
        self.end.store(range.end.0, Ordering::Release);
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

/// Whether `tail` leaves more than `fraction` of the bytes of its chunks empty; never without a
/// chunk that holds rows.
fn passes(tail: Tail, fraction: f64) -> bool {
    tail.used > 0
        && t3dd_base::noise::real(tail.empty) > fraction * t3dd_base::noise::real(tail.used)
}

/// The version `version` alone: the boundary out of a step, or the step of a run alone.
pub(crate) fn one_version(version: u64) -> VersionRange {
    VersionRange {
        start: WorldVersion(version),
        end: WorldVersion(version.saturating_add(1)),
    }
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

    /// The steps of this world (`open_step`): the number of its step, counted from 1 for the
    /// first, which a system called back at a step compares with (`WakeAt`). The steps of the
    /// systems run alone (`run_system_alone`, `TestWorld`) do not count: they never move the
    /// step a system is called back at (amendment 24 point 13).
    pub fn steps_opened(&self) -> u64 {
        self.cells.run_versions.steps()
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

    /// Opens a step whose versions are `step` (node 1 of the step, at its step (f)): the
    /// world is in a step until `written_in` or `abandon_step`; no share of the storage is
    /// taken inside it. The segment of the step starts in the structure log, and the oldest
    /// segments past the window go. Refused: `BindingOpen` while a binding of the storage
    /// lives (the step is neither played nor opened); `StepOpen` inside a step;
    /// `VersionOutOfStep` for versions that do not start after the version of the boundary,
    /// or that hold none.
    pub fn open_step(&mut self, step: VersionRange) -> Result<(), EcsError> {
        self.open_step_counted(step, true)
    }

    /// `open_step`, the step counted among the steps of the world (`steps_opened`) or not: a
    /// step of a system run alone is not.
    pub(crate) fn open_step_counted(
        &mut self,
        step: VersionRange,
        counted: bool,
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        if self.cells.bindings.load(Ordering::Acquire) > 0 {
            return Err(EcsError::BindingOpen);
        }
        if step.start.0 <= self.version || step.end.0 <= step.start.0 {
            return Err(EcsError::VersionOutOfStep);
        }
        let rules = self.cells.rules;
        self.cells.log.exclusive()?.open_step(
            step.start.0,
            rules.log_retained_ticks,
            rules.log_max_bytes,
        );
        self.step = Some(step);
        self.version = step.start.0;
        self.cells.run_versions.set(step);
        if counted {
            self.cells.run_versions.steps.fetch_add(1, Ordering::AcqRel);
        }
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

    /// Whether a type or a resource written by a node of `executed`, an event ranged, or a
    /// record of the log, is in `step`.
    fn wrote(&self, step: VersionRange, executed: &NodeSet) -> bool {
        let stores = &self.cells.stores;
        let graph = self.node_writes.graphs.get(executed.graph);
        for rank in executed.ranks.iter() {
            let keys = graph.map_or(&[][..], |graph| graph.of(rank));
            for &key in keys {
                let version = stores.type_version(key).unwrap_or(0);
                if step.contains(WorldVersion(version)) {
                    return true;
                }
            }
        }
        // The resources the nodes that ran write, other than the clock (lot L5).
        if self.resources_written_in(step, executed) {
            return true;
        }
        if self.cells.log_unwritten_until.load(Ordering::Acquire) > step.start.0 {
            return true;
        }
        // An event ranged in the step: its readers have something to read (lot L5).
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
    /// once (amendment 24 points 14 to 20): a system run again sees the changes and the events
    /// again. A node planned before that point keeps its run: its changes are applied and its
    /// events ranged, never made twice. A point that stopped on its way ends at the first
    /// writer it did not reach: the nodes of the writers left are taken back and play their
    /// changes again, none of them refused. The writer it stopped in keeps what was applied of
    /// it; the rest of its changes are refused and counted (amendment 23 point 1), and its node
    /// is not taken back. The losses of a reader are never given back: its cursor
    /// comes back no further than the oldest event kept, and never past where it is. The
    /// queues of the events do not turn (`close_dropped_step`). Out of a step, nothing
    /// changes.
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
    /// grows without a bound (amendment 24 point 17).
    pub(crate) fn close_dropped_step(&mut self) {
        if self.step.is_none() {
            return;
        }
        self.dropped_in_row = self.dropped_in_row.saturating_add(1);
        let turn = self.dropped_in_row > self.cells.rules.events_retention_steps;
        self.end_step(turn);
    }

    /// The step open ends: the current version is its end, the version of the boundary.
    /// A step that alone passed `ecs.log.max_bytes` is counted here, once (`log_oversized_steps`).
    /// The rows left empty in the last chunks of the archetypes are compared with the chunks
    /// that hold rows, two sums kept up to date: past `ecs.archetype.warn_tail_fraction`, and
    /// not past it at the step before, the journal says it (`ecs.archetype_tail_fragmented`).
    fn end_step(&mut self, turn_events: bool) {
        self.apply.point_in_step = None;
        if let Some(step) = self.step.take() {
            self.version = self.version.max(step.end.0);
            self.cells.run_versions.set(one_version(self.version));
            // Read shared: only the world writes the log, and it is here.
            if let Ok(log) = self.cells.log.shared() {
                log.end_step(self.cells.rules.log_max_bytes);
            }
            if turn_events {
                self.cells.events.next_step();
            }
            self.compare_tails();
        }
    }

    /// Whether the rows left empty in the last chunks pass the share of the chunks that hold
    /// rows `ecs.archetype.warn_tail_fraction` gives: once per step, two reads and a
    /// comparison; said in the journal when they pass it and did not at the step before.
    fn compare_tails(&mut self) {
        let fraction = self.cells.rules.archetype_warn_tail_fraction;
        let tail = self.cells.stores.tail_bytes();
        let fragmented = passes(tail, fraction);
        if fragmented && !self.tail_fragmented {
            self.tail_fragmented_warnings = self.tail_fragmented_warnings.saturating_add(1);
            self.say_tails(tail, fraction);
        }
        self.tail_fragmented = fragmented;
    }

    /// Says the warning: the sums, then each archetype whose own rows left empty pass the
    /// share, its types and the type of the key of its groups. A walk of the archetypes, only
    /// when the world passes the share upward.
    fn say_tails(&self, tail: Tail, fraction: f64) {
        let code = codes::ARCHETYPE_TAIL_FRAGMENTED.as_str();
        t3dd_journal::journal!(
            warn,
            "ecs",
            "{}: the last chunks of the archetypes leave {} of their {} bytes empty, past {} of them (ecs.archetype.warn_tail_fraction)",
            code,
            tail.empty,
            tail.used,
            fraction
        );
        let Ok(archetypes) = self.cells.archetypes() else {
            return;
        };
        let types = &self.cells.types;
        for (id, archetype) in archetypes.iter() {
            let Ok(own) = self.cells.stores.tail_of(id) else {
                continue;
            };
            if !passes(own, fraction) {
                continue;
            }
            let group_key = archetype
                .group_key()
                .map_or("none", |key| types.name_of(key));
            t3dd_journal::journal!(
                warn,
                "ecs",
                "{}: the archetype {} leaves {} of its {} bytes empty in its last chunks; the key of its groups: {}",
                code,
                id.raw(),
                own.empty,
                own.used,
                group_key
            );
            for &key in archetype.by_name() {
                t3dd_journal::journal!(
                    warn,
                    "ecs",
                    "{}: the archetype {} holds {}",
                    code,
                    id.raw(),
                    types.name_of(key)
                );
            }
        }
    }

    /// Declares the types the node of rank `node` of the graph 0 writes, for `written_in`:
    /// when a graph is bound, out of a step. A second declaration of a rank replaces the
    /// first. `StepOpen` inside a step. The API of low level of the graph 0;
    /// `prepare_systems` (lot L6a) is the ordinary way, for any graph.
    pub fn declare_node_writes(
        &mut self,
        node: NodeRank,
        keys: &[ComponentKey],
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let rank = usize::try_from(node.0).map_err(|_| EcsError::Full)?;
        self.node_writes
            .graphs
            .get_mut(GraphSlot::default())
            .declare(rank, keys)
    }

    /// Forgets the types declared by every node of the graph 0: a new graph is bound.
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
    /// replication, the rollback): the window kept is the greatest of
    /// `ecs.log.retained_ticks` and of the requests, each request at most the bound of that
    /// rule (65 536 steps), always under `ecs.log.max_bytes`. 0 withdraws the request.
    pub fn require_log_window(&mut self, reader: LogReaderId, ticks: u32) -> Result<(), EcsError> {
        let rules = self.cells.rules;
        self.cells.log.exclusive()?.require_window(
            reader,
            ticks,
            rules.log_retained_ticks,
            rules.log_max_bytes,
        );
        Ok(())
    }

    /// Makes room in the structure log for `records` records more, so that writing them
    /// allocates nothing: a loader before a batch of changes of structure that `reserve_rows`
    /// does not cover (destructions, components removed), out of a frame. Never past the
    /// records `ecs.log.max_bytes` holds; `Full` when the memory is refused.
    pub fn reserve_log(&mut self, records: u32) -> Result<(), EcsError> {
        let records = usize::try_from(records).map_err(|_| EcsError::Full)?;
        let max_bytes = self.cells.rules.log_max_bytes;
        self.cells.log.exclusive()?.reserve(records, max_bytes)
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
        let mut read = self.log.shared()?.read_since(since, f);
        // Records that could not be written while the log was read elsewhere are a gap too.
        let unwritten = self.log_unwritten_until.load(Ordering::Acquire);
        if since.0.saturating_add(1) < unwritten {
            let end = read.gap.map_or(unwritten, |gap| gap.end.0.max(unwritten));
            read.gap = Some(VersionRange {
                start: WorldVersion(since.0.saturating_add(1)),
                end: WorldVersion(end),
            });
        }
        if read.gap.is_some() {
            self.log_gaps.fetch_add(1, Ordering::Relaxed);
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
