//! The propagation of the placement (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.12, precision 27 points 1, 3 and
//! 4): the system `spatial.propagate`, of the phase `react`, `predicted` and `derived`, which
//! deduces `GlobalPlacement` from `Placement` and the hierarchy, only where something changed.
//!
//! - **The entities alone** (without a parent nor a child): their global placement is their
//!   placement. The plan gives one block per chunk whose `Placement` changed since the last
//!   run; each task computes its chunks, the two columns walked side by side.
//! - **The trees**, in one of two forms, chosen at the plan by the costs calibrated at start on
//!   the machine where the world runs (`PropagationCosts`): by depths when
//!   `n × c_levels / W + passes × c_wake < ecs.spatial.level_pass_margin × d × c_dirty`, in
//!   series otherwise, and in series until the costs are known. The plan stops marking as soon
//!   as the nodes marked pass what the series can win; else it counts the union of their
//!   subtrees exactly (precision 29 point 5), and the form is chosen on that count.
//! - **The inputs of a row** (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 1 (f)): its rows of
//!   `Placement`, of `ParentLink` and of `HierarchyDepth`, and the global placement of its
//!   parent. `HierarchyLinks` is not one: its siblings change without moving it. A node without
//!   `Placement` has the neutral placement (`Placement::default()`), by the same composition
//!   (point 4); what an archetype of nodes holds is read once, when the plan first sees it.
//! - **In series, by dirty subtrees**: the plan sets one bit per node one of whose rows changed
//!   (found by the node number its row of links holds, then its slot in the table: no hash
//!   table); one task walks, for each bit in order, the subtree of its node — the slots that
//!   follow it while they are deeper, from page to page — the parent of each slot the last one
//!   seen a depth above, widened once, the parent of the root of the subtree read by the table;
//!   and skips the subtrees nested in it.
//! - **By depths**: the rows of a depth are grouped (`HierarchyDepth`), so a chunk holds one
//!   depth. A row is computed when one of its inputs changed since the last run; its parent is
//!   read in the chunks of the depth before, finished, and read and widened once for all its
//!   children that follow one another (point 9).
//! - **By passes**: the plan is written for a system compiled in passes. The first pass takes
//!   the decision of the step, says how many passes have work, and moves the comparison on once
//!   each of them planned and every block finished; pass k gives the chunks of depth k, one
//!   block each, and plans only on a decision of its own step; the last gives one block for the
//!   deeper depths. A system compiled in one pass gives one block that does every depth:
//!   exact, not parallel between depths, and the choice counts it on one worker.
//! - **The places of the rows**: a slot of the table holds the archetype and the row of its
//!   node, which the keeper follows at each move (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 12):
//!   the series reads the rows there, never in the table of the entities.
//! - **The jump** (`015-plan-de-tests-et-de-mesures.md` precision 31 point 43): a row whose bit of the jump says it jumped has its
//!   global placement marked even when its value does not change, so that the publication sees
//!   every jump, in place too; read in the chunk of `Placement` already borrowed, and only in a
//!   chunk that may hold one.
//!
//! The two forms make the same operations on each node (`ParentFrame::place`, the parent
//! widened once), and a row not computed has inputs unchanged: the choice never changes the
//! result, to the bit. A row of `GlobalPlacement` is written only when its value changes, and
//! only then marked. A
//! world where nothing moved does not run the system at all: its plan reads one version per
//! type it reads. No allocation once the keeper made the room of the work; the counters, one
//! addition per task. A plan that fails leaves no decision; a task that fails raises the
//! version of the type it wrote and adds its counters before it gives its error; while the
//! keeper has writes of the world left, the plan computes the entities alone only and does not
//! move the comparison on (point 6).
//!
//! Never filtered by entity (a system `derived`): a client recomputes the global placement of
//! the entities it receives as of those it predicts.

use core::convert::Infallible;
use core::ops::Range;
use core::sync::atomic::{AtomicU32, Ordering};

use atomic_refcell::{AtomicRef, AtomicRefCell};
use t3dd_collections::{WordOnes, bit_place};
use t3dd_tasks::WorkPlan;

use crate::change::WorldVersion;
use crate::change::marks::{ChunkMarks, WORD_BITS};
use crate::entity::EntityHandle;
use crate::entity::table::EntityTable;
use crate::entity::world::{StorageShare, WorldCells};
use crate::query::{AccessMode, SameBits, absent_as_none};
use crate::registry::ArchetypeId;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::resource::{ResourceKey, ResourceRead};
use crate::room_to_free::RoomToFree;
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{
    GlobalPlacement, HierarchyLinks, JUMPED, ParentFrame, ParentLink, Placement,
};
use crate::spatial::table::{
    HierarchyTable, OwnedFrame, PropagationCosts, PropagationCounters, Slot,
};
use crate::stage::{AccessKey, NeedBuild, NeedPlan, RunCtx, SystemNeed};
use crate::storage::{
    BlockIndex, ChunkExclusive, ChunkMeta, ChunkShared, LayoutsGuard, MetaColumn, MetaShared,
    StoreGuard, as_index,
};

/// The form of the trees in a run of the propagation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PropagationForm {
    /// In series, by dirty subtrees.
    DirtyTrees,
    /// By depths, on the chunks of one depth.
    Levels,
}

/// The cost predicted of the form by depths for `attached` nodes in `passes` passes, in
/// nanoseconds: every node once, shared among the workers, and one wake per pass.
fn depth_cost(attached: u32, costs: &PropagationCosts, passes: u32) -> f64 {
    f64::from(attached) * costs.levels_ns / f64::from(costs.workers)
        + f64::from(passes) * costs.wake_ns
}

/// The count of nodes to compute in series past which the series loses: the cost by depths
/// over the cost of a node in series, times the margin; never passed while no cost is known.
fn series_limit(attached: u32, costs: Option<PropagationCosts>, passes: u32, margin: f64) -> f64 {
    costs.map_or(f64::INFINITY, |costs| {
        depth_cost(attached, &costs, passes) / (margin * costs.dirty_trees_ns)
    })
}

/// The form for `dirty` nodes to compute in series, past `limit` (`series_limit`).
fn form_past(dirty: u32, limit: f64) -> PropagationForm {
    if f64::from(dirty) > limit {
        PropagationForm::Levels
    } else {
        PropagationForm::DirtyTrees
    }
}

/// The costs as the form by depths pays them when the system is compiled in `compiled`
/// passes: in one pass, the form is one task, on one worker and without a wake
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 20 (c)).
fn as_compiled(costs: PropagationCosts, compiled: u32) -> PropagationCosts {
    if compiled > 1 {
        costs
    } else {
        PropagationCosts {
            workers: 1,
            wake_ns: 0.0,
            ..costs
        }
    }
}

/// The passes by depths of a decision, for a system compiled in `compiled` passes and trees of
/// depth `deepest`: the passes compiled, or `depth_passes` (`ecs.spatial.depth_passes`) while it
/// is one; never more than the depths.
fn passes_of(compiled: u32, depth_passes: u32, deepest: u16) -> u32 {
    let most = if compiled > 1 { compiled } else { depth_passes };
    most.min(u32::from(deepest).saturating_add(1))
}

/// What the blocks of a pass do past the chunks of entities alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum PassWork {
    /// Nothing more.
    #[default]
    Nothing,
    /// One block: the dirty subtrees, in series.
    Series,
    /// By depths, on the stores of the depths.
    Depths(DepthWork),
}

/// What the blocks of a pass by depths do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DepthWork {
    /// One block: every depth, one after the other (a system compiled in one pass).
    All,
    /// One block: this depth and the deeper ones, one after the other (the last pass).
    Tail(u16),
    /// One block per chunk of this depth (`StepWork::depth_chunks`).
    Chunks(u16),
}

impl PropagationForm {
    /// The form for `dirty` nodes to compute in series among `attached` nodes, by the costs
    /// `costs`, the passes `passes` and the margin `margin` (`ecs.spatial.level_pass_margin`):
    /// by depths when `attached × c_levels / W + passes × c_wake < margin × dirty × c_dirty`;
    /// in series otherwise, and while the costs are not calibrated.
    pub fn choose(
        attached: u32,
        dirty: u32,
        costs: Option<PropagationCosts>,
        passes: u32,
        margin: f64,
    ) -> Self {
        form_past(dirty, series_limit(attached, costs, passes, margin))
    }
}

/// The decision of a step, written by the plan and read by the tasks: a field of the table of
/// the hierarchy, so that the passes of a system compiled in passes read the decision of the
/// first. Neither fingerprinted nor photographed.
#[derive(Debug, Default)]
pub(crate) struct StepWork {
    /// The dirty nodes, by their bit in the table: the room made by the keeper.
    pub(crate) dirty: DirtyNodes,
    /// The version of the last decision whose blocks all finished: what a run compares with;
    /// none before the first (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 20 (b)).
    since: Option<u64>,
    /// The version of the last decision, until it is known to have finished.
    pending: Option<u64>,
    /// The blocks the passes of the last decision planned.
    planned: u32,
    /// The plans of the last decision, of the passes that have work: one per pass.
    plans: u32,
    /// The passes of the last decision that have work (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point
    /// 12): the first, and every pass by depths of a system compiled in passes; a pass past
    /// them plans nothing and is not waited for.
    working: u32,
    /// The first version of the step whose first pass took the decision, written last, once its
    /// plan succeeded: a pass k > 0, whose node has a version of its own in the same step, plans
    /// only on a decision of its own step (`007-placement-hierarchie-replication-et-reflexion.md` precision 31 point 12).
    decided: Option<u64>,
    /// The passes the system is compiled in, as the last decision found it.
    compiled: u32,
    /// The blocks of the last decision its tasks finished: one addition per task.
    finished: AtomicU32,
    /// The version this run compares with: a row changed after it is computed again.
    compare: u64,
    /// Whether this run computes every row: the first one (a row made at the first version of
    /// the world is not after any version).
    every: bool,
    /// The form of the trees of this run, if they have something to compute.
    form: Option<PropagationForm>,
    /// The passes by depths of this run.
    passes: u32,
    /// The deepest depth of this run.
    deepest: u16,
    /// What the blocks of the pass planned last do past its chunks of entities alone.
    work: PassWork,
    /// The chunks of entities alone of the pass planned last: those of `lone` in the first
    /// pass, none in the others.
    lone_blocks: u32,
    /// The chunks of entities alone to compute, one block each.
    lone: Vec<(ArchetypeId, BlockIndex)>,
    /// The chunks of the depth of the pass planned last, one block each.
    depth_chunks: Vec<(NodeArchetype, BlockIndex)>,
    /// The archetypes of the graph already looked at.
    seen: usize,
    /// The archetypes of the entities alone: `Placement` and `GlobalPlacement`, without
    /// `HierarchyLinks`.
    alone: Vec<ArchetypeId>,
    /// The archetypes of the nodes of trees: `HierarchyLinks`, `HierarchyDepth` and
    /// `GlobalPlacement`, with what else they hold.
    nodes: Vec<NodeArchetype>,
    /// A fault of trial: the next plan of the first pass fails at its end, once.
    #[cfg(test)]
    pub(crate) fail_plan: bool,
    /// A fault of trial: the next task fails after its blocks, once.
    #[cfg(test)]
    pub(crate) fail_task: core::sync::atomic::AtomicBool,
}

/// An archetype of nodes of trees, with what the plan read of it once, when it first saw it
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 4): whether it holds `Placement` (a node without one
/// has the neutral placement) and `ParentLink` (a root has none).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NodeArchetype {
    id: ArchetypeId,
    placed: bool,
    linked: bool,
}

impl StepWork {
    /// Makes the room of the lists of the plan: `alone_chunks` chunks of entities alone,
    /// `node_chunks` chunks of nodes of trees, `archetypes` archetypes. Whether a list grew.
    pub(crate) fn reserve(
        &mut self,
        alone_chunks: usize,
        node_chunks: usize,
        archetypes: usize,
    ) -> bool {
        let mut grew = false;
        let mut room = |capacity: usize, len: usize, wanted: usize| {
            let short = capacity < wanted;
            grew |= short;
            short.then(|| wanted.saturating_sub(len))
        };
        if let Some(more) = room(self.lone.capacity(), self.lone.len(), alone_chunks) {
            self.lone.reserve(more);
        }
        if let Some(more) = room(
            self.depth_chunks.capacity(),
            self.depth_chunks.len(),
            node_chunks,
        ) {
            self.depth_chunks.reserve(more);
        }
        if let Some(more) = room(self.alone.capacity(), self.alone.len(), archetypes) {
            self.alone.reserve(more);
        }
        if let Some(more) = room(self.nodes.capacity(), self.nodes.len(), archetypes) {
            self.nodes.reserve(more);
        }
        grew
    }

    /// The bytes of the room of the work of the plan.
    pub(crate) fn room_bytes(&self) -> usize {
        use crate::held::room_of;
        self.dirty
            .room_bytes()
            .saturating_add(room_of(&self.lone))
            .saturating_add(room_of(&self.depth_chunks))
            .saturating_add(room_of(&self.alone))
            .saturating_add(room_of(&self.nodes))
    }

    /// The room of the set of the dirty nodes, in bits.
    #[cfg(test)]
    pub(crate) fn dirty_room(&self) -> usize {
        self.dirty.capacity()
    }

    /// Gives back the room past the need, at `World::trim`: the set of the dirty nodes to
    /// `bits` bits, the lists of the plan to the room the keeper last made for the world
    /// (`need`: chunks of entities alone, chunks of nodes, archetypes).
    pub(crate) fn trim(&mut self, bits: usize, need: (usize, usize, usize), gone: &mut RoomToFree) {
        if self.dirty.capacity() > bits {
            gone.keep(core::mem::replace(
                &mut self.dirty,
                DirtyNodes::with_capacity(bits),
            ));
        }
        let (alone_chunks, node_chunks, archetypes) = need;
        gone.shrink(&mut self.lone, alone_chunks);
        gone.shrink(&mut self.depth_chunks, node_chunks);
        gone.shrink(&mut self.alone, archetypes);
        gone.shrink(&mut self.nodes, archetypes);
    }
}

/// The set of the dirty nodes, a bit each, on two levels (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31
/// point 5): a word of bits per 64 nodes, and a bit per word that holds one. Its walk and its
/// clear read only the words set, found by the second level, whatever the size of the forest;
/// of the second level, only the words between the first and the last it set, 1 / 4096 of the
/// span.
#[derive(Debug, Default)]
pub(crate) struct DirtyNodes {
    words: Vec<u64>,
    /// One bit per word of `words` that holds a set bit.
    summary: Vec<u64>,
    /// The words of `summary` set, from `low` to before `high`; none when they are equal.
    low: usize,
    high: usize,
    /// The words of the first level read by the walks, for the tests.
    #[cfg(test)]
    pub(crate) words_read: core::sync::atomic::AtomicU64,
}

impl DirtyNodes {
    /// An empty set with the room of `bits` bits.
    pub(crate) fn with_capacity(bits: usize) -> Self {
        let words = bits.div_ceil(WORD_BITS);
        Self {
            words: vec![0; words],
            summary: vec![0; words.div_ceil(WORD_BITS)],
            low: 0,
            high: 0,
            #[cfg(test)]
            words_read: core::sync::atomic::AtomicU64::new(0),
        }
    }

    /// The bits it holds without growing.
    pub(crate) fn capacity(&self) -> usize {
        self.words.len().saturating_mul(WORD_BITS)
    }

    /// The bytes of its room.
    pub(crate) fn room_bytes(&self) -> usize {
        self.words
            .capacity()
            .saturating_add(self.summary.capacity())
            .saturating_mul(size_of::<u64>())
    }

    /// Sets `bit`; whether it was not set. Past the room the keeper made, the set grows: a
    /// defect of the reservation, which the test of allocation would see.
    pub(crate) fn insert(&mut self, bit: usize) -> bool {
        let (word, mask) = bit_place(bit);
        if word >= self.words.len() {
            self.words.resize(word.saturating_add(1), 0);
            self.summary.resize(self.words.len().div_ceil(WORD_BITS), 0);
        }
        let Some(slot) = self.words.get_mut(word) else {
            return false;
        };
        let was_clear = *slot & mask == 0;
        let first_in_word = *slot == 0;
        *slot |= mask;
        if first_in_word {
            let (above, above_mask) = bit_place(word);
            if let Some(summary) = self.summary.get_mut(above) {
                *summary |= above_mask;
            }
            if self.low == self.high {
                self.low = above;
                self.high = above.saturating_add(1);
            } else {
                self.low = self.low.min(above);
                self.high = self.high.max(above.saturating_add(1));
            }
        }
        was_clear
    }

    /// Clears the words set, found by the second level.
    pub(crate) fn clear(&mut self) {
        let Self {
            words,
            summary,
            low,
            high,
            ..
        } = self;
        if let Some(used) = summary.get_mut(*low..*high) {
            for (at, held) in used.iter_mut().enumerate() {
                let base = low.saturating_add(at).saturating_mul(WORD_BITS);
                for word in WordOnes::new(*held, base) {
                    if let Some(word) = words.get_mut(word) {
                        *word = 0;
                    }
                }
                *held = 0;
            }
        }
        *low = 0;
        *high = 0;
    }

    /// The bits set, in increasing order: the words set, found by the second level.
    pub(crate) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        let low = self.low;
        self.summary
            .get(self.low..self.high)
            .unwrap_or_default()
            .iter()
            .enumerate()
            .flat_map(move |(at, &held)| {
                WordOnes::new(held, low.saturating_add(at).saturating_mul(WORD_BITS))
            })
            .flat_map(move |word| {
                #[cfg(test)]
                self.words_read
                    .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                WordOnes::new(
                    self.words.get(word).copied().unwrap_or(0),
                    word.saturating_mul(WORD_BITS),
                )
            })
    }
}

/// What a run did, counted once per task.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Ran {
    /// The nodes of trees computed.
    pub(crate) nodes: u64,
    /// The entities alone computed.
    pub(crate) alone: u64,
    /// The rows of `GlobalPlacement` written.
    pub(crate) written: u64,
    /// The rows of `GlobalPlacement` marked for a jump, their value unchanged.
    pub(crate) jumps_marked: u64,
    /// The parents read and widened for children computed, in both forms.
    pub(crate) parents_located: u64,
}

impl Ran {
    /// Counts what a write of a global placement did.
    fn count(&mut self, written: Written) {
        if written.changed {
            self.written = self.written.saturating_add(1);
        } else if written.marked {
            self.jumps_marked = self.jumps_marked.saturating_add(1);
        }
    }
}

/// What a run reads: the storage, the keys, its version and the table.
pub(crate) struct Run<'a> {
    pub(crate) cells: &'a WorldCells,
    pub(crate) keys: SpatialKeys,
    pub(crate) version: u64,
    pub(crate) table: &'a HierarchyTable,
}

/// The stores every task borrows, in shared mode, for its life: those of the two columns it
/// reads and writes; their chunks one at a time. A task of entities alone borrows nothing more.
struct Stores<'a> {
    placement: StoreGuard<'a>,
    global: StoreGuard<'a>,
}

impl<'a> Stores<'a> {
    /// The stores of `run`.
    fn borrow(run: &Run<'a>) -> Result<Self, EcsError> {
        let stores = &run.cells.stores;
        Ok(Self {
            placement: stores.borrow_store(run.keys.placement)?,
            global: stores.borrow_store(run.keys.global)?,
        })
    }
}

/// What a task of the trees borrows more, once, before its first block, for its life: the
/// layouts.
struct TreeStores<'a> {
    layouts: LayoutsGuard<'a>,
}

/// The work of the trees of a task, and what it borrowed for it, made once before its first
/// block: the series reads the parents, the depths and the places of the rows in the table of
/// the hierarchy; the form by depths reads them in its own stores.
enum TreeWork<'a> {
    /// The dirty subtrees, in series.
    Series,
    /// By depths, with the stores of the depths.
    Depths(DepthWork, DepthStores<'a>),
}

/// What the form by depths reads more: the links to the parents, the depths, and the table of
/// the entities, where a parent named by a link is found.
struct DepthStores<'a> {
    parent: StoreGuard<'a>,
    depth: StoreGuard<'a>,
    entities: AtomicRef<'a, EntityTable>,
    /// The lookups of the table of the entities, for the tests.
    #[cfg(test)]
    entity_lookups: &'a core::sync::atomic::AtomicU64,
}

impl<'a> DepthStores<'a> {
    /// The stores of the form by depths of `run`.
    fn borrow(run: &Run<'a>) -> Result<Self, EcsError> {
        let stores = &run.cells.stores;
        Ok(Self {
            parent: stores.borrow_store(run.keys.parent)?,
            depth: stores.borrow_store(run.keys.depth)?,
            entities: run.cells.entities()?,
            #[cfg(test)]
            entity_lookups: &run.table.counters.entity_lookups,
        })
    }
}

/// A chunk kept while the next row read or written is in it.
struct Held<C> {
    at: (ArchetypeId, BlockIndex),
    chunk: C,
}

/// The chunk of `GlobalPlacement` a task writes, with whether a row of it was marked.
type HeldGlobal<'a> = Held<(ChunkExclusive<'a, GlobalPlacement>, bool)>;

/// The chunks a task in series keeps for one depth: since a chunk holds the rows of one depth,
/// a walk that goes down and up its trees borrows again only when it really changes chunk
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 20 (e)). The chunk of `Placement` is none for an
/// archetype without it.
#[derive(Default)]
pub(crate) struct DepthHeld<'a> {
    placement: Option<Held<Option<ChunkShared<'a, Placement>>>>,
    global: Option<HeldGlobal<'a>>,
}

/// The room of the chunks kept per depth, from one task to the next: a list that holds no
/// chunk between two tasks, its memory reserved by the keeper to the deepest depth plus one.
#[derive(Default)]
pub(crate) struct HeldRoom(pub(crate) AtomicRefCell<Vec<DepthHeld<'static>>>);

impl HeldRoom {
    /// The bytes of its room.
    pub(crate) fn room_bytes(&self) -> usize {
        self.0
            .try_borrow()
            .map_or(0, |list| crate::held::room_of(&list))
    }
}

impl core::fmt::Debug for HeldRoom {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let room = self.0.try_borrow().map_or(0, |list| list.capacity());
        f.debug_struct("HeldRoom").field("room", &room).finish()
    }
}

/// A list of chunks kept, emptied, as a list of another life: its memory kept, since the two
/// have the same layout and the list is collected in place (the test of allocation proves it
/// for every form).
fn recycle<'a, 'b>(mut list: Vec<DepthHeld<'a>>) -> Vec<DepthHeld<'b>> {
    list.clear();
    list.into_iter().map(|_| DepthHeld::default()).collect()
}

/// Plans the pass `pass` of a system compiled in `compiled` passes, at `version`: the first
/// takes the decision of the step (the archetypes matched, the chunks of entities alone, the
/// form of the trees and their dirty nodes) and moves the comparison on; every pass gives the
/// blocks of its own work by that decision (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 20 (d)).
/// Returns the blocks of the pass: in the first, one per chunk of entities alone, then those of
/// the trees. What says the decision taken and the pass planned is written last, once the plan
/// succeeded: a plan that fails leaves nothing to move the comparison on (precision 29
/// point 6 (a)).
fn plan_pass(
    run: &Run<'_>,
    step: &mut StepWork,
    pass: u32,
    compiled: u32,
) -> Result<u32, EcsError> {
    let trees_wait = if pass == 0 {
        // A new decision: the one before is no one's to plan by until this one is taken.
        step.decided = None;
        decide(run, step, compiled)?
    } else {
        step.lone_blocks = 0;
        // Only on the decision of this step: a first pass that failed, or did not run, leaves
        // nothing to plan by (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 12).
        if step.decided != Some(run.cells.run_versions.step_start()) || pass >= step.working {
            step.work = PassWork::Nothing;
            return Ok(0);
        }
        false
    };
    let tree_blocks = plan_trees_of_pass(run, step, pass)?;
    let blocks = step.lone_blocks.saturating_add(tree_blocks);
    #[cfg(test)]
    if pass == 0 && core::mem::take(&mut step.fail_plan) {
        return Err(EcsError::Busy);
    }
    if pass == 0 {
        PropagationCounters::add(&run.table.counters.runs, u64::from(blocks > 0));
        step.finished.store(0, Ordering::Release);
        step.planned = blocks;
        step.plans = 1;
        // While the keeper has writes left, the trees wait: the comparison does not move on.
        step.pending = (!trees_wait).then_some(run.version);
        step.decided = Some(run.cells.run_versions.step_start());
    } else {
        step.planned = step.planned.saturating_add(blocks);
        step.plans = step.plans.saturating_add(1);
    }
    Ok(blocks)
}

/// Whether the keeper has writes of the world left (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point
/// 6 (c)): the trees wait for them.
fn writes_waiting(table: &HierarchyTable) -> bool {
    table.postponed.load(Ordering::Acquire) > 0
}

/// The decision of a step, by the first pass: the decision before it moves the comparison on
/// when every pass of it planned and every block of it finished, then is forgotten. Whether
/// the trees wait for writes of the keeper, read once for the plan.
fn decide(run: &Run<'_>, step: &mut StepWork, compiled: u32) -> Result<bool, EcsError> {
    let table = run.table;
    let trees_wait = writes_waiting(table);
    // The comparison moves on only past a decision every pass of which planned and every block
    // of which finished: a step abandoned after the plan, or a task that failed, loses no row.
    if let Some(pending) = step.pending.take()
        && step.plans >= step.working
        && step.finished.load(Ordering::Acquire) == step.planned
    {
        step.since = Some(pending);
    }
    match_archetypes(run, step)?;
    step.every = step.since.is_none();
    step.compare = step.since.unwrap_or(0);
    step.compiled = compiled;
    let placement = run.cells.stores.borrow_store(run.keys.placement)?;
    let layouts = run.cells.stores.read_layouts()?;
    plan_alone(run, step, &placement, &layouts)?;
    step.lone_blocks = t3dd_base::saturated_u32(step.lone.len());
    step.form = None;
    step.deepest = table.depth();
    let attached = t3dd_base::saturated_u32(table.node_count());
    let mut marked = 0_u64;
    if attached > 0 && !trees_wait {
        let rules = &table.rules;
        step.passes = passes_of(compiled, rules.depth_passes, step.deepest);
        let costs = table.costs.map(|costs| as_compiled(costs, compiled));
        let limit = series_limit(attached, costs, step.passes, rules.level_pass_margin);
        let dirty = mark_dirty(run, step, &placement, &layouts, limit, &mut marked)?;
        if dirty > 0 {
            step.form = Some(form_past(dirty, limit));
        }
    }
    // The passes with work: every pass by depths when the system is compiled in passes, the
    // first alone otherwise.
    step.working = match step.form {
        Some(PropagationForm::Levels) if compiled > 1 => step.passes.max(1),
        _ => 1,
    };
    let counters = &table.counters;
    PropagationCounters::add(&counters.rows_marked, marked);
    PropagationCounters::add(
        &counters.dirty_tree_runs,
        u64::from(step.form == Some(PropagationForm::DirtyTrees)),
    );
    PropagationCounters::add(
        &counters.level_runs,
        u64::from(step.form == Some(PropagationForm::Levels)),
    );
    Ok(trees_wait)
}

/// The work of the trees in the pass `pass`, by the decision: in series, one block in the
/// first pass; by depths, in a system of one pass, one block for every depth; else the chunks
/// of the depth of the pass, one block each, and one block for the deeper depths in the last.
/// Returns its blocks.
fn plan_trees_of_pass(run: &Run<'_>, step: &mut StepWork, pass: u32) -> Result<u32, EcsError> {
    let passes = step.passes;
    step.work = match step.form {
        None => PassWork::Nothing,
        Some(PropagationForm::DirtyTrees) if pass == 0 => PassWork::Series,
        Some(PropagationForm::DirtyTrees) => PassWork::Nothing,
        Some(PropagationForm::Levels) if step.compiled <= 1 => PassWork::Depths(DepthWork::All),
        Some(PropagationForm::Levels) => {
            let depth = t3dd_base::saturated_u16_of_u32(pass);
            match pass.saturating_add(1).cmp(&passes) {
                core::cmp::Ordering::Less => PassWork::Depths(DepthWork::Chunks(depth)),
                core::cmp::Ordering::Equal => PassWork::Depths(DepthWork::Tail(depth)),
                core::cmp::Ordering::Greater => PassWork::Nothing,
            }
        }
    };
    let counters = &run.table.counters;
    match step.work {
        PassWork::Nothing => Ok(0),
        PassWork::Series => Ok(1),
        PassWork::Depths(DepthWork::All) => {
            PropagationCounters::add(&counters.depth_passes, u64::from(passes));
            Ok(1)
        }
        PassWork::Depths(DepthWork::Tail(_)) => {
            PropagationCounters::add(&counters.depth_passes, 1);
            Ok(1)
        }
        PassWork::Depths(DepthWork::Chunks(depth)) => {
            PropagationCounters::add(&counters.depth_passes, 1);
            let layouts = run.cells.stores.read_layouts()?;
            let StepWork {
                depth_chunks,
                nodes,
                ..
            } = step;
            depth_chunks.clear();
            for &archetype in nodes.iter() {
                layouts.group_chunks(
                    archetype.id,
                    u128::from(depth),
                    0,
                    &mut |_, block, rows| {
                        if rows > 0 {
                            depth_chunks.push((archetype, block));
                        }
                        true
                    },
                )?;
            }
            Ok(t3dd_base::saturated_u32(depth_chunks.len()))
        }
    }
}

/// Prepares a run of the trees alone in `form`, comparing with `compare`: every root marked
/// dirty. What the calibration times, after a move of the roots.
pub(crate) fn plan_trees(
    run: &Run<'_>,
    step: &mut StepWork,
    form: PropagationForm,
    compare: u64,
) -> Result<(), EcsError> {
    let table = run.table;
    match_archetypes(run, step)?;
    step.every = false;
    step.compare = compare;
    step.pending = None;
    step.lone.clear();
    step.lone_blocks = 0;
    step.form = Some(form);
    step.compiled = 1;
    step.deepest = table.depth();
    step.passes = passes_of(step.compiled, table.rules.depth_passes, step.deepest);
    step.work = match form {
        PropagationForm::DirtyTrees => PassWork::Series,
        PropagationForm::Levels => PassWork::Depths(DepthWork::All),
    };
    step.dirty.clear();
    mark_roots(table, &mut step.dirty);
    Ok(())
}

/// Brings the lists of archetypes up to the archetypes of the world: only those made since
/// the last plan are looked at, each once: `seen` moves past an archetype as soon as it is
/// read.
fn match_archetypes(run: &Run<'_>, step: &mut StepWork) -> Result<(), EcsError> {
    let archetypes = run.cells.archetypes()?;
    let keys = run.keys;
    for at in step.seen..archetypes.len() {
        let Ok(raw) = u32::try_from(at) else {
            break;
        };
        let id = ArchetypeId(raw);
        let archetype = archetypes.get(id)?;
        step.seen = at.saturating_add(1);
        let global = archetype.has(keys.global);
        let links = archetype.has(keys.links);
        if global && links && archetype.has(keys.depth) {
            step.nodes.push(NodeArchetype {
                id,
                placed: archetype.has(keys.placement),
                linked: archetype.has(keys.parent),
            });
        } else if global && !links && archetype.has(keys.placement) {
            step.alone.push(id);
        }
    }
    step.seen = archetypes.len();
    Ok(())
}

/// The chunks of entities alone whose `Placement` changed since the last run, all of them at
/// the first: the type, then the column, then the chunk compared.
fn plan_alone(
    run: &Run<'_>,
    step: &mut StepWork,
    placement: &StoreGuard<'_>,
    layouts: &LayoutsGuard<'_>,
) -> Result<(), EcsError> {
    step.lone.clear();
    let every = step.every;
    let compare = step.compare;
    if !every && run.cells.stores.type_version(run.keys.placement)? <= compare {
        return Ok(());
    }
    let StepWork { lone, alone, .. } = step;
    for &archetype in alone.iter() {
        // The marks of the column found once for all its chunks; none read at the first run.
        let metas = if every {
            None
        } else if placement.column_version(archetype)? <= compare {
            continue;
        } else {
            Some(placement.meta_column(archetype)?)
        };
        let mut failure = Ok(());
        layouts.chunks_in_order(archetype, &mut |block, rows| {
            if rows == 0 || failure.is_err() {
                return;
            }
            let changed = match &metas {
                None => Ok(true),
                Some(metas) => metas
                    .meta(block)
                    .map(|meta| meta.marks().changed_since(compare)),
            };
            match changed {
                Ok(true) => lone.push((archetype, block)),
                Ok(false) => {}
                Err(error) => failure = Err(error),
            }
        })?;
        failure?;
    }
    Ok(())
}

/// Marks the dirty nodes: each node whose row of `Placement`, of `ParentLink` or of
/// `HierarchyDepth` changed since the last run (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 1 (f)), a
/// column read only in an archetype that holds it; every root at the first run. Returns the
/// nodes to compute in series (precision 29 point 5): the nodes marked, a lower bound, as soon
/// as they pass `limit`, the marking stopped there; without a finite `limit` (no costs given),
/// the nodes marked too, the series kept whatever their union, which is not counted; else the
/// union of their subtrees, counted exactly up to past `limit`. Counts in `marked` the rows
/// found changed.
fn mark_dirty(
    run: &Run<'_>,
    step: &mut StepWork,
    placement: &StoreGuard<'_>,
    layouts: &LayoutsGuard<'_>,
    limit: f64,
    marked: &mut u64,
) -> Result<u32, EcsError> {
    let table = run.table;
    let compare = step.compare;
    let every = step.every;
    let StepWork { dirty, nodes, .. } = step;
    dirty.clear();
    if every {
        let all = t3dd_base::saturated_u32(table.node_count());
        if f64::from(all) <= limit {
            mark_roots(table, dirty);
        }
        return Ok(all);
    }
    let keys = run.keys;
    let moved = |key| {
        run.cells
            .stores
            .type_version(key)
            .map(|version| version > compare)
    };
    if !moved(keys.placement)? && !moved(keys.parent)? && !moved(keys.depth)? {
        return Ok(0);
    }
    let links = run.cells.stores.borrow_store(keys.links)?;
    let parents = run.cells.stores.borrow_store(keys.parent)?;
    let depths = run.cells.stores.borrow_store(keys.depth)?;
    let mut distinct = 0_u32;
    for &archetype in nodes.iter() {
        let id = archetype.id;
        let column_moved =
            |store: &StoreGuard<'_>| store.column_version(id).map(|version| version > compare);
        // Only the columns whose version passed the comparison can have a chunk or a row that
        // did: the others are not borrowed, chunk by chunk (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31
        // point 6).
        let placed_moved = archetype.placed && column_moved(placement)?;
        let linked_moved = archetype.linked && column_moved(&parents)?;
        let depth_moved = column_moved(&depths)?;
        if !placed_moved && !linked_moved && !depth_moved {
            continue;
        }
        // The marks of each column that moved, found once for all the chunks of the archetype.
        let depth_column = meta_column_if(depth_moved, &depths, id)?;
        let placed_column = meta_column_if(placed_moved, placement, id)?;
        let linked_column = meta_column_if(linked_moved, &parents, id)?;
        let links_column = links.column::<HierarchyLinks>(id)?;
        let mut stop = false;
        let mut failure = Ok(());
        layouts.chunks_from(id, 0, &mut |block, rows| {
            if rows == 0 {
                return true;
            }
            let outcome = (|| -> Result<bool, EcsError> {
                let depth_meta = meta_if(depth_column.as_ref(), block)?;
                let placed_meta = meta_if(placed_column.as_ref(), block)?;
                let linked_meta = meta_if(linked_column.as_ref(), block)?;
                let depth_marks = depth_meta.as_ref().map(|meta| meta.marks());
                let placed_marks = placed_meta.as_ref().map(|meta| meta.marks());
                let linked_marks = linked_meta.as_ref().map(|meta| meta.marks());
                let changed = |marks: Option<&ChunkMarks>| {
                    marks.is_some_and(|marks| marks.changed_since(compare))
                };
                if !changed(depth_marks) && !changed(placed_marks) && !changed(linked_marks) {
                    return Ok(false);
                }
                let row_links = links_column.chunk(block)?;
                for (row, held) in row_links.rows().iter().enumerate() {
                    if !inputs_moved(depth_marks, placed_marks, linked_marks, row, compare) {
                        continue;
                    }
                    *marked = marked.saturating_add(1);
                    if let Some(bit) = table.bit_of(held.node())
                        && dirty.insert(bit)
                    {
                        distinct = distinct.saturating_add(1);
                        if f64::from(distinct) > limit {
                            return Ok(true);
                        }
                    }
                }
                Ok(false)
            })();
            match outcome {
                Ok(past) => stop = past,
                Err(error) => failure = Err(error),
            }
            !stop && failure.is_ok()
        })?;
        failure?;
        if stop {
            return Ok(distinct);
        }
    }
    // No limit is finite while no cost is given: the series is kept whatever the union.
    if !limit.is_finite() {
        return Ok(distinct);
    }
    Ok(union_count(table, dirty, limit))
}

/// The marks of the column of `archetype` in `store`, found only when the column `moved` past
/// the comparison.
fn meta_column_if<'g>(
    moved: bool,
    store: &'g StoreGuard<'_>,
    archetype: ArchetypeId,
) -> Result<Option<MetaColumn<'g>>, EcsError> {
    if moved {
        store.meta_column(archetype).map(Some)
    } else {
        Ok(None)
    }
}

/// The marks of the chunk `block` of `column`, borrowed only when the column moved (`Some`).
fn meta_if<'g>(
    column: Option<&MetaColumn<'g>>,
    block: BlockIndex,
) -> Result<Option<MetaShared<'g>>, EcsError> {
    column.map(|column| column.meta(block)).transpose()
}

/// Whether one of the inputs of the row `row` changed after `compare` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
/// precision 29 point 1 (f)): its depth, its placement, its link to its parent, by the marks of
/// its chunk of each; a column is none in an archetype that does not hold it. The one rule of
/// the marking and of the form by depths.
fn inputs_moved(
    depth: Option<&ChunkMarks>,
    placed: Option<&ChunkMarks>,
    linked: Option<&ChunkMarks>,
    row: usize,
    compare: u64,
) -> bool {
    let moved = |marks: &ChunkMarks| marks.row_version(row) > compare;
    depth.is_some_and(moved) || placed.is_some_and(moved) || linked.is_some_and(moved)
}

/// The nodes of the union of the subtrees of the dirty nodes (`walk_dirty`); stops once past
/// `limit`.
fn union_count(table: &HierarchyTable, dirty: &DirtyNodes, limit: f64) -> u32 {
    let mut count = 0_u32;
    let Ok(()) = walk_dirty(table, dirty, |_, _| -> Result<bool, Infallible> {
        count = count.saturating_add(1);
        Ok(f64::from(count) <= limit)
    });
    count
}

/// The one walk of the subtrees of the dirty nodes, for their union and for the series: the
/// bits in order, the subtree of each read in the table (its slot, then the slots that follow
/// it while they are deeper), the subtrees nested in one already walked skipped. `visit` gets
/// each slot, and whether it is the root of its subtree, and says whether to go on.
fn walk_dirty<E>(
    table: &HierarchyTable,
    dirty: &DirtyNodes,
    mut visit: impl FnMut(&Slot, bool) -> Result<bool, E>,
) -> Result<(), E> {
    let mut skip_until = 0_usize;
    for bit in dirty.iter() {
        if bit < skip_until {
            continue;
        }
        let mut walk = table.slots_from(bit);
        let Some((_, root)) = walk.next() else {
            continue;
        };
        let top = root.depth;
        if !visit(root, true)? {
            return Ok(());
        }
        skip_until = usize::MAX;
        for (next, slot) in walk {
            if slot.depth <= top {
                skip_until = next;
                break;
            }
            if !visit(slot, false)? {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Sets the bit of every root of the table, in the order of the walk.
fn mark_roots(table: &HierarchyTable, dirty: &mut DirtyNodes) {
    for (bit, slot) in table.slots_from(0) {
        if slot.depth == 0 {
            dirty.insert(bit);
        }
    }
}

/// One task of a pass: its blocks, by the decision of the plan and the work of the pass, what
/// it did in `ran` even when it fails. It borrows the stores of the trees once, before its
/// first block, only when it has a block of trees; the last parent read by depths is kept from
/// one block to the next.
pub(crate) fn run_blocks(
    run: &Run<'_>,
    step: &StepWork,
    blocks: Range<u32>,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let stores = Stores::borrow(run)?;
    // The work of the trees and what it borrows, once: none for a task without a block of
    // trees.
    let trees = match step.work {
        _ if blocks.end <= step.lone_blocks => None,
        PassWork::Nothing => None,
        PassWork::Series => Some(TreeWork::Series),
        PassWork::Depths(work) => Some(TreeWork::Depths(work, DepthStores::borrow(run)?)),
    }
    .map(|work| {
        let layouts = run.cells.stores.read_layouts()?;
        Ok::<_, EcsError>((TreeStores { layouts }, work))
    })
    .transpose()?;
    let mut parents = LastParent::default();
    for block in blocks {
        if block < step.lone_blocks {
            if let Some(&(archetype, chunk)) = step.lone.get(as_index(block)) {
                alone_chunk(run, step, &stores, archetype, chunk, ran)?;
            }
            continue;
        }
        let Some((trees, work)) = trees.as_ref() else {
            continue;
        };
        let task = (run, step, &stores, trees);
        match work {
            TreeWork::Series => by_dirty_subtrees(task, ran)?,
            TreeWork::Depths(DepthWork::All, depths) => {
                by_depths_from(task, depths, 0, &mut parents, ran)?;
            }
            TreeWork::Depths(DepthWork::Tail(from), depths) => {
                by_depths_from(task, depths, *from, &mut parents, ran)?;
            }
            TreeWork::Depths(DepthWork::Chunks(depth), depths) => {
                let at = as_index(block.saturating_sub(step.lone_blocks));
                if let Some(&chunk) = step.depth_chunks.get(at) {
                    depth_chunk(task, depths, chunk, *depth, &mut parents, ran)?;
                }
            }
        }
    }
    #[cfg(test)]
    if step.fail_task.swap(false, Ordering::Relaxed) {
        return Err(EcsError::Busy);
    }
    Ok(())
}

/// What a task of the trees reads: its run, the decision, and its stores.
type TreeTask<'t, 'a> = (
    &'t Run<'a>,
    &'t StepWork,
    &'t Stores<'a>,
    &'t TreeStores<'a>,
);

/// The entities alone of one chunk whose `Placement` changed after the last run: the two
/// columns side by side.
fn alone_chunk(
    run: &Run<'_>,
    step: &StepWork,
    stores: &Stores<'_>,
    archetype: ArchetypeId,
    block: BlockIndex,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let placements = stores.placement.chunk::<Placement>(archetype, block)?;
    let placed_meta = placements.meta();
    let marks = placed_meta.marks();
    let jumps = may_hold_jumps(placed_meta);
    let mut globals = stores
        .global
        .chunk_mut::<GlobalPlacement>(archetype, block)?;
    let (rows_out, meta) = globals.parts_mut();
    let marks_out = meta.marks_mut();
    let mut marked = false;
    for (row, (local, slot)) in placements
        .rows()
        .iter()
        .zip(rows_out.iter_mut())
        .enumerate()
    {
        if !step.every && marks.row_version(row) <= step.compare {
            continue;
        }
        ran.alone = ran.alone.saturating_add(1);
        let global = GlobalPlacement::of_root(local);
        let jumped = jumps && row_jumped(placed_meta, row);
        let written = write_changed(slot, marks_out, row, global, run.version, jumped);
        marked |= written.marked;
        ran.count(written);
    }
    if marked {
        globals.raise_column_version(run.version);
    }
    Ok(())
}

/// The global placement of a row placed `local`, under a parent widened in `parent` if it has
/// one: the one composition of every form.
fn compose(parent: Option<&ParentFrame>, local: &Placement) -> GlobalPlacement {
    match parent {
        Some(parent) => parent.place(local),
        None => GlobalPlacement::of_root(local),
    }
}

/// Writes `global` in `slot`, the row `row` of its chunk, when its bits differ; the row marked
/// in `marks` at `version` when it wrote or when the row `jumped`, its value unchanged
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/015-plan-de-tests-et-de-mesures.md precision 31 point 43). What it did.
fn write_changed(
    slot: &mut GlobalPlacement,
    marks: &mut ChunkMarks,
    row: usize,
    global: GlobalPlacement,
    version: u64,
    jumped: bool,
) -> Written {
    let changed = !slot.same_bits(&global);
    if changed {
        *slot = global;
    }
    let marked = changed | jumped;
    if marked {
        marks.mark(row, version);
    }
    Written { changed, marked }
}

/// What a write of a global placement did: its value changed, its row marked (a change, or a
/// jump).
#[derive(Clone, Copy, Debug, Default)]
struct Written {
    changed: bool,
    marked: bool,
}

/// Whether a chunk of `Placement` of marks and switches `meta` may hold a row that jumped:
/// with the jump said by a switch on, a chunk where none is on holds none, read once for the
/// chunk; a row is read then (`row_jumped`).
fn may_hold_jumps(meta: &ChunkMeta) -> bool {
    !JUMPED || meta.switched_on() > 0
}

/// Whether the row `row` of a chunk of `Placement` of marks and switches `meta` jumped.
fn row_jumped(meta: &ChunkMeta, row: usize) -> bool {
    u32::try_from(row).is_ok_and(|offset| meta.switch(offset) == JUMPED)
}

/// Where the row of the node of `node` is: the place its slot holds, which the keeper follows at
/// every move (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 12): no check at the read, but in a debug
/// build.
fn place_of(
    trees: &TreeStores<'_>,
    node: &Slot,
) -> Result<(ArchetypeId, BlockIndex, usize), EcsError> {
    let (block, offset) = trees.layouts.block_of(node.archetype, node.row)?;
    debug_assert_eq!(
        trees.layouts.entity_at(node.archetype, block, offset),
        Ok(node.entity),
        "the slot of a node holds the place of its row"
    );
    Ok((node.archetype, block, as_index(offset)))
}

/// Where the row of `entity` is, by the table of the entities: the parent a row of the form by
/// depths names by its link.
fn entity_place(
    trees: &TreeStores<'_>,
    by_depths: &DepthStores<'_>,
    entity: EntityHandle,
) -> Result<(ArchetypeId, BlockIndex, usize), EcsError> {
    #[cfg(test)]
    PropagationCounters::add(by_depths.entity_lookups, 1);
    let location = by_depths.entities.locate(entity)?;
    let (block, offset) = trees.layouts.block_of(location.archetype, location.row)?;
    Ok((location.archetype, block, as_index(offset)))
}

/// In series: for each dirty node in order, its subtree, the subtrees nested in it skipped; one
/// chunk kept per depth for the task, and one parent widened per depth, from the room the
/// keeper made.
fn by_dirty_subtrees(task: TreeTask<'_, '_>, ran: &mut Ran) -> Result<(), EcsError> {
    let (run, step, _, _) = task;
    let table = run.table;
    let depths = usize::from(step.deepest).saturating_add(1);
    let mut frames = table.frames.try_borrow_mut().map_err(|_| EcsError::Busy)?;
    frames.clear();
    frames.resize(depths, None);
    let mut room = table.held.0.try_borrow_mut().map_err(|_| EcsError::Busy)?;
    // An empty list of a longer life is one of this life as it is: only the way back is
    // collected again.
    let mut held: Vec<DepthHeld<'_>> = core::mem::take(&mut *room);
    held.resize_with(depths, DepthHeld::default);
    let outcome = walk_dirty_subtrees(task, &mut frames, &mut held, ran);
    for slot in &mut held {
        release(slot.global.take(), run.version);
    }
    *room = recycle(held);
    outcome
}

/// The walk of `by_dirty_subtrees`: for each dirty node, its slot and the deeper slots that
/// follow it, from page to page. The parent of a slot is the last one seen a depth above: the
/// slot just before it when it is the first child, widened then, once, for all its children.
/// The parent of the root of a subtree is read by the table, unless the frame of its depth is
/// its own already: each frame says whose it is, so that a parent that does not move is read
/// once in the step, whatever the order of the dirty roots under it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
/// precision 31 point 13 (d)).
fn walk_dirty_subtrees<'s>(
    task: TreeTask<'s, '_>,
    frames: &mut [Option<OwnedFrame>],
    held: &mut [DepthHeld<'s>],
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let (run, step, stores, trees) = task;
    let table = run.table;
    // The depth, the node and the global placement of the slot computed last.
    let mut last: Option<(u16, u32, GlobalPlacement)> = None;
    walk_dirty(table, &step.dirty, |slot, root| {
        let depth = slot.depth;
        if root {
            if let Some(above) = depth.checked_sub(1) {
                // The number of the parent first: its slot is looked for only when the frame
                // of its depth is another's.
                let parent = table.parent_of(slot.node);
                let at = usize::from(above);
                if frames
                    .get(at)
                    .and_then(Option::as_ref)
                    .is_none_or(|own| own.owner != parent)
                {
                    let parent_slot = table.slot_of(parent).ok_or(EcsError::NoSuchRow)?;
                    let place = place_of(trees, parent_slot)?;
                    let frame = read_global(stores, place, held.get(at))?.as_parent();
                    if let Some(cell) = frames.get_mut(at) {
                        *cell = Some(OwnedFrame {
                            owner: parent,
                            frame,
                        });
                    }
                    ran.parents_located = ran.parents_located.saturating_add(1);
                }
            }
        } else if let Some((computed, owner, global)) = last
            && depth.checked_sub(1) == Some(computed)
            && let Some(frame) = frames.get_mut(usize::from(computed))
        {
            // The first child of the slot just computed: its parent widened once, for all.
            *frame = Some(OwnedFrame {
                owner,
                frame: global.as_parent(),
            });
        }
        let global = compute_slot(task, slot, frames, held, ran)?;
        last = Some((depth, slot.node, global));
        Ok(true)
    })
}

/// Computes the node of `slot` under the parent widened for its depth, its chunks kept in
/// `held`; its global placement.
fn compute_slot<'s>(
    task: TreeTask<'s, '_>,
    slot: &Slot,
    frames: &[Option<OwnedFrame>],
    held: &mut [DepthHeld<'s>],
    ran: &mut Ran,
) -> Result<GlobalPlacement, EcsError> {
    let depth = slot.depth;
    let parent = usize::from(depth)
        .checked_sub(1)
        .and_then(|above| frames.get(above))
        .and_then(Option::as_ref)
        .map(|own| &own.frame);
    let place = place_of(task.3, slot)?;
    let kept = held
        .get_mut(usize::from(depth))
        .ok_or(EcsError::NoSuchRow)?;
    let (local, jumped) = read_placement(task, place, &mut kept.placement)?;
    let global = compose(parent, &local);
    ran.count(write_global(task, place, global, jumped, &mut kept.global)?);
    ran.nodes = ran.nodes.saturating_add(1);
    Ok(global)
}

/// The global placement at `place`: from the chunk kept for its depth, when it is that one,
/// else read in shared mode (no other task nor depth holds it).
fn read_global(
    stores: &Stores<'_>,
    place: (ArchetypeId, BlockIndex, usize),
    held: Option<&DepthHeld<'_>>,
) -> Result<GlobalPlacement, EcsError> {
    let (archetype, block, row) = place;
    if let Some(held) = held.and_then(|slot| slot.global.as_ref())
        && held.at == (archetype, block)
    {
        return held
            .chunk
            .0
            .rows()
            .get(row)
            .copied()
            .ok_or(EcsError::NoSuchRow);
    }
    stores
        .global
        .chunk::<GlobalPlacement>(archetype, block)?
        .rows()
        .get(row)
        .copied()
        .ok_or(EcsError::NoSuchRow)
}

/// The `Placement` of the row at `place`, its chunk kept while the next read of its depth is in
/// it, and whether the row jumped; the placement of the origin, without a jump, for an entity
/// without one.
fn read_placement<'s>(
    task: TreeTask<'s, '_>,
    place: (ArchetypeId, BlockIndex, usize),
    held: &mut Option<Held<Option<ChunkShared<'s, Placement>>>>,
) -> Result<(Placement, bool), EcsError> {
    let (_, _, stores, _) = task;
    let (archetype, block, row) = place;
    if held
        .as_ref()
        .is_none_or(|held| held.at != (archetype, block))
    {
        *held = None;
        // An archetype without `Placement` has no column of it: the neutral placement, found
        // without a look in the graph of the archetypes.
        let chunk = absent_as_none(stores.placement.chunk::<Placement>(archetype, block))?;
        *held = Some(Held {
            at: (archetype, block),
            chunk,
        });
    }
    let Some(chunk) = held.as_ref().and_then(|held| held.chunk.as_ref()) else {
        return Ok((Placement::default(), false));
    };
    let meta = chunk.meta();
    let jumped = may_hold_jumps(meta) && row_jumped(meta, row);
    Ok((chunk.rows().get(row).copied().unwrap_or_default(), jumped))
}

/// Writes `global` at `place` when its bits differ, the row marked then, or when it `jumped`;
/// what it did. The chunk is kept while the next write of its depth is in it, and its column
/// raised when it is let go.
fn write_global<'s>(
    task: TreeTask<'s, '_>,
    place: (ArchetypeId, BlockIndex, usize),
    global: GlobalPlacement,
    jumped: bool,
    held: &mut Option<HeldGlobal<'s>>,
) -> Result<Written, EcsError> {
    let (run, _, stores, _) = task;
    let (archetype, block, row) = place;
    if held
        .as_ref()
        .is_none_or(|held| held.at != (archetype, block))
    {
        release(held.take(), run.version);
        // The keeper gives `GlobalPlacement` to every node: no look in the graph.
        *held = Some(Held {
            at: (archetype, block),
            chunk: (
                stores
                    .global
                    .chunk_mut::<GlobalPlacement>(archetype, block)?,
                false,
            ),
        });
    }
    let Some(held) = held.as_mut() else {
        return Ok(Written::default());
    };
    let (chunk, marked) = &mut held.chunk;
    let (rows, meta) = chunk.parts_mut();
    let marks = meta.marks_mut();
    let Some(slot) = rows.get_mut(row) else {
        return Ok(Written::default());
    };
    let written = write_changed(slot, marks, row, global, run.version, jumped);
    *marked |= written.marked;
    Ok(written)
}

/// Lets go of the chunk held, its column raised when a row of it was marked.
fn release(held: Option<HeldGlobal<'_>>, version: u64) {
    if let Some(held) = held
        && held.chunk.1
    {
        held.chunk.0.raise_column_version(version);
    }
}

/// The parent the form by depths read last, kept while the rows that follow have the same: its
/// handle, whether its global placement changed since the last run, its global placement
/// widened; and the chunk of the parents held while the next parent is in it.
#[derive(Default)]
struct LastParent<'s> {
    chunk: Option<Held<ChunkShared<'s, GlobalPlacement>>>,
    last: Option<(EntityHandle, bool, ParentFrame)>,
}

/// By depths, in one task: the depths from `from` to the deepest, one after the other, each on
/// its chunks.
fn by_depths_from<'s>(
    task: TreeTask<'s, '_>,
    by_depths: &'s DepthStores<'_>,
    from: u16,
    parents: &mut LastParent<'s>,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let (_, step, _, trees) = task;
    for depth in from..=step.deepest {
        for &archetype in &step.nodes {
            let mut failure = Ok(());
            trees.layouts.group_chunks(
                archetype.id,
                u128::from(depth),
                0,
                &mut |_, block, rows| {
                    if rows > 0 {
                        failure =
                            depth_chunk(task, by_depths, (archetype, block), depth, parents, ran);
                    }
                    failure.is_ok()
                },
            )?;
            failure?;
        }
    }
    Ok(())
}

/// The parent `entity` of a row: from the last read when it is the same, else found in the
/// table of the entities, its row read in the chunk of the parents (kept while the next parent
/// is in it) and widened once. Whether its global placement changed since `compare`, and its
/// frame.
fn parent_of_row<'s>(
    task: TreeTask<'s, '_>,
    by_depths: &DepthStores<'_>,
    entity: EntityHandle,
    parents: &mut LastParent<'s>,
    ran: &mut Ran,
) -> Result<(bool, ParentFrame), EcsError> {
    if let Some((last, moved, frame)) = parents.last
        && last == entity
    {
        return Ok((moved, frame));
    }
    let (_, step, stores, trees) = task;
    ran.parents_located = ran.parents_located.saturating_add(1);
    let (archetype, block, row) = entity_place(trees, by_depths, entity)?;
    if parents
        .chunk
        .as_ref()
        .is_none_or(|held| held.at != (archetype, block))
    {
        parents.chunk = None;
        parents.chunk = Some(Held {
            at: (archetype, block),
            chunk: stores.global.chunk::<GlobalPlacement>(archetype, block)?,
        });
    }
    let held = parents.chunk.as_ref().ok_or(EcsError::NoSuchRow)?;
    let moved = held.chunk.meta().marks().row_version(row) > step.compare;
    let global = held
        .chunk
        .rows()
        .get(row)
        .copied()
        .ok_or(EcsError::NoSuchRow)?;
    let frame = global.as_parent();
    parents.last = Some((entity, moved, frame));
    Ok((moved, frame))
}

/// The rows of one chunk of depth `depth`: each computed when one of its inputs changed since
/// the last run (its placement, its link to its parent, its depth, the global placement of its
/// parent), a column read only in an archetype that holds it.
fn depth_chunk<'s>(
    task: TreeTask<'s, '_>,
    by_depths: &'s DepthStores<'_>,
    at: (NodeArchetype, BlockIndex),
    depth: u16,
    parents: &mut LastParent<'s>,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let (run, step, stores, _) = task;
    let (archetype, block) = at;
    let id = archetype.id;
    let compare = step.compare;
    let depths = by_depths.depth.chunk_meta(id, block)?;
    let depth_marks = depths.marks();
    let placements = if archetype.placed {
        Some(stores.placement.chunk::<Placement>(id, block)?)
    } else {
        None
    };
    let links_to_parents = if archetype.linked && depth > 0 {
        Some(by_depths.parent.chunk::<ParentLink>(id, block)?)
    } else {
        None
    };
    let placed_meta = placements.as_ref().map(|chunk| chunk.meta());
    let placed_marks = placed_meta.map(ChunkMeta::marks);
    let jumps = placed_meta.filter(|meta| may_hold_jumps(meta));
    let linked_marks = links_to_parents.as_ref().map(|chunk| chunk.meta().marks());
    let mut globals = stores.global.chunk_mut::<GlobalPlacement>(id, block)?;
    let rows = globals.rows().len();
    let mut marked = false;
    for row in 0..rows {
        let mut dirty =
            step.every || inputs_moved(Some(depth_marks), placed_marks, linked_marks, row, compare);
        let parent = match links_to_parents
            .as_ref()
            .and_then(|chunk| chunk.rows().get(row))
        {
            None => None,
            Some(link) => {
                let (moved, frame) = parent_of_row(task, by_depths, link.parent, parents, ran)?;
                dirty |= moved;
                Some(frame)
            }
        };
        if !dirty {
            continue;
        }
        let local = placements
            .as_ref()
            .and_then(|chunk| chunk.rows().get(row))
            .copied()
            .unwrap_or_default();
        let global = compose(parent.as_ref(), &local);
        ran.nodes = ran.nodes.saturating_add(1);
        let jumped = jumps.is_some_and(|meta| row_jumped(meta, row));
        let (rows_out, meta) = globals.parts_mut();
        let marks_out = meta.marks_mut();
        if let Some(slot) = rows_out.get_mut(row) {
            let written = write_changed(slot, marks_out, row, global, run.version, jumped);
            marked |= written.marked;
            ran.count(written);
        }
    }
    if marked {
        globals.raise_column_version(run.version);
    }
    Ok(())
}

/// Adds what a task did to the counters of the table: one addition per counter and per task.
fn count(counters: &PropagationCounters, ran: &Ran) {
    PropagationCounters::add(&counters.nodes_computed, ran.nodes);
    PropagationCounters::add(&counters.lone_computed, ran.alone);
    PropagationCounters::add(&counters.rows_written, ran.written);
    PropagationCounters::add(&counters.parents_located, ran.parents_located);
}

/// The parameter of the propagation: the blocks its plan gives (in the first pass, one per
/// chunk of entities alone to compute; then one for the trees in series or in one pass, or one
/// per chunk of the depth of a pass) and what a task needs. It reads `Placement`, `ParentLink`,
/// `HierarchyLinks`, `HierarchyDepth` and the table of the hierarchy, and writes
/// `GlobalPlacement`.
pub struct Propagation<'a> {
    keys: SpatialKeys,
    share: &'a StorageShare,
    version: WorldVersion,
    blocks: Range<u32>,
}

/// What the parameter keeps: the keys of the build it was made for, the key of the table of the
/// hierarchy among its resources, found once, and its pass among the passes the system is
/// compiled in. The decision of a step lives in the table of the hierarchy.
#[derive(Debug)]
pub struct PropagationState {
    keys: SpatialKeys,
    table: ResourceKey,
    pass: u32,
    passes: u32,
}

impl SystemNeed for Propagation<'_> {
    type State = PropagationState;
    type Item<'a, 'b>
        = Propagation<'a>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let keys = SpatialKeys::of(need.types()).ok_or(EcsError::UnknownType)?;
        // The table read at each plan by its key, never looked for by its type
        // (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 14 (e)).
        let table = need
            .types()
            .resources()
            .key_or_unknown::<HierarchyTable>()?;
        // It computes every entity of a tree it touches, received or predicted: it cannot keep
        // the entities predicted alone, so a system that would be filtered so is refused.
        if need.keeps_predicted_rows() {
            return Err(EcsError::QueryRefused {
                ty: GlobalPlacement::DECL.stable_name(),
                reason: "the propagation computes every entity of a tree, predicted or received: its system is `derived`, never filtered by entity",
            });
        }
        let accesses = need.accesses();
        for read in [keys.placement, keys.parent, keys.links, keys.depth] {
            accesses.push(AccessKey::Component(read), AccessMode::Read);
        }
        accesses.push(AccessKey::Component(keys.global), AccessMode::Write);
        Ok(PropagationState {
            keys,
            table,
            pass: need.pass(),
            passes: need.passes(),
        })
    }

    fn plan(state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let blocks = {
            let share = plan.share();
            let table = share.resource_read_at::<HierarchyTable>(state.table)?;
            let mut step = table.step.try_borrow_mut().map_err(|_| EcsError::Busy)?;
            let run = Run {
                cells: &share.cells,
                keys: state.keys,
                version: plan.version().0,
                table: &table,
            };
            plan_pass(&run, &mut step, state.pass, state.passes)?
        };
        plan.work = Some(WorkPlan { blocks, rows: None });
        Ok(())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(Propagation {
            keys: state.keys,
            share: ctx.share(),
            version: ctx.version(),
            blocks: ctx.blocks(),
        })
    }
}

impl PropagationState {
    /// The state of the types of `world`, in a step of one pass.
    #[cfg(test)]
    pub(crate) fn for_world(world: &crate::entity::world::World) -> Result<Self, EcsError> {
        Self::of_setup(world, |setup| setup)
    }

    /// The state of the types of `world`, for the pass `pass` of a system compiled in
    /// `passes`: built as the graph builds the node of that pass, through the setup the
    /// template gives it (`SystemSetup::with_pass`, `SystemSetup::with_passes`), so that the
    /// state holds the count the build read (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point 1).
    #[cfg(test)]
    pub(crate) fn for_pass(
        world: &crate::entity::world::World,
        pass: u32,
        passes: u32,
    ) -> Result<Self, EcsError> {
        Self::of_setup(world, |setup| setup.with_pass(pass).with_passes(passes))
    }

    /// The state the propagation builds from the setup of `world` that `shape` gives.
    #[cfg(test)]
    fn of_setup(
        world: &crate::entity::world::World,
        shape: impl FnOnce(crate::stage::SystemSetup<'_>) -> crate::stage::SystemSetup<'_>,
    ) -> Result<Self, EcsError> {
        let setup =
            crate::stage::SystemSetup::new(world.id(), world.types(), t3dd_tasks::NodeRank(0));
        let mut need = NeedBuild::new(shape(setup), &PROPAGATE);
        <Propagation<'_> as SystemNeed>::build(&mut need)
    }
}

impl<'a> Propagation<'a> {
    /// The parameter of the task of the blocks `blocks`, out of a node.
    #[cfg(test)]
    pub(crate) fn for_blocks(
        state: &PropagationState,
        share: &'a StorageShare,
        version: WorldVersion,
        blocks: Range<u32>,
    ) -> Self {
        Self {
            keys: state.keys,
            share,
            version,
            blocks,
        }
    }
}

impl Propagation<'_> {
    /// The blocks of this task, by the decision of the plan, over the table `table`: what it
    /// did added to the counters of the table once, and the version of `GlobalPlacement` raised
    /// when it wrote, even when it fails; its blocks count as finished only when it did not
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 6 (b)).
    ///
    /// # Errors
    ///
    /// A borrow refused without waiting (a defect of declaration), or a version out of the
    /// step.
    pub fn run(&self, table: &HierarchyTable) -> Result<(), EcsError> {
        let cells = &self.share.cells;
        cells.run_versions.check(self.version, self.version)?;
        let step = table.step.try_borrow().map_err(|_| EcsError::Busy)?;
        let run = Run {
            cells,
            keys: self.keys,
            version: self.version.0,
            table,
        };
        let mut ran = Ran::default();
        let outcome = run_blocks(&run, &step, self.blocks.clone(), &mut ran);
        if ran.written > 0 || ran.jumps_marked > 0 {
            cells
                .stores
                .raise_type_version(self.keys.global, self.version.0);
        }
        count(&table.counters, &ran);
        outcome?;
        step.finished.fetch_add(
            self.blocks.end.saturating_sub(self.blocks.start),
            Ordering::AcqRel,
        );
        Ok(())
    }
}

/// The propagation of the placement: `GlobalPlacement` deduced from `Placement` and the
/// hierarchy, for what changed since the last run; compiled in the passes of
/// `ecs.spatial.depth_passes`, pass d doing the depth d of the form by depths, the last one the
/// deeper depths (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 points 1 (b) and 2).
#[crate::system(
    module = "spatial",
    phase = "react",
    predicted,
    derived,
    passes = crate::settings::EcsSpatialSettings::DEPTH_PASSES_NAME
)]
pub fn propagate(
    propagation: Propagation<'_>,
    table: ResourceRead<'_, HierarchyTable>,
) -> Result<(), EcsError> {
    propagation.run(&table)
}
