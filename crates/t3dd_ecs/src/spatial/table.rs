//! The table of the hierarchy in the order of the walk (docs/design/ecs.md §3.12, amendment 27
//! point 5): per tree (a root and its descendants), one contiguous segment of nodes
//! `{ entity, rank of the parent, rank past its subtree, tree, archetype, row }`, parents
//! before children and the children of a node in the order of their attachment. The segments
//! live in blocks, as the columns do: a block holds whole segments, a tree bigger than a block
//! has its own, the table grows by a block and never copies itself whole, a block is compacted
//! when its dead nodes outnumber its live ones. Kept by the keeper of the structure, read by the
//! propagation: a resource of the world.
//!
//! A node is found by its tree and its rank, which its row of `HierarchyLinks` holds: no hash
//! table on the way of a step. The keeper alone keeps the tree and the rank of each entity by
//! its index, to find the trees of the entities destroyed.
//!
//! The archetype and the row of a node are where the entity was when its tree was last built:
//! the propagation checks them against the entity of that row, one read, and finds the entity
//! by the table of the entities when it moved since; it is never wrong, only slower until the
//! tree is built again (amendment 27 point 12: `ecs-L7c` follows the moves).

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::MemoryAccount;
use t3dd_collections::FastMap;

use crate::entity::EntityHandle;
use crate::registry::ArchetypeId;
use crate::resource::{Resource, ResourceDecl};
use crate::settings::SpatialRules;
use crate::spatial::placement::ParentFrame;
use crate::spatial::propagate::{DirtyNodes, HeldRoom, StepWork};
use crate::storage::Row;

/// Fixed (structure): the rank of the parent of the root of a segment, which has none.
pub(crate) const NO_PARENT: u32 = u32::MAX;

/// Fixed (structure): the dead nodes per live node of a block past which the block is
/// compacted: at one for one, a compaction moves at most as many nodes as died since the last,
/// so its cost stays amortised, as the growth of a vector by doubling.
const DEAD_PER_LIVE: usize = 1;

/// The name of the memory account of the table of the hierarchy (docs/design/ecs.md §6.2).
pub const HIERARCHY_ACCOUNT: &str = "ecs.hierarchy";

/// One node of a tree, in the order of the walk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TreeNode {
    /// The entity.
    pub(crate) entity: EntityHandle,
    /// The rank of its parent in the segment; `NO_PARENT` for the root.
    pub(crate) parent: u32,
    /// The rank past its subtree: its subtree is the ranks from its own to this one.
    pub(crate) end: u32,
    /// The number of its tree.
    pub(crate) tree: u32,
    /// Its archetype when the tree was last built.
    pub(crate) archetype: ArchetypeId,
    /// Its row in that archetype then.
    pub(crate) row: Row,
}

/// One tree: its segment of nodes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Tree {
    /// The block of its segment.
    pub(crate) block: u32,
    /// The first node of its segment in the block.
    pub(crate) start: u32,
    /// The nodes of its segment; 0 for a tree retired, whose number waits to be taken again.
    pub(crate) len: u32,
}

/// A block of the table: whole segments, its room fixed when it is made.
#[derive(Debug)]
pub(crate) struct TableBlock {
    /// The nodes of its segments, back to back; those of retired trees wait to be compacted.
    pub(crate) nodes: Vec<TreeNode>,
    /// Its room, in nodes, fixed when it is made: its nodes never pass it, so never move.
    room: usize,
    /// The bit of its first node in the set of the dirty nodes of the propagation: the room
    /// of the blocks before it.
    pub(crate) first_bit: usize,
    /// Its nodes of retired trees.
    dead: usize,
}

impl TableBlock {
    /// The room of the block, in nodes.
    pub(crate) fn room(&self) -> usize {
        self.room
    }
}

/// The cost of one node by each form of the propagation, calibrated on the machine where the
/// world runs (`calibrate_propagation`), with what the choice needs of the scheduler.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PropagationCosts {
    /// A node in series, by dirty subtrees, in nanoseconds.
    pub dirty_trees_ns: f64,
    /// A node by depths, in nanoseconds.
    pub levels_ns: f64,
    /// The frame workers the passes by depths are shared among.
    pub workers: u32,
    /// The cost of waking the workers for one pass, in nanoseconds: the wake the scheduler
    /// calibrates (docs/design/ordonnanceur.md §3.9).
    pub wake_ns: f64,
}

/// What the propagation and the table counted since the world was made: what a step pays,
/// read as numbers (`World::hierarchy_status`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HierarchyStatus {
    /// The trees of the table.
    pub trees: u32,
    /// The nodes of the trees: the entities attached, and the roots that have a child.
    pub nodes: u32,
    /// The depth of the deepest node.
    pub depth: u16,
    /// The blocks of the table.
    pub blocks: u32,
    /// The applications of changes of structure the keeper built trees again for.
    pub applications: u64,
    /// The runs of the propagation that found something to compute.
    pub runs: u64,
    /// Those of them whose trees went in series.
    pub dirty_tree_runs: u64,
    /// Those of them whose trees went by depths.
    pub level_runs: u64,
    /// The nodes of trees computed.
    pub nodes_computed: u64,
    /// The entities without a parent nor a child computed.
    pub lone_computed: u64,
    /// The rows of `GlobalPlacement` written: those whose value changed.
    pub rows_written: u64,
    /// The rows the plans found changed while they marked the dirty subtrees.
    pub rows_marked: u64,
    /// The passes by depths planned: those the form is written for, which one block plays one
    /// after the other in a system of one pass.
    pub depth_passes: u64,
    /// The parents the form by depths found in the table of the entities: one per run of
    /// siblings, never one per sibling.
    pub parents_located: u64,
    /// The links to a parent refused: a cycle, an entity that is not live, or itself.
    pub links_refused: u64,
}

/// The counters of the propagation: written once per task while the table is read in shared
/// mode, so atomics, without a lock, and never a write of the resource (which would wake the
/// propagation itself again).
#[derive(Debug, Default)]
pub(crate) struct PropagationCounters {
    /// The runs that found something to compute.
    pub(crate) runs: AtomicU64,
    /// Those whose trees went in series.
    pub(crate) dirty_tree_runs: AtomicU64,
    /// Those whose trees went by depths.
    pub(crate) level_runs: AtomicU64,
    /// The nodes of trees computed.
    pub(crate) nodes_computed: AtomicU64,
    /// The entities alone computed.
    pub(crate) lone_computed: AtomicU64,
    /// The rows of `GlobalPlacement` written.
    pub(crate) rows_written: AtomicU64,
    /// The rows the plans found changed.
    pub(crate) rows_marked: AtomicU64,
    /// The passes by depths planned.
    pub(crate) depth_passes: AtomicU64,
    /// The parents the form by depths found in the table of the entities.
    pub(crate) parents_located: AtomicU64,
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
    /// The blocks of the segments.
    pub(crate) blocks: Vec<TableBlock>,
    /// The trees, by number; a retired one has no node.
    pub(crate) trees: Vec<Tree>,
    /// The numbers of the trees retired, to take again.
    free_trees: Vec<u32>,
    /// The tree and the rank of each entity of a tree, by the index of the entity: the keeper's
    /// alone, to find the tree of an entity destroyed; never read in a step.
    slots: FastMap<u32, (u32, u32)>,
    /// The nodes a block holds when its trees are small: `ecs.chunk.target_bytes` over the
    /// bytes of a node.
    nodes_per_block: usize,
    /// The room of all the blocks, in nodes: the bits of the set of the dirty nodes.
    bits: usize,
    /// The nodes of the live trees, by depth.
    depth_counts: Vec<u32>,
    /// The nodes of the live trees.
    live_nodes: usize,
    /// The live trees.
    live_trees: usize,
    /// The nodes of the biggest live tree.
    biggest: usize,
    /// The costs of a node by each form, once calibrated; until then, the propagation goes in
    /// series, which computes only what changed.
    pub(crate) costs: Option<PropagationCosts>,
    /// The rules of `ecs.spatial.*` the propagation reads, applied by
    /// `World::apply_spatial_rules`.
    pub(crate) rules: SpatialRules,
    /// The place among its siblings asked for the next attachment of an entity
    /// (`World::set_parent_now`).
    pub(crate) placing: Option<(EntityHandle, crate::spatial::links::ChildPlace)>,
    /// The links to a parent refused.
    pub(crate) links_refused: u64,
    /// The applications the keeper built trees again for.
    pub(crate) applications: u64,
    /// What the propagation counted.
    pub(crate) counters: PropagationCounters,
    /// The decision of the step: written by the plan of the propagation, read by its tasks.
    pub(crate) step: AtomicRefCell<StepWork>,
    /// The global placements of the subtree the task in series computes, with their depths.
    pub(crate) segment: AtomicRefCell<Vec<(Option<ParentFrame>, u16)>>,
    /// The room of the chunks the task in series keeps, one per depth.
    pub(crate) held: HeldRoom,
    /// The depths of the nodes of a segment, while a tree is retired.
    depths: Vec<u16>,
    /// The account of the memory of the table.
    account: MemoryAccount,
    /// The bytes the account holds for the table now.
    counted: AtomicUsize,
    /// The first block that may have room past its nodes: those before it are full.
    first_room: usize,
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
    /// An empty table, its blocks of `block_bytes` bytes, its memory counted in `account`.
    pub(crate) fn new(block_bytes: usize, account: MemoryAccount) -> Self {
        Self {
            blocks: Vec::new(),
            trees: Vec::new(),
            free_trees: Vec::new(),
            slots: FastMap::default(),
            nodes_per_block: block_bytes / size_of::<TreeNode>(),
            bits: 0,
            depth_counts: Vec::new(),
            live_nodes: 0,
            live_trees: 0,
            biggest: 0,
            costs: None,
            rules: SpatialRules::default(),
            placing: None,
            links_refused: 0,
            applications: 0,
            counters: PropagationCounters::default(),
            step: AtomicRefCell::new(StepWork::default()),
            segment: AtomicRefCell::new(Vec::new()),
            held: HeldRoom::default(),
            depths: Vec::new(),
            account,
            counted: AtomicUsize::new(0),
            first_room: 0,
        }
    }

    /// The tree and the rank of `entity`, if it is in a tree: the keeper's lookup.
    pub(crate) fn slot_of(&self, entity: EntityHandle) -> Option<(u32, u32)> {
        let &(tree, rank) = self.slots.get(&entity.raw().index())?;
        (self.node(tree, rank)?.entity == entity).then_some((tree, rank))
    }

    /// The tree `tree`.
    pub(crate) fn tree(&self, tree: u32) -> Option<&Tree> {
        self.trees.get(index(tree))
    }

    /// The segment of the tree `tree`.
    pub(crate) fn segment(&self, tree: u32) -> &[TreeNode] {
        self.tree(tree)
            .filter(|tree| tree.len > 0)
            .and_then(|tree| {
                let start = index(tree.start);
                self.blocks
                    .get(index(tree.block))?
                    .nodes
                    .get(start..start.saturating_add(index(tree.len)))
            })
            .unwrap_or_default()
    }

    /// The node of rank `rank` of the tree `tree`.
    pub(crate) fn node(&self, tree: u32, rank: u32) -> Option<&TreeNode> {
        self.segment(tree).get(index(rank))
    }

    /// The bit of the node of rank `rank` of the tree `tree` in the set of the dirty nodes.
    pub(crate) fn bit_of(&self, tree: u32, rank: u32) -> Option<usize> {
        let tree = self
            .tree(tree)
            .filter(|tree| tree.len > 0 && rank < tree.len)?;
        let block = self.blocks.get(index(tree.block))?;
        Some(
            block
                .first_bit
                .saturating_add(index(tree.start))
                .saturating_add(index(rank)),
        )
    }

    /// Retires the tree `tree`: its entities leave the table, its number waits to be taken
    /// again, its block is compacted when its dead nodes outnumber its live ones.
    pub(crate) fn retire(&mut self, tree: u32) {
        let Some(&found) = self.tree(tree) else {
            return;
        };
        if found.len == 0 {
            return;
        }
        let segment_len = index(found.len);
        self.depths.clear();
        let Self {
            blocks,
            slots,
            depths,
            depth_counts,
            ..
        } = self;
        let start = index(found.start);
        let segment = blocks
            .get(index(found.block))
            .and_then(|block| block.nodes.get(start..start.saturating_add(segment_len)))
            .unwrap_or_default();
        for (rank, node) in segment.iter().enumerate() {
            let depth = match depths.get(index(node.parent)) {
                Some(&parent) if node.parent != NO_PARENT => parent.saturating_add(1),
                _ => 0,
            };
            depths.push(depth);
            if let Some(count) = depth_counts.get_mut(usize::from(depth)) {
                *count = count.saturating_sub(1);
            }
            let index_of_entity = node.entity.raw().index();
            let at = u32::try_from(rank).unwrap_or(u32::MAX);
            if slots.get(&index_of_entity) == Some(&(tree, at)) {
                slots.remove(&index_of_entity);
            }
        }
        if let Some(slot) = self.trees.get_mut(index(tree)) {
            slot.len = 0;
        }
        self.live_nodes = self.live_nodes.saturating_sub(segment_len);
        self.live_trees = self.live_trees.saturating_sub(1);
        self.free_trees.push(tree);
        if let Some(block) = self.blocks.get_mut(index(found.block)) {
            block.dead = block.dead.saturating_add(segment_len);
        }
        self.compact_if_sparse(found.block);
    }

    /// A number for a new tree: one retired, or a new one.
    pub(crate) fn take_tree_number(&mut self) -> u32 {
        if let Some(number) = self.free_trees.pop() {
            return number;
        }
        let number = u32::try_from(self.trees.len()).unwrap_or(u32::MAX);
        self.trees.push(Tree {
            block: 0,
            start: 0,
            len: 0,
        });
        number
    }

    /// Places the tree of number `number` (taken by `take_tree_number`), of the segment
    /// `segment` whose nodes have the depths `depths`.
    pub(crate) fn add_tree(&mut self, number: u32, segment: &[TreeNode], depths: &[u16]) {
        let len = segment.len();
        let block = self.block_for(len);
        let Some(target) = self.blocks.get_mut(block) else {
            return;
        };
        let start = target.nodes.len();
        target.nodes.extend_from_slice(segment);
        for node in target.nodes.iter_mut().skip(start) {
            node.tree = number;
        }
        for (rank, node) in segment.iter().enumerate() {
            let rank = u32::try_from(rank).unwrap_or(u32::MAX);
            self.slots.insert(node.entity.raw().index(), (number, rank));
        }
        for &depth in depths {
            let depth = usize::from(depth);
            if self.depth_counts.len() <= depth {
                self.depth_counts.resize(depth.saturating_add(1), 0);
            }
            if let Some(count) = self.depth_counts.get_mut(depth) {
                *count = count.saturating_add(1);
            }
        }
        if let Some(slot) = self.trees.get_mut(index(number)) {
            *slot = Tree {
                block: u32::try_from(block).unwrap_or(u32::MAX),
                start: u32::try_from(start).unwrap_or(u32::MAX),
                len: u32::try_from(len).unwrap_or(u32::MAX),
            };
        }
        self.live_nodes = self.live_nodes.saturating_add(len);
        self.live_trees = self.live_trees.saturating_add(1);
        self.biggest = self.biggest.max(len);
    }

    /// The block a segment of `len` nodes goes in: the first one with the room past its
    /// nodes (a block compacted is filled again), else a new one, of the room of a block, or,
    /// for a segment bigger than a block, of the power of two above it: a tree that grows node
    /// by node takes a new block only when it doubles, and the blocks it leaves take the trees
    /// that come after. Out of a step: a walk of the blocks.
    fn block_for(&mut self, len: usize) -> usize {
        let has_room = |block: &TableBlock| block.room > block.nodes.len();
        while self
            .blocks
            .get(self.first_room)
            .is_some_and(|block| !has_room(block))
        {
            self.first_room = self.first_room.saturating_add(1);
        }
        if let Some(found) = self
            .blocks
            .iter()
            .skip(self.first_room)
            .position(|block| block.room.saturating_sub(block.nodes.len()) >= len)
        {
            return found.saturating_add(self.first_room);
        }
        let room = if len > self.nodes_per_block {
            len.checked_next_power_of_two().unwrap_or(len)
        } else {
            self.nodes_per_block
        };
        self.blocks.push(TableBlock {
            nodes: Vec::with_capacity(room),
            room,
            first_bit: self.bits,
            dead: 0,
        });
        self.bits = self.bits.saturating_add(room);
        self.recount();
        self.blocks.len().saturating_sub(1)
    }

    /// Compacts the block `block` when its dead nodes outnumber its live ones
    /// (`DEAD_PER_LIVE`): its live segments slide down in their order, within its room.
    fn compact_if_sparse(&mut self, block: u32) {
        let Some(found) = self.blocks.get_mut(index(block)) else {
            return;
        };
        let live = found.nodes.len().saturating_sub(found.dead);
        if found.dead <= live.saturating_mul(DEAD_PER_LIVE) {
            return;
        }
        let trees = &mut self.trees;
        let mut to = 0_usize;
        // The segment being slid: its nodes run to this rank of the block as it was.
        let mut sliding_until = 0_usize;
        for from in 0..found.nodes.len() {
            let Some(&node) = found.nodes.get(from) else {
                break;
            };
            if from >= sliding_until {
                // The first node of a live segment of this block, or a dead node.
                let Some(tree) = trees.get_mut(index(node.tree)) else {
                    continue;
                };
                if tree.len == 0 || tree.block != block || index(tree.start) != from {
                    continue;
                }
                sliding_until = from.saturating_add(index(tree.len));
                tree.start = u32::try_from(to).unwrap_or(u32::MAX);
            }
            if from != to {
                found.nodes.swap(from, to);
            }
            to = to.saturating_add(1);
        }
        found.nodes.truncate(to);
        found.dead = 0;
        self.first_room = self.first_room.min(index(block));
    }

    /// Brings the memory account up to the room of the table and of the work of the
    /// propagation: the blocks, the trees, the slots of the keeper, the counts by depth, the set
    /// of the dirty nodes, the room of a subtree and of the chunks kept per depth, and the lists
    /// of the plan (docs/design/ecs.md §6.2).
    pub(crate) fn recount(&self) {
        let bytes = |count: usize, each: usize| count.saturating_mul(each);
        let slot_bytes = size_of::<u32>().saturating_add(size_of::<(u32, u32)>());
        let mut room = bytes(self.bits, size_of::<TreeNode>())
            .saturating_add(bytes(self.blocks.capacity(), size_of::<TableBlock>()))
            .saturating_add(bytes(self.trees.capacity(), size_of::<Tree>()))
            .saturating_add(bytes(self.free_trees.capacity(), size_of::<u32>()))
            .saturating_add(bytes(self.slots.capacity(), slot_bytes))
            .saturating_add(bytes(self.depth_counts.capacity(), size_of::<u32>()))
            .saturating_add(bytes(self.depths.capacity(), size_of::<u16>()));
        if let Ok(segment) = self.segment.try_borrow() {
            room = room.saturating_add(bytes(
                segment.capacity(),
                size_of::<(Option<ParentFrame>, u16)>(),
            ));
        }
        room = room.saturating_add(self.held.room_bytes());
        if let Ok(step) = self.step.try_borrow() {
            room = room.saturating_add(step.room_bytes());
        }
        let counted = self.counted.swap(room, Ordering::Relaxed);
        if room == counted {
            return;
        }
        if counted > 0 {
            self.account.block_given_back(counted);
        }
        if room > 0 {
            self.account.block_taken(room);
        }
    }

    /// Makes the room of the lists of the plan of the propagation, out of a step: the chunks
    /// of entities alone `alone_chunks`, the chunks of nodes of trees `node_chunks`, the
    /// archetypes `archetypes`; so that a world which grows between two steps does not allocate
    /// at the plan (docs/design/ecs.md amendment 27 point 20 (f)). Through a shared borrow: the
    /// table is not written, and does not wake the propagation.
    pub(crate) fn reserve_plan(&self, alone_chunks: usize, node_chunks: usize, archetypes: usize) {
        let grew = self
            .step
            .try_borrow_mut()
            .is_ok_and(|mut step| step.reserve(alone_chunks, node_chunks, archetypes));
        if grew {
            self.recount();
        }
    }

    /// Makes the room of the work of the propagation, out of a step: the set of the dirty
    /// nodes for every node the blocks can hold, the global placements of the biggest tree, a
    /// chunk kept per depth.
    pub(crate) fn reserve_work(&mut self) {
        if let Ok(mut step) = self.step.try_borrow_mut()
            && step.dirty.capacity() < self.bits
        {
            step.dirty = DirtyNodes::with_capacity(self.bits);
        }
        if let Ok(mut segment) = self.segment.try_borrow_mut()
            && segment.capacity() < self.biggest
        {
            segment.reserve(self.biggest);
        }
        let depths = usize::from(self.depth()).saturating_add(1);
        if let Ok(mut held) = self.held.0.try_borrow_mut()
            && held.capacity() < depths
        {
            held.reserve(depths);
        }
        self.recount();
    }

    /// The nodes of the live trees.
    pub(crate) fn node_count(&self) -> usize {
        self.live_nodes
    }

    /// Whether the table holds no tree.
    pub(crate) fn is_empty(&self) -> bool {
        self.live_trees == 0
    }

    /// The depth of the deepest node of the live trees, from the counts by depth: no walk of
    /// the trees.
    pub(crate) fn depth(&self) -> u16 {
        self.depth_counts
            .iter()
            .rposition(|&count| count > 0)
            .and_then(|depth| u16::try_from(depth).ok())
            .unwrap_or(0)
    }

    /// The live trees, by number.
    pub(crate) fn live_trees(&self) -> impl Iterator<Item = (u32, &Tree)> {
        self.trees
            .iter()
            .enumerate()
            .filter(|(_, tree)| tree.len > 0)
            .filter_map(|(number, tree)| Some((u32::try_from(number).ok()?, tree)))
    }

    /// What the table and the propagation counted.
    pub(crate) fn status(&self) -> HierarchyStatus {
        let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        let counters = &self.counters;
        HierarchyStatus {
            trees: u32::try_from(self.live_trees).unwrap_or(u32::MAX),
            nodes: u32::try_from(self.live_nodes).unwrap_or(u32::MAX),
            depth: self.depth(),
            blocks: u32::try_from(self.blocks.len()).unwrap_or(u32::MAX),
            applications: self.applications,
            runs: read(&counters.runs),
            dirty_tree_runs: read(&counters.dirty_tree_runs),
            level_runs: read(&counters.level_runs),
            nodes_computed: read(&counters.nodes_computed),
            lone_computed: read(&counters.lone_computed),
            rows_written: read(&counters.rows_written),
            rows_marked: read(&counters.rows_marked),
            depth_passes: read(&counters.depth_passes),
            parents_located: read(&counters.parents_located),
            links_refused: self.links_refused,
        }
    }
}

/// A rank or a number as an index.
pub(crate) fn index(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

impl Drop for HierarchyTable {
    /// The memory of the table goes back to the account with it.
    fn drop(&mut self) {
        let counted = *self.counted.get_mut();
        if counted > 0 {
            self.account.block_given_back(counted);
        }
    }
}
