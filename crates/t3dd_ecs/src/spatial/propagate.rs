//! The propagation of the placement (docs/design/ecs.md §3.12, amendment 27 points 1, 3 and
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
//!   as the series cannot win any more.
//! - **In series, by dirty subtrees**: the plan sets one bit per node whose row of `Placement`,
//!   of `HierarchyLinks` or of `ParentLink` changed (found by the tree and the rank its row of
//!   links holds, no hash table); one task computes, for each bit in
//!   order, the subtree of its node (a contiguous run of its segment), its parent read once in
//!   the column, and skips the subtrees nested in it.
//! - **By depths**: the rows of a depth are grouped (`HierarchyDepth`), so a chunk holds one
//!   depth. Pass d walks the chunks of depth d and reads the parents in the chunks of depth
//!   d − 1, finished; a row is computed when its placement, its links, its link to its parent
//!   or the global placement of its parent changed since the last run. Written for `ecs.spatial.depth_passes` passes,
//!   the last doing the deeper depths one after the other; played in one task until the step
//!   graph compiles a system in passes (`ecs-L7c`): exact, not yet parallel between depths.
//!
//! The two forms make the same operations on each node (`GlobalPlacement::then_local`), and a
//! row not computed has inputs unchanged: the choice never changes the result, to the bit. A
//! row of `GlobalPlacement` is written only when its value changes, and only then marked. A
//! world where nothing moved does not run the system at all: its plan reads one version per
//! type it reads. No allocation once the keeper made the room of the work; the counters, one
//! addition per task.
//!
//! Never filtered by entity (a system `derived`): a client recomputes the global placement of
//! the entities it receives as of those it predicts.

use core::ops::Range;
use core::sync::atomic::{AtomicU32, Ordering};

use atomic_refcell::AtomicRef;
use t3dd_collections::BitSet;
use t3dd_tasks::WorkPlan;

use crate::change::WorldVersion;
use crate::entity::EntityHandle;
use crate::entity::table::EntityTable;
use crate::entity::world::{StorageShare, WorldCells};
use crate::query::{AccessMode, SameBits};
use crate::registry::ArchetypeId;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::resource::ResourceRead;
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{GlobalPlacement, HierarchyLinks, ParentLink, Placement};
use crate::spatial::table::{
    HierarchyTable, NO_PARENT, PropagationCosts, PropagationCounters, TreeNode, index,
};
use crate::stage::{AccessKey, NeedBuild, NeedPlan, RunCtx, SystemNeed};
use crate::storage::{BlockIndex, ChunkExclusive, ChunkShared, LayoutsGuard, StoreGuard};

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
    let workers = f64::from(costs.workers.max(1));
    f64::from(attached) * costs.levels_ns / workers + f64::from(passes) * costs.wake_ns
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
        match costs {
            Some(costs)
                if depth_cost(attached, &costs, passes)
                    < margin * f64::from(dirty) * costs.dirty_trees_ns =>
            {
                Self::Levels
            }
            _ => Self::DirtyTrees,
        }
    }
}

/// The decision of a step, written by the plan and read by the tasks: a field of the table of
/// the hierarchy, so that the passes of a system compiled in passes read the decision of the
/// first. Neither fingerprinted nor photographed.
#[derive(Debug, Default)]
pub(crate) struct StepWork {
    /// The dirty nodes, by their bit in the table: the room made by the keeper.
    pub(crate) dirty: BitSet,
    /// The version of the last decision whose blocks all finished: what a run compares with;
    /// none before the first (docs/design/ecs.md amendment 27 point 20 (b)).
    since: Option<u64>,
    /// The version of the last decision, until it is known to have finished.
    pending: Option<u64>,
    /// The blocks the last decision planned.
    planned: u32,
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
    /// The chunks of entities alone to compute, one block each.
    lone: Vec<(ArchetypeId, BlockIndex)>,
    /// The archetypes of the graph already looked at.
    seen: usize,
    /// The archetypes of the entities alone: `Placement` and `GlobalPlacement`, without
    /// `HierarchyLinks`.
    alone: Vec<ArchetypeId>,
    /// The archetypes of the nodes of trees: `HierarchyLinks`, `HierarchyDepth` and
    /// `GlobalPlacement`.
    nodes: Vec<ArchetypeId>,
}

impl StepWork {
    /// The room of the set of the dirty nodes, in bits.
    #[cfg(test)]
    pub(crate) fn dirty_room(&self) -> usize {
        self.dirty.capacity()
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
    /// The passes by depths played.
    pub(crate) passes: u64,
}

/// What a run reads: the storage, the keys, its version and the table.
pub(crate) struct Run<'a> {
    pub(crate) cells: &'a WorldCells,
    pub(crate) keys: SpatialKeys,
    pub(crate) version: u64,
    pub(crate) table: &'a HierarchyTable,
}

/// The stores a task borrows, in shared mode, for its life; their chunks one at a time.
pub(crate) struct Stores<'a> {
    placement: StoreGuard<'a>,
    global: StoreGuard<'a>,
    links: StoreGuard<'a>,
    parent: StoreGuard<'a>,
    layouts: LayoutsGuard<'a>,
    entities: AtomicRef<'a, EntityTable>,
}

impl<'a> Stores<'a> {
    /// The stores of `run`.
    pub(crate) fn borrow(run: &Run<'a>) -> Result<Self, EcsError> {
        let stores = &run.cells.stores;
        Ok(Self {
            placement: stores.borrow_store(run.keys.placement)?,
            global: stores.borrow_store(run.keys.global)?,
            links: stores.borrow_store(run.keys.links)?,
            parent: stores.borrow_store(run.keys.parent)?,
            layouts: stores.read_layouts()?,
            entities: run.cells.entities()?,
        })
    }
}

/// A chunk kept while the next row read or written is in it.
struct Held<C> {
    at: (ArchetypeId, BlockIndex),
    chunk: C,
}

/// The chunk of `GlobalPlacement` a task writes, with whether a row of it changed.
type HeldGlobal<'a> = Held<(ChunkExclusive<'a, GlobalPlacement>, bool)>;

/// Plans one run at `version`: the archetypes matched, the chunks of entities alone, the form
/// of the trees and their dirty nodes. Returns the blocks of the run: one per chunk of
/// entities alone, and one for the trees when they have something to compute.
pub(crate) fn plan_run(run: &Run<'_>, step: &mut StepWork) -> Result<u32, EcsError> {
    let table = run.table;
    match_archetypes(run, step)?;
    // The comparison moves on only past a decision all of whose blocks finished: a step
    // abandoned after the plan, or a task that failed, loses no row.
    if let Some(pending) = step.pending.take()
        && step.finished.load(Ordering::Acquire) == step.planned
    {
        step.since = Some(pending);
    }
    step.every = step.since.is_none();
    step.compare = step.since.unwrap_or(0);
    let placement = run.cells.stores.borrow_store(run.keys.placement)?;
    let layouts = run.cells.stores.read_layouts()?;
    plan_alone(run, step, &placement, &layouts)?;
    step.form = None;
    let attached = u32::try_from(table.node_count()).unwrap_or(u32::MAX);
    let mut marked = 0_u64;
    if attached > 0 {
        let rules = &table.rules;
        let deepest = u32::from(table.depth());
        step.passes = rules.depth_passes.min(deepest.saturating_add(1));
        // The series loses once its nodes pass this count; never while no cost is known.
        let limit = table.costs.map_or(f64::INFINITY, |costs| {
            depth_cost(attached, &costs, step.passes)
                / (rules.level_pass_margin * costs.dirty_trees_ns)
        });
        let dirty = mark_dirty(run, step, &placement, &layouts, limit, &mut marked)?;
        if dirty > 0 {
            let past = f64::from(dirty) > limit;
            step.form = Some(if past {
                PropagationForm::Levels
            } else {
                PropagationForm::choose(
                    attached,
                    dirty,
                    table.costs,
                    step.passes,
                    rules.level_pass_margin,
                )
            });
        }
    }
    let counters = &table.counters;
    PropagationCounters::add(&counters.rows_marked, marked);
    let trees = u32::from(step.form.is_some());
    let blocks = u32::try_from(step.lone.len())
        .unwrap_or(u32::MAX)
        .saturating_add(trees);
    step.pending = Some(run.version);
    step.planned = blocks;
    step.finished.store(0, Ordering::Release);
    PropagationCounters::add(&counters.runs, u64::from(blocks > 0));
    PropagationCounters::add(
        &counters.dirty_tree_runs,
        u64::from(step.form == Some(PropagationForm::DirtyTrees)),
    );
    PropagationCounters::add(
        &counters.level_runs,
        u64::from(step.form == Some(PropagationForm::Levels)),
    );
    Ok(blocks)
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
    step.form = Some(form);
    step.passes = table
        .rules
        .depth_passes
        .min(u32::from(table.depth()).saturating_add(1));
    step.dirty.clear();
    let mut count = 0_u32;
    for (number, _) in table.live_trees() {
        mark(
            table,
            &mut step.dirty,
            (number, 0),
            &mut count,
            f64::INFINITY,
        );
    }
    Ok(())
}

/// Brings the lists of archetypes up to the archetypes of the world: only those made since
/// the last plan are looked at.
fn match_archetypes(run: &Run<'_>, step: &mut StepWork) -> Result<(), EcsError> {
    let archetypes = run.cells.archetypes()?;
    let keys = run.keys;
    for (id, archetype) in archetypes.iter().skip(step.seen) {
        let global = archetype.has(keys.global);
        let links = archetype.has(keys.links);
        if global && links && archetype.has(keys.depth) {
            step.nodes.push(id);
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
        if !every && placement.column_version(archetype)? <= compare {
            continue;
        }
        let mut failure = Ok(());
        layouts.chunks_in_order(archetype, &mut |block, rows| {
            if rows == 0 || failure.is_err() {
                return;
            }
            let changed = if every {
                Ok(true)
            } else {
                placement
                    .chunk_meta(archetype, block)
                    .map(|meta| meta.marks().changed_since(compare))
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

/// Marks the dirty nodes: each node whose row of `Placement`, of `HierarchyLinks` or of
/// `ParentLink` changed since the last run (docs/design/ecs.md amendment 27 point 20 (a)); every
/// root at the first run. Stops as soon as their subtrees pass `limit` nodes. Returns the nodes
/// of their subtrees (a nested subtree counted again: an upper bound), and counts the rows read
/// in `marked`.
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
    let mut count = 0_u32;
    if every {
        for (number, _) in table.live_trees() {
            if mark(table, dirty, (number, 0), &mut count, limit) {
                return Ok(count);
            }
        }
        return Ok(count);
    }
    let keys = run.keys;
    let moved = |key| {
        run.cells
            .stores
            .type_version(key)
            .map(|version| version > compare)
    };
    if !moved(keys.placement)? && !moved(keys.links)? && !moved(keys.parent)? {
        return Ok(count);
    }
    let links = run.cells.stores.borrow_store(keys.links)?;
    let parents = run.cells.stores.borrow_store(keys.parent)?;
    let archetypes = run.cells.archetypes()?;
    for &archetype in nodes.iter() {
        let linked = archetypes.get(archetype)?.has(keys.parent);
        let column_moved = |store: &StoreGuard<'_>| {
            store
                .column_version(archetype)
                .map(|version| version > compare)
        };
        if !column_moved(placement)?
            && !column_moved(&links)?
            && !(linked && column_moved(&parents)?)
        {
            continue;
        }
        let mut stop = false;
        let mut failure = Ok(());
        layouts.chunks_in_order(archetype, &mut |block, rows| {
            if stop || failure.is_err() || rows == 0 {
                return;
            }
            let outcome = (|| -> Result<bool, EcsError> {
                let row_links = links.chunk::<HierarchyLinks>(archetype, block)?;
                let links_marks = row_links.meta().marks();
                let placed = placement.chunk_meta(archetype, block)?;
                let placed_marks = placed.marks();
                let linked_meta = if linked {
                    Some(parents.chunk_meta(archetype, block)?)
                } else {
                    None
                };
                let linked_marks = linked_meta.as_ref().map(|meta| meta.marks());
                if !links_marks.changed_since(compare)
                    && !placed_marks.changed_since(compare)
                    && !linked_marks.is_some_and(|marks| marks.changed_since(compare))
                {
                    return Ok(false);
                }
                for (row, held) in row_links.rows().iter().enumerate() {
                    if links_marks.row_version(row) <= compare
                        && placed_marks.row_version(row) <= compare
                        && linked_marks.is_none_or(|marks| marks.row_version(row) <= compare)
                    {
                        continue;
                    }
                    *marked = marked.saturating_add(1);
                    if mark(table, dirty, (held.tree(), held.rank()), &mut count, limit) {
                        return Ok(true);
                    }
                }
                Ok(false)
            })();
            match outcome {
                Ok(past) => stop = past,
                Err(error) => failure = Err(error),
            }
        })?;
        failure?;
        if stop {
            break;
        }
    }
    Ok(count)
}

/// Sets the bit of the node `node` (tree, rank) when it is not set yet, its subtree added to
/// `count`; whether `count` passed `limit`.
fn mark(
    table: &HierarchyTable,
    dirty: &mut BitSet,
    node: (u32, u32),
    count: &mut u32,
    limit: f64,
) -> bool {
    let (tree, rank) = node;
    if let (Some(bit), Some(found)) = (table.bit_of(tree, rank), table.node(tree, rank))
        && dirty.insert(bit)
    {
        *count = count.saturating_add(found.end.saturating_sub(rank));
    }
    f64::from(*count) > limit
}

/// One task of a run: its blocks, by the decision of the plan.
pub(crate) fn run_blocks(
    run: &Run<'_>,
    step: &StepWork,
    blocks: Range<u32>,
) -> Result<Ran, EcsError> {
    let stores = Stores::borrow(run)?;
    let mut ran = Ran::default();
    for block in blocks {
        match step.lone.get(index(block)) {
            Some(&(archetype, chunk)) => {
                alone_chunk(run, step, &stores, archetype, chunk, &mut ran)?
            }
            None => match step.form {
                Some(PropagationForm::DirtyTrees) => {
                    by_dirty_subtrees(run, step, &stores, &mut ran)?
                }
                Some(PropagationForm::Levels) => by_depths(run, step, &stores, &mut ran)?,
                None => {}
            },
        }
    }
    Ok(ran)
}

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
    let marks = placements.meta().marks();
    let mut globals = stores
        .global
        .chunk_mut::<GlobalPlacement>(archetype, block)?;
    let (rows_out, marks_out) = globals.parts_mut();
    let mut changed = false;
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
        if !slot.same_bits(&global) {
            *slot = global;
            marks_out.mark(row, run.version);
            changed = true;
            ran.written = ran.written.saturating_add(1);
        }
    }
    if changed {
        globals.raise_column_version(run.version);
    }
    Ok(())
}

/// Where the row of `node` is now: its place in the table when the entity is still there, or
/// else its place in the table of the entities (until `ecs-L7c` follows the moves).
fn place_of(
    stores: &Stores<'_>,
    node: &TreeNode,
) -> Result<(ArchetypeId, BlockIndex, usize), EcsError> {
    if let Ok((block, offset)) = stores.layouts.block_of(node.archetype, node.row)
        && stores.layouts.entity_at(node.archetype, block, offset) == Ok(node.entity)
    {
        return Ok((node.archetype, block, index(offset)));
    }
    entity_place(stores, node.entity)
}

/// Where the row of `entity` is, by the table of the entities.
fn entity_place(
    stores: &Stores<'_>,
    entity: EntityHandle,
) -> Result<(ArchetypeId, BlockIndex, usize), EcsError> {
    let location = stores.entities.locate(entity)?;
    let (block, offset) = stores.layouts.block_of(location.archetype, location.row)?;
    Ok((location.archetype, block, index(offset)))
}

/// In series: for each dirty node in order, its subtree, its parent read once in the column,
/// the subtrees nested in it skipped.
fn by_dirty_subtrees(
    run: &Run<'_>,
    step: &StepWork,
    stores: &Stores<'_>,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let table = run.table;
    let mut segment = table.segment.try_borrow_mut().map_err(|_| EcsError::Busy)?;
    let mut held_global: Option<HeldGlobal<'_>> = None;
    let mut held_placement: Option<Held<ChunkShared<'_, Placement>>> = None;
    let outcome = (|| {
        let mut skip_until = 0_usize;
        let mut cursor = 0_usize;
        for bit in step.dirty.iter() {
            if bit < skip_until {
                continue;
            }
            while table
                .blocks
                .get(cursor)
                .is_some_and(|block| bit >= block.first_bit.saturating_add(block.room()))
            {
                cursor = cursor.saturating_add(1);
            }
            let Some(block) = table.blocks.get(cursor) else {
                break;
            };
            let position = bit.saturating_sub(block.first_bit);
            let Some(&first) = block.nodes.get(position) else {
                continue;
            };
            let Some(tree) = table.tree(first.tree) else {
                continue;
            };
            let start = index(tree.start);
            let rank = u32::try_from(position.saturating_sub(start)).unwrap_or(u32::MAX);
            let end = start.saturating_add(index(first.end));
            skip_until = block.first_bit.saturating_add(end);
            let parent_global = if first.parent == NO_PARENT {
                None
            } else {
                let parent = block
                    .nodes
                    .get(start.saturating_add(index(first.parent)))
                    .ok_or(EcsError::NoSuchRow)?;
                let place = place_of(stores, parent)?;
                Some(read_global(stores, place, &held_global)?)
            };
            segment.clear();
            for node in block.nodes.get(position..end).unwrap_or_default() {
                let place = place_of(stores, node)?;
                let local = read_placement(run, stores, place, &mut held_placement)?;
                let global = if segment.is_empty() {
                    match parent_global {
                        Some(parent) => parent.then_local(&local),
                        None => GlobalPlacement::of_root(&local),
                    }
                } else {
                    match segment.get(index(node.parent.saturating_sub(rank))) {
                        Some(parent) => parent.then_local(&local),
                        None => GlobalPlacement::of_root(&local),
                    }
                };
                segment.push(global);
                if write_global(run, stores, place, global, &mut held_global)? {
                    ran.written = ran.written.saturating_add(1);
                }
                ran.nodes = ran.nodes.saturating_add(1);
            }
        }
        Ok(())
    })();
    release(held_global, run.version);
    outcome
}

/// The global placement at `place`: from the chunk written, when it is that one, else read
/// in shared mode.
fn read_global(
    stores: &Stores<'_>,
    place: (ArchetypeId, BlockIndex, usize),
    held: &Option<HeldGlobal<'_>>,
) -> Result<GlobalPlacement, EcsError> {
    let (archetype, block, row) = place;
    if let Some(held) = held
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

/// The `Placement` of the row at `place`, its chunk kept while the next read is in it; the
/// placement of the origin for an entity without one.
fn read_placement<'a>(
    run: &Run<'_>,
    stores: &'a Stores<'_>,
    place: (ArchetypeId, BlockIndex, usize),
    held: &mut Option<Held<ChunkShared<'a, Placement>>>,
) -> Result<Placement, EcsError> {
    let (archetype, block, row) = place;
    if held
        .as_ref()
        .is_none_or(|held| held.at != (archetype, block))
    {
        *held = None;
        if !run
            .cells
            .archetypes()?
            .get(archetype)?
            .has(run.keys.placement)
        {
            return Ok(Placement::default());
        }
        *held = Some(Held {
            at: (archetype, block),
            chunk: stores.placement.chunk::<Placement>(archetype, block)?,
        });
    }
    Ok(held
        .as_ref()
        .and_then(|held| held.chunk.rows().get(row))
        .copied()
        .unwrap_or_default())
}

/// Writes `global` at `place` when its bits differ, the row marked; whether it wrote. The
/// chunk is kept while the next write is in it, and its column raised when it is let go.
fn write_global<'a>(
    run: &Run<'_>,
    stores: &'a Stores<'_>,
    place: (ArchetypeId, BlockIndex, usize),
    global: GlobalPlacement,
    held: &mut Option<HeldGlobal<'a>>,
) -> Result<bool, EcsError> {
    let (archetype, block, row) = place;
    if held
        .as_ref()
        .is_none_or(|held| held.at != (archetype, block))
    {
        release(held.take(), run.version);
        if !run.cells.archetypes()?.get(archetype)?.has(run.keys.global) {
            return Ok(false);
        }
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
        return Ok(false);
    };
    let (chunk, changed) = &mut held.chunk;
    let (rows, marks) = chunk.parts_mut();
    let Some(slot) = rows.get_mut(row) else {
        return Ok(false);
    };
    if slot.same_bits(&global) {
        return Ok(false);
    }
    *slot = global;
    marks.mark(row, run.version);
    *changed = true;
    Ok(true)
}

/// Lets go of the chunk held, its column raised when a row of it changed.
fn release(held: Option<HeldGlobal<'_>>, version: u64) {
    if let Some(held) = held
        && held.chunk.1
    {
        held.chunk.0.raise_column_version(version);
    }
}

/// By depths: the passes one after the other, pass d on the chunks of depth d, the last pass
/// on the deeper depths one after the other.
fn by_depths(
    run: &Run<'_>,
    step: &StepWork,
    stores: &Stores<'_>,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let passes = step.passes.max(1);
    let deepest = run.table.depth();
    for pass in 0..passes {
        let last = pass.saturating_add(1) == passes;
        let first_depth = u16::try_from(pass).unwrap_or(u16::MAX);
        let depths = if last {
            first_depth..=deepest
        } else {
            first_depth..=first_depth
        };
        for depth in depths {
            depth_pass(run, step, stores, depth, ran)?;
        }
        ran.passes = ran.passes.saturating_add(1);
    }
    Ok(())
}

/// The rows of depth `depth`, chunk by chunk: the chunks of the group of that depth in each
/// archetype of nodes.
fn depth_pass(
    run: &Run<'_>,
    step: &StepWork,
    stores: &Stores<'_>,
    depth: u16,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let mut parents: Option<Held<ChunkShared<'_, GlobalPlacement>>> = None;
    for &archetype in &step.nodes {
        let mut failure = Ok(());
        stores
            .layouts
            .group_chunks(archetype, u128::from(depth), &mut |_, block, rows| {
                if rows > 0 {
                    failure = depth_chunk(
                        run,
                        step,
                        stores,
                        (archetype, block),
                        depth,
                        &mut parents,
                        ran,
                    );
                }
                failure.is_ok()
            })?;
        failure?;
    }
    Ok(())
}

/// The rows of one chunk of depth `depth`: each computed when its placement, its links, its
/// link to its parent or the global placement of its parent changed since the last run.
fn depth_chunk<'a>(
    run: &Run<'_>,
    step: &StepWork,
    stores: &'a Stores<'_>,
    at: (ArchetypeId, BlockIndex),
    depth: u16,
    parents: &mut Option<Held<ChunkShared<'a, GlobalPlacement>>>,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let (archetype, block) = at;
    let compare = step.compare;
    let links = stores.links.chunk::<HierarchyLinks>(archetype, block)?;
    let links_marks = links.meta().marks();
    let placements = if run
        .cells
        .archetypes()?
        .get(archetype)?
        .has(run.keys.placement)
    {
        Some(stores.placement.chunk::<Placement>(archetype, block)?)
    } else {
        None
    };
    let links_to_parents = if depth > 0 {
        Some(stores.parent.chunk::<ParentLink>(archetype, block)?)
    } else {
        None
    };
    let mut globals = stores
        .global
        .chunk_mut::<GlobalPlacement>(archetype, block)?;
    let mut changed = false;
    for row in 0..links.rows().len() {
        let placed_moved = placements
            .as_ref()
            .is_some_and(|chunk| chunk.meta().marks().row_version(row) > compare);
        let mut dirty = step.every || placed_moved || links_marks.row_version(row) > compare;
        let parent_global = match links_to_parents
            .as_ref()
            .and_then(|chunk| chunk.rows().get(row))
        {
            None => None,
            Some(link) => {
                dirty |= links_to_parents
                    .as_ref()
                    .is_some_and(|chunk| chunk.meta().marks().row_version(row) > compare);
                let (parent_archetype, parent_block, parent_row) =
                    entity_place(stores, link.parent)?;
                if parents
                    .as_ref()
                    .is_none_or(|held| held.at != (parent_archetype, parent_block))
                {
                    *parents = Some(Held {
                        at: (parent_archetype, parent_block),
                        chunk: stores
                            .global
                            .chunk::<GlobalPlacement>(parent_archetype, parent_block)?,
                    });
                }
                let held = parents.as_ref().ok_or(EcsError::NoSuchRow)?;
                dirty |= held.chunk.meta().marks().row_version(parent_row) > compare;
                Some(
                    held.chunk
                        .rows()
                        .get(parent_row)
                        .copied()
                        .ok_or(EcsError::NoSuchRow)?,
                )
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
        let global = match parent_global {
            Some(parent) => parent.then_local(&local),
            None => GlobalPlacement::of_root(&local),
        };
        ran.nodes = ran.nodes.saturating_add(1);
        let (rows_out, marks_out) = globals.parts_mut();
        if let Some(slot) = rows_out.get_mut(row)
            && !slot.same_bits(&global)
        {
            *slot = global;
            marks_out.mark(row, run.version);
            changed = true;
            ran.written = ran.written.saturating_add(1);
        }
    }
    if changed {
        globals.raise_column_version(run.version);
    }
    Ok(())
}

/// Adds what a task did to the counters of the table: one addition per counter and per task.
pub(crate) fn count(counters: &PropagationCounters, ran: &Ran) {
    PropagationCounters::add(&counters.nodes_computed, ran.nodes);
    PropagationCounters::add(&counters.lone_computed, ran.alone);
    PropagationCounters::add(&counters.rows_written, ran.written);
    PropagationCounters::add(&counters.depth_passes, ran.passes);
}

/// The parameter of the propagation: the blocks its plan gives (one per chunk of entities
/// alone to compute, one for the trees) and what a task needs. It reads `Placement`,
/// `ParentLink`, `HierarchyLinks`, `HierarchyDepth` and the table of the hierarchy, and writes
/// `GlobalPlacement`.
pub struct Propagation<'a> {
    keys: SpatialKeys,
    share: &'a StorageShare,
    version: WorldVersion,
    blocks: Range<u32>,
}

/// What the parameter keeps: the keys of the build it was made for. The decision of a step
/// lives in the table of the hierarchy.
#[derive(Debug)]
pub struct PropagationState {
    keys: SpatialKeys,
}

impl SystemNeed for Propagation<'_> {
    type State = PropagationState;
    type Item<'a, 'b>
        = Propagation<'a>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let keys = SpatialKeys::of(need.types()).ok_or(EcsError::UnknownType)?;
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
        Ok(PropagationState { keys })
    }

    fn plan(state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let blocks = {
            let share = plan.share();
            let table = share.resource_read::<HierarchyTable>()?;
            let mut step = table.step.try_borrow_mut().map_err(|_| EcsError::Busy)?;
            let run = Run {
                cells: &share.cells,
                keys: state.keys,
                version: plan.version().0,
                table: &table,
            };
            plan_run(&run, &mut step)?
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
    /// The state of the keys `keys`.
    #[cfg(test)]
    pub(crate) fn for_keys(keys: SpatialKeys) -> Self {
        Self { keys }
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
    /// did added to the counters of the table once.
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
        let ran = run_blocks(&run, &step, self.blocks.clone())?;
        step.finished.fetch_add(
            self.blocks.end.saturating_sub(self.blocks.start),
            Ordering::AcqRel,
        );
        if ran.written > 0 {
            cells
                .stores
                .raise_type_version(self.keys.global, self.version.0);
        }
        count(&table.counters, &ran);
        Ok(())
    }
}

/// The propagation of the placement: `GlobalPlacement` deduced from `Placement` and the
/// hierarchy, for what changed since the last run.
#[crate::system(module = "spatial", phase = "react", predicted, derived)]
pub fn propagate(
    propagation: Propagation<'_>,
    table: ResourceRead<'_, HierarchyTable>,
) -> Result<(), EcsError> {
    propagation.run(&table)
}
