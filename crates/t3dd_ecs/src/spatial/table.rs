//! The table of the hierarchy in the order of the walk (docs/design/ecs.md §3.12): per tree (a
//! root and its descendants), one contiguous segment of nodes `{ entity, rank of the parent in
//! the segment, archetype, row }`, parents before children and the children of a node in the
//! order of their attachment. Kept by the observer of the structure at the points of
//! application (`keeper`), read by the propagation: a resource of the world.
//!
//! The archetype and the row of a node are where the entity was when its tree was last built:
//! the propagation checks them against the entity of that row, one read, and finds the entity
//! by the table of the entities when it moved since (a change of structure elsewhere in its
//! archetype); it is never wrong, only slower until the tree is built again.

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_alloc::MemoryAccount;
use t3dd_collections::FastMap;

use crate::entity::EntityHandle;
use crate::registry::ArchetypeId;
use crate::resource::{Resource, ResourceDecl};
use crate::settings::SpatialRules;
use crate::storage::Row;

/// Fixed (structure): the rank of the parent of the root of a segment, which has none.
pub(crate) const NO_PARENT: u32 = u32::MAX;

/// The name of the memory account of the table of the hierarchy (docs/design/ecs.md §6.2).
pub const HIERARCHY_ACCOUNT: &str = "ecs.hierarchy";

/// One node of a tree, in the order of the walk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TreeNode {
    /// The entity.
    pub(crate) entity: EntityHandle,
    /// The rank of its parent in the segment; `NO_PARENT` for the root.
    pub(crate) parent: u32,
    /// Its archetype when the tree was last built.
    pub(crate) archetype: ArchetypeId,
    /// Its row in that archetype then.
    pub(crate) row: Row,
}

/// One tree: its segment of nodes and when it was last built.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Tree {
    /// The first node of its segment.
    pub(crate) start: u32,
    /// The nodes of its segment; 0 for a tree retired, whose number waits to be taken again.
    pub(crate) len: u32,
    /// The version of the world it was last built at: the propagation computes it again
    /// whole when that is after its last run.
    pub(crate) built_at: u64,
    /// The depth of its deepest node.
    pub(crate) depth: u16,
}

impl Tree {
    /// The range of its segment in the nodes of the table.
    pub(crate) fn range(&self) -> core::ops::Range<usize> {
        let start = usize::try_from(self.start).unwrap_or(usize::MAX);
        start..start.saturating_add(usize::try_from(self.len).unwrap_or(usize::MAX))
    }
}

/// The cost of one node by each form of the propagation, calibrated at start on the machine
/// where the world runs (`calibrate_propagation`), in nanoseconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PropagationCosts {
    /// A node by dirty trees: a linear read of the table, a read of `Placement` and a write
    /// of `GlobalPlacement` at random, the parent read in the work table.
    pub dirty_trees_ns: f64,
    /// A node by levels: a linear read and write of the columns, one read of the parent.
    pub levels_ns: f64,
}

/// What the propagation and the table counted since the world was made: what a step pays,
/// read as numbers (`World::hierarchy_status`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HierarchyStatus {
    /// The trees of the table.
    pub trees: u32,
    /// The nodes of the trees: the entities attached, and the roots that have a child.
    pub nodes: u32,
    /// The runs of the propagation that found something to compute.
    pub runs: u64,
    /// Those of them that went by dirty trees.
    pub dirty_tree_runs: u64,
    /// Those of them that went by levels.
    pub level_runs: u64,
    /// The nodes of trees computed.
    pub nodes_computed: u64,
    /// The entities without a parent nor a child computed.
    pub lone_computed: u64,
    /// The rows of `GlobalPlacement` written: those whose value changed.
    pub rows_written: u64,
    /// The links to a parent refused: a cycle, an entity that is not live, or itself.
    pub links_refused: u64,
    /// The rows of `ParentLink` written in place, without a change of structure: the link
    /// keeps the parent the table knows; a change of parent is made by taking the link off and
    /// giving it again (`World::set_parent_now`).
    pub links_written_in_place: u64,
}

/// The counters of the propagation: written by its one task while the table is read in shared
/// mode, so atomics, without a lock, and never a write of the resource (which would wake the
/// propagation itself again).
#[derive(Debug, Default)]
pub(crate) struct PropagationCounters {
    /// The runs that found something to compute.
    pub(crate) runs: AtomicU64,
    /// Those that went by dirty trees.
    pub(crate) dirty_tree_runs: AtomicU64,
    /// Those that went by levels.
    pub(crate) level_runs: AtomicU64,
    /// The nodes of trees computed.
    pub(crate) nodes_computed: AtomicU64,
    /// The entities alone computed.
    pub(crate) lone_computed: AtomicU64,
    /// The rows of `GlobalPlacement` written.
    pub(crate) rows_written: AtomicU64,
    /// The rows of `ParentLink` found written in place.
    pub(crate) links_written_in_place: AtomicU64,
}

impl PropagationCounters {
    /// Adds `count` to `counter`.
    pub(crate) fn add(counter: &AtomicU64, count: u64) {
        if count > 0 {
            counter.fetch_add(count, Ordering::Relaxed);
        }
    }
}

/// The table of the hierarchy of a world: a resource of the module `spatial`, placed by
/// `World::keep_hierarchy` with the observer that keeps it.
#[derive(Debug)]
pub struct HierarchyTable {
    /// The segments of the trees, back to back; the segments of trees retired wait for the
    /// next compaction.
    pub(crate) nodes: Vec<TreeNode>,
    /// The tree of each node of `nodes`.
    pub(crate) node_tree: Vec<u32>,
    /// The trees, by number; a retired one has no node.
    pub(crate) trees: Vec<Tree>,
    /// The numbers of the trees retired, to take again.
    free_trees: Vec<u32>,
    /// The node of each entity of a tree, by the index of the entity.
    slots: FastMap<u32, u32>,
    /// The nodes of `nodes` that belong to no tree any more.
    garbage: usize,
    /// The nodes of the live trees.
    live_nodes: usize,
    /// The live trees.
    live_trees: usize,
    /// The latest version a tree was built at.
    pub(crate) built_at: u64,
    /// The costs of a node by each form, once calibrated; until then, the propagation goes by
    /// dirty trees, which computes only what changed.
    pub(crate) costs: Option<PropagationCosts>,
    /// The rules of `ecs.spatial.*` the propagation reads, applied by
    /// `World::apply_spatial_rules`.
    pub(crate) rules: SpatialRules,
    /// The links to a parent refused.
    pub(crate) links_refused: u64,
    /// What the propagation counted.
    pub(crate) counters: PropagationCounters,
    /// The account of the memory of the table.
    account: MemoryAccount,
    /// The bytes the account holds for the table now.
    counted: usize,
}

/// The description of `HierarchyTable`: an opaque value.
static HIERARCHY_TABLE_DESC: t3dd_reflect::TypeDesc = t3dd_reflect::TypeDesc::opaque(
    "spatial.hierarchy_table",
    t3dd_reflect::ValueKind::Composite,
    None,
);

impl Resource for HierarchyTable {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&HIERARCHY_TABLE_DESC);
}

impl HierarchyTable {
    /// An empty table, its memory counted in `account`.
    pub(crate) fn new(account: MemoryAccount) -> Self {
        Self {
            nodes: Vec::new(),
            node_tree: Vec::new(),
            trees: Vec::new(),
            free_trees: Vec::new(),
            slots: FastMap::default(),
            garbage: 0,
            live_nodes: 0,
            live_trees: 0,
            built_at: 0,
            costs: None,
            rules: SpatialRules::default(),
            links_refused: 0,
            counters: PropagationCounters::default(),
            account,
            counted: 0,
        }
    }

    /// The node of `entity`, if it is in a tree: its rank in `nodes`.
    pub(crate) fn node_of(&self, entity: EntityHandle) -> Option<usize> {
        let node = *self.slots.get(&entity.raw().index())?;
        let at = usize::try_from(node).ok()?;
        (self.nodes.get(at)?.entity == entity).then_some(at)
    }

    /// The tree of the node `node` and its rank in the segment.
    pub(crate) fn tree_of_node(&self, node: usize) -> Option<(u32, u32)> {
        let tree = *self.node_tree.get(node)?;
        let start = self.trees.get(usize::try_from(tree).ok()?)?.start;
        let rank = u32::try_from(node).ok()?.checked_sub(start)?;
        Some((tree, rank))
    }

    /// The segment of the tree `tree`.
    pub(crate) fn segment(&self, tree: u32) -> &[TreeNode] {
        usize::try_from(tree)
            .ok()
            .and_then(|tree| self.trees.get(tree))
            .and_then(|tree| self.nodes.get(tree.range()))
            .unwrap_or_default()
    }

    /// Retires the tree `tree`: its entities leave the table, its number waits to be taken
    /// again, its segment to be compacted.
    pub(crate) fn retire(&mut self, tree: u32) {
        let Some(slot) = usize::try_from(tree)
            .ok()
            .and_then(|at| self.trees.get_mut(at))
        else {
            return;
        };
        if slot.len == 0 {
            return;
        }
        let range = slot.range();
        slot.len = 0;
        for (rank, node) in self
            .nodes
            .get(range.clone())
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let index = node.entity.raw().index();
            let at = u32::try_from(range.start.saturating_add(rank)).unwrap_or(u32::MAX);
            if self.slots.get(&index) == Some(&at) {
                self.slots.remove(&index);
            }
        }
        self.garbage = self.garbage.saturating_add(range.len());
        self.live_nodes = self.live_nodes.saturating_sub(range.len());
        self.live_trees = self.live_trees.saturating_sub(1);
        self.free_trees.push(tree);
    }

    /// Adds a tree of the segment `segment`, built at `version`, `depth` deep.
    pub(crate) fn add_tree(&mut self, segment: &[TreeNode], depth: u16, version: u64) {
        let (Ok(start), Ok(len)) = (
            u32::try_from(self.nodes.len()),
            u32::try_from(segment.len()),
        ) else {
            return;
        };
        let tree = Tree {
            start,
            len,
            built_at: version,
            depth,
        };
        let number = match self.free_trees.pop() {
            Some(number) => {
                if let Some(slot) = usize::try_from(number)
                    .ok()
                    .and_then(|at| self.trees.get_mut(at))
                {
                    *slot = tree;
                }
                number
            }
            None => {
                let Ok(number) = u32::try_from(self.trees.len()) else {
                    return;
                };
                self.trees.push(tree);
                number
            }
        };
        for (rank, node) in segment.iter().enumerate() {
            let at = start.saturating_add(u32::try_from(rank).unwrap_or(u32::MAX));
            self.slots.insert(node.entity.raw().index(), at);
        }
        self.nodes.extend_from_slice(segment);
        self.node_tree
            .extend(core::iter::repeat_n(number, segment.len()));
        self.live_nodes = self.live_nodes.saturating_add(segment.len());
        self.live_trees = self.live_trees.saturating_add(1);
        self.built_at = self.built_at.max(version);
    }

    /// Compacts the segments when the nodes of retired trees outnumber those of the live
    /// ones: the live segments slide down in their order, without allocation.
    pub(crate) fn compact_if_sparse(&mut self) {
        if self.garbage <= self.live_nodes {
            self.recount();
            return;
        }
        // One walk in the order of the nodes: a node is kept when it lies in the segment of its
        // live tree (a number taken again marks the nodes of the retired tree as garbage, out
        // of the new segment), and slides down; the segments keep their order.
        let mut to = 0_usize;
        for from in 0..self.nodes.len() {
            let tree = self.node_tree.get(from).copied().unwrap_or(u32::MAX);
            let kept = usize::try_from(tree)
                .ok()
                .and_then(|tree| self.trees.get(tree))
                .is_some_and(|tree| tree.len > 0 && tree.range().contains(&from));
            if !kept {
                continue;
            }
            if from != to {
                self.nodes.swap(from, to);
                self.node_tree.swap(from, to);
            }
            to = to.saturating_add(1);
        }
        self.nodes.truncate(to);
        self.node_tree.truncate(to);
        // Each segment starts where the first of its nodes now is; the slots follow.
        let mut previous = None;
        for (at, (&tree, node)) in self.node_tree.iter().zip(&self.nodes).enumerate() {
            let Ok(node_at) = u32::try_from(at) else {
                break;
            };
            if previous != Some(tree)
                && let Some(slot) = usize::try_from(tree)
                    .ok()
                    .and_then(|tree| self.trees.get_mut(tree))
            {
                slot.start = node_at;
            }
            previous = Some(tree);
            self.slots.insert(node.entity.raw().index(), node_at);
        }
        self.garbage = 0;
        self.recount();
    }

    /// Brings the memory account up to the room of the table.
    fn recount(&mut self) {
        let room = self
            .nodes
            .capacity()
            .saturating_mul(size_of::<TreeNode>())
            .saturating_add(self.node_tree.capacity().saturating_mul(size_of::<u32>()))
            .saturating_add(self.trees.capacity().saturating_mul(size_of::<Tree>()));
        if room == self.counted {
            return;
        }
        if self.counted > 0 {
            self.account.block_given_back(self.counted);
        }
        if room > 0 {
            self.account.block_taken(room);
        }
        self.counted = room;
    }

    /// The live trees, by number.
    pub(crate) fn live_trees(&self) -> impl Iterator<Item = (u32, &Tree)> {
        self.trees.iter().enumerate().filter_map(|(number, tree)| {
            (tree.len > 0)
                .then(|| u32::try_from(number).ok().map(|number| (number, tree)))
                .flatten()
        })
    }

    /// The nodes of the live trees.
    pub(crate) fn node_count(&self) -> usize {
        self.live_nodes
    }

    /// The depth of the deepest node of the live trees.
    pub(crate) fn depth(&self) -> u16 {
        self.live_trees()
            .map(|(_, tree)| tree.depth)
            .max()
            .unwrap_or(0)
    }

    /// What the table and the propagation counted.
    pub(crate) fn status(&self) -> HierarchyStatus {
        let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        let counters = &self.counters;
        HierarchyStatus {
            trees: u32::try_from(self.live_trees).unwrap_or(u32::MAX),
            nodes: u32::try_from(self.live_nodes).unwrap_or(u32::MAX),
            runs: read(&counters.runs),
            dirty_tree_runs: read(&counters.dirty_tree_runs),
            level_runs: read(&counters.level_runs),
            nodes_computed: read(&counters.nodes_computed),
            lone_computed: read(&counters.lone_computed),
            rows_written: read(&counters.rows_written),
            links_refused: self.links_refused,
            links_written_in_place: read(&counters.links_written_in_place),
        }
    }
}

impl Drop for HierarchyTable {
    /// The memory of the table goes back to the account with it.
    fn drop(&mut self) {
        if self.counted > 0 {
            self.account.block_given_back(self.counted);
        }
    }
}
