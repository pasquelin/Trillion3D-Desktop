//! The keeper of the table of the hierarchy: the observer of the structure the module
//! `spatial` registers with the world (docs/design/ecs.md §3.12, §14). At the end of each
//! application of changes of structure it reads the records that touch the hierarchy — an
//! entity created with a `ParentLink`, a link given or taken off, an entity of a tree
//! destroyed, a derived type of a tree taken off — and builds the trees they touch again, at a
//! cost in their size, once: never at each step.
//!
//! - **A link given** attaches the entity as the last child of its parent, in the order of the
//!   records: the order of the children is the order of their attachment.
//! - **A link refused**: a parent that is not live, the entity itself, or one of its own
//!   descendants (a cycle), or a tree deeper than its depth can say: the link is taken off,
//!   counted (`links_refused`) and said in the journal.
//! - **A parent destroyed** detaches its children: each becomes the root of its own subtree,
//!   its link taken off, its placement unchanged.
//! - **A tree built again**: the links of its entities (`HierarchyLinks`) written, given to
//!   those that have none, and `GlobalPlacement` given to those that have none, so that the
//!   propagation finds every node of a tree in the columns; an entity that leaves every tree
//!   loses its `HierarchyLinks`, and its global placement becomes its own placement at once
//!   (its placement did not change: the propagation would not look at it).
//!
//! It keeps no key of a type from one call to the next: the keys are read in the types of the
//! world at each call (docs/design/ecs.md amendment 24 point 10), so that a world whose types
//! are given new keys finds it right. What it changes in the world is not observed again.

use t3dd_collections::FastMap;

use crate::entity::EntityHandle;
use crate::entity::observer::{AppliedFrom, StructureKind, StructureObserver, StructureRecord};
use crate::entity::world::World;
use crate::registry::ComponentKey;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::spatial::placement::{GlobalPlacement, HierarchyLinks, ParentLink, Placement};
use crate::spatial::rows::{read_row, write_row};
use crate::spatial::table::{HierarchyTable, NO_PARENT, TreeNode};

/// Fixed (structure): no node of the work forest.
const NONE: u32 = u32::MAX;

/// The keys of the types of the module `spatial` in a build, read at each call.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpatialKeys {
    pub(crate) placement: ComponentKey,
    pub(crate) global: ComponentKey,
    pub(crate) parent: ComponentKey,
    pub(crate) links: ComponentKey,
}

impl SpatialKeys {
    /// The keys of `types`; `None` when the module `spatial` is not declared there.
    pub(crate) fn of(types: &FrozenTypes) -> Option<Self> {
        Some(Self {
            placement: types.key_of::<Placement>()?,
            global: types.key_of::<GlobalPlacement>()?,
            parent: types.key_of::<ParentLink>()?,
            links: types.key_of::<HierarchyLinks>()?,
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
        self.by_index.clear();
    }

    /// The node of `entity`, if loaded.
    fn find(&self, entity: EntityHandle) -> Option<u32> {
        let node = *self.by_index.get(&entity.raw().index())?;
        (self.entity.get(at(node))? == &entity).then_some(node)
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
        self.by_index.insert(entity.raw().index(), node);
        node
    }

    /// The node of `entity`: found, or loaded with its whole tree, or made alone. The trees
    /// loaded are added to `loaded`.
    fn load(&mut self, entity: EntityHandle, table: &HierarchyTable, loaded: &mut Vec<u32>) -> u32 {
        if let Some(node) = self.find(entity) {
            return node;
        }
        let Some((tree, _)) = table
            .node_of(entity)
            .and_then(|node| table.tree_of_node(node))
        else {
            return self.push(entity);
        };
        loaded.push(tree);
        let base = u32::try_from(self.entity.len()).unwrap_or(NONE);
        for node in table.segment(tree) {
            let made = self.push(node.entity);
            if node.parent != NO_PARENT {
                self.tie(made, base.saturating_add(node.parent));
            }
        }
        self.find(entity).unwrap_or(NONE)
    }

    /// Ties `node` as the last child of `parent`.
    fn tie(&mut self, node: u32, parent: u32) {
        let last = get(&self.last, parent);
        set(&mut self.parent, node, parent);
        set(&mut self.previous, node, last);
        set(&mut self.next, node, NONE);
        if last == NONE {
            set(&mut self.first, parent, node);
        } else {
            set(&mut self.next, last, node);
        }
        set(&mut self.last, parent, node);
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

/// The rank of a node of the forest as an index.
fn at(node: u32) -> usize {
    usize::try_from(node).unwrap_or(usize::MAX)
}

/// The link `node` of `links`; `NONE` past them.
fn get(links: &[u32], node: u32) -> u32 {
    links.get(at(node)).copied().unwrap_or(NONE)
}

/// Sets the link `node` of `links`.
fn set(links: &mut [u32], node: u32, value: u32) {
    if let Some(slot) = links.get_mut(at(node)) {
        *slot = value;
    }
}

/// One node of a tree built again: its place in the walk, and its links to write.
#[derive(Clone, Copy, Debug)]
struct Built {
    entity: EntityHandle,
    parent: u32,
    links: HierarchyLinks,
}

/// The observer that keeps the table of the hierarchy. Its lists keep their room from one
/// application to the next: an application that builds no tree bigger than before allocates
/// nothing.
#[derive(Debug, Default)]
pub(crate) struct HierarchyKeeper {
    asks: Vec<(Ask, EntityHandle)>,
    forest: Forest,
    loaded: Vec<u32>,
    /// The links to take off: refused, or of a child whose parent was destroyed.
    unlink: Vec<EntityHandle>,
    /// The nodes of the trees built again, tree after tree, and where each tree ends.
    built: Vec<Built>,
    trees: Vec<(usize, u16)>,
    /// The rank of each node of the forest in the walk of its tree.
    rank: Vec<u32>,
    /// The entities that leave every tree.
    leaving: Vec<EntityHandle>,
    /// The nodes of the trees built again with their places, to give the table.
    placed: Vec<TreeNode>,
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
    /// Follows the records of one application.
    fn keep(&mut self, world: &mut World, records: &[StructureRecord]) -> Result<(), EcsError> {
        let Some(keys) = SpatialKeys::of(world.types()) else {
            return Ok(());
        };
        if !self.gather(world, records, keys)? {
            return Ok(());
        }
        self.forest.clear();
        self.loaded.clear();
        self.unlink.clear();
        let mut refused = 0_u64;
        {
            let table = world.resource::<HierarchyTable>()?;
            for &(ask, entity) in &self.asks {
                match ask {
                    Ask::Gone | Ask::Detach | Ask::Repair => {
                        if table.node_of(entity).is_some() {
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
                .get(at(node))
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
                        self.unlink.push(entity);
                    }
                }
            }
        }
        self.walk_trees();
        self.write(world, keys)?;
        // The places are read once every change of structure of the application is made.
        self.placed.clear();
        {
            let entities = world.cells.entities()?;
            for built in &self.built {
                let location = entities.locate(built.entity)?;
                self.placed.push(TreeNode {
                    entity: built.entity,
                    parent: built.parent,
                    archetype: location.archetype,
                    row: location.row,
                });
            }
        }
        let version = world.version;
        let mut table = world.resource_mut::<HierarchyTable>()?;
        for &tree in &self.loaded {
            table.retire(tree);
        }
        let mut start = 0_usize;
        for &(end, depth) in &self.trees {
            table.add_tree(
                self.placed.get(start..end).unwrap_or_default(),
                depth,
                version,
            );
            start = end;
        }
        table.links_refused = table.links_refused.saturating_add(refused);
        table.compact_if_sparse();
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

    /// Reads in `records` what touches the hierarchy, into `asks`; whether anything does.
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
                    if (key == keys.global || key == keys.links)
                        && table.node_of(entity).is_some() =>
                {
                    Some(Ask::Repair)
                }
                (StructureKind::Destroy, _) if table.node_of(entity).is_some() => Some(Ask::Gone),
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
            if let Some(&entity) = self.forest.entity.get(at(child)) {
                self.unlink.push(entity);
            }
            child = next;
        }
        if let Some(gone) = self.forest.gone.get_mut(at(node)) {
            *gone = true;
        }
    }

    /// Attaches `node` under the parent its link names; false when the link is refused: a
    /// parent that is not live, itself, one of its descendants, or a depth past what a node
    /// can say. An entity without a link any more has nothing to attach.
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
        if get(&self.forest.parent, node) == parent {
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
        self.forest.cut(node);
        self.forest.tie(node, parent);
        // A child of a parent destroyed earlier in the application, attached again: its new
        // link stays.
        self.unlink.retain(|&kept| kept != entity);
        true
    }

    /// Walks each tree of the forest from its root, parents before children, into `built` and
    /// `trees`; the nodes alone, without a parent nor a child, into `leaving`.
    fn walk_trees(&mut self) {
        self.built.clear();
        self.trees.clear();
        self.leaving.clear();
        let forest = &self.forest;
        self.rank.clear();
        self.rank.resize(forest.entity.len(), NONE);
        for root in 0..forest.entity.len() {
            let Ok(root) = u32::try_from(root) else {
                break;
            };
            if get_bool(&forest.gone, root) || get(&forest.parent, root) != NONE {
                continue;
            }
            if get(&forest.first, root) == NONE {
                if let Some(&entity) = forest.entity.get(at(root)) {
                    self.leaving.push(entity);
                }
                continue;
            }
            let start = self.built.len();
            let mut deepest = 0_u16;
            let mut node = root;
            let mut depth = 0_u16;
            loop {
                let rank = u32::try_from(self.built.len().saturating_sub(start)).unwrap_or(NONE);
                set(&mut self.rank, node, rank);
                let up = get(&forest.parent, node);
                let entity_of = |node: u32| forest.entity.get(at(node)).copied();
                self.built.push(Built {
                    entity: entity_of(node).unwrap_or(EntityHandle::DANGLING),
                    parent: if node == root {
                        NO_PARENT
                    } else {
                        get(&self.rank, up)
                    },
                    links: HierarchyLinks {
                        first_child: entity_of(get(&forest.first, node)),
                        next_sibling: if node == root {
                            None
                        } else {
                            entity_of(get(&forest.next, node))
                        },
                        previous_sibling: if node == root {
                            None
                        } else {
                            entity_of(get(&forest.previous, node))
                        },
                        depth,
                    },
                });
                deepest = deepest.max(depth);
                let child = get(&forest.first, node);
                if child != NONE {
                    node = child;
                    depth = depth.saturating_add(1);
                    continue;
                }
                let mut ended = false;
                loop {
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
            self.trees.push((self.built.len(), deepest));
        }
    }

    /// Writes what the trees built again ask of the world: the links taken off, the links of
    /// the hierarchy written or given, `GlobalPlacement` given where missing, the links of the
    /// hierarchy taken from the entities that leave every tree.
    fn write(&mut self, world: &mut World, keys: SpatialKeys) -> Result<(), EcsError> {
        for &entity in &self.unlink {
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
            // Alone now, its global placement is its own: written here, by the one
            // composition, since its placement did not change and the propagation would not
            // look at it.
            if let Some(local) = read_row::<Placement>(&world.cells, keys.placement, entity)? {
                let version = world.version;
                write_row(
                    &world.cells,
                    keys.global,
                    entity,
                    GlobalPlacement::of_root(&local),
                    version,
                )?;
            }
        }
        for at_built in 0..self.built.len() {
            let Some(&built) = self.built.get(at_built) else {
                break;
            };
            if !world.contains(built.entity) {
                continue;
            }
            if !world.has(built.entity, keys.global)? {
                world.insert_now(built.entity, GlobalPlacement::default())?;
            }
            let version = world.version;
            if !write_row(&world.cells, keys.links, built.entity, built.links, version)? {
                world.insert_now(built.entity, built.links)?;
            }
        }
        Ok(())
    }
}

/// The flag `node` of `flags`.
fn get_bool(flags: &[bool], node: u32) -> bool {
    flags.get(at(node)).copied().unwrap_or(false)
}
