//! The propagation of the placement (docs/design/ecs.md §3.12): the system `spatial.propagate`,
//! of the phase `react`, `predicted` and `derived`, which deduces `GlobalPlacement` from
//! `Placement` and the table of the hierarchy, only where something changed.
//!
//! - **The entities alone** (without a parent nor a child): their global placement is their
//!   placement, computed for the rows of `Placement` changed since the last run, the two
//!   columns walked side by side, chunk by chunk.
//! - **The trees**: a tree is dirty when one of its nodes has a row of `Placement` changed
//!   since the last run (read in the marks), or when it was built again since. With `d` nodes
//!   in dirty trees and `n` nodes in all, the form is chosen by the costs calibrated at start on
//!   the machine where the world runs (`PropagationCosts`): by levels when
//!   `n × c_levels < ecs.spatial.level_pass_margin × d × c_dirty`, by dirty trees otherwise, and
//!   by dirty trees until the costs are known.
//! - **By dirty trees**: each dirty segment in its order, parents before children; the
//!   placement of a node read at its place, its parent's global placement read in the work
//!   table, already computed: two reads at random, none depending on another.
//! - **By levels**: depth after depth from the roots, the columns of the nodes of that depth
//!   walked chunk by chunk, the parent's global placement read at its row.
//!
//! The two forms make the same operations on each node (`GlobalPlacement::then_local`), so
//! the choice never changes the result, to the bit. A row of `GlobalPlacement` is written only
//! when its value changes, and only then marked: the publication copies what moved and nothing
//! else. A world where nothing moved does not run the system at all: its plan reads one
//! version per type it reads. No allocation once the work table holds the biggest tree.
//!
//! Never filtered by entity (a system `derived`): a client recomputes the global placement of
//! the entities it receives as of those it predicts.

use atomic_refcell::{AtomicRef, AtomicRefCell};
use t3dd_collections::BitSet;

use crate::change::WorldVersion;
use crate::entity::EntityHandle;
use crate::entity::table::EntityTable;
use crate::entity::world::{StorageShare, WorldCells};
use crate::query::{AccessMode, SameBits};
use crate::registry::ArchetypeId;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::resource::ResourceRead;
use crate::settings::SpatialRules;
use crate::spatial::keeper::SpatialKeys;
use crate::spatial::placement::{GlobalPlacement, HierarchyLinks, ParentLink, Placement};
use crate::spatial::table::{HierarchyTable, NO_PARENT, PropagationCounters, TreeNode};
use crate::stage::{AccessKey, NeedBuild, RunCtx, SystemNeed};
use crate::storage::{BlockIndex, ChunkExclusive, ChunkShared, LayoutsGuard, StoreGuard};

/// The form of a run of the propagation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PropagationForm {
    /// The dirty trees, segment after segment.
    DirtyTrees,
    /// Depth after depth, the columns walked.
    Levels,
}

impl PropagationForm {
    /// The form for `dirty` nodes to compute again among `attached` nodes, by the costs
    /// `costs` and the margin `margin` (`ecs.spatial.level_pass_margin`): by levels when
    /// `attached × c_levels < margin × dirty × c_dirty`; by dirty trees otherwise, and while
    /// the costs are not calibrated.
    pub fn choose(
        attached: u32,
        dirty: u32,
        costs: Option<crate::spatial::table::PropagationCosts>,
        margin: f64,
    ) -> Self {
        match costs {
            Some(costs)
                if f64::from(attached) * costs.levels_ns
                    < margin * f64::from(dirty) * costs.dirty_trees_ns =>
            {
                Self::Levels
            }
            _ => Self::DirtyTrees,
        }
    }
}

/// What a run of the propagation keeps from one run to the next: the archetypes it walks,
/// found as they are made, and its work lists, their room kept.
#[derive(Debug, Default)]
pub(crate) struct Work {
    /// The archetypes of the graph already looked at.
    seen: usize,
    /// The archetypes of the entities alone: `Placement` and `GlobalPlacement`, without
    /// `HierarchyLinks`.
    alone: Vec<ArchetypeId>,
    /// The archetypes of the nodes of trees: `HierarchyLinks` and `GlobalPlacement`.
    nodes: Vec<ArchetypeId>,
    /// Those of them that have `Placement`.
    placed_nodes: Vec<ArchetypeId>,
    /// Those of them that have `ParentLink`.
    linked_nodes: Vec<ArchetypeId>,
    /// The dirty trees, by number.
    dirty: BitSet,
    /// The global placements of the segment being computed, by rank.
    segment: Vec<GlobalPlacement>,
    /// Whether a run went before: the first computes every row, whatever its marks say (a
    /// row made at the first version of the world is not after any version).
    started: bool,
}

/// What a run reads: the storage, the keys, the versions and the table.
pub(crate) struct Run<'a> {
    pub(crate) cells: &'a WorldCells,
    pub(crate) keys: SpatialKeys,
    pub(crate) version: u64,
    pub(crate) since: u64,
    pub(crate) table: &'a HierarchyTable,
}

/// What a run did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Ran {
    /// The form of the trees, when some tree was dirty.
    pub(crate) form: Option<PropagationForm>,
    /// The nodes of trees computed.
    pub(crate) nodes: u64,
    /// The entities alone computed.
    pub(crate) alone: u64,
    /// The rows of `GlobalPlacement` written.
    pub(crate) written: u64,
    /// The links found written in place.
    pub(crate) links_in_place: u64,
}

/// The stores a run borrows, in shared mode, for its life; their chunks one at a time.
pub(crate) struct Stores<'a> {
    placement: StoreGuard<'a>,
    global: StoreGuard<'a>,
    links: StoreGuard<'a>,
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
            layouts: stores.read_layouts()?,
            entities: run.cells.entities()?,
        })
    }
}

/// The chunk of `GlobalPlacement` a run writes, kept while the next row it writes is in it.
struct HeldGlobal<'a> {
    at: (ArchetypeId, BlockIndex),
    chunk: ChunkExclusive<'a, GlobalPlacement>,
    changed: bool,
}

/// The chunk of `Placement` a run reads, kept while the next row it reads is in it.
struct HeldPlacement<'a> {
    at: (ArchetypeId, BlockIndex),
    chunk: ChunkShared<'a, Placement>,
}

impl Work {
    /// Brings the lists of archetypes up to the archetypes of the world: only those made
    /// since the last run are looked at.
    fn match_archetypes(&mut self, run: &Run<'_>) -> Result<(), EcsError> {
        let archetypes = run.cells.archetypes()?;
        let keys = run.keys;
        for (id, archetype) in archetypes.iter().skip(self.seen) {
            let global = archetype.has(keys.global);
            let links = archetype.has(keys.links);
            let placement = archetype.has(keys.placement);
            if global && links {
                self.nodes.push(id);
                if placement {
                    self.placed_nodes.push(id);
                }
                if archetype.has(keys.parent) {
                    self.linked_nodes.push(id);
                }
            } else if global && placement {
                self.alone.push(id);
            }
        }
        self.seen = archetypes.len();
        Ok(())
    }

    /// Marks every live tree dirty: what the calibration times.
    pub(crate) fn mark_all(&mut self, table: &HierarchyTable) {
        self.dirty.clear();
        if self.dirty.capacity() < table.trees.len() {
            self.dirty = BitSet::with_capacity(table.trees.len());
        }
        for (number, _) in table.live_trees() {
            self.dirty.insert(at(number));
        }
    }

    /// One run: the entities alone, then the dirty trees in the form the costs choose.
    pub(crate) fn propagate(
        &mut self,
        run: &Run<'_>,
        rules: &SpatialRules,
    ) -> Result<Ran, EcsError> {
        self.match_archetypes(run)?;
        let stores = Stores::borrow(run)?;
        let mut ran = Ran::default();
        let first = !core::mem::replace(&mut self.started, true);
        self.alone_rows(run, &stores, first, &mut ran)?;
        let dirty = if first {
            self.mark_all(run.table);
            u32::try_from(run.table.node_count()).unwrap_or(u32::MAX)
        } else {
            self.mark_dirty(run, &stores, &mut ran)?
        };
        if dirty > 0 {
            let attached = u32::try_from(run.table.node_count()).unwrap_or(u32::MAX);
            let form =
                PropagationForm::choose(attached, dirty, run.table.costs, rules.level_pass_margin);
            self.trees(run, &stores, form, &mut ran)?;
            ran.form = Some(form);
        }
        if ran.written > 0 {
            run.cells
                .stores
                .raise_type_version(run.keys.global, run.version);
        }
        Ok(ran)
    }

    /// The trees, in `form`: what `propagate` runs, and what the calibration times.
    pub(crate) fn trees(
        &mut self,
        run: &Run<'_>,
        stores: &Stores<'_>,
        form: PropagationForm,
        ran: &mut Ran,
    ) -> Result<(), EcsError> {
        self.match_archetypes(run)?;
        match form {
            PropagationForm::DirtyTrees => self.by_dirty_trees(run, stores, ran),
            PropagationForm::Levels => self.by_levels(run, stores, ran),
        }
    }

    /// The entities alone whose `Placement` changed since the last run; all of them at the
    /// first run (`every`).
    fn alone_rows(
        &self,
        run: &Run<'_>,
        stores: &Stores<'_>,
        every: bool,
        ran: &mut Ran,
    ) -> Result<(), EcsError> {
        if !every && run.cells.stores.type_version(run.keys.placement)? <= run.since {
            return Ok(());
        }
        for &archetype in &self.alone {
            if !every && stores.placement.column_version(archetype)? <= run.since {
                continue;
            }
            let mut failure = Ok(());
            stores
                .layouts
                .chunks_in_order(archetype, &mut |block, rows| {
                    if failure.is_ok() {
                        failure = alone_chunk(run, stores, archetype, block, rows, every, ran);
                    }
                })?;
            failure?;
        }
        Ok(())
    }

    /// Marks the dirty trees: built again since the last run, or with a row of `Placement`
    /// changed since; counts the links written in place. Returns their nodes.
    fn mark_dirty(
        &mut self,
        run: &Run<'_>,
        stores: &Stores<'_>,
        ran: &mut Ran,
    ) -> Result<u32, EcsError> {
        let table = run.table;
        self.dirty.clear();
        if self.dirty.capacity() < table.trees.len() {
            self.dirty = BitSet::with_capacity(table.trees.len());
        }
        if table.built_at > run.since {
            for (number, tree) in table.live_trees() {
                if tree.built_at > run.since {
                    self.dirty.insert(at(number));
                }
            }
        }
        if run.cells.stores.type_version(run.keys.placement)? > run.since {
            for &archetype in &self.placed_nodes {
                if stores.placement.column_version(archetype)? <= run.since {
                    continue;
                }
                let dirty = &mut self.dirty;
                let mut failure = Ok(());
                stores
                    .layouts
                    .chunks_in_order(archetype, &mut |block, rows| {
                        if failure.is_err() {
                            return;
                        }
                        failure = changed_rows::<Placement>(
                            &stores.placement,
                            &stores.layouts,
                            archetype,
                            block,
                            rows,
                            run.since,
                            &mut |entity, _| {
                                if let Some((tree, _)) = table
                                    .node_of(entity)
                                    .and_then(|node| table.tree_of_node(node))
                                {
                                    dirty.insert(at(tree));
                                }
                            },
                        );
                    })?;
                failure?;
            }
        }
        if run.cells.stores.type_version(run.keys.parent)? > run.since {
            let parents = run.cells.stores.borrow_store(run.keys.parent)?;
            for &archetype in &self.linked_nodes {
                if parents.column_version(archetype)? <= run.since {
                    continue;
                }
                let mut failure = Ok(());
                stores
                    .layouts
                    .chunks_in_order(archetype, &mut |block, rows| {
                        if failure.is_err() {
                            return;
                        }
                        failure = changed_rows::<ParentLink>(
                            &parents,
                            &stores.layouts,
                            archetype,
                            block,
                            rows,
                            run.since,
                            &mut |entity, link| {
                                if table_parent(table, entity) != Some(link.parent) {
                                    ran.links_in_place = ran.links_in_place.saturating_add(1);
                                }
                            },
                        );
                    })?;
                failure?;
            }
        }
        let mut nodes = 0_u32;
        for number in self.dirty.iter() {
            let tree = table.trees.get(number).map_or(0, |tree| tree.len);
            nodes = nodes.saturating_add(tree);
        }
        Ok(nodes)
    }

    /// By dirty trees: each dirty segment in its order, the parent read in the work table.
    fn by_dirty_trees(
        &mut self,
        run: &Run<'_>,
        stores: &Stores<'_>,
        ran: &mut Ran,
    ) -> Result<(), EcsError> {
        let mut held_global: Option<HeldGlobal<'_>> = None;
        let mut held_placement: Option<HeldPlacement<'_>> = None;
        let outcome = (|| {
            for number in self.dirty.iter() {
                let Ok(number) = u32::try_from(number) else {
                    break;
                };
                self.segment.clear();
                for node in run.table.segment(number) {
                    let place = place_of(stores, node)?;
                    let local = read_placement(run, stores, place, &mut held_placement)?;
                    let global = match self.segment.get(at(node.parent)) {
                        Some(parent) if node.parent != NO_PARENT => parent.then_local(&local),
                        _ => GlobalPlacement::of_root(&local),
                    };
                    self.segment.push(global);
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

    /// By levels: depth after depth, the columns of the nodes walked chunk by chunk, the
    /// parent's global placement read at its row.
    fn by_levels(
        &mut self,
        run: &Run<'_>,
        stores: &Stores<'_>,
        ran: &mut Ran,
    ) -> Result<(), EcsError> {
        let deepest = run.table.depth();
        for depth in 0..=deepest {
            for &archetype in &self.nodes {
                let mut failure = Ok(());
                stores
                    .layouts
                    .chunks_in_order(archetype, &mut |block, rows| {
                        if failure.is_ok() {
                            failure = level_chunk(run, stores, archetype, block, rows, depth, ran);
                        }
                    })?;
                failure?;
            }
        }
        Ok(())
    }
}

/// The rank `value` as an index.
fn at(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// The parent of `entity` the table knows.
fn table_parent(table: &HierarchyTable, entity: EntityHandle) -> Option<EntityHandle> {
    let node = table.node_of(entity)?;
    let (tree, _) = table.tree_of_node(node)?;
    let start = at(table.trees.get(at(tree))?.start);
    let parent = table.nodes.get(node)?.parent;
    if parent == NO_PARENT {
        return None;
    }
    Some(table.nodes.get(start.saturating_add(at(parent)))?.entity)
}

/// Calls `f` with the entity and the value of each row of the chunk `block` of `archetype`
/// in the store `store` (of `T`) changed after `since`: the chunk skipped in one comparison
/// when none did.
fn changed_rows<T: crate::registry::decl::Component + Copy>(
    store: &StoreGuard<'_>,
    layouts: &LayoutsGuard<'_>,
    archetype: ArchetypeId,
    block: BlockIndex,
    rows: u32,
    since: u64,
    f: &mut dyn FnMut(EntityHandle, T),
) -> Result<(), EcsError> {
    let chunk = store.chunk::<T>(archetype, block)?;
    let marks = chunk.meta().marks();
    if !marks.changed_since(since) {
        return Ok(());
    }
    let entities = layouts.chunk_entities(archetype, block)?;
    let values = chunk.rows();
    for row in 0..at(rows) {
        if marks.row_version(row) > since
            && let (Some(&entity), Some(&value)) = (entities.get(row), values.get(row))
        {
            f(entity, value);
        }
    }
    Ok(())
}

/// The entities alone of one chunk whose `Placement` changed after the last run: the two
/// columns side by side.
fn alone_chunk(
    run: &Run<'_>,
    stores: &Stores<'_>,
    archetype: ArchetypeId,
    block: BlockIndex,
    rows: u32,
    every: bool,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let placements = stores.placement.chunk::<Placement>(archetype, block)?;
    let marks = placements.meta().marks();
    if !every && !marks.changed_since(run.since) {
        return Ok(());
    }
    let mut globals = stores
        .global
        .chunk_mut::<GlobalPlacement>(archetype, block)?;
    let (rows_out, marks_out) = globals.parts_mut();
    let mut changed = false;
    for row in 0..at(rows) {
        if !every && marks.row_version(row) <= run.since {
            continue;
        }
        let (Some(local), Some(slot)) = (placements.rows().get(row), rows_out.get_mut(row)) else {
            continue;
        };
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
/// else its place in the table of the entities.
fn place_of(
    stores: &Stores<'_>,
    node: &TreeNode,
) -> Result<(ArchetypeId, BlockIndex, usize), EcsError> {
    if let Ok((block, offset)) = stores.layouts.block_of(node.archetype, node.row)
        && stores.layouts.entity_at(node.archetype, block, offset) == Ok(node.entity)
    {
        return Ok((node.archetype, block, at(offset)));
    }
    let location = stores.entities.locate(node.entity)?;
    let (block, offset) = stores.layouts.block_of(location.archetype, location.row)?;
    Ok((location.archetype, block, at(offset)))
}

/// The `Placement` of the row at `place`, its chunk kept while the next read is in it; the
/// placement of the origin for an entity without one.
fn read_placement<'a>(
    run: &Run<'_>,
    stores: &'a Stores<'_>,
    place: (ArchetypeId, BlockIndex, usize),
    held: &mut Option<HeldPlacement<'a>>,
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
        *held = Some(HeldPlacement {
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
        *held = Some(HeldGlobal {
            at: (archetype, block),
            chunk: stores
                .global
                .chunk_mut::<GlobalPlacement>(archetype, block)?,
            changed: false,
        });
    }
    let Some(held) = held.as_mut() else {
        return Ok(false);
    };
    let (rows, marks) = held.chunk.parts_mut();
    let Some(slot) = rows.get_mut(row) else {
        return Ok(false);
    };
    if slot.same_bits(&global) {
        return Ok(false);
    }
    *slot = global;
    marks.mark(row, run.version);
    held.changed = true;
    Ok(true)
}

/// Lets go of the chunk held, its column raised when a row of it changed.
fn release(held: Option<HeldGlobal<'_>>, version: u64) {
    if let Some(held) = held
        && held.changed
    {
        held.chunk.raise_column_version(version);
    }
}

/// The nodes of depth `depth` of one chunk.
fn level_chunk(
    run: &Run<'_>,
    stores: &Stores<'_>,
    archetype: ArchetypeId,
    block: BlockIndex,
    rows: u32,
    depth: u16,
    ran: &mut Ran,
) -> Result<(), EcsError> {
    let links = stores.links.chunk::<HierarchyLinks>(archetype, block)?;
    if !links.rows().iter().any(|links| links.depth == depth) {
        return Ok(());
    }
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
    let entities = stores.layouts.chunk_entities(archetype, block)?;
    let mut globals = stores
        .global
        .chunk_mut::<GlobalPlacement>(archetype, block)?;
    let mut changed = false;
    for row in 0..at(rows) {
        if links
            .rows()
            .get(row)
            .is_none_or(|links| links.depth != depth)
        {
            continue;
        }
        let Some(&entity) = entities.get(row) else {
            continue;
        };
        // A row the table does not hold is no node of a tree: the dirty trees would not
        // compute it either.
        let Some(node) = run.table.node_of(entity) else {
            continue;
        };
        let local = placements
            .as_ref()
            .and_then(|placements| placements.rows().get(row))
            .copied()
            .unwrap_or_default();
        let global = match parent_node(run.table, node) {
            None => GlobalPlacement::of_root(&local),
            Some(parent) => {
                let (parent_archetype, parent_block, parent_row) = place_of(stores, parent)?;
                let parent_global = if (parent_archetype, parent_block) == (archetype, block) {
                    globals.rows().get(parent_row).copied()
                } else {
                    stores
                        .global
                        .chunk::<GlobalPlacement>(parent_archetype, parent_block)?
                        .rows()
                        .get(parent_row)
                        .copied()
                };
                parent_global.unwrap_or_default().then_local(&local)
            }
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

/// The node of the parent of the node `node` of the table; `None` for a root.
fn parent_node(table: &HierarchyTable, node: usize) -> Option<&TreeNode> {
    let parent = table.nodes.get(node)?.parent;
    if parent == NO_PARENT {
        return None;
    }
    let (tree, _) = table.tree_of_node(node)?;
    let start = at(table.trees.get(at(tree))?.start);
    table.nodes.get(start.saturating_add(at(parent)))
}

/// The parameter of the propagation: what its one task needs, its work kept from one run to
/// the next. It reads `Placement`, `ParentLink`, `HierarchyLinks` and the table of the
/// hierarchy, and writes `GlobalPlacement`; one task, which walks what it needs, in order.
pub struct Propagation<'a> {
    state: &'a PropagationState,
    share: &'a StorageShare,
    version: WorldVersion,
    since: WorldVersion,
}

/// What the parameter keeps: the keys of the build it was made for, and its work.
#[derive(Debug)]
pub struct PropagationState {
    keys: SpatialKeys,
    work: AtomicRefCell<Work>,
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
        accesses.push(AccessKey::Component(keys.placement), AccessMode::Read);
        accesses.push(AccessKey::Component(keys.parent), AccessMode::Read);
        accesses.push(AccessKey::Component(keys.links), AccessMode::Read);
        accesses.push(AccessKey::Component(keys.global), AccessMode::Write);
        // One task: the dirty trees write rows anywhere in the columns, which two tasks at
        // once would refuse each other.
        need.single_task();
        Ok(PropagationState {
            keys,
            work: AtomicRefCell::new(Work::default()),
        })
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        Ok(Propagation {
            state,
            share: ctx.share(),
            version: ctx.version(),
            since: ctx.since(),
        })
    }
}

impl Propagation<'_> {
    /// One run over the table `table`: the rows written, counted in the table.
    ///
    /// # Errors
    ///
    /// A borrow refused without waiting (a defect of declaration), or a version out of the
    /// step.
    pub fn run(&self, table: &HierarchyTable) -> Result<(), EcsError> {
        let cells = &self.share.cells;
        cells.run_versions.check(self.version, self.since)?;
        let mut work = self
            .state
            .work
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        let run = Run {
            cells,
            keys: self.state.keys,
            version: self.version.0,
            since: self.since.0,
            table,
        };
        let ran = work.propagate(&run, &table.rules)?;
        count(&table.counters, &ran);
        Ok(())
    }
}

/// Adds what a run did to the counters of the table.
pub(crate) fn count(counters: &PropagationCounters, ran: &Ran) {
    PropagationCounters::add(
        &counters.runs,
        u64::from(ran.form.is_some() || ran.alone > 0),
    );
    PropagationCounters::add(
        &counters.dirty_tree_runs,
        u64::from(ran.form == Some(PropagationForm::DirtyTrees)),
    );
    PropagationCounters::add(
        &counters.level_runs,
        u64::from(ran.form == Some(PropagationForm::Levels)),
    );
    PropagationCounters::add(&counters.nodes_computed, ran.nodes);
    PropagationCounters::add(&counters.lone_computed, ran.alone);
    PropagationCounters::add(&counters.rows_written, ran.written);
    PropagationCounters::add(&counters.links_written_in_place, ran.links_in_place);
}

/// The propagation of the placement: `GlobalPlacement` deduced from `Placement` and the table
/// of the hierarchy, for what changed since the last run.
#[crate::system(module = "spatial", phase = "react", predicted, derived)]
pub fn propagate(
    propagation: Propagation<'_>,
    table: ResourceRead<'_, HierarchyTable>,
) -> Result<(), EcsError> {
    propagation.run(&table)
}

#[cfg(test)]
mod tests {
    use t3dd_math::{Quat, Vec3, WorldPosition};
    use t3dd_tasks::NodeRank;

    use super::*;
    use crate::change::NodeSet;
    use crate::change::step::one_version;
    use crate::entity::ReflectedValues;
    use crate::entity::world::World;
    use crate::registry::decl::Component;
    use crate::registry::frozen::TypeRegistry;
    use crate::registry::rules::{EcsFacts, EcsRules};
    use crate::spatial::rows::write_row;
    use crate::spatial::table::PropagationCosts;
    use crate::spatial::{SPATIAL_RESOURCES, SPATIAL_TYPES};

    /// A world of the module `spatial` keeping its hierarchy, of small chunks.
    fn world() -> Result<World, EcsError> {
        let mut registry = TypeRegistry::new();
        registry.declare(&SPATIAL_TYPES);
        registry.declare_resources(&SPATIAL_RESOURCES);
        let types = registry.freeze()?;
        let mut rules = EcsRules::with_rules(EcsFacts {
            l1d_bytes: Some(32 * 1024),
            page_bytes: 4 * 1024,
            allowed_bytes: 1 << 30,
            returns_to_system: true,
            memory_budget_bytes: 1 << 29,
            max_backlog_ticks: 16,
            step_nanos: 8_333_333,
        });
        rules.chunk_target_bytes = Some(1024);
        rules.chunk_min_rows = 1;
        let mut world = World::new(&types, &rules)?;
        world.keep_hierarchy()?;
        Ok(world)
    }

    /// A placement turned by `turn` at `x`.
    fn local(x: f64, turn: f32) -> Placement {
        Placement {
            position: WorldPosition::from_array([x, 1.0, -2.0]),
            rotation: Quat::from_axis_angle(Vec3::Y, turn),
            scale: Vec3::new(1.0, 2.0, 0.5),
        }
    }

    /// A forest of 600 entities: one root in twenty, the others under an entity made before.
    fn forest(world: &mut World) -> Result<Vec<EntityHandle>, EcsError> {
        let mut made: Vec<EntityHandle> = Vec::new();
        for at in 0..600_u32 {
            let placement = local(f64::from(at), 0.1);
            let global = GlobalPlacement::default();
            let parent = if at % 20 == 0 {
                None
            } else {
                made.get(usize::try_from(at / 3).unwrap_or(0)).copied()
            };
            let entity = match parent {
                Some(parent) => world.create_now(&mut ReflectedValues(&[
                    (Placement::DECL, &placement),
                    (GlobalPlacement::DECL, &global),
                    (ParentLink::DECL, &ParentLink { parent }),
                ]))?,
                None => world.create_now(&mut ReflectedValues(&[
                    (Placement::DECL, &placement),
                    (GlobalPlacement::DECL, &global),
                ]))?,
            };
            made.push(entity);
        }
        Ok(made)
    }

    /// Steps after steps on a forest, entities moved in each step out of the measure, by each
    /// form in turn: the run of the propagation (the body of its system) allocates nothing once
    /// its work table holds the biggest tree. The node around it is the one of every system,
    /// measured by `system_node_allocates_nothing`.
    #[test]
    fn propagation_allocates_nothing() -> Result<(), EcsError> {
        let mut world = world()?;
        let made = forest(&mut world)?;
        let keys = SpatialKeys::of(world.types()).ok_or(EcsError::UnknownType)?;
        let state = PropagationState {
            keys,
            work: AtomicRefCell::new(Work::default()),
        };
        let mut binding = world.storage_binding()?;
        let share = binding.share();
        drop(binding);
        let mut since = WorldVersion(0);
        let mut turn = 0_u16;
        let mut frame = |world: &mut World, costs: PropagationCosts| -> Result<u64, EcsError> {
            world.set_propagation_costs(costs)?;
            let step = one_version(world.version().0.saturating_add(1));
            world.open_step(step)?;
            for entity in made.iter().step_by(17) {
                turn = turn.wrapping_add(1);
                let moved = local(f64::from(turn), f32::from(turn % 200) / 100.0);
                write_row(&world.cells, keys.placement, *entity, moved, step.start.0)?;
            }
            world
                .cells
                .stores
                .raise_type_version(keys.placement, step.start.0);
            let table = share.resource_read::<HierarchyTable>()?;
            let propagation = Propagation {
                state: &state,
                share: &share,
                version: step.start,
                since,
            };
            let mut outcome = Ok(());
            let allocations = allocation_counter::measure(|| {
                outcome = propagation.run(&table);
            })
            .count_total;
            outcome?;
            drop(table);
            since = step.start;
            let mut ran = NodeSet::with_capacity(1);
            ran.insert(NodeRank(0));
            world.written_in(step, &ran);
            Ok(allocations)
        };
        let dirty = PropagationCosts {
            dirty_trees_ns: 1.0,
            levels_ns: 1.0e12,
        };
        let levels = PropagationCosts {
            dirty_trees_ns: 1.0e12,
            levels_ns: 1.0,
        };
        for _ in 0..3 {
            frame(&mut world, dirty)?;
            frame(&mut world, levels)?;
        }
        let before = world.hierarchy_status()?;
        for _ in 0..5 {
            assert_eq!(frame(&mut world, dirty)?, 0);
            assert_eq!(frame(&mut world, levels)?, 0);
        }
        let after = world.hierarchy_status()?;
        // Both forms ran, and computed: an allocation-free run that computes nothing proves
        // nothing.
        assert_eq!(after.dirty_tree_runs - before.dirty_tree_runs, 5);
        assert_eq!(after.level_runs - before.level_runs, 5);
        assert!(after.rows_written > before.rows_written);
        Ok(())
    }
}
