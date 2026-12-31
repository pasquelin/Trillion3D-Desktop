//! The keeper of the table of the hierarchy: the observer of the structure the module
//! `spatial` registers with the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.12, §14, precisions 27 and 29). At
//! the end of each application of changes of structure it reads the records that touch the
//! hierarchy — an entity created with a `ParentLink`, a link given or taken off, an entity of a
//! tree destroyed, a derived type of a node taken off — and pays for what moves only, never at
//! a step.
//!
//! - **It looks first** (`007-placement-hierarchie-replication-et-reflexion.md` precision 29 point 8): the room of the lists of the plan of the
//!   propagation is made again only when the world made a chunk or an archetype since the last
//!   application; a world with no node, no write waiting and no row of `ParentLink` (read on the
//!   few archetypes that held one) leaves at once.
//! - **The links, in the order of the records**, in the forest the table holds by node number:
//!   a link given, or replaced by one of another parent (`Replace`, `ParentLink` being
//!   `replace_recorded`), attaches the entity at the place asked (`World::set_parent_now`), last
//!   by default; a link taken off detaches it; a parent destroyed detaches its children, each the
//!   root of its own subtree, their links taken off. A child without a child closes no cycle;
//!   another walks up the parents of the table. **A link refused** — a parent that is not live,
//!   the entity itself, one of its descendants, or a tree deeper than a depth can say — is taken
//!   off, counted (`links_refused`) and said in the journal; a link to a parent destroyed in the
//!   same application is a detachment, neither counted nor said (point 7).
//! - **The places, once**: each subtree that moves leaves the pages with its run and goes right
//!   after its new parent, or at the end of the order for a root, the new nodes of one parent in
//!   one run; a parent placed before its children. An entity that ends without a parent nor a
//!   child leaves the table.
//! - **The world last** (point 6 (c)): from a list the table keeps, only the nodes touched —
//!   `HierarchyLinks` of a node whose links changed, `HierarchyDepth` of a node whose depth
//!   changed (its row moved to the group of its depth at once), `GlobalPlacement` of a node that
//!   has none, given with its value; the links and the depth taken from an entity that leaves
//!   every tree, whose global placement becomes its own at once. A write that fails leaves the
//!   rest of the list to the next application, which makes it first; until then the
//!   propagation plans no tree.
//!
//! - **The places of the rows** (precision 27 point 12): the keeper asks for the entities that
//!   changed place in each application (a move of archetype, a swap at a removal, a change of
//!   group), and writes the archetype and the row of the slot of each node of the list, found by
//!   its node number; the propagation reads the place in the slot, never in the table of the
//!   entities. An entity named twice is read once more; one not live is skipped.
//!
//! It keeps no key of a type from one call to the next: the keys are read in the types of the
//! world at each call (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 24 point 10), so that a world whose types
//! are given new keys finds it right. What it changes in the world is not observed again. Its
//! lists live in the table, which counts them and gives them back at `World::trim`.

use core::mem;

use crate::entity::EntityHandle;
use crate::entity::observer::{AppliedFrom, StructureKind, StructureObserver, StructureRecord};
use crate::entity::table::Location;
use crate::entity::world::{World, WorldCells};
use crate::registry::archetype::ArchetypeGraph;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::room_to_free::RoomToFree;
use crate::spatial::links::ChildPlace;
use crate::spatial::placement::{
    GlobalPlacement, HierarchyDepth, HierarchyLinks, ParentLink, Placement,
};
use crate::spatial::rows::{ChunkRow, mark_at, read_held, read_row, row_at, write_at, write_row};
use crate::spatial::table::{HierarchyTable, NONE, NodeEntry, Slot, UNPLACED};
use crate::storage::as_index;
use crate::{BundleValue, BundleVisitor, ComponentBundle};

/// Fixed (format): the name the journal lines of a table of the hierarchy that could not follow
/// start with.
const HIERARCHY_NOT_KEPT_LINE: &str = "spatial.hierarchy_not_kept";

/// The keys of the types of the module `spatial` in a build, read at each call.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpatialKeys {
    pub(crate) placement: ComponentKey,
    pub(crate) global: ComponentKey,
    pub(crate) parent: ComponentKey,
    pub(crate) links: ComponentKey,
    pub(crate) depth: ComponentKey,
}

impl SpatialKeys {
    /// The keys of `types`; `None` when the module `spatial` is not declared there.
    pub(crate) fn of(types: &FrozenTypes) -> Option<Self> {
        Some(Self {
            placement: types.key_of::<Placement>()?,
            global: types.key_of::<GlobalPlacement>()?,
            parent: types.key_of::<ParentLink>()?,
            links: types.key_of::<HierarchyLinks>()?,
            depth: types.key_of::<HierarchyDepth>()?,
        })
    }
}

/// Fixed (format): a mark of a node in one application: its links or its depth changed, its
/// row is to be written.
const TOUCHED: u8 = 1;
/// Fixed (format): a mark: its parent changed, or it is new; its run is to be placed.
const MOVING: u8 = 1 << 1;
/// Fixed (format): a mark: it may end without a parent nor a child.
const CANDIDATE: u8 = 1 << 2;
/// Fixed (format): a mark: its entity was destroyed.
const GONE: u8 = 1 << 3;
/// Fixed (format): a mark: it left every tree.
const LEFT: u8 = 1 << 4;
/// Fixed (format): a mark: its `Placement` was taken off; its row is made an input that
/// changed, so that it and its subtree are computed again.
const DIRTY: u8 = 1 << 5;
/// Fixed (format): a mark: its slot is placed in this application.
const PLACED: u8 = 1 << 6;
/// Fixed (format): a mark: it entered the table in this application, its global placement the
/// value its entity held out of any tree, never composed under a parent.
const BORN: u8 = 1 << 7;

/// One record that touches the hierarchy, with what the keeper read of the world for it.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// Attach `child`, at `at`, under the parent its link names, at `parent_at`; none for a
    /// parent that is not live.
    Attach {
        child: EntityHandle,
        at: Location,
        parent: EntityHandle,
        parent_at: Option<Location>,
    },
    /// Detach the entity from its parent.
    Detach(EntityHandle),
    /// The entity was destroyed.
    Gone(EntityHandle),
    /// A derived type of a node was taken off: its row is written again.
    Repair(EntityHandle),
    /// The `Placement` of a node was taken off (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 1): the
    /// row moved, its versions kept, so nothing says it changed; the keeper says it.
    Dirty(EntityHandle),
}

/// A write of the world the keeper makes, from its list, once the table took its new state.
#[derive(Clone, Copy, Debug)]
enum WorldWrite {
    /// A node of the table: its links and its depth written where they changed, given where
    /// missing, and its global placement given with its value when it has none.
    Node {
        entity: EntityHandle,
        links: HierarchyLinks,
        depth: u16,
        parent: Option<EntityHandle>,
        /// Whether its row is to be marked changed though nothing of it is written.
        dirty: bool,
        /// Whether it entered the table in this application: its global placement is written
        /// composed under its parent.
        born: bool,
    },
    /// An entity that left every tree: its links and its depth taken off, its global placement
    /// its own (or the neutral one) at once.
    Leave(EntityHandle),
    /// A link refused, or to a parent destroyed: taken off while it still names `parent`.
    Unlink {
        child: EntityHandle,
        parent: EntityHandle,
    },
}

/// What the tests read of the work of the keeper, never kept out of them.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct KeeperProbes {
    /// The entities the keeper found by the table of the entities.
    pub(crate) entity_lookups: u64,
    /// The walks of every archetype of the world.
    pub(crate) archetype_walks: u64,
    /// The parents walked up to look for a cycle.
    pub(crate) parents_walked: u64,
    /// The groups placed, each a run of children under one parent.
    pub(crate) groups_placed: u64,
    /// A fault of trial: the write of this rank among the next fails, once.
    pub(crate) fail_write_at: Option<u32>,
}

/// The lists of work of the keeper, a field of the table: they keep their room from one
/// application to the next, so that an application in steady state allocates nothing; counted
/// in `ecs.hierarchy` and given back at `World::trim` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 3).
#[derive(Debug, Default)]
pub(crate) struct KeeperWork {
    /// The archetypes and the chunks of the world when the keeper last looked.
    looked: Option<(usize, u64)>,
    /// The archetypes of the world already looked at for a `ParentLink`.
    archetypes_seen: usize,
    /// The archetypes of the world that hold a `ParentLink`.
    pub(crate) linked: Vec<ArchetypeId>,
    /// The room of the lists of the plan last made: chunks of entities alone, chunks of nodes,
    /// archetypes.
    plan_need: (usize, usize, usize),
    /// The application being followed: the stamp of the marks of the nodes.
    stamp: u32,
    asks: Vec<Ask>,
    /// The entities destroyed in the application, sorted once: listed only when a link of the
    /// application names a parent that is not live.
    destroyed: Vec<EntityHandle>,
    /// The nodes made in the application, before they have a slot: their entity and its place.
    fresh: Vec<(EntityHandle, Location)>,
    touched: Vec<u32>,
    moving: Vec<u32>,
    candidates: Vec<u32>,
    /// The nodes whose slot leaves the pages: destroyed, or alone now.
    removals: Vec<u32>,
    /// The pages that lost slots to the removals, closed once at their end.
    closing: Vec<u32>,
    /// The entities alone now that were nodes.
    leaving: Vec<EntityHandle>,
    unlinks: Vec<(EntityHandle, EntityHandle)>,
    /// The runs to place: (the parent, or `NONE` for a root; the rank of the run; the node).
    groups: Vec<(u32, u32, u32)>,
    /// The parents whose runs can be placed.
    queue: Vec<u32>,
    /// The new nodes of a subtree waiting to be laid in the order of the walk, with their depths.
    fresh_below: Vec<(u32, u16)>,
    run: Vec<Slot>,
    pending: Vec<Slot>,
    spill: Vec<Slot>,
    order: Vec<(usize, u32)>,
    /// The writes of the world left to make, the first made first.
    writes: Vec<WorldWrite>,
    refused: u64,
    #[cfg(test)]
    pub(crate) probes: KeeperProbes,
}

impl KeeperWork {
    /// The bytes of its room.
    pub(crate) fn room_bytes(&self) -> usize {
        let bytes = |count: usize, each: usize| count.saturating_mul(each);
        let slot = size_of::<Slot>();
        bytes(self.linked.capacity(), size_of::<ArchetypeId>())
            .saturating_add(bytes(self.asks.capacity(), size_of::<Ask>()))
            .saturating_add(bytes(self.destroyed.capacity(), size_of::<EntityHandle>()))
            .saturating_add(bytes(
                self.fresh.capacity(),
                size_of::<(EntityHandle, Location)>(),
            ))
            .saturating_add(bytes(
                self.touched
                    .capacity()
                    .saturating_add(self.moving.capacity())
                    .saturating_add(self.candidates.capacity())
                    .saturating_add(self.removals.capacity())
                    .saturating_add(self.closing.capacity())
                    .saturating_add(self.queue.capacity()),
                size_of::<u32>(),
            ))
            .saturating_add(bytes(self.fresh_below.capacity(), size_of::<(u32, u16)>()))
            .saturating_add(bytes(self.leaving.capacity(), size_of::<EntityHandle>()))
            .saturating_add(bytes(
                self.unlinks.capacity(),
                size_of::<(EntityHandle, EntityHandle)>(),
            ))
            .saturating_add(bytes(self.groups.capacity(), size_of::<(u32, u32, u32)>()))
            .saturating_add(bytes(
                self.run
                    .capacity()
                    .saturating_add(self.pending.capacity())
                    .saturating_add(self.spill.capacity()),
                slot,
            ))
            .saturating_add(bytes(self.order.capacity(), size_of::<(usize, u32)>()))
            .saturating_add(bytes(self.writes.capacity(), size_of::<WorldWrite>()))
    }

    /// Gives back the room of the lists of one application: the writes left, and what the
    /// keeper looked at, stay.
    pub(crate) fn trim(&mut self, gone: &mut RoomToFree) {
        gone.empty(&mut self.asks);
        gone.empty(&mut self.destroyed);
        gone.empty(&mut self.fresh);
        gone.empty(&mut self.touched);
        gone.empty(&mut self.moving);
        gone.empty(&mut self.candidates);
        gone.empty(&mut self.removals);
        gone.empty(&mut self.closing);
        gone.empty(&mut self.leaving);
        gone.empty(&mut self.unlinks);
        gone.empty(&mut self.groups);
        gone.empty(&mut self.queue);
        gone.empty(&mut self.fresh_below);
        gone.empty(&mut self.run);
        gone.empty(&mut self.pending);
        gone.empty(&mut self.spill);
        gone.empty(&mut self.order);
        gone.shrink(&mut self.writes, 0);
        gone.shrink(&mut self.linked, 0);
    }

    /// The room of the lists of the plan last made.
    pub(crate) fn plan_need(&self) -> (usize, usize, usize) {
        self.plan_need
    }
}

/// The observer that keeps the table of the hierarchy: it keeps nothing of its own, its lists
/// live in the table.
#[derive(Debug, Default)]
pub(crate) struct HierarchyKeeper;

impl StructureObserver for HierarchyKeeper {
    fn applied(&mut self, world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        if let Err(error) = keep(world, records) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                line = HIERARCHY_NOT_KEPT_LINE,
                "the table of the hierarchy could not read an application of changes of structure ({}); it is as it was before it",
                t3dd_base::HasErrorCode::code(&error)
            );
        }
    }

    /// The keeper follows the places of the rows of its nodes (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27
    /// point 12).
    fn asks_moves(&self) -> bool {
        true
    }

    fn moved(&mut self, world: &World, entities: &[EntityHandle]) {
        if let Err(error) = follow_moves(world, entities) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                line = HIERARCHY_NOT_KEPT_LINE,
                "the table of the hierarchy could not follow the rows that changed place ({}); the propagation reads their former places until the next move",
                t3dd_base::HasErrorCode::code(&error)
            );
        }
    }
}

/// Writes the place each entity of `entities` holds now in the slot of its node, through the
/// cell of the table, the world read only: the archetype and the row, found by the node number
/// (`number_of`, a direct table by the index of the entity), then the table of the entities. An
/// entity that is no node costs one read of the table; one that is not live is skipped; one
/// named twice is read twice, to the same place. A world without a tree leaves at once. The
/// version of the table is not raised: a place followed changes nothing the propagation decides
/// on.
fn follow_moves(world: &World, entities: &[EntityHandle]) -> Result<(), EcsError> {
    let cells = &world.cells;
    let key = cells.types.resources().key_or_unknown::<HierarchyTable>()?;
    let (mut table, _) = cells.write_resource::<HierarchyTable>(key)?;
    if table.is_empty() {
        return Ok(());
    }
    let located = cells.entities()?;
    for &entity in entities {
        let Some(number) = table.number_of(entity, &[]) else {
            continue;
        };
        match located.locate(entity) {
            Ok(location) => table.set_row(number, entity, location),
            Err(EcsError::Stale | EcsError::Reserved) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Follows the records of one application; the account of the table made again once at its
/// end, when its room may have changed, once the keeper gave its lists back
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 6).
fn keep(world: &mut World, records: &[StructureRecord]) -> Result<(), EcsError> {
    let Some(keys) = SpatialKeys::of(world.types()) else {
        return Ok(());
    };
    let mut recount = false;
    let outcome = follow_records(world, records, keys, &mut recount);
    if recount {
        world.resource::<HierarchyTable>()?.recount();
    }
    outcome
}

/// `keep`, its room changed said in `recount`.
fn follow_records(
    world: &mut World,
    records: &[StructureRecord],
    keys: SpatialKeys,
    recount: &mut bool,
) -> Result<(), EcsError> {
    {
        let table = world.resource::<HierarchyTable>()?;
        let mut work = table.work.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        *recount |= look(world, &table, &mut work, keys)?;
        let waiting = !work.writes.is_empty();
        if !waiting && table.is_empty() && !linked_rows(&world.cells, &work)? {
            return Ok(());
        }
        gather(world, &table, &mut work, records, keys)?;
        if work.asks.is_empty() && !waiting {
            return Ok(());
        }
    }
    let (asked, resting) = {
        let mut table = world.resource_mut::<HierarchyTable>()?;
        let table = &mut *table;
        let mut work = mem::take(table.work.get_mut());
        let asked = !work.asks.is_empty();
        if asked {
            Edit {
                table: &mut *table,
                work: &mut work,
            }
            .follow_all();
        }
        *table.work.get_mut() = work;
        (asked, table.is_empty())
    };
    *recount = true;
    // The entities that change place are asked for only while the table holds a node: from
    // here, so that the rows the writes below move are followed; a node made in this
    // application holds the place its entity had when it was gathered.
    world.apply.moved.keeper_rests(resting);
    if write_world(world, keys, asked)? {
        // The writes move rows into archetypes and chunks the look before them did not see: a
        // second look, a comparison of two counts, makes the room of the plan for them
        // (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 7).
        let table = world.resource::<HierarchyTable>()?;
        let mut work = table.work.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        look(world, &table, &mut work, keys)?;
    }
    Ok(())
}

/// Makes the room of the lists of the plan of the propagation for the world as this application
/// left it, and brings the archetypes that hold a `ParentLink` up to date: a walk of the
/// archetypes, only when the world made a chunk or an archetype since the last look (the
/// storage counts the chunks it made; docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 8). Whether the
/// room of the lists of the plan, or of the list of the archetypes that hold a link, changed:
/// the account of the table follows both (`007-placement-hierarchie-replication-et-reflexion.md` precision 31 point 13 (c)).
fn look(
    world: &World,
    table: &HierarchyTable,
    work: &mut KeeperWork,
    keys: SpatialKeys,
) -> Result<bool, EcsError> {
    let archetypes = world.cells.archetypes()?;
    let now = (archetypes.len(), world.cells.stores.chunks_made());
    if work.looked == Some(now) {
        return Ok(false);
    }
    work.looked = Some(now);
    #[cfg(test)]
    {
        work.probes.archetype_walks = work.probes.archetype_walks.saturating_add(1);
    }
    let linked_room = work.linked.capacity();
    let mut alone_chunks = 0_usize;
    let mut node_chunks = 0_usize;
    // The archetypes the plan lists: those that hold a global placement, alone or of a tree; a
    // world whose entities are not placed lists none, and makes no room for them.
    let mut placed = 0_usize;
    for (at, (id, archetype)) in archetypes.iter().enumerate() {
        if at >= work.archetypes_seen && archetype.has(keys.parent) {
            work.linked.push(id);
        }
        if !archetype.has(keys.global) {
            continue;
        }
        placed = placed.saturating_add(1);
        if archetype.has(keys.links) {
            node_chunks = node_chunks.saturating_add(world.cells.stores.chunk_count(id)?);
        } else if archetype.has(keys.placement) {
            alone_chunks = alone_chunks.saturating_add(world.cells.stores.chunk_count(id)?);
        }
    }
    work.archetypes_seen = archetypes.len();
    work.plan_need = (alone_chunks, node_chunks, placed);
    let grew = table.reserve_plan(alone_chunks, node_chunks, placed);
    Ok(grew || work.linked.capacity() != linked_room)
}

/// Whether an archetype that held a `ParentLink` has a row.
fn linked_rows(cells: &WorldCells, work: &KeeperWork) -> Result<bool, EcsError> {
    if work.linked.is_empty() {
        return Ok(false);
    }
    let layouts = cells.stores.read_layouts()?;
    for &archetype in &work.linked {
        if layouts.rows(archetype)? > 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Reads in `records` what touches the hierarchy, into `asks`, with what each needs of the
/// world; the entities destroyed into `destroyed`, sorted, when an ask names a parent that is
/// not live.
fn gather(
    world: &World,
    table: &HierarchyTable,
    work: &mut KeeperWork,
    records: &[StructureRecord],
    keys: SpatialKeys,
) -> Result<(), EcsError> {
    work.asks.clear();
    work.destroyed.clear();
    let cells = &world.cells;
    // The archetypes borrowed once for the application, not once per entity created.
    let archetypes = cells.archetypes()?;
    let mut dead_parent = false;
    for record in records {
        let entity = record.entity();
        let ask = match (record.kind(), record.key()) {
            (StructureKind::Create, _) => attach_ask(cells, &archetypes, keys, entity, work)?,
            // A link given, or replaced by one that names another parent.
            (StructureKind::Add | StructureKind::Replace, Some(key)) if key == keys.parent => {
                attach_ask(cells, &archetypes, keys, entity, work)?
            }
            // A link taken off detaches a node only.
            (StructureKind::Remove, Some(key))
                if key == keys.parent && table.number_of(entity, &[]).is_some() =>
            {
                Some(Ask::Detach(entity))
            }
            (StructureKind::Remove, Some(key))
                if (key == keys.global || key == keys.links || key == keys.depth)
                    && table.number_of(entity, &[]).is_some() =>
            {
                Some(Ask::Repair(entity))
            }
            (StructureKind::Remove, Some(key))
                if key == keys.placement && table.number_of(entity, &[]).is_some() =>
            {
                Some(Ask::Dirty(entity))
            }
            (StructureKind::Destroy, _) => table
                .number_of(entity, &[])
                .is_some()
                .then_some(Ask::Gone(entity)),
            _ => None,
        };
        if let Some(ask) = ask {
            dead_parent |= matches!(
                ask,
                Ask::Attach {
                    parent_at: None,
                    ..
                }
            );
            work.asks.push(ask);
        }
    }
    // Read only on the path of a parent that is not live
    // (`007-placement-hierarchie-replication-et-reflexion.md` precision 29 point 7): an application
    // without one neither lists nor sorts its destroyed entities.
    if dead_parent {
        work.destroyed.extend(
            records
                .iter()
                .filter(|record| record.kind() == StructureKind::Destroy)
                .map(StructureRecord::entity),
        );
        work.destroyed.sort_unstable();
    }
    Ok(())
}

/// The place of `entity` by the table of the entities, counted for the tests; `None` for an
/// entity that is not live.
fn locate(
    cells: &WorldCells,
    entity: EntityHandle,
    work: &mut KeeperWork,
) -> Result<Option<Location>, EcsError> {
    #[cfg(test)]
    {
        work.probes.entity_lookups = work.probes.entity_lookups.saturating_add(1);
    }
    #[cfg(not(test))]
    let _ = work;
    live_location(cells, entity)
}

/// The place of `entity` by the table of the entities; `None` for an entity that is not live.
fn live_location(cells: &WorldCells, entity: EntityHandle) -> Result<Option<Location>, EcsError> {
    match cells.entities()?.locate(entity) {
        Ok(location) => Ok(Some(location)),
        Err(EcsError::Stale | EcsError::Reserved) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The attachment a record of `entity` asks, when it is live and holds a `ParentLink`: with
/// its place, and the place of its parent when it is live.
fn attach_ask(
    cells: &WorldCells,
    archetypes: &ArchetypeGraph,
    keys: SpatialKeys,
    entity: EntityHandle,
    work: &mut KeeperWork,
) -> Result<Option<Ask>, EcsError> {
    let Some(at) = locate(cells, entity, work)? else {
        return Ok(None);
    };
    // Its row looked for only when its archetype holds a link.
    if !archetypes.get(at.archetype)?.has(keys.parent) {
        return Ok(None);
    }
    let Some(link) = read_held::<ParentLink>(cells, keys.parent, row_at(cells, at)?)? else {
        return Ok(None);
    };
    let parent_at = locate(cells, link.parent, work)?;
    Ok(Some(Ask::Attach {
        child: entity,
        at,
        parent: link.parent,
        parent_at,
    }))
}

/// A place among the children of a parent, by node numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    First,
    Last,
    Before(u32),
    After(u32),
}

/// One application followed in the table: the links in the order of the records, then the
/// places, then the list of the writes of the world.
struct Edit<'e> {
    table: &'e mut HierarchyTable,
    work: &'e mut KeeperWork,
}

impl Edit<'_> {
    /// Follows the asks of the application.
    fn follow_all(&mut self) {
        self.begin();
        for at in 0..self.work.asks.len() {
            let Some(&ask) = self.work.asks.get(at) else {
                break;
            };
            self.follow(ask);
        }
        self.leave_alone(0);
        let after_links = self.work.candidates.len();
        self.place();
        self.leave_alone(after_links);
        self.remove();
        self.table.rerank();
        self.table.reserve_work();
        self.list_writes();
        let refused = mem::take(&mut self.work.refused);
        self.table.links_refused = self.table.links_refused.saturating_add(refused);
        self.table.applications = self.table.applications.saturating_add(1);
        if refused > 0 {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "spatial.link_refused: {} links to a parent were refused (a parent that is not live, the entity itself, one of its descendants, or a tree too deep) and taken off",
                refused
            );
        }
    }

    /// A new stamp for the marks, the lists of one application emptied.
    fn begin(&mut self) {
        self.work.stamp = self.work.stamp.wrapping_add(1);
        if self.work.stamp == 0 {
            // Past the last stamp: every mark cleared once, the stamps start again.
            for entry in &mut self.table.nodes {
                entry.stamp = 0;
                entry.flags = 0;
            }
            self.work.stamp = 1;
        }
        let work = &mut *self.work;
        work.fresh.clear();
        work.touched.clear();
        work.moving.clear();
        work.candidates.clear();
        work.removals.clear();
        work.leaving.clear();
        work.unlinks.clear();
        work.groups.clear();
        work.queue.clear();
        work.order.clear();
        work.refused = 0;
    }

    /// The entry of the node `node`.
    fn entry(&self, node: u32) -> NodeEntry {
        self.table
            .nodes
            .get(as_index(node))
            .copied()
            .unwrap_or(NodeEntry::FREE)
    }

    /// Changes the entry of the node `node`.
    fn change(&mut self, node: u32, f: impl FnOnce(&mut NodeEntry)) {
        if let Some(entry) = self.table.nodes.get_mut(as_index(node)) {
            f(entry);
        }
    }

    /// The marks of the node `node` in this application.
    fn flags(&self, node: u32) -> u8 {
        let entry = self.entry(node);
        if entry.stamp == self.work.stamp {
            entry.flags
        } else {
            0
        }
    }

    /// Adds `flags` to the marks of `node`; the marks it had.
    fn mark(&mut self, node: u32, flags: u8) -> u8 {
        let before = self.flags(node);
        let stamp = self.work.stamp;
        self.change(node, |entry| {
            entry.stamp = stamp;
            entry.flags = before | flags;
        });
        before
    }

    /// Marks that the row of `node` is to be written.
    fn touch(&mut self, node: u32) {
        if node != NONE && self.mark(node, TOUCHED) & TOUCHED == 0 {
            self.work.touched.push(node);
        }
    }

    /// Marks that the run of `node` is to be placed, and its row written.
    fn moving(&mut self, node: u32) {
        self.touch(node);
        if self.mark(node, MOVING) & MOVING == 0 {
            self.work.moving.push(node);
        }
    }

    /// Marks that `node` may end without a parent nor a child.
    fn candidate(&mut self, node: u32) {
        if node != NONE && self.mark(node, CANDIDATE) & CANDIDATE == 0 {
            self.work.candidates.push(node);
        }
    }

    /// The node of `entity`, with the nodes the application made.
    fn number_of(&self, entity: EntityHandle) -> Option<u32> {
        self.table.number_of(entity, &self.work.fresh)
    }

    /// The entity of the node `node`.
    fn entity_of(&self, node: u32) -> Option<EntityHandle> {
        self.table.entity_of(node, &self.work.fresh)
    }

    /// The node of `entity`, at `at`: the one it is, or a new one, without a slot yet.
    fn node_for(&mut self, entity: EntityHandle, at: Location) -> u32 {
        if let Some(node) = self.number_of(entity) {
            return node;
        }
        let node = self.table.take_number();
        let position = u32::try_from(self.work.fresh.len()).unwrap_or(NONE);
        self.work.fresh.push((entity, at));
        self.change(node, |entry| {
            *entry = NodeEntry {
                page: UNPLACED,
                position,
                ..NodeEntry::FREE
            };
        });
        self.table.set_number_of(entity, node);
        self.mark(node, BORN);
        self.moving(node);
        self.candidate(node);
        node
    }

    /// Cuts `node` from its parent: it becomes a root.
    fn cut(&mut self, node: u32) {
        let entry = self.entry(node);
        let parent = entry.parent;
        if parent == NONE {
            return;
        }
        let (previous, next) = (entry.previous, entry.next);
        if previous == NONE {
            self.change(parent, |entry| entry.first_child = next);
            self.touch(parent);
        } else {
            self.change(previous, |entry| entry.next = next);
            self.touch(previous);
        }
        if next == NONE {
            self.change(parent, |entry| entry.last_child = previous);
        } else {
            self.change(next, |entry| entry.previous = previous);
            self.touch(next);
        }
        self.change(node, |entry| {
            entry.parent = NONE;
            entry.previous = NONE;
            entry.next = NONE;
        });
        self.moving(node);
        self.candidate(node);
        self.candidate(parent);
    }

    /// Ties the root `node` under `parent` at `place`: last when the sibling named is not a
    /// child of `parent`.
    fn tie(&mut self, node: u32, parent: u32, place: Place) {
        let sibling = |edit: &Self, sibling: u32| {
            (sibling != node && sibling != NONE && edit.entry(sibling).parent == parent)
                .then(|| edit.entry(sibling))
        };
        let last = self.entry(parent).last_child;
        let (previous, next) = match place {
            Place::First => (NONE, self.entry(parent).first_child),
            Place::Before(other) => match sibling(self, other) {
                Some(entry) => (entry.previous, other),
                None => (last, NONE),
            },
            Place::After(other) => match sibling(self, other) {
                Some(entry) => (other, entry.next),
                None => (last, NONE),
            },
            Place::Last => (last, NONE),
        };
        self.change(node, |entry| {
            entry.parent = parent;
            entry.previous = previous;
            entry.next = next;
        });
        if previous == NONE {
            self.change(parent, |entry| entry.first_child = node);
            self.touch(parent);
        } else {
            self.change(previous, |entry| entry.next = node);
            self.touch(previous);
        }
        if next == NONE {
            self.change(parent, |entry| entry.last_child = node);
        } else {
            self.change(next, |entry| entry.previous = node);
            self.touch(next);
        }
        self.moving(node);
    }

    /// Whether `entity` was destroyed in this application.
    fn destroyed_here(&self, entity: EntityHandle) -> bool {
        self.work.destroyed.binary_search(&entity).is_ok()
    }

    /// The link of `child` to `parent` is taken off: `child` detached, and the refusal counted
    /// when `counted`.
    fn unlink(&mut self, child: EntityHandle, parent: EntityHandle, counted: bool) {
        if let Some(node) = self.number_of(child) {
            self.cut(node);
        }
        self.take_link_off(child, parent, counted);
    }

    /// The link of `child` to `parent` to take off its row, counted as a refusal when `counted`.
    fn take_link_off(&mut self, child: EntityHandle, parent: EntityHandle, counted: bool) {
        self.work.unlinks.push((child, parent));
        if counted {
            self.work.refused = self.work.refused.saturating_add(1);
        }
    }

    /// Follows one ask.
    fn follow(&mut self, ask: Ask) {
        match ask {
            Ask::Attach {
                child,
                at,
                parent,
                parent_at,
            } => self.attach(child, at, parent, parent_at),
            Ask::Detach(entity) => {
                if let Some(node) = self.number_of(entity) {
                    self.cut(node);
                }
            }
            Ask::Gone(entity) => self.forget(entity),
            Ask::Repair(entity) => {
                if let Some(node) = self.number_of(entity) {
                    self.touch(node);
                }
            }
            Ask::Dirty(entity) => {
                if let Some(node) = self.number_of(entity) {
                    self.touch(node);
                    self.mark(node, DIRTY);
                }
            }
        }
    }

    /// Attaches `child` under `parent` at the place asked for it, or refuses the link.
    fn attach(
        &mut self,
        child: EntityHandle,
        at: Location,
        parent: EntityHandle,
        parent_at: Option<Location>,
    ) {
        if child == parent {
            self.unlink(child, parent, true);
            return;
        }
        let Some(parent_at) = parent_at else {
            // A parent destroyed in this application detaches its child, as it would have had
            // it been attached first; one destroyed before is a refusal.
            let counted = !self.destroyed_here(parent);
            self.unlink(child, parent, counted);
            return;
        };
        let node = self.node_for(child, at);
        let above = self.node_for(parent, parent_at);
        let asked = self
            .table
            .placing
            .filter(|&(placed, _)| placed == child)
            .map(|(_, place)| place);
        if self.entry(node).parent == above && asked.is_none() {
            return;
        }
        // A node without a child closes no cycle; another walks up the parents.
        let (cycle, walked) = self.table.walks_up_to(above, node);
        #[cfg(test)]
        {
            self.work.probes.parents_walked =
                self.work.probes.parents_walked.saturating_add(walked);
        }
        #[cfg(not(test))]
        let _ = walked;
        if cycle {
            self.candidate(above);
            self.unlink(child, parent, true);
            return;
        }
        let place = match asked {
            None | Some(ChildPlace::Last) => Place::Last,
            Some(ChildPlace::First) => Place::First,
            Some(ChildPlace::Before(other)) => Place::Before(self.number_of(other).unwrap_or(NONE)),
            Some(ChildPlace::After(other)) => Place::After(self.number_of(other).unwrap_or(NONE)),
        };
        self.cut(node);
        self.tie(node, above, place);
    }

    /// The node of `entity` is gone: cut from its parent, its children cut from it, each the
    /// root of its subtree, their links to take off.
    fn forget(&mut self, entity: EntityHandle) {
        let Some(node) = self.number_of(entity) else {
            return;
        };
        if self.mark(node, GONE) & GONE != 0 {
            return;
        }
        self.cut(node);
        let mut child = self.entry(node).first_child;
        while child != NONE {
            let next = self.entry(child).next;
            self.cut(child);
            if let Some(orphan) = self.entity_of(child) {
                self.work.unlinks.push((orphan, entity));
            }
            child = next;
        }
        self.work.removals.push(node);
    }

    /// The candidates from `from` on that end without a parent nor a child leave the table:
    /// their slot taken out, their number freed, their rows written as of an entity alone.
    fn leave_alone(&mut self, from: usize) {
        for at in from..self.work.candidates.len() {
            let Some(&node) = self.work.candidates.get(at) else {
                break;
            };
            let entry = self.entry(node);
            if self.flags(node) & (GONE | LEFT) != 0
                || entry.parent != NONE
                || entry.first_child != NONE
            {
                continue;
            }
            self.mark(node, LEFT);
            if entry.is_placed() {
                if let Some(entity) = self.entity_of(node) {
                    self.work.leaving.push(entity);
                }
                self.work.removals.push(node);
            } else if let Some(entity) = self.entity_of(node) {
                self.table.free_number(node, entity);
            }
        }
    }

    /// Places the runs that move, a parent before its children: the runs of one parent in one
    /// insertion right after it, the roots at the end of the order.
    fn place(&mut self) {
        let mut groups = mem::take(&mut self.work.groups);
        groups.clear();
        for (rank, &node) in self.work.moving.iter().enumerate() {
            // Gone, alone now, or its number freed already: nothing to place.
            if self.flags(node) & (GONE | LEFT) != 0 || self.entry(node).page == NONE {
                continue;
            }
            let rank = u32::try_from(rank).unwrap_or(NONE);
            groups.push((self.entry(node).parent, rank, node));
        }
        groups.sort_unstable();
        self.work.groups = groups;
        self.work.queue.clear();
        let mut last = None;
        for at in 0..self.work.groups.len() {
            let Some(&(parent, _, _)) = self.work.groups.get(at) else {
                break;
            };
            if last == Some(parent) {
                continue;
            }
            last = Some(parent);
            if parent == NONE || self.flags(parent) & MOVING == 0 {
                self.work.queue.push(parent);
            }
        }
        let mut head = 0_usize;
        while let Some(&parent) = self.work.queue.get(head) {
            head = head.saturating_add(1);
            self.place_group(parent);
        }
    }

    /// The members of the group of `parent`: the runs to place under it, from `start` to `end`.
    fn group_range(&self, parent: u32) -> (usize, usize) {
        let groups = &self.work.groups;
        (
            groups.partition_point(|&(group, _, _)| group < parent),
            groups.partition_point(|&(group, _, _)| group <= parent),
        )
    }

    /// The runs of the children of `parent` (`NONE`: of the roots) that move, placed; the new
    /// ones with their new descendants in one run, in the order of the walk, so that a new tree
    /// goes in in one insertion and moves nothing of its own.
    fn place_group(&mut self, parent: u32) {
        #[cfg(test)]
        {
            self.work.probes.groups_placed = self.work.probes.groups_placed.saturating_add(1);
        }
        let (start, end) = self.group_range(parent);
        let deepest = self.table.deepest();
        let base = if parent == NONE {
            Some(0)
        } else {
            self.table
                .slot_of(parent)
                .and_then(|slot| slot.depth.checked_add(1))
                .filter(|&depth| depth <= deepest)
        };
        self.work.pending.clear();
        for at in start..end {
            let Some(&(_, _, node)) = self.work.groups.get(at) else {
                break;
            };
            if self.flags(node) & PLACED != 0 {
                continue;
            }
            match base {
                // A new node that fits: with its new descendants, in one run.
                Some(depth) if !self.entry(node).is_placed() => self.place_fresh(node, depth),
                _ => {
                    self.place_one(parent, node, base);
                    self.mark(node, PLACED);
                    self.queue_group(node);
                }
            }
        }
        self.flush(parent);
    }

    /// Puts the group of `node` in the queue, when it has one.
    fn queue_group(&mut self, node: u32) {
        let (start, end) = self.group_range(node);
        if start < end {
            self.work.queue.push(node);
        }
    }

    /// The new node `node` at the depth `depth`, and the new nodes below it, depth first, into
    /// the run waiting to go after its parent. The group of one of them is queued only for what
    /// this run does not lay: a run already placed that moves under it, or a child too deep,
    /// which its group refuses (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 13 (a)).
    fn place_fresh(&mut self, node: u32, depth: u16) {
        // Read once: nothing in the walk changes it.
        let deepest = self.table.deepest();
        let mut below = mem::take(&mut self.work.fresh_below);
        below.clear();
        below.push((node, depth));
        while let Some((at, depth)) = below.pop() {
            let entry = self.entry(at);
            let Some(&(entity, location)) = self.work.fresh.get(as_index(entry.position)) else {
                continue;
            };
            self.work.pending.push(Slot {
                entity,
                node: at,
                archetype: location.archetype,
                row: location.row,
                depth,
            });
            self.mark(at, PLACED);
            let (start, end) = self.group_range(at);
            // The new children last first, so that they come out first: in the order of their
            // group. Those too deep wait for the group of `at`, which refuses them.
            let child_depth = depth.checked_add(1).filter(|&depth| depth <= deepest);
            let mut waits = child_depth.is_none() && start < end;
            if let Some(child_depth) = child_depth {
                for rank in (start..end).rev() {
                    let Some(&(_, _, child)) = self.work.groups.get(rank) else {
                        continue;
                    };
                    if self.flags(child) & PLACED != 0 {
                        continue;
                    }
                    if self.entry(child).is_placed() {
                        waits = true;
                    } else {
                        below.push((child, child_depth));
                    }
                }
            }
            if waits {
                self.work.queue.push(at);
            }
        }
        self.work.fresh_below = below;
    }

    /// Places the run of `node` under `parent`, its depth `base` (none: too deep); a new node
    /// comes here only too deep, those that fit going by `place_fresh`.
    fn place_one(&mut self, parent: u32, node: u32, base: Option<u16>) {
        let entry = self.entry(node);
        if !entry.is_placed() {
            let Some(&(entity, at)) = self.work.fresh.get(as_index(entry.position)) else {
                return;
            };
            self.refuse_deep(node, Some(entity), parent);
            self.table.append_end(&[Slot {
                entity,
                node,
                archetype: at.archetype,
                row: at.row,
                depth: 0,
            }]);
            return;
        }
        self.flush(parent);
        // Its entity read while its slot is still in the pages: once its run is out, the slot
        // at its place is another's.
        let child = self.entity_of(node);
        let mut run = mem::take(&mut self.work.run);
        run.clear();
        let height = self.table.take_run(node, &mut run);
        let limit = self.table.deepest();
        let deepest = base
            .and_then(|base| base.checked_add(height))
            .filter(|&depth| depth <= limit);
        let base = match deepest {
            Some(_) => base.unwrap_or(0),
            None => {
                self.refuse_deep(node, child, parent);
                0
            }
        };
        let old = run.first().map_or(0, |slot| slot.depth);
        for at in 0..run.len() {
            let Some(slot) = run.get_mut(at) else {
                break;
            };
            let depth = slot.depth.saturating_sub(old).saturating_add(base);
            if depth != slot.depth {
                slot.depth = depth;
                let moved = slot.node;
                self.touch(moved);
            }
        }
        if deepest.is_none() || parent == NONE {
            self.table.append_end(&run);
        } else {
            self.table.insert_after(parent, &run, &mut self.work.spill);
        }
        self.work.run = run;
    }

    /// The runs waiting to go right after `parent`, inserted in one go.
    fn flush(&mut self, parent: u32) {
        if self.work.pending.is_empty() {
            return;
        }
        if parent == NONE {
            self.table.append_end(&self.work.pending);
        } else {
            self.table
                .insert_after(parent, &self.work.pending, &mut self.work.spill);
        }
        self.work.pending.clear();
    }

    /// The node `node` of the entity `child`, read before its run left the pages, would pass the
    /// deepest depth under `parent`: it is detached, a root, its link taken off and counted.
    fn refuse_deep(&mut self, node: u32, child: Option<EntityHandle>, parent: u32) {
        let (Some(child), Some(above)) = (child, self.entity_of(parent)) else {
            return;
        };
        // Its number known: its slot may be out of the pages already, where no lookup finds it.
        self.cut(node);
        self.take_link_off(child, above, true);
    }

    /// The slots of the nodes destroyed or alone now leave the pages, and their numbers are
    /// freed.
    fn remove(&mut self) {
        let mut removals = mem::take(&mut self.work.removals);
        // Highest first, then by number: the same order on every machine, and an ancestor
        // takes the slots of its removed descendants with its own (`007-placement-hierarchie-replication-et-reflexion.md` precision 31 point 3).
        let table = &*self.table;
        removals
            .sort_unstable_by_key(|&node| (table.slot_of(node).map_or(0, |slot| slot.depth), node));
        let mut closing = mem::take(&mut self.work.closing);
        for &node in &removals {
            let entry = self.entry(node);
            if entry.page == NONE {
                continue;
            }
            if entry.page == UNPLACED {
                if let Some(entity) = self.entity_of(node) {
                    self.table.free_number(node, entity);
                }
                continue;
            }
            self.table.take_run_off(node, &mut closing);
        }
        self.table.close_pages(&mut closing);
        self.work.closing = closing;
        self.work.removals = removals;
    }

    /// The writes of the world the application asks, after those left: the links taken off,
    /// the entities alone now, then the nodes touched in the order of the walk, a parent before
    /// its children.
    fn list_writes(&mut self) {
        let work = &mut *self.work;
        work.writes.extend(
            work.unlinks
                .iter()
                .map(|&(child, parent)| WorldWrite::Unlink { child, parent }),
        );
        work.writes
            .extend(work.leaving.iter().copied().map(WorldWrite::Leave));
        let mut order = mem::take(&mut self.work.order);
        order.clear();
        for &node in &self.work.touched {
            if self.flags(node) & (GONE | LEFT) != 0 {
                continue;
            }
            if let Some(bit) = self.table.bit_of(node) {
                order.push((bit, node));
            }
        }
        order.sort_unstable();
        for &(_, node) in &order {
            let Some(&slot) = self.table.slot_of(node) else {
                continue;
            };
            let entry = self.entry(node);
            let entity_of = |other: u32| self.table.entity_of(other, &[]);
            let links = HierarchyLinks::new(
                entity_of(entry.first_child),
                (entity_of(entry.previous), entity_of(entry.next)),
                node,
            );
            self.work.writes.push(WorldWrite::Node {
                entity: slot.entity,
                links,
                depth: slot.depth,
                parent: entity_of(entry.parent),
                dirty: self.flags(node) & DIRTY != 0,
                born: self.flags(node) & BORN != 0,
            });
        }
        self.work.order = order;
    }
}

/// Makes the writes of the world the table listed, in order; a write that fails leaves the rest
/// to the next application, said in the journal. The rows they move reach the slots of their
/// nodes by the list of the entities that changed place (`follow_moves`). Whether a row was
/// written.
fn write_world(world: &mut World, keys: SpatialKeys, asked: bool) -> Result<bool, EcsError> {
    let (mut writes, mut probe) = {
        let table = world.resource::<HierarchyTable>()?;
        let mut work = table.work.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        (mem::take(&mut work.writes), WriteProbe::take(&mut work))
    };
    let mut written = 0_u64;
    let mut done = 0_usize;
    let mut failure = None;
    for write in &writes {
        match write_one(world, keys, write, &mut written, &mut probe) {
            Ok(()) => done = done.saturating_add(1),
            Err(error) => {
                failure = Some(error);
                break;
            }
        }
    }
    writes.drain(..done);
    let left = writes.len();
    {
        let mut table = world.resource_mut::<HierarchyTable>()?;
        if asked || written > 0 {
            table.keeper_rows_written = table.keeper_rows_written.saturating_add(written);
        }
        table
            .postponed
            .store(left, core::sync::atomic::Ordering::Release);
        let mut work = table.work.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        work.writes = writes;
        probe.give_back(&mut work);
    }
    if let Some(error) = failure {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "spatial.hierarchy_writes_postponed: {} writes of the hierarchy postponed to the next application ({}); the trees wait",
            left,
            t3dd_base::HasErrorCode::code(&error)
        );
    }
    Ok(written > 0)
}

/// What the writes count for the tests: the lookups, and the fault of trial.
struct WriteProbe {
    #[cfg(test)]
    lookups: u64,
    #[cfg(test)]
    fail_at: Option<u32>,
}

impl WriteProbe {
    /// Takes the probe of the writes out of `work`.
    fn take(work: &mut KeeperWork) -> Self {
        #[cfg(test)]
        {
            Self {
                lookups: 0,
                fail_at: work.probes.fail_write_at.take(),
            }
        }
        #[cfg(not(test))]
        {
            let _ = work;
            Self {}
        }
    }

    /// Gives what the writes counted back to `work`.
    fn give_back(self, work: &mut KeeperWork) {
        #[cfg(test)]
        {
            work.probes.entity_lookups = work.probes.entity_lookups.saturating_add(self.lookups);
            work.probes.fail_write_at = self.fail_at;
        }
        #[cfg(not(test))]
        let _ = (self, work);
    }

    /// One lookup of an entity.
    fn looked_up(&mut self) {
        #[cfg(test)]
        {
            self.lookups = self.lookups.saturating_add(1);
        }
    }

    /// Whether this write is the fault of trial.
    fn fails(&mut self) -> bool {
        #[cfg(test)]
        {
            match self.fail_at {
                Some(0) => {
                    self.fail_at = None;
                    return true;
                }
                Some(count) => self.fail_at = Some(count.saturating_sub(1)),
                None => {}
            }
        }
        false
    }
}

/// Which of the types of a node the archetype of a row holds.
#[derive(Clone, Copy, Debug)]
struct Holds {
    links: bool,
    depth: bool,
    global: bool,
    placement: bool,
}

/// The row of the live `entity` and what its archetype holds; `None` for an entity that is not
/// live any more (a write left by an application, whose entity died since).
fn node_row(
    cells: &WorldCells,
    entity: EntityHandle,
    keys: SpatialKeys,
    probe: &mut WriteProbe,
) -> Result<Option<(ChunkRow, Holds)>, EcsError> {
    probe.looked_up();
    let Some(location) = live_location(cells, entity)? else {
        return Ok(None);
    };
    let holds = {
        let archetypes = cells.archetypes()?;
        let archetype = archetypes.get(location.archetype)?;
        Holds {
            links: archetype.has(keys.links),
            depth: archetype.has(keys.depth),
            global: archetype.has(keys.global),
            placement: archetype.has(keys.placement),
        }
    };
    Ok(Some((row_at(cells, location)?, holds)))
}

/// What a node lacks of the rows of the hierarchy — its links, its depth, its global
/// placement — given in one move of archetype (`World::insert_all_now`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
/// precision 31 point 12), with a depth changed among them.
struct NodeRows {
    links: Option<HierarchyLinks>,
    depth: Option<HierarchyDepth>,
    global: Option<GlobalPlacement>,
}

impl NodeRows {
    /// Whether it gives nothing.
    fn is_empty(&self) -> bool {
        self.links.is_none() && self.depth.is_none() && self.global.is_none()
    }

    /// The rows it gives: written counts each one.
    fn count(&self) -> u64 {
        u64::from(self.links.is_some())
            + u64::from(self.depth.is_some())
            + u64::from(self.global.is_some())
    }
}

impl ComponentBundle for NodeRows {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        if self.links.is_some() {
            visitor.component(HierarchyLinks::DECL, BundleValue::Moved(&mut self.links));
        }
        if self.depth.is_some() {
            visitor.component(HierarchyDepth::DECL, BundleValue::Moved(&mut self.depth));
        }
        if self.global.is_some() {
            visitor.component(GlobalPlacement::DECL, BundleValue::Moved(&mut self.global));
        }
    }
}

/// Makes one write of the world, its rows written counted in `written`.
fn write_one(
    world: &mut World,
    keys: SpatialKeys,
    write: &WorldWrite,
    written: &mut u64,
    probe: &mut WriteProbe,
) -> Result<(), EcsError> {
    if probe.fails() {
        return Err(EcsError::Busy);
    }
    let version = world.version;
    match *write {
        WorldWrite::Node {
            entity,
            links,
            depth,
            parent,
            dirty,
            born,
        } => {
            let Some((place, holds)) = node_row(&world.cells, entity, keys, probe)? else {
                return Ok(());
            };
            let Holds {
                links: has_links,
                depth: has_depth,
                global: has_global,
                placement: has_placement,
            } = holds;
            // In place first, while the row is where it was found.
            if has_links && write_at(&world.cells, keys.links, place, links, version)? {
                *written = written.saturating_add(1);
            }
            let held = if has_depth {
                read_held::<HierarchyDepth>(&world.cells, keys.depth, place)?
            } else {
                None
            };
            // A global placement never composed under a parent: missing, or held by a node that
            // entered the table in this application (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 4).
            let unset = !has_global || born;
            let local = if unset && has_placement {
                read_held::<Placement>(&world.cells, keys.placement, place)?
            } else {
                None
            };
            let depth = HierarchyDepth::new(depth);
            if dirty && held == Some(depth) {
                // Its depth is an input of its row: marked, it makes the row and its subtree
                // computed again in both forms. A depth given or changed below is marked.
                mark_at::<HierarchyDepth>(&world.cells, keys.depth, place, version)?;
                *written = written.saturating_add(1);
            }
            let mut given = NodeRows {
                links: (!has_links).then_some(links),
                // A depth changed moves the row to the group of its depth, at once.
                depth: (held != Some(depth)).then_some(depth),
                global: None,
            };
            if unset {
                // Given with its value, or written over the starting value: its parent,
                // written before it in the order of the walk, composed with its own placement
                // (`007-placement-hierarchie-replication-et-reflexion.md` precision 29 point 4), so that a node born under a parent is in its place
                // from its birth, before any propagation.
                let local = local.unwrap_or_default();
                let above = match parent {
                    Some(parent) => {
                        probe.looked_up();
                        read_row::<GlobalPlacement>(&world.cells, keys.global, parent)?
                    }
                    None => None,
                };
                let global = match above {
                    Some(above) => above.then_local(&local),
                    None => GlobalPlacement::of_root(&local),
                };
                if !has_global {
                    given.global = Some(global);
                } else if write_at(&world.cells, keys.global, place, global, version)? {
                    *written = written.saturating_add(1);
                }
            }
            if !given.is_empty() {
                // Every row it lacks in one move; the place it moves to reaches its slot by the
                // list of the entities that changed place.
                let count = given.count();
                // During the application, whose list of records it is: made on the stack.
                world.insert_all_in_application(entity, &mut given)?;
                *written = written.saturating_add(count);
            }
        }
        WorldWrite::Leave(entity) => {
            if world
                .resource::<HierarchyTable>()?
                .number_of(entity, &[])
                .is_some()
            {
                // A node again since the write was listed.
                return Ok(());
            }
            let Some((place, holds)) = node_row(&world.cells, entity, keys, probe)? else {
                return Ok(());
            };
            let Holds {
                links: has_links,
                depth: has_depth,
                placement: has_placement,
                ..
            } = holds;
            // Alone now, its global placement is its own, or the neutral one for an entity
            // without a placement (`007-placement-hierarchie-replication-et-reflexion.md` precision 29 point 4): written here, by the one
            // composition, since nothing of its inputs changed and the propagation would not
            // look at it.
            let local = if has_placement {
                read_held::<Placement>(&world.cells, keys.placement, place)?
            } else {
                None
            };
            // Its links and its depth taken off in one move (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46
            // point 4): the row leaves the archetype of the nodes once, its records made on the
            // stack, since the list of the records of the world is the application's while the
            // keeper writes: a tree left allocates nothing.
            let both = [keys.links, keys.depth];
            // The links first, then the depth: those the row holds, one after the other.
            let first = usize::from(!has_links);
            let held = first..first + usize::from(has_links) + usize::from(has_depth);
            if let Some(taken) = both.get(held) {
                world.remove_all_in_application(entity, taken)?;
                *written = written.saturating_add(u64::try_from(taken.len()).unwrap_or(u64::MAX));
            }
            let global = GlobalPlacement::of_root(&local.unwrap_or_default());
            probe.looked_up();
            if write_row(&world.cells, keys.global, entity, global, version)? == Some(true) {
                *written = written.saturating_add(1);
            }
        }
        WorldWrite::Unlink { child, parent } => {
            probe.looked_up();
            let link = match read_row::<ParentLink>(&world.cells, keys.parent, child) {
                Ok(link) => link,
                Err(EcsError::Stale | EcsError::Reserved) => return Ok(()),
                Err(error) => return Err(error),
            };
            if link.is_some_and(|link| link.parent == parent) {
                world.remove_now(child, keys.parent)?;
                *written = written.saturating_add(1);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod node_rows_tests {
    use super::NodeRows;
    use crate::registry::decl::ComponentDecl;
    use crate::{BundleValue, BundleVisitor, ComponentBundle};

    /// Counts the records a bundle can write: one per type, one more per companion it may
    /// bring with it.
    #[derive(Default)]
    struct Records(usize);

    impl BundleVisitor for Records {
        fn component(&mut self, decl: &'static ComponentDecl, _value: BundleValue<'_>) {
            self.0 += 1 + usize::from(decl.companion.is_some());
        }
    }

    /// Every row the keeper gives a node at once, with the companions they could bring, holds
    /// in the records an application keeps on its stack (`STACK_RECORDS`,
    /// `World::insert_all_in_application`): a type or a companion added to `NodeRows` fails
    /// here, every field written whole so that a new one does not compile without it.
    #[test]
    fn the_rows_of_a_node_fit_the_records_of_the_stack() {
        let mut rows = NodeRows {
            links: Some(Default::default()),
            depth: Some(Default::default()),
            global: Some(Default::default()),
        };
        let mut records = Records::default();
        rows.visit(&mut records);
        assert!(records.0 >= 3, "every row visited: {}", records.0);
        assert!(
            records.0 <= crate::entity::world::STACK_RECORDS,
            "{} records against {}",
            records.0,
            crate::entity::world::STACK_RECORDS
        );
    }
}
