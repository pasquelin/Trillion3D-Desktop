//! The keeper of the table of the hierarchy: the observer of the structure the module
//! `spatial` registers with the world (docs/design/ecs.md §3.12, §14, amendment 27). At the end
//! of each application of changes of structure it reads the records that touch the hierarchy —
//! an entity created with a `ParentLink`, a link given or taken off, an entity of a tree
//! destroyed, a derived type of a tree taken off — and builds the trees they touch again, at a
//! cost in their size, once: never at each step. A world without a tree nor a row of
//! `ParentLink` leaves an application at once (point 6, point 20 (g)), once it made the room of
//! the lists of the plan of the propagation for the world as it grew (point 20 (f)).
//!
//! - **A link given** attaches the entity among the children of its parent at the place asked
//!   (`World::set_parent_now`), last by default: the order of the children is the order of
//!   their attachment.
//! - **A link refused**: a parent that is not live, the entity itself, or one of its own
//!   descendants (a cycle), or a tree deeper than its depth can say: the link is taken off,
//!   counted (`links_refused`) and said in the journal.
//! - **A parent destroyed** detaches its children: each becomes the root of its own subtree,
//!   its link taken off, its placement unchanged.
//! - **A tree built again**: its entities get their links (`HierarchyLinks`: siblings, tree,
//!   rank), their depth (`HierarchyDepth`, the key of their group: a depth changed moves the
//!   row to its group, by taking the depth off and giving it again until the world changes a
//!   group at once), and `GlobalPlacement` when they have none; an entity that leaves every
//!   tree loses its links and its depth, and its global placement becomes its own placement at
//!   once. The room of the work of the propagation is made here when the table grows, never in
//!   a step.
//!
//! It keeps no key of a type from one call to the next: the keys are read in the types of the
//! world at each call (docs/design/ecs.md amendment 24 point 10), so that a world whose types
//! are given new keys finds it right. What it changes in the world is not observed again.

use t3dd_collections::FastMap;

use crate::entity::EntityHandle;
use crate::entity::observer::{AppliedFrom, StructureKind, StructureObserver, StructureRecord};
use crate::entity::world::World;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::spatial::links::ChildPlace;
use crate::spatial::placement::{
    GlobalPlacement, HierarchyDepth, HierarchyLinks, ParentLink, Placement,
};
use crate::spatial::rows::{read_row, write_row};
use crate::spatial::table::{HierarchyTable, NO_PARENT, TreeNode, index};

/// Fixed (structure): no node of the work forest.
const NONE: u32 = u32::MAX;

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

/// What an application asks of the hierarchy, in the order of its records.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ask {
    /// Attach the entity under the parent its link names.
    Attach,
    /// Detach the entity from its parent.
    Detach,
    /// The entity was destroyed.
    Gone,
    /// A derived type of a node of a tree was taken off: its tree is built again.
    Repair,
}

/// A place among the children of a parent, by the nodes of the forest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    First,
    Last,
    Before(u32),
    After(u32),
}

/// The trees an application touches, loaded in links that can be cut and tied: one node per
/// entity, by the index of the entity.
#[derive(Debug, Default)]
struct Forest {
    entity: Vec<EntityHandle>,
    parent: Vec<u32>,
    first: Vec<u32>,
    last: Vec<u32>,
    next: Vec<u32>,
    previous: Vec<u32>,
    gone: Vec<bool>,
    /// Whether the link of the node is to be taken off.
    unlink: Vec<bool>,
    by_index: FastMap<u32, u32>,
}

impl Forest {
    /// Empties the forest, its room kept.
    fn clear(&mut self) {
        self.entity.clear();
        self.parent.clear();
        self.first.clear();
        self.last.clear();
        self.next.clear();
        self.previous.clear();
        self.gone.clear();
        self.unlink.clear();
        self.by_index.clear();
    }

    /// The node of `entity`, if loaded.
    fn find(&self, entity: EntityHandle) -> Option<u32> {
        let node = *self.by_index.get(&entity.raw().index())?;
        (self.entity.get(index(node))? == &entity).then_some(node)
    }

    /// A node for `entity`, alone.
    fn push(&mut self, entity: EntityHandle) -> u32 {
        let node = u32::try_from(self.entity.len()).unwrap_or(NONE);
        self.entity.push(entity);
        self.parent.push(NONE);
        self.first.push(NONE);
        self.last.push(NONE);
        self.next.push(NONE);
        self.previous.push(NONE);
        self.gone.push(false);
        self.unlink.push(false);
        self.by_index.insert(entity.raw().index(), node);
        node
    }

    /// Gives `entity` a node, unless it has one: loaded with its whole tree, or made alone.
    /// The trees loaded are added to `loaded`.
    fn load(&mut self, entity: EntityHandle, table: &HierarchyTable, loaded: &mut Vec<u32>) {
        if self.find(entity).is_some() {
            return;
        }
        let Some((tree, _)) = table.slot_of(entity) else {
            self.push(entity);
            return;
        };
        loaded.push(tree);
        let base = u32::try_from(self.entity.len()).unwrap_or(NONE);
        for node in table.segment(tree) {
            let made = self.push(node.entity);
            if node.parent != NO_PARENT {
                self.tie_at(made, base.saturating_add(node.parent), Place::Last);
            }
        }
    }

    /// Ties `node` under `parent` at `place`: first, last, or beside a child of `parent`;
    /// last when the sibling named is not one.
    fn tie_at(&mut self, node: u32, parent: u32, place: Place) {
        let beside = |sibling: u32| {
            (sibling != NONE && sibling != node && get(&self.parent, sibling) == parent)
                .then_some(sibling)
        };
        let (previous, next) = match place {
            Place::First => (NONE, get(&self.first, parent)),
            Place::Before(sibling) => match beside(sibling) {
                Some(sibling) => (get(&self.previous, sibling), sibling),
                None => (get(&self.last, parent), NONE),
            },
            Place::After(sibling) => match beside(sibling) {
                Some(sibling) => (sibling, get(&self.next, sibling)),
                None => (get(&self.last, parent), NONE),
            },
            Place::Last => (get(&self.last, parent), NONE),
        };
        set(&mut self.parent, node, parent);
        set(&mut self.previous, node, previous);
        set(&mut self.next, node, next);
        if previous == NONE {
            set(&mut self.first, parent, node);
        } else {
            set(&mut self.next, previous, node);
        }
        if next == NONE {
            set(&mut self.last, parent, node);
        } else {
            set(&mut self.previous, next, node);
        }
    }

    /// Cuts `node` from its parent: it becomes a root.
    fn cut(&mut self, node: u32) {
        let parent = get(&self.parent, node);
        if parent == NONE {
            return;
        }
        let previous = get(&self.previous, node);
        let next = get(&self.next, node);
        if previous == NONE {
            set(&mut self.first, parent, next);
        } else {
            set(&mut self.next, previous, next);
        }
        if next == NONE {
            set(&mut self.last, parent, previous);
        } else {
            set(&mut self.previous, next, previous);
        }
        set(&mut self.parent, node, NONE);
        set(&mut self.previous, node, NONE);
        set(&mut self.next, node, NONE);
    }

    /// Whether `ancestor` is `node` or one of its ancestors; and the depth of `node`.
    fn ancestry(&self, node: u32, ancestor: u32) -> (bool, u32) {
        let mut at = node;
        let mut depth = 0_u32;
        loop {
            if at == ancestor {
                return (true, depth);
            }
            let up = get(&self.parent, at);
            if up == NONE {
                return (false, depth);
            }
            at = up;
            depth = depth.saturating_add(1);
        }
    }

    /// The height of the subtree of `node`: 0 for a node without a child.
    fn height(&self, node: u32) -> u32 {
        let mut deepest = 0_u32;
        let mut depth = 0_u32;
        let mut at = node;
        loop {
            let child = get(&self.first, at);
            if child != NONE {
                at = child;
                depth = depth.saturating_add(1);
                deepest = deepest.max(depth);
                continue;
            }
            loop {
                if at == node {
                    return deepest;
                }
                let next = get(&self.next, at);
                if next != NONE {
                    at = next;
                    break;
                }
                at = get(&self.parent, at);
                depth = depth.saturating_sub(1);
            }
        }
    }
}

/// The link `node` of `links`; `NONE` past them.
fn get(links: &[u32], node: u32) -> u32 {
    links.get(index(node)).copied().unwrap_or(NONE)
}

/// Sets the link `node` of `links`.
fn set(links: &mut [u32], node: u32, value: u32) {
    if let Some(slot) = links.get_mut(index(node)) {
        *slot = value;
    }
}

/// The flag `node` of `flags`.
fn get_bool(flags: &[bool], node: u32) -> bool {
    flags.get(index(node)).copied().unwrap_or(false)
}

/// One node of a tree built again: its place in the walk, and its links to write.
#[derive(Clone, Copy, Debug)]
struct Built {
    entity: EntityHandle,
    parent: u32,
    end: u32,
    depth: u16,
    first_child: Option<EntityHandle>,
    siblings: (Option<EntityHandle>, Option<EntityHandle>),
}

/// The observer that keeps the table of the hierarchy. Its lists keep their room from one
/// application to the next: an application that builds no tree bigger than before allocates
/// nothing.
#[derive(Debug, Default)]
pub(crate) struct HierarchyKeeper {
    asks: Vec<(Ask, EntityHandle)>,
    forest: Forest,
    loaded: Vec<u32>,
    /// The nodes whose link may be taken off: refused, or of a child whose parent was
    /// destroyed; their flag in the forest says whether it still is.
    unlink: Vec<u32>,
    /// The nodes of the trees built again, tree after tree, and where each tree ends.
    built: Vec<Built>,
    trees: Vec<usize>,
    /// The numbers of the trees built again, in their order.
    numbers: Vec<u32>,
    /// The rank of each node of the forest in the walk of its tree.
    rank: Vec<u32>,
    /// The entities that leave every tree.
    leaving: Vec<EntityHandle>,
    /// The nodes of the trees built again with their places, to give the table, and their
    /// depths.
    placed: Vec<TreeNode>,
    depths: Vec<u16>,
    /// The place asked for the next attachment of an entity.
    placing: Option<(EntityHandle, ChildPlace)>,
    /// The archetypes of the world already looked at for a `ParentLink`.
    archetypes_seen: usize,
    /// The archetypes of the world that hold a `ParentLink`.
    linked: Vec<ArchetypeId>,
}

impl StructureObserver for HierarchyKeeper {
    fn applied(&mut self, world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        if let Err(error) = self.keep(world, records) {
            t3dd_journal::journal!(
                warn,
                "ecs",
                "spatial.hierarchy_not_kept: the table of the hierarchy could not follow an application of changes of structure ({}); the propagation keeps the trees as they were",
                t3dd_base::HasErrorCode::code(&error)
            );
        }
    }
}

impl HierarchyKeeper {
    /// Makes the room of the lists of the plan of the propagation for the world as this
    /// application left it, and brings the archetypes that hold a `ParentLink` up to date: a
    /// walk of the archetypes, whose number of chunks the storage holds. Whether the
    /// application can touch no tree: no tree in the table, and no row of `ParentLink`
    /// (docs/design/ecs.md amendment 27 point 20 (g)), read on the few archetypes that hold one.
    fn reserve_and_look(&mut self, world: &World, keys: SpatialKeys) -> Result<bool, EcsError> {
        let archetypes = world.cells.archetypes()?;
        for (id, archetype) in archetypes.iter().skip(self.archetypes_seen) {
            if archetype.has(keys.parent) {
                self.linked.push(id);
            }
        }
        self.archetypes_seen = archetypes.len();
        let mut alone_chunks = 0_usize;
        let mut node_chunks = 0_usize;
        for (id, archetype) in archetypes.iter() {
            if !archetype.has(keys.global) {
                continue;
            }
            if archetype.has(keys.links) {
                node_chunks = node_chunks.saturating_add(world.cells.stores.chunk_count(id)?);
            } else if archetype.has(keys.placement) {
                alone_chunks = alone_chunks.saturating_add(world.cells.stores.chunk_count(id)?);
            }
        }
        let table = world.resource::<HierarchyTable>()?;
        table.reserve_plan(alone_chunks, node_chunks, archetypes.len());
        if !table.is_empty() {
            return Ok(false);
        }
        let layouts = world.cells.stores.read_layouts()?;
        for &archetype in &self.linked {
            if layouts.rows(archetype)? > 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Follows the records of one application.
    fn keep(&mut self, world: &mut World, records: &[StructureRecord]) -> Result<(), EcsError> {
        let Some(keys) = SpatialKeys::of(world.types()) else {
            return Ok(());
        };
        if self.reserve_and_look(world, keys)? || !self.gather(world, records, keys)? {
            return Ok(());
        }
        self.forest.clear();
        self.loaded.clear();
        self.unlink.clear();
        let mut refused = 0_u64;
        {
            let table = world.resource::<HierarchyTable>()?;
            self.placing = table.placing;
            for &(ask, entity) in &self.asks {
                match ask {
                    Ask::Gone | Ask::Detach | Ask::Repair => {
                        if table.slot_of(entity).is_some() {
                            self.forest.load(entity, &table, &mut self.loaded);
                        }
                    }
                    Ask::Attach => {
                        self.forest.load(entity, &table, &mut self.loaded);
                        if let Some(link) =
                            read_row::<ParentLink>(&world.cells, keys.parent, entity)
                                .ok()
                                .flatten()
                            && world.contains(link.parent)
                        {
                            self.forest.load(link.parent, &table, &mut self.loaded);
                        }
                    }
                }
            }
        }
        // A node loaded whose entity is no longer live is gone, as if its record had come.
        for node in 0..self.forest.entity.len() {
            let Ok(node) = u32::try_from(node) else {
                break;
            };
            let live = self
                .forest
                .entity
                .get(index(node))
                .is_some_and(|&entity| world.contains(entity));
            if !live {
                self.forget(node);
            }
        }
        for at_ask in 0..self.asks.len() {
            let Some(&(ask, entity)) = self.asks.get(at_ask) else {
                break;
            };
            let Some(node) = self.forest.find(entity) else {
                continue;
            };
            match ask {
                Ask::Gone => self.forget(node),
                Ask::Detach => self.forest.cut(node),
                Ask::Repair => {}
                Ask::Attach if get_bool(&self.forest.gone, node) => {}
                Ask::Attach => {
                    if !self.attach(world, keys, node, entity) {
                        refused += 1;
                        self.forest.cut(node);
                        self.mark_unlink(node);
                    }
                }
            }
        }
        self.walk_trees();
        // The trees touched leave the table, and the new ones take their numbers, before the
        // links that name them are written.
        {
            let mut table = world.resource_mut::<HierarchyTable>()?;
            for &tree in &self.loaded {
                table.retire(tree);
            }
            self.numbers.clear();
            for _ in &self.trees {
                let number = table.take_tree_number();
                self.numbers.push(number);
            }
        }
        self.write(world, keys)?;
        // The places are read once every change of structure of the application is made.
        self.placed.clear();
        self.depths.clear();
        {
            let entities = world.cells.entities()?;
            for built in &self.built {
                let location = entities.locate(built.entity)?;
                self.placed.push(TreeNode {
                    entity: built.entity,
                    parent: built.parent,
                    end: built.end,
                    tree: NONE,
                    archetype: location.archetype,
                    row: location.row,
                });
                self.depths.push(built.depth);
            }
        }
        let mut table = world.resource_mut::<HierarchyTable>()?;
        let mut start = 0_usize;
        for (&end, &number) in self.trees.iter().zip(&self.numbers) {
            table.add_tree(
                number,
                self.placed.get(start..end).unwrap_or_default(),
                self.depths.get(start..end).unwrap_or_default(),
            );
            start = end;
        }
        table.links_refused = table.links_refused.saturating_add(refused);
        table.applications = table.applications.saturating_add(1);
        table.reserve_work();
        if refused > 0 {
            t3dd_journal::journal!(
                warn,
                "ecs",
                "spatial.link_refused: {} links to a parent were refused (a parent that is not live, the entity itself, one of its descendants, or a tree too deep) and taken off",
                refused
            );
        }
        Ok(())
    }

    /// Reads in `records` what touches the hierarchy, into `asks`; whether anything does. A
    /// record `Replace` of a `ParentLink` (docs/design/ecs.md amendment 27 point 11, written by
    /// `ecs-L7b`) is to be read as a link given, `Ask::Attach`, beside `Add`, once the world
    /// writes that sort of record: it does not yet.
    fn gather(
        &mut self,
        world: &World,
        records: &[StructureRecord],
        keys: SpatialKeys,
    ) -> Result<bool, EcsError> {
        self.asks.clear();
        let table = world.resource::<HierarchyTable>()?;
        for record in records {
            let entity = record.entity();
            let ask = match (record.kind(), record.key()) {
                (StructureKind::Create, _) => {
                    let has = world.contains(entity) && world.has(entity, keys.parent)?;
                    has.then_some(Ask::Attach)
                }
                (StructureKind::Add, Some(key)) if key == keys.parent => Some(Ask::Attach),
                (StructureKind::Remove, Some(key)) if key == keys.parent => Some(Ask::Detach),
                (StructureKind::Remove, Some(key))
                    if (key == keys.global || key == keys.links || key == keys.depth)
                        && table.slot_of(entity).is_some() =>
                {
                    Some(Ask::Repair)
                }
                (StructureKind::Destroy, _) if table.slot_of(entity).is_some() => Some(Ask::Gone),
                _ => None,
            };
            if let Some(ask) = ask {
                self.asks.push((ask, entity));
            }
        }
        Ok(!self.asks.is_empty())
    }

    /// The entity of `node` is gone: cut from its parent, its children cut from it, each the
    /// root of its subtree, their links to take off.
    fn forget(&mut self, node: u32) {
        if get_bool(&self.forest.gone, node) {
            return;
        }
        self.forest.cut(node);
        let mut child = get(&self.forest.first, node);
        while child != NONE {
            let next = get(&self.forest.next, child);
            self.forest.cut(child);
            self.mark_unlink(child);
            child = next;
        }
        if let Some(gone) = self.forest.gone.get_mut(index(node)) {
            *gone = true;
        }
    }

    /// Attaches `node` under the parent its link names, at the place asked for it; false when
    /// the link is refused: a parent that is not live, itself, one of its descendants, or a
    /// depth past what a node can say. An entity without a link any more has nothing to
    /// attach.
    fn attach(
        &mut self,
        world: &World,
        keys: SpatialKeys,
        node: u32,
        entity: EntityHandle,
    ) -> bool {
        // A link taken off later in the same application, or an entity gone since: nothing to
        // attach, and nothing refused.
        let Some(link) = read_row::<ParentLink>(&world.cells, keys.parent, entity)
            .ok()
            .flatten()
        else {
            return true;
        };
        let Some(parent) = self.forest.find(link.parent) else {
            return false;
        };
        if get_bool(&self.forest.gone, parent) || !world.contains(link.parent) {
            return false;
        }
        let asked = self
            .placing
            .filter(|&(placed, _)| placed == entity)
            .map(|(_, place)| place);
        if get(&self.forest.parent, node) == parent && asked.is_none() {
            return true;
        }
        let (cycle, depth) = self.forest.ancestry(parent, node);
        if cycle {
            return false;
        }
        let deepest = depth
            .saturating_add(1)
            .saturating_add(self.forest.height(node));
        if deepest > u32::from(u16::MAX) {
            return false;
        }
        let forest = &self.forest;
        let sibling = |other: EntityHandle| forest.find(other).unwrap_or(NONE);
        let place = match asked {
            None | Some(ChildPlace::Last) => Place::Last,
            Some(ChildPlace::First) => Place::First,
            Some(ChildPlace::Before(other)) => Place::Before(sibling(other)),
            Some(ChildPlace::After(other)) => Place::After(sibling(other)),
        };
        self.forest.cut(node);
        self.forest.tie_at(node, parent, place);
        // A child of a parent destroyed earlier in the application, attached again: its new
        // link stays.
        if let Some(flag) = self.forest.unlink.get_mut(index(node)) {
            *flag = false;
        }
        true
    }

    /// Marks that the link of `node` is to be taken off, once.
    fn mark_unlink(&mut self, node: u32) {
        if let Some(flag) = self.forest.unlink.get_mut(index(node))
            && !*flag
        {
            *flag = true;
            self.unlink.push(node);
        }
    }

    /// Walks each tree of the forest from its root, parents before children, into `built` and
    /// `trees`, the rank past the subtree of each node with it; the nodes alone, without a
    /// parent nor a child, into `leaving`.
    fn walk_trees(&mut self) {
        self.built.clear();
        self.trees.clear();
        self.leaving.clear();
        let forest = &self.forest;
        self.rank.clear();
        self.rank.resize(forest.entity.len(), NONE);
        let entity_of = |node: u32| forest.entity.get(index(node)).copied();
        for root in 0..forest.entity.len() {
            let Ok(root) = u32::try_from(root) else {
                break;
            };
            if get_bool(&forest.gone, root) || get(&forest.parent, root) != NONE {
                continue;
            }
            if get(&forest.first, root) == NONE {
                if let Some(entity) = entity_of(root) {
                    self.leaving.push(entity);
                }
                continue;
            }
            let start = self.built.len();
            let mut node = root;
            let mut depth = 0_u16;
            loop {
                let rank = u32::try_from(self.built.len().saturating_sub(start)).unwrap_or(NONE);
                set(&mut self.rank, node, rank);
                let (parent, siblings) = if node == root {
                    (NO_PARENT, (None, None))
                } else {
                    (
                        get(&self.rank, get(&forest.parent, node)),
                        (
                            entity_of(get(&forest.previous, node)),
                            entity_of(get(&forest.next, node)),
                        ),
                    )
                };
                self.built.push(Built {
                    entity: entity_of(node).unwrap_or(EntityHandle::DANGLING),
                    parent,
                    end: rank.saturating_add(1),
                    depth,
                    first_child: entity_of(get(&forest.first, node)),
                    siblings,
                });
                let child = get(&forest.first, node);
                if child != NONE {
                    node = child;
                    depth = depth.saturating_add(1);
                    continue;
                }
                let mut ended = false;
                loop {
                    // The subtree of `node` is done: its end is the rank of the next node.
                    let done =
                        u32::try_from(self.built.len().saturating_sub(start)).unwrap_or(NONE);
                    let node_at = start.saturating_add(index(get(&self.rank, node)));
                    if let Some(built) = self.built.get_mut(node_at) {
                        built.end = done;
                    }
                    if node == root {
                        ended = true;
                        break;
                    }
                    let next = get(&forest.next, node);
                    if next != NONE {
                        node = next;
                        break;
                    }
                    node = get(&forest.parent, node);
                    depth = depth.saturating_sub(1);
                }
                if ended {
                    break;
                }
            }
            self.trees.push(self.built.len());
        }
    }

    /// Writes what the trees built again ask of the world: the links taken off, the links of
    /// the hierarchy and the depths written or given, `GlobalPlacement` given where missing,
    /// the links and the depths taken from the entities that leave every tree.
    fn write(&mut self, world: &mut World, keys: SpatialKeys) -> Result<(), EcsError> {
        for &node in &self.unlink {
            if !get_bool(&self.forest.unlink, node) {
                continue;
            }
            let Some(&entity) = self.forest.entity.get(index(node)) else {
                continue;
            };
            if world.contains(entity) && world.has(entity, keys.parent)? {
                world.remove_now(entity, keys.parent)?;
            }
        }
        for &entity in &self.leaving {
            if !world.contains(entity) {
                continue;
            }
            if world.has(entity, keys.links)? {
                world.remove_now(entity, keys.links)?;
            }
            if world.has(entity, keys.depth)? {
                world.remove_now(entity, keys.depth)?;
            }
            // Alone now, its global placement is its own, or the neutral one for an entity
            // without a placement (amendment 29 point 4): written here, by the one
            // composition, since nothing of its inputs changed and the propagation would not
            // look at it.
            let local =
                read_row::<Placement>(&world.cells, keys.placement, entity)?.unwrap_or_default();
            let version = world.version;
            write_row(
                &world.cells,
                keys.global,
                entity,
                GlobalPlacement::of_root(&local),
                version,
            )?;
        }
        let mut start = 0_usize;
        for (tree_at, &end) in self.trees.iter().enumerate() {
            let number = self.numbers.get(tree_at).copied().unwrap_or(NONE);
            for at_built in start..end {
                let Some(&built) = self.built.get(at_built) else {
                    break;
                };
                if !world.contains(built.entity) {
                    continue;
                }
                if !world.has(built.entity, keys.global)? {
                    // Given with its value: its parent, written before it in the walk, composed
                    // with its own placement (amendment 29 point 4), since none of its inputs
                    // need have changed for the propagation to compute it.
                    let local = read_row::<Placement>(&world.cells, keys.placement, built.entity)?
                        .unwrap_or_default();
                    let parent = self
                        .built
                        .get(start.saturating_add(index(built.parent)))
                        .filter(|_| built.parent != NO_PARENT)
                        .map(|parent| {
                            read_row::<GlobalPlacement>(&world.cells, keys.global, parent.entity)
                        })
                        .transpose()?
                        .flatten();
                    let global = match parent {
                        Some(parent) => parent.then_local(&local),
                        None => GlobalPlacement::of_root(&local),
                    };
                    world.insert_now(built.entity, global)?;
                }
                let rank = u32::try_from(at_built.saturating_sub(start)).unwrap_or(NONE);
                let links = HierarchyLinks::new(built.first_child, built.siblings, number, rank);
                let version = world.version;
                if !write_row(&world.cells, keys.links, built.entity, links, version)? {
                    world.insert_now(built.entity, links)?;
                }
                let depth = HierarchyDepth::new(built.depth);
                match read_row::<HierarchyDepth>(&world.cells, keys.depth, built.entity)? {
                    Some(held) if held == depth => {}
                    Some(_) => {
                        // Another group: taken off and given again until the world changes a
                        // group at once (amendment 27 point 1).
                        world.remove_now(built.entity, keys.depth)?;
                        world.insert_now(built.entity, depth)?;
                    }
                    None => world.insert_now(built.entity, depth)?,
                }
            }
            start = end;
        }
        Ok(())
    }
}
