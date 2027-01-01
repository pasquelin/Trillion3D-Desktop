//! The table of the hierarchy (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.12, precision 29 points 1 to 3): the order
//! of the walk of the whole forest — parents before children, each tree in one run — held in
//! pages of the same room ranked in an order, and the forest by node number, which the keeper
//! of the structure edits without reading the world. A resource of the world, kept by the
//! keeper at the points of application, read by the propagation.
//!
//! - **A slot** holds a node: its number, its depth, its entity, and where its row is, which the
//!   keeper follows at every move of the entity (precision 27 point 12): the propagation reads
//!   the row there, never in the table of the entities. The subtree of a node is the slots that follow it while they
//!   are deeper: neither rank nor end is written.
//! - **A page** holds its slots at its start and its room at its end. A full page splits in two
//!   halves, a page under `ecs.spatial.page_merge_fill` of its room gives its slots to a
//!   neighbour with the room, a page emptied goes to the reserve.
//! - **The bit of a slot** in the set of the dirty nodes is the rank of its page times the room
//!   of a page, plus its position: the order of the bits is the order of the walk. The ranks are
//!   made again once, at the end of an application that changed the order of the pages.
//! - **A node number** is stable from the attachment of the node to its leaving every tree (the
//!   smallest free one), written once in its `HierarchyLinks`. Per number, the table holds the
//!   place of the slot, the parent, the first and the last child and the two siblings: the
//!   forest an application edits, in which a slot moved rewrites the table only, never a row of
//!   the world.
//!
//! The order of the pages and of the slots, and the numbers, come from the sequence of the
//! changes only: no hash table is walked.

use core::cmp::Reverse;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::collections::BinaryHeap;

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::{MemoryAccount, TrimReport, TrimScope};

use crate::entity::EntityHandle;
use crate::entity::table::Location;
use crate::registry::ArchetypeId;
use crate::resource::{Resource, ResourceDecl};
use crate::room_to_free::RoomToFree;
use crate::settings::EcsSpatialSettings;
use crate::spatial::keeper::KeeperWork;
use crate::spatial::placement::ParentFrame;
use crate::spatial::propagate::{DirtyNodes, HeldRoom, StepWork};
use crate::storage::{Row, as_index};

/// Fixed (structure): no node, no page, no link.
pub(crate) const NONE: u32 = u32::MAX;

/// Fixed (structure): the page of a live node that has no slot yet (made by the application
/// being followed, placed at its end).
pub(crate) const UNPLACED: u32 = u32::MAX - 1;

/// Fixed (structure): the parts a full page splits in: two halves of the same room, so that
/// either has the room of half a page; any other cut would bet on where the next insertions
/// fall.
const PAGE_PARTS: usize = 2;

/// A parent widened for its children in the series, with the number of the node it is: the
/// frame of a depth says whose it is (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 13 (d)).
#[derive(Clone, Debug)]
pub(crate) struct OwnedFrame {
    /// The node whose global placement it is.
    pub(crate) owner: u32,
    /// Its global placement, widened.
    pub(crate) frame: ParentFrame,
}

/// Fixed (format): the deepest depth a slot holds, the greatest its field of 16 bits says.
pub(crate) const DEEPEST: u16 = u16::MAX;

/// Fixed (structure): the factor the set of the dirty nodes grows by when the pages pass its
/// room: by doubling, its making again stays amortised over the pages added.
const GROWTH: usize = 2;

/// Fixed (format): the bytes of a slot, its entity, its number, its archetype, its row and its
/// depth (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 1 (a)); checked when the crate compiles.
pub(crate) const SLOT_BYTES: usize = 24;

const _: () = assert!(size_of::<Slot>() == SLOT_BYTES);

/// Fixed (format): the bytes of an entry of a node number: seven numbers, a stamp and its marks
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 15 (a)); checked when the crate compiles.
const NODE_ENTRY_BYTES: usize = 36;

const _: () = assert!(size_of::<NodeEntry>() == NODE_ENTRY_BYTES);

/// The name of the memory account of the table of the hierarchy (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/012-memoire.md §6.2).
pub const HIERARCHY_ACCOUNT: &str = "ecs.hierarchy";

/// One node in the order of the walk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Slot {
    /// The entity.
    pub(crate) entity: EntityHandle,
    /// Its node number.
    pub(crate) node: u32,
    /// Its archetype when the keeper last wrote it.
    pub(crate) archetype: ArchetypeId,
    /// Its row in that archetype then.
    pub(crate) row: Row,
    /// Its depth in its tree, 0 for a root.
    pub(crate) depth: u16,
}

/// What the table holds of one node number: the place of its slot, and its links in the
/// forest, each a node number or `NONE`; with the marks the keeper gives it in one application.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NodeEntry {
    /// The page of its slot; `UNPLACED` for a live node without one yet, `NONE` for a number
    /// free.
    pub(crate) page: u32,
    /// The position of its slot in the page; for a node `UNPLACED`, its rank among the nodes
    /// the application made.
    pub(crate) position: u32,
    pub(crate) parent: u32,
    pub(crate) first_child: u32,
    pub(crate) last_child: u32,
    pub(crate) next: u32,
    pub(crate) previous: u32,
    /// The application its marks belong to.
    pub(crate) stamp: u32,
    /// Its marks in that application (`keeper::mark`).
    pub(crate) flags: u8,
}

impl NodeEntry {
    /// The entry of a number free.
    pub(crate) const FREE: Self = Self {
        page: NONE,
        position: NONE,
        parent: NONE,
        first_child: NONE,
        last_child: NONE,
        next: NONE,
        previous: NONE,
        stamp: 0,
        flags: 0,
    };

    /// Whether the node has a slot in a page.
    pub(crate) const fn is_placed(&self) -> bool {
        self.page != NONE && self.page != UNPLACED
    }
}

/// A page of the table: its slots at its start, its room fixed when it is made.
#[derive(Debug)]
pub(crate) struct Page {
    /// The slots, never more than the room of a page: they never move in memory.
    pub(crate) slots: Vec<Slot>,
    /// Its rank in the order of the pages, made again at the end of an application.
    rank: u32,
    /// The page before it and after it in the order; `NONE` at the ends, or out of the order.
    previous: u32,
    next: u32,
    /// Whether it is in the order: false in the reserve.
    live: bool,
    /// Whether slots of it were taken off in this application and wait for the page to close.
    closing: bool,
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
    /// calibrates (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/005-ordonnanceur-le-monde-pendant-une-etape-une-s.md §3.9).
    pub wake_ns: f64,
}

/// What the propagation and the table counted since the world was made: what a step and an
/// application pay, read as numbers (`World::hierarchy_status`, and the command
/// `world.hierarchy.status`).
#[t3dd_command::command_result]
#[reflect(name = "world.hierarchy_status_result", default)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HierarchyStatus {
    /// The trees of the table: its roots.
    pub trees: u32,
    /// The nodes of the trees: the entities attached, and the roots that have a child.
    pub nodes: u32,
    /// The depth of the deepest node.
    pub depth: u16,
    /// The pages of the table in its order (those of the reserve not counted).
    pub pages: u32,
    /// The applications of changes of structure that changed the table.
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
    /// The parents read and widened for children computed: by depths, found in the table of
    /// the entities, one per run of siblings; in series, the parent of the root of a dirty
    /// subtree, read by the table, one per parent of dirty roots that follow one another
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 4). Never one per sibling.
    pub parents_located: u64,
    /// The slots the keeper moved in the pages: a slot written at another place.
    pub slots_moved: u64,
    /// The rows of the world the keeper wrote: a component written, given or taken off.
    pub keeper_rows_written: u64,
    /// The links to a parent the keeper refused: a parent that is not live (and not destroyed
    /// in the same application), the entity itself, one of its descendants (a cycle), or a
    /// tree deeper than a depth can say.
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
    /// The parents read and widened for children computed, in both forms.
    pub(crate) parents_located: AtomicU64,
    /// The lookups of the table of the entities the tasks made, for the tests: by depths, one
    /// per parent named by a link; never in series, which reads the places in the slots.
    #[cfg(test)]
    pub(crate) entity_lookups: AtomicU64,
}

impl PropagationCounters {
    /// Adds `count` to `counter`.
    pub(crate) fn add(counter: &AtomicU64, count: u64) {
        if count > 0 {
            counter.fetch_add(count, Ordering::Relaxed);
        }
    }
}

/// What the tests read of the work of the table, never kept out of them.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct TableProbes {
    /// The pages an append at the end of the order looked at: the last, and each one taken.
    pub(crate) pages_looked: u64,
    /// The slots the removals of the nodes read.
    pub(crate) slots_removed_read: u64,
}

/// The table of the hierarchy of a world: a resource of the module `spatial`, placed with the
/// observer that keeps it by the creation of every world.
#[derive(Debug)]
pub struct HierarchyTable {
    /// Every page made: those of the order and those of the reserve.
    pub(crate) pages: Vec<Page>,
    /// The pages of the reserve, empty, the last taken first.
    spare: Vec<u32>,
    /// The first and the last page of the order.
    first_page: u32,
    last_page: u32,
    /// The pages of the order, by rank.
    by_rank: Vec<u32>,
    /// Whether the order of the pages changed since the ranks were made.
    order_changed: bool,
    /// The slots a page holds: `ecs.chunk.target_bytes` over the bytes of a slot, read once, when
    /// the table is made; a change of the setting after it is not followed (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
    /// precision 29 point 1 (a)).
    room: usize,
    /// The pages that hold their room in memory: in the order, or in the reserve until the
    /// trim gives it back.
    rooms: usize,
    /// What the table holds of each node number.
    pub(crate) nodes: Vec<NodeEntry>,
    /// The numbers free, the smallest taken first.
    free_numbers: BinaryHeap<Reverse<u32>>,
    /// The node number of each entity of a tree, by the index of the entity; `NONE` for
    /// another. The keeper's alone, to find the node of a record: never read in a step.
    number_of: Vec<u32>,
    /// The slots of the pages, by depth.
    depth_counts: Vec<u32>,
    /// The slots of the pages.
    live_nodes: usize,
    /// The costs of a node by each form, once calibrated; until then, the propagation goes in
    /// series, which computes only what changed.
    pub(crate) costs: Option<PropagationCosts>,
    /// The rules of `ecs.spatial.*` the propagation and the keeper read, applied by
    /// `World::apply_spatial_rules`.
    pub(crate) rules: EcsSpatialSettings,
    /// The place among its siblings asked for the next attachment of an entity
    /// (`World::set_parent_now`).
    pub(crate) placing: Option<(EntityHandle, crate::spatial::links::ChildPlace)>,
    /// The links to a parent refused.
    pub(crate) links_refused: u64,
    /// The deepest depth a slot may hold: `DEEPEST`, lowered by the tests alone, so that a
    /// refusal for a tree too deep is tried without a chain of that many nodes
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 9).
    deepest: u16,
    /// The applications that changed the table.
    pub(crate) applications: u64,
    /// The slots the keeper moved in the pages.
    pub(crate) slots_moved: u64,
    /// The rows of the world the keeper wrote.
    pub(crate) keeper_rows_written: u64,
    /// The writes of the world the keeper could not make yet: while there is one, the
    /// propagation plans no tree and does not move its comparison on (`007-placement-hierarchie-replication-et-reflexion.md` precision 29 point
    /// 6 (c)). Set by the keeper through a shared borrow.
    pub(crate) postponed: AtomicUsize,
    /// What the propagation counted.
    pub(crate) counters: PropagationCounters,
    /// The decision of the step: written by the plan of the propagation, read by its tasks.
    pub(crate) step: AtomicRefCell<StepWork>,
    /// The parent of the node being computed at each depth, widened, with its number, for the
    /// task in series.
    pub(crate) frames: AtomicRefCell<Vec<Option<OwnedFrame>>>,
    /// The room of the chunks the task in series keeps, one per depth.
    pub(crate) held: HeldRoom,
    /// The lists of work of the keeper, kept with their room from one application to the next.
    pub(crate) work: AtomicRefCell<KeeperWork>,
    /// The account of the memory of the table.
    account: MemoryAccount,
    /// The bytes the account holds for the table now.
    pub(crate) counted: AtomicUsize,
    #[cfg(test)]
    pub(crate) probes: TableProbes,
}

/// The description of `HierarchyTable`: an opaque value.
static HIERARCHY_TABLE_DESC: t3dd_reflect::TypeDesc = t3dd_reflect::TypeDesc::opaque(
    core::any::TypeId::of::<HierarchyTable>(),
    "spatial.hierarchy_table",
    t3dd_reflect::ValueKind::Composite,
    None,
);

impl Resource for HierarchyTable {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&HIERARCHY_TABLE_DESC)
        .with_trim(trim_table)
        .of_each_world();
}

/// What the table gives back at `World::trim`, in the scope given (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
/// precision 29 point 3).
fn trim_table(
    value: &mut dyn core::any::Any,
    scope: TrimScope,
    report: &mut TrimReport,
    gone: &mut RoomToFree,
) {
    if let Some(table) = value.downcast_mut::<HierarchyTable>() {
        let given = table.trim(scope, gone);
        if given > 0 {
            report.record(HIERARCHY_ACCOUNT, u64::try_from(given).unwrap_or(u64::MAX));
        }
    }
}

/// The slots of the pages from a bit on, in the order of the walk, each with its bit.
pub(crate) struct SlotWalk<'t> {
    table: &'t HierarchyTable,
    rank: usize,
    position: usize,
}

impl<'t> Iterator for SlotWalk<'t> {
    type Item = (usize, &'t Slot);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let page = self
                .table
                .pages
                .get(as_index(*self.table.by_rank.get(self.rank)?))?;
            if let Some(slot) = page.slots.get(self.position) {
                let bit = self
                    .rank
                    .saturating_mul(self.table.room)
                    .saturating_add(self.position);
                self.position = self.position.saturating_add(1);
                return Some((bit, slot));
            }
            self.rank = self.rank.saturating_add(1);
            self.position = 0;
        }
    }
}

impl HierarchyTable {
    /// An empty table, its pages of `page_bytes` bytes, read once here and never again, its
    /// memory counted in `account`.
    pub(crate) fn new(page_bytes: usize, account: MemoryAccount) -> Self {
        Self {
            pages: Vec::new(),
            spare: Vec::new(),
            first_page: NONE,
            last_page: NONE,
            by_rank: Vec::new(),
            order_changed: false,
            room: (page_bytes / SLOT_BYTES).max(PAGE_PARTS),
            rooms: 0,
            nodes: Vec::new(),
            free_numbers: BinaryHeap::new(),
            number_of: Vec::new(),
            depth_counts: Vec::new(),
            live_nodes: 0,
            costs: None,
            rules: EcsSpatialSettings::default(),
            placing: None,
            links_refused: 0,
            deepest: DEEPEST,
            applications: 0,
            slots_moved: 0,
            keeper_rows_written: 0,
            postponed: AtomicUsize::new(0),
            counters: PropagationCounters::default(),
            step: AtomicRefCell::new(StepWork::default()),
            frames: AtomicRefCell::new(Vec::new()),
            held: HeldRoom::default(),
            work: AtomicRefCell::new(KeeperWork::default()),
            account,
            counted: AtomicUsize::new(0),
            #[cfg(test)]
            probes: TableProbes::default(),
        }
    }

    /// The slots a page holds.
    #[cfg(test)]
    pub(crate) fn room(&self) -> usize {
        self.room
    }

    /// The pages of the order.
    pub(crate) fn live_pages(&self) -> usize {
        self.by_rank.len()
    }

    /// The node number of `entity`, if it is a node of a tree: placed, or among the nodes
    /// `fresh` an application made.
    pub(crate) fn number_of(
        &self,
        entity: EntityHandle,
        fresh: &[(EntityHandle, Location)],
    ) -> Option<u32> {
        let number = *self.number_of.get(as_index(entity.raw().index()))?;
        (self.entity_of(number, fresh) == Some(entity)).then_some(number)
    }

    /// The entity of the node `number`: from its slot, or for a node not placed yet from the
    /// nodes `fresh` the application made.
    pub(crate) fn entity_of(
        &self,
        number: u32,
        fresh: &[(EntityHandle, Location)],
    ) -> Option<EntityHandle> {
        let entry = self.nodes.get(as_index(number))?;
        if entry.page == UNPLACED {
            return fresh
                .get(as_index(entry.position))
                .map(|(entity, _)| *entity);
        }
        self.slot_of(number).map(|slot| slot.entity)
    }

    /// Records that `entity` is the node `number`, or none.
    pub(crate) fn set_number_of(&mut self, entity: EntityHandle, number: u32) {
        let at = as_index(entity.raw().index());
        if self.number_of.len() <= at {
            self.number_of.resize(at.saturating_add(1), NONE);
        }
        if let Some(slot) = self.number_of.get_mut(at) {
            *slot = number;
        }
    }

    /// A number for a new node: the smallest free, or a new one.
    pub(crate) fn take_number(&mut self) -> u32 {
        if let Some(Reverse(number)) = self.free_numbers.pop() {
            return number;
        }
        let number = u32::try_from(self.nodes.len()).unwrap_or(NONE);
        self.nodes.push(NodeEntry::FREE);
        number
    }

    /// Frees the number of the node `number`, whose slot left the pages, and of its entity.
    pub(crate) fn free_number(&mut self, number: u32, entity: EntityHandle) {
        let at = as_index(entity.raw().index());
        if let Some(slot) = self.number_of.get_mut(at)
            && *slot == number
        {
            *slot = NONE;
        }
        if let Some(entry) = self.nodes.get_mut(as_index(number)) {
            *entry = NodeEntry::FREE;
            self.free_numbers.push(Reverse(number));
        }
    }

    /// The slot of the node `number`.
    pub(crate) fn slot_of(&self, number: u32) -> Option<&Slot> {
        let entry = self.nodes.get(as_index(number))?;
        if !entry.is_placed() {
            return None;
        }
        self.pages
            .get(as_index(entry.page))?
            .slots
            .get(as_index(entry.position))
    }

    /// The number of the parent of the node `number`; `NONE` for a root.
    pub(crate) fn parent_of(&self, number: u32) -> u32 {
        self.nodes
            .get(as_index(number))
            .map_or(NONE, |entry| entry.parent)
    }

    /// The bit of the node `number` in the set of the dirty nodes.
    pub(crate) fn bit_of(&self, number: u32) -> Option<usize> {
        let entry = self.nodes.get(as_index(number))?;
        if !entry.is_placed() {
            return None;
        }
        let rank = self.pages.get(as_index(entry.page))?.rank;
        Some(
            as_index(rank)
                .saturating_mul(self.room)
                .saturating_add(as_index(entry.position)),
        )
    }

    /// The slots from the bit `bit` on, in the order of the walk.
    pub(crate) fn slots_from(&self, bit: usize) -> SlotWalk<'_> {
        SlotWalk {
            table: self,
            rank: bit / self.room,
            position: bit % self.room,
        }
    }

    /// Whether the node `ancestor` is the node `from` or one of its parents, by a walk up the
    /// parents of the table; with the parents walked. Only a node that has a child can be a
    /// parent: the walk is paid for it alone, and a node without one answers no, even for
    /// itself (both callers refuse a node as its own parent before they ask). One walk, for the
    /// keeper and for `World::set_parent_now`.
    pub(crate) fn walks_up_to(&self, from: u32, ancestor: u32) -> (bool, u64) {
        let has_child = self
            .nodes
            .get(as_index(ancestor))
            .is_some_and(|entry| entry.first_child != NONE);
        if !has_child {
            return (false, 0);
        }
        let mut walked = 0_u64;
        let mut up = from;
        while up != NONE {
            walked = walked.saturating_add(1);
            if up == ancestor {
                return (true, walked);
            }
            up = self.parent_of(up);
        }
        (false, walked)
    }

    /// The deepest depth a slot may hold.
    pub(crate) fn deepest(&self) -> u16 {
        self.deepest
    }

    /// Lowers the deepest depth a slot may hold, for a test of the refusal of a tree too deep.
    #[cfg(test)]
    pub(crate) fn set_deepest(&mut self, deepest: u16) {
        self.deepest = deepest;
    }

    /// The height of the subtree of the node `number`: the deepest slot of its run below its
    /// own, 0 for a node without a descendant.
    pub(crate) fn height_of(&self, number: u32) -> u16 {
        let top = self.slot_of(number).map_or(0, |slot| slot.depth);
        self.run_under(number)
            .map(|slot| slot.depth)
            .max()
            .map_or(0, |depth| depth.saturating_sub(top))
    }

    /// The slots of the descendants of the node `number`, in the order of the walk: its run, its
    /// own slot left out.
    pub(crate) fn run_under(&self, number: u32) -> impl Iterator<Item = &Slot> {
        let mut walk = self
            .bit_of(number)
            .map(|bit| self.slots_from(bit))
            .into_iter()
            .flatten()
            .map(|(_, slot)| slot);
        let top = walk.next().map_or(0, |root| root.depth);
        walk.take_while(move |slot| slot.depth > top)
    }

    /// The first root of the order, if any.
    pub(crate) fn first_root(&self) -> Option<&Slot> {
        self.slots_from(0)
            .map(|(_, slot)| slot)
            .find(|slot| slot.depth == 0)
    }

    /// The slots of the page `page`.
    fn page_len(&self, page: u32) -> usize {
        self.pages
            .get(as_index(page))
            .map_or(0, |page| page.slots.len())
    }

    /// Writes the place of each slot of the page `page` from the position `from` on in the
    /// entry of its node; counts the slots that were somewhere else.
    fn reseat(&mut self, page: u32, from: usize) {
        let Self {
            pages,
            nodes,
            slots_moved,
            ..
        } = self;
        let Some(found) = pages.get(as_index(page)) else {
            return;
        };
        for (position, slot) in found.slots.iter().enumerate().skip(from) {
            let Some(entry) = nodes.get_mut(as_index(slot.node)) else {
                continue;
            };
            let position = u32::try_from(position).unwrap_or(NONE);
            if entry.is_placed() && (entry.page, entry.position) != (page, position) {
                *slots_moved = slots_moved.saturating_add(1);
            }
            entry.page = page;
            entry.position = position;
        }
    }

    /// Adds the slots `slots` to the counts by depth, or takes them off.
    pub(crate) fn count_depths(&mut self, slots: &[Slot], added: bool) {
        for slot in slots {
            let depth = usize::from(slot.depth);
            if added && self.depth_counts.len() <= depth {
                self.depth_counts.resize(depth.saturating_add(1), 0);
            }
            if let Some(count) = self.depth_counts.get_mut(depth) {
                *count = if added {
                    count.saturating_add(1)
                } else {
                    count.saturating_sub(1)
                };
            }
        }
        self.live_nodes = if added {
            self.live_nodes.saturating_add(slots.len())
        } else {
            // The depths left empty at the bottom go, their room kept: the deepest depth is
            // then the last count, never a walk of the depths a gone tree held.
            while self.depth_counts.last() == Some(&0) {
                self.depth_counts.pop();
            }
            self.live_nodes.saturating_sub(slots.len())
        };
    }

    /// A page linked into the order after `after`, or first when the order is empty (`after`
    /// is `NONE`): from the reserve, or made with the room of a page.
    fn page_after(&mut self, after: u32) -> u32 {
        let room = self.room;
        let page = match self.spare.pop() {
            Some(page) => page,
            None => {
                self.pages.push(Page {
                    slots: Vec::new(),
                    rank: 0,
                    previous: NONE,
                    next: NONE,
                    live: false,
                    closing: false,
                });
                u32::try_from(self.pages.len().saturating_sub(1)).unwrap_or(NONE)
            }
        };
        let next = match self.pages.get(as_index(after)) {
            Some(found) => found.next,
            None => self.first_page,
        };
        if let Some(made) = self.pages.get_mut(as_index(page)) {
            if made.slots.capacity() < room {
                made.slots.reserve_exact(room);
                self.rooms = self.rooms.saturating_add(1);
            }
            made.previous = after;
            made.next = next;
            made.live = true;
        }
        match self.pages.get_mut(as_index(after)) {
            Some(before) => before.next = page,
            None => self.first_page = page,
        }
        match self.pages.get_mut(as_index(next)) {
            Some(after_it) => after_it.previous = page,
            None => self.last_page = page,
        }
        self.order_changed = true;
        #[cfg(test)]
        {
            self.probes.pages_looked = self.probes.pages_looked.saturating_add(1);
        }
        page
    }

    /// Takes the page `page`, empty, out of the order, into the reserve.
    fn unlink_page(&mut self, page: u32) {
        let Some(found) = self.pages.get_mut(as_index(page)) else {
            return;
        };
        if !found.live {
            return;
        }
        let (previous, next) = (found.previous, found.next);
        found.previous = NONE;
        found.next = NONE;
        found.live = false;
        match self.pages.get_mut(as_index(previous)) {
            Some(before) => before.next = next,
            None => self.first_page = next,
        }
        match self.pages.get_mut(as_index(next)) {
            Some(after) => after.previous = previous,
            None => self.last_page = previous,
        }
        self.spare.push(page);
        self.order_changed = true;
    }

    /// Moves the slots of the page `from` to the end of the page `to`, or before the slots of
    /// `to` when `to_front`; `from` goes to the reserve.
    fn give_slots(&mut self, from: u32, to: u32, to_front: bool) {
        let Some(found) = self.pages.get_mut(as_index(from)) else {
            return;
        };
        let mut moved = core::mem::take(&mut found.slots);
        let count = moved.len();
        let mut start = 0_usize;
        if let Some(target) = self.pages.get_mut(as_index(to)) {
            start = target.slots.len();
            target.slots.extend_from_slice(&moved);
            if to_front {
                target.slots.rotate_right(count);
                start = 0;
            }
        }
        moved.clear();
        if let Some(found) = self.pages.get_mut(as_index(from)) {
            found.slots = moved;
        }
        self.reseat(to, start);
        self.unlink_page(from);
    }

    /// After slots left the page `page`: an empty page goes to the reserve, a page under
    /// `ecs.spatial.page_merge_fill` of its room gives its slots to a neighbour that has the
    /// room for them.
    fn settle(&mut self, page: u32) {
        let Some(found) = self.pages.get(as_index(page)) else {
            return;
        };
        if !found.live {
            return;
        }
        let len = found.slots.len();
        if len == 0 {
            self.unlink_page(page);
            return;
        }
        let room = self.room;
        let as_real = |count: usize| t3dd_base::noise::real(u64::try_from(count).unwrap_or(0));
        if as_real(len) >= self.rules.page_merge_fill * as_real(room) {
            return;
        }
        let (previous, next) = (found.previous, found.next);
        if previous != NONE && self.page_len(previous).saturating_add(len) <= room {
            self.give_slots(page, previous, false);
        } else if next != NONE && self.page_len(next).saturating_add(len) <= room {
            self.give_slots(page, next, true);
        }
    }

    /// Appends `slots` to the page `page`, then to pages linked after it as each fills; the
    /// last page written.
    fn fill(&mut self, mut page: u32, slots: &[Slot]) -> u32 {
        let room = self.room;
        let mut rest = slots;
        loop {
            let len = self.page_len(page);
            let (now, later) = rest.split_at(room.saturating_sub(len).min(rest.len()));
            if !now.is_empty() {
                if let Some(found) = self.pages.get_mut(as_index(page)) {
                    found.slots.extend_from_slice(now);
                }
                self.reseat(page, len);
            }
            rest = later;
            if rest.is_empty() {
                return page;
            }
            page = self.page_after(page);
        }
    }

    /// Inserts `run`, its depths set, right after the slot of the node `after`: in its page
    /// when it has the room; past the last slot of a full page, in its free room then in the
    /// pages after it, nothing moved (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 2); else the page
    /// split in two halves, the run in the half of its place; a run longer than half a page
    /// goes to pages of its own, the end of the page after it. `spill` is room of the keeper's.
    pub(crate) fn insert_after(&mut self, after: u32, run: &[Slot], spill: &mut Vec<Slot>) {
        let Some(entry) = self.nodes.get(as_index(after)).copied() else {
            return;
        };
        if !entry.is_placed() || run.is_empty() {
            return;
        }
        self.count_depths(run, true);
        self.insert_at(
            entry.page,
            as_index(entry.position).saturating_add(1),
            run,
            spill,
        );
    }

    /// Inserts `run` at the position `at` of the page `page`.
    fn insert_at(&mut self, page: u32, at: usize, run: &[Slot], spill: &mut Vec<Slot>) {
        let room = self.room;
        let len = self.page_len(page);
        let count = run.len();
        if len.saturating_add(count) <= room {
            if let Some(found) = self.pages.get_mut(as_index(page)) {
                found.slots.extend_from_slice(run);
                if let Some(moved) = found.slots.get_mut(at..) {
                    moved.rotate_right(count);
                }
            }
            self.reseat(page, at);
            return;
        }
        if at >= len {
            // Nothing follows in the page: the split would only leave it half empty.
            self.fill(page, run);
            return;
        }
        let half = room / PAGE_PARTS;
        if count <= half {
            let second = self.page_after(page);
            let mut taken = self
                .pages
                .get_mut(as_index(second))
                .map(|found| core::mem::take(&mut found.slots))
                .unwrap_or_default();
            if let Some(found) = self.pages.get_mut(as_index(page)) {
                taken.extend(found.slots.drain(half..));
            }
            if let Some(found) = self.pages.get_mut(as_index(second)) {
                found.slots = taken;
            }
            self.reseat(second, 0);
            if at <= half {
                self.insert_at(page, at, run, spill);
            } else {
                self.insert_at(second, at.saturating_sub(half), run, spill);
            }
            return;
        }
        spill.clear();
        if let Some(found) = self.pages.get_mut(as_index(page)) {
            spill.extend(found.slots.drain(at..));
        }
        let last = self.fill(page, run);
        let last = self.fill(last, spill);
        spill.clear();
        self.settle(last);
    }

    /// Appends `run`, its depths set, at the end of the order: in the last page while it has
    /// the room, then in pages taken from the reserve or made (`007-placement-hierarchie-replication-et-reflexion.md` precision 29 point 2: no page
    /// is searched).
    pub(crate) fn append_end(&mut self, run: &[Slot]) {
        if run.is_empty() {
            return;
        }
        self.count_depths(run, true);
        let last = if self.last_page == NONE {
            self.page_after(NONE)
        } else {
            #[cfg(test)]
            {
                self.probes.pages_looked = self.probes.pages_looked.saturating_add(1);
            }
            self.last_page
        };
        self.fill(last, run);
    }

    /// Takes the run of the node `number` off the order, for good: its slot and the deeper ones
    /// that follow stay in their pages until `close_pages`, their numbers freed and their
    /// depths off the counts; each page touched is listed in `closing`, once. A run read again
    /// is a run already taken: the removals of an application go highest first, so that an
    /// ancestor takes its removed descendants with it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 3).
    pub(crate) fn take_run_off(&mut self, number: u32, closing: &mut Vec<u32>) {
        let Some(entry) = self.nodes.get(as_index(number)).copied() else {
            return;
        };
        let Some(&root) = self.slot_of(number) else {
            return;
        };
        let (mut page, mut position) = (entry.page, as_index(entry.position));
        let mut first = true;
        while let Some(found) = self.pages.get(as_index(page)) {
            let Some(&slot) = found.slots.get(position) else {
                page = found.next;
                position = 0;
                continue;
            };
            if !first && slot.depth <= root.depth {
                break;
            }
            first = false;
            #[cfg(test)]
            {
                self.probes.slots_removed_read = self.probes.slots_removed_read.saturating_add(1);
            }
            if !found.closing {
                closing.push(page);
                if let Some(found) = self.pages.get_mut(as_index(page)) {
                    found.closing = true;
                }
            }
            self.count_depths(core::slice::from_ref(&slot), false);
            self.free_number(slot.node, slot.entity);
            position = position.saturating_add(1);
        }
    }

    /// Closes each page of `closing` once: the slots taken off by `take_run_off` leave it from the
    /// first of them, those left after it are placed again, then each page is weighed once for
    /// a merge.
    pub(crate) fn close_pages(&mut self, closing: &mut Vec<u32>) {
        for &page in closing.iter() {
            let Self { pages, nodes, .. } = &mut *self;
            let Some(found) = pages.get_mut(as_index(page)) else {
                continue;
            };
            found.closing = false;
            let live = |slot: &Slot| {
                nodes
                    .get(as_index(slot.node))
                    .is_some_and(|entry| entry.page == page)
            };
            let from = found
                .slots
                .iter()
                .position(|slot| !live(slot))
                .unwrap_or(found.slots.len());
            // From the first dead slot on only: those before it are neither read again nor
            // moved (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 13 (b)).
            let mut kept = from;
            for at in from.saturating_add(1)..found.slots.len() {
                let Some(&slot) = found.slots.get(at) else {
                    break;
                };
                if live(&slot) {
                    if let Some(to) = found.slots.get_mut(kept) {
                        *to = slot;
                    }
                    kept = kept.saturating_add(1);
                }
            }
            found.slots.truncate(kept);
            self.reseat(page, from);
        }
        for &page in closing.iter() {
            self.settle(page);
        }
        closing.clear();
    }

    /// Takes the run of the node `number` — its slot and the deeper ones that follow — out of
    /// the pages, appended to `out`, its depths off the counts; returns its height, 0 for a
    /// node without a descendant. The entries of the nodes taken keep their old place until the
    /// run is placed again.
    pub(crate) fn take_run(&mut self, number: u32, out: &mut Vec<Slot>) -> u16 {
        let Some(entry) = self.nodes.get(as_index(number)).copied() else {
            return 0;
        };
        let Some(&root) = self.slot_of(number) else {
            return 0;
        };
        let start = out.len();
        out.push(root);
        let (first, at) = (entry.page, as_index(entry.position));
        let mut height = 0_u16;
        let mut page = first;
        let mut position = at.saturating_add(1);
        while let Some(found) = self.pages.get(as_index(page)) {
            match found.slots.get(position) {
                Some(slot) if slot.depth > root.depth => {
                    out.push(*slot);
                    height = height.max(slot.depth.saturating_sub(root.depth));
                    position = position.saturating_add(1);
                }
                Some(_) => break,
                None => {
                    page = found.next;
                    position = 0;
                }
            }
        }
        // The run ends before the slot `position` of `page` (`NONE` past the last page).
        if page == first {
            if let Some(found) = self.pages.get_mut(as_index(first)) {
                found.slots.drain(at..position);
            }
            self.reseat(first, at);
            self.settle(first);
        } else {
            if let Some(found) = self.pages.get_mut(as_index(first)) {
                found.slots.truncate(at);
            }
            let mut between = self
                .pages
                .get(as_index(first))
                .map_or(NONE, |found| found.next);
            while between != page && between != NONE {
                let next = self
                    .pages
                    .get(as_index(between))
                    .map_or(NONE, |found| found.next);
                if let Some(found) = self.pages.get_mut(as_index(between)) {
                    found.slots.clear();
                }
                self.unlink_page(between);
                between = next;
            }
            // The last page touched only when the run took slots of it (a run that ends with a
            // page leaves the next one as it is); cut before the first page is weighed, which
            // may give its slots to it, and weighed after.
            let touched = position > 0;
            if touched {
                if let Some(found) = self.pages.get_mut(as_index(page)) {
                    found.slots.drain(..position);
                }
                self.reseat(page, 0);
            }
            self.settle(first);
            if touched {
                self.settle(page);
            }
        }
        self.count_depths(out.get(start..).unwrap_or_default(), false);
        height
    }

    /// Writes the place of the row of the node `number`, its slot holding `entity`.
    pub(crate) fn set_row(&mut self, number: u32, entity: EntityHandle, location: Location) {
        let Some(entry) = self.nodes.get(as_index(number)).copied() else {
            return;
        };
        if !entry.is_placed() {
            return;
        }
        if let Some(slot) = self
            .pages
            .get_mut(as_index(entry.page))
            .and_then(|page| page.slots.get_mut(as_index(entry.position)))
            && slot.entity == entity
        {
            slot.archetype = location.archetype;
            slot.row = location.row;
        }
    }

    /// Makes the ranks of the pages again when their order changed: a walk of the order.
    pub(crate) fn rerank(&mut self) {
        if !self.order_changed {
            return;
        }
        self.order_changed = false;
        self.by_rank.clear();
        let mut page = self.first_page;
        while let Some(found) = self.pages.get_mut(as_index(page)) {
            found.rank = u32::try_from(self.by_rank.len()).unwrap_or(NONE);
            self.by_rank.push(page);
            page = found.next;
        }
    }

    /// Brings the memory account up to the room of the table and of the work of the
    /// propagation and of the keeper: the pages, the entries of the numbers, the lists, the set
    /// of the dirty nodes, the parents and the chunks kept per depth, and the lists of the plan
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/012-memoire.md §6.2, `007-placement-hierarchie-replication-et-reflexion.md` precision 29 point 3).
    pub(crate) fn recount(&self) {
        let bytes = |count: usize, each: usize| count.saturating_mul(each);
        let slots = self.rooms.saturating_mul(self.room);
        let mut room = bytes(slots, SLOT_BYTES)
            .saturating_add(bytes(self.pages.capacity(), size_of::<Page>()))
            .saturating_add(bytes(self.spare.capacity(), size_of::<u32>()))
            .saturating_add(bytes(self.by_rank.capacity(), size_of::<u32>()))
            .saturating_add(bytes(self.nodes.capacity(), size_of::<NodeEntry>()))
            .saturating_add(bytes(self.free_numbers.capacity(), size_of::<u32>()))
            .saturating_add(bytes(self.number_of.capacity(), size_of::<u32>()))
            .saturating_add(bytes(self.depth_counts.capacity(), size_of::<u32>()));
        if let Ok(frames) = self.frames.try_borrow() {
            room = room.saturating_add(bytes(frames.capacity(), size_of::<Option<OwnedFrame>>()));
        }
        room = room.saturating_add(self.held.room_bytes());
        if let Ok(step) = self.step.try_borrow() {
            room = room.saturating_add(step.room_bytes());
        }
        if let Ok(work) = self.work.try_borrow() {
            room = room.saturating_add(work.room_bytes());
        }
        let counted = self.counted.swap(room, Ordering::Relaxed);
        crate::held::recount_block(self.account, counted, room);
    }

    /// Makes the room of the lists of the plan of the propagation, out of a step: the chunks
    /// of entities alone `alone_chunks`, the chunks of nodes of trees `node_chunks`, the
    /// archetypes `archetypes`; so that a world which grows between two steps does not allocate
    /// at the plan (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 20 (f)). Through a shared borrow: the
    /// table is not written, and does not wake the propagation.
    pub(crate) fn reserve_plan(
        &self,
        alone_chunks: usize,
        node_chunks: usize,
        archetypes: usize,
    ) -> bool {
        self.step
            .try_borrow_mut()
            .is_ok_and(|mut step| step.reserve(alone_chunks, node_chunks, archetypes))
    }

    /// Makes the room of the work of the propagation, out of a step: the set of the dirty
    /// nodes for every slot the pages of the order can hold, the parents and the chunks kept
    /// for every depth.
    pub(crate) fn reserve_work(&mut self) {
        let bits = self.live_pages().saturating_mul(self.room);
        if let Ok(mut step) = self.step.try_borrow_mut()
            && step.dirty.capacity() < bits
        {
            // By doubling: a forest that grows page by page makes the set again a few times,
            // never at each page; the trim brings it back to the pages of the order.
            let doubled = step.dirty.capacity().saturating_mul(GROWTH);
            step.dirty = DirtyNodes::with_capacity(bits.max(doubled));
        }
        let depths = usize::from(self.depth()).saturating_add(1);
        if let Ok(mut frames) = self.frames.try_borrow_mut()
            && frames.capacity() < depths
        {
            let more = depths.saturating_sub(frames.len());
            frames.reserve(more);
        }
        if let Ok(mut held) = self.held.0.try_borrow_mut()
            && held.capacity() < depths
        {
            let more = depths.saturating_sub(held.len());
            held.reserve(more);
        }
    }

    /// Gives back what the table holds past its need (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 3),
    /// at `World::trim`, never at a point of application nor in a step, by the scope given
    /// (precision 29 point 15 (f)): in the scope of the blocks (`pools`), the pages of the
    /// reserve past `ecs.spatial.spare_pages`; in the scope of the buffers, the lists of the
    /// keeper, the set of the dirty nodes past the pages of the order, the parents and the
    /// chunks kept past the deepest depth, the entries past the greatest live number, the lists
    /// of the plan past their need. The bytes given back.
    pub(crate) fn trim(&mut self, scope: TrimScope, gone: &mut RoomToFree) -> usize {
        let before = self.counted.load(Ordering::Relaxed);
        if scope.covers_pools() {
            self.trim_pages(gone);
        }
        if scope.covers_buffers() {
            self.trim_buffers(gone);
        }
        self.recount();
        let given = before.saturating_sub(self.counted.load(Ordering::Relaxed));
        gone.count_until_freed(self.account, u64::try_from(given).unwrap_or(u64::MAX));
        given
    }

    /// The pages of the reserve past `ecs.spatial.spare_pages` given back, their room with them.
    fn trim_pages(&mut self, gone: &mut RoomToFree) {
        let keep = usize::try_from(self.rules.spare_pages).unwrap_or(usize::MAX);
        if self.live_nodes == 0 {
            // No slot: every page is empty, in the reserve; `keep` pages that hold their room
            // kept, wherever an older trim left them (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 8),
            // the others dropped, the order empty.
            let mut kept = 0_usize;
            for at in 0..self.pages.len() {
                if kept < keep
                    && self
                        .pages
                        .get(at)
                        .is_some_and(|page| page.slots.capacity() > 0)
                {
                    self.pages.swap(at, kept);
                    kept = kept.saturating_add(1);
                }
            }
            if kept < self.pages.len() {
                gone.keep(self.pages.split_off(kept));
            }
            for page in &mut self.pages {
                page.slots.clear();
                page.previous = NONE;
                page.next = NONE;
                page.live = false;
            }
            self.spare.clear();
            self.spare
                .extend((0..self.pages.len()).filter_map(|page| u32::try_from(page).ok()));
            self.first_page = NONE;
            self.last_page = NONE;
            self.by_rank.clear();
            self.order_changed = false;
        } else {
            // Of the pages of the reserve that hold their room, the `keep` the next splits take
            // first keep it; a page an older trim left without room is not counted.
            let mut kept = 0_usize;
            for &page in self.spare.iter().rev() {
                if let Some(found) = self.pages.get_mut(as_index(page))
                    && found.slots.capacity() > 0
                {
                    if kept < keep {
                        kept = kept.saturating_add(1);
                    } else {
                        gone.empty(&mut found.slots);
                    }
                }
            }
        }
        gone.shrink(&mut self.pages, 0);
        self.rooms = self
            .pages
            .iter()
            .filter(|page| page.slots.capacity() > 0)
            .count();
        gone.shrink(&mut self.by_rank, 0);
        gone.shrink(&mut self.spare, 0);
    }

    /// The room of the lists past their need given back: the entries past the greatest live
    /// number, the lists of the keeper and of the plan, the work of the series.
    fn trim_buffers(&mut self, gone: &mut RoomToFree) {
        // The entries past the greatest live number, and the numbers free among them.
        while self.nodes.last().is_some_and(|entry| entry.page == NONE) {
            self.nodes.pop();
        }
        let live = u32::try_from(self.nodes.len()).unwrap_or(NONE);
        let mut free = core::mem::take(&mut self.free_numbers).into_vec();
        free.retain(|Reverse(number)| *number < live);
        gone.shrink(&mut free, 0);
        self.free_numbers = BinaryHeap::from(free);
        gone.shrink(&mut self.nodes, 0);
        while self.number_of.last() == Some(&NONE) {
            self.number_of.pop();
        }
        gone.shrink(&mut self.number_of, 0);
        gone.shrink(&mut self.depth_counts, 0);
        let depths = usize::from(self.depth()).saturating_add(1);
        if let Ok(mut frames) = self.frames.try_borrow_mut() {
            frames.clear();
            gone.shrink(&mut frames, depths);
        }
        if let Ok(mut held) = self.held.0.try_borrow_mut() {
            held.clear();
            gone.shrink(&mut held, depths);
        }
        let bits = self.live_pages().saturating_mul(self.room);
        if let Ok(mut work) = self.work.try_borrow_mut() {
            work.trim(gone);
            if let Ok(mut step) = self.step.try_borrow_mut() {
                step.trim(bits, work.plan_need(), gone);
            }
        }
    }

    /// The nodes of the live trees.
    pub(crate) fn node_count(&self) -> usize {
        self.live_nodes
    }

    /// Whether the table holds no tree.
    pub(crate) fn is_empty(&self) -> bool {
        self.live_nodes == 0
    }

    /// The depth of the deepest node, from the counts by depth, which end on a count above zero:
    /// no walk of the trees nor of the depths.
    pub(crate) fn depth(&self) -> u16 {
        self.depth_counts
            .len()
            .checked_sub(1)
            .and_then(|depth| u16::try_from(depth).ok())
            .unwrap_or(0)
    }

    /// What the table and the propagation counted.
    pub(crate) fn status(&self) -> HierarchyStatus {
        let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        let counters = &self.counters;
        HierarchyStatus {
            trees: self.depth_counts.first().copied().unwrap_or(0),
            nodes: t3dd_base::saturated_u32(self.live_nodes),
            depth: self.depth(),
            pages: t3dd_base::saturated_u32(self.live_pages()),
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
            slots_moved: self.slots_moved,
            keeper_rows_written: self.keeper_rows_written,
            links_refused: self.links_refused,
        }
    }
}

#[cfg(test)]
impl HierarchyTable {
    /// What is wrong in the table, if anything: the pages linked and ranked in their order,
    /// none empty nor past its room; each slot where the entry of its node says, under the last
    /// slot a depth above as its parent, its entity numbered so; the siblings of each node
    /// linked both ways, its last child the last; the counts by depth; the numbers free.
    pub(crate) fn check(&self) -> Result<(), String> {
        let mut above: Vec<u32> = Vec::new();
        let mut counts: Vec<u32> = Vec::new();
        let mut children = vec![0_u32; self.nodes.len()];
        let (mut page, mut previous, mut rank) = (self.first_page, NONE, 0_usize);
        while page != NONE {
            let found = self
                .pages
                .get(as_index(page))
                .ok_or("a page past the pages")?;
            if !found.live || found.previous != previous || as_index(found.rank) != rank {
                return Err(format!("page {page}: its links or its rank"));
            }
            if self.by_rank.get(rank) != Some(&page) {
                return Err(format!("page {page}: not at its rank"));
            }
            if found.slots.is_empty() || found.slots.len() > self.room {
                return Err(format!("page {page}: {} slots", found.slots.len()));
            }
            for (position, slot) in found.slots.iter().enumerate() {
                let entry = self.nodes.get(as_index(slot.node)).ok_or("a number past")?;
                if (entry.page, as_index(entry.position)) != (page, position) {
                    return Err(format!("node {}: its entry says another place", slot.node));
                }
                let depth = usize::from(slot.depth);
                if depth > above.len() {
                    return Err(format!("node {}: a depth skipped", slot.node));
                }
                above.truncate(depth);
                let parent = above.last().copied().unwrap_or(NONE);
                if entry.parent != parent {
                    return Err(format!(
                        "node {}: its parent is not the slot above",
                        slot.node
                    ));
                }
                if let Some(count) = children.get_mut(as_index(parent)) {
                    *count += 1;
                }
                above.push(slot.node);
                if self.number_of.get(as_index(slot.entity.raw().index())) != Some(&slot.node) {
                    return Err(format!("node {}: its entity has another number", slot.node));
                }
                if counts.len() <= depth {
                    counts.resize(depth + 1, 0);
                }
                counts[depth] += 1;
            }
            previous = page;
            page = found.next;
            rank += 1;
        }
        if self.last_page != previous || self.by_rank.len() != rank {
            return Err("the end of the order".into());
        }
        // The counts end on a count above zero: `count_depths` keeps it so, and `depth` reads it.
        let held = &self.depth_counts;
        if *held != counts || self.live_nodes != counts.iter().sum::<u32>() as usize {
            return Err(format!("the counts by depth: {held:?} against {counts:?}"));
        }
        for (number, entry) in self.nodes.iter().enumerate() {
            let number = u32::try_from(number).map_err(|_| "a number")?;
            if entry.page == NONE {
                continue;
            }
            if !entry.is_placed() {
                return Err(format!("node {number}: live without a slot"));
            }
            let (mut child, mut before, mut seen) = (entry.first_child, NONE, 0_u32);
            while child != NONE {
                let found = self.nodes.get(as_index(child)).ok_or("a child past")?;
                if found.parent != number || found.previous != before {
                    return Err(format!(
                        "node {number}: its child {child} is not linked back"
                    ));
                }
                before = child;
                child = found.next;
                seen += 1;
            }
            if entry.last_child != before || children.get(as_index(number)) != Some(&seen) {
                return Err(format!("node {number}: its children"));
            }
            if entry.parent == NONE && entry.first_child == NONE {
                return Err(format!("node {number}: alone in the table"));
            }
        }
        for Reverse(free) in self.free_numbers.iter() {
            if self
                .nodes
                .get(as_index(*free))
                .is_some_and(|entry| entry.page != NONE)
            {
                return Err(format!("number {free}: free and live"));
            }
        }
        Ok(())
    }

    /// The pages of the reserve that hold their room.
    pub(crate) fn spare_with_room(&self) -> usize {
        self.spare
            .iter()
            .filter(|&&page| {
                self.pages
                    .get(as_index(page))
                    .is_some_and(|found| found.slots.capacity() > 0)
            })
            .count()
    }

    /// The address of the slots of the first page of the order in memory.
    pub(crate) fn first_page_slots(&self) -> Option<usize> {
        self.pages
            .get(as_index(self.first_page))
            .map(|page| page.slots.as_ptr().addr())
    }

    /// The entities of the slots in the order of the walk, with their depths and their node
    /// numbers.
    pub(crate) fn walk_order(&self) -> Vec<(EntityHandle, u16, u32)> {
        self.slots_from(0)
            .map(|(_, slot)| (slot.entity, slot.depth, slot.node))
            .collect()
    }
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
