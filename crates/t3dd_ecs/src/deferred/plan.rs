//! The node of plan of a point of application (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8), exclusive: in the
//! order of the key, for each record, the archetype of destination (by the edge kept), the
//! row of destination, the moves by swap it causes, and the handles of the pending entities.
//! It leaves, for each store of columns concerned, its list of steps, which its node replays
//! in parallel with the others; the table of the entities, the identities, the keyed stores
//! and the links are kept by the plan itself, which reads them for the records that follow
//! (the stores of identity, and of authority in a world in `remote`, are replayed at once for
//! the same reason). The node "entities and log" then writes the structure log and calls the
//! observers.
//!
//! A point where nothing waits reads one mark (`DeferredCells::waiting`), counts itself (which
//! closes the rounds left empty) and hands on the moves an immediate change left: no cell of
//! the stores is borrowed, no writer walked, nothing allocated. A point where something waits
//! begins a change of the stores, borrows the layouts, the table of the entities and the index
//! of the identities, and passes the writers in the order of the systems (all of them, unless
//! it stops on its way), one read of its state each, walking the blocks only of those whose
//! round is written; it closes the rounds left empty by counting itself, as a quiet point
//! does, without walking them. Its end borrows the log of each lane of the writers applied
//! and empties the queues those lanes filled, none other. The hooks add to it, unplugged, one
//! boolean (the mode of authority) and two options (the check of the records, the sinks) per
//! application; a lane writes nothing shared.

use core::any::Any;
use core::sync::atomic::Ordering;
use std::sync::Arc;

use atomic_refcell::{AtomicRef, AtomicRefMut};
use t3dd_base::FieldPath;
use t3dd_collections::BitSet;
use t3dd_reflect::value_as;

use crate::deferred::hooks::{
    AuthorityCheck, DeferredRecord, Hooks, IndexFate, RecordKind, RecordVerdict, SystemId,
};
use crate::deferred::lanes::{
    Item, Lane, LaneLog, Op, Record, WriterTable, pending_handle_of, pending_rank, round,
};
use crate::deferred::reach::{Reach, say_outside_reach};
use crate::deferred::values::{ValueQueue, leads_to_entity};
use crate::deferred::writer::QueryFilter;
use crate::entity::EntityHandle;
use crate::entity::observer::{AppliedFrom, StructureKind, StructureRecord};
use crate::entity::pairs::Linked;
use crate::entity::table::{EntityTable, Location};
use crate::entity::world::index_of;
use crate::entity::world::{
    World, WorldCells, WorldTally, arrive_adding, changes_bits, link_records, relocate_moved,
    replaces_held, step_archetype, step_archetype_adding,
};
use crate::event::EventKey;
use crate::event::presentation::RangedAt;
use crate::held::BYTE_BITS;
use crate::identity::stable_index::StableIndex;
use crate::identity::{Authority, StableIdentity};
use crate::registry::archetype::{ArchetypeGraph, EMPTY_ARCHETYPE};
use crate::registry::decl::{BundleValue, ComponentDecl, OnTargetDestroyed, Storage};
use crate::registry::error::EcsError;
use crate::registry::rules::EcsRules;
use crate::registry::{ArchetypeId, ComponentKey, KeyMap};
use crate::room_to_free::RoomToFree;
use crate::storage::{Change, RefTally, ReplaySource, SinkParts, StoreOp, ValueAt};

/// One insertion, as the plan reads it.
#[derive(Clone, Copy)]
struct Insertion {
    target: EntityHandle,
    location: Location,
    key: ComponentKey,
    index: u32,
    copy: bool,
    kind: RecordKind,
}

/// What an application did: what `World::write_queued_now` returns, and what the node
/// "entities and log" counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ApplyReport {
    /// The records of structure written to the log.
    pub records: u32,
    /// The entities created.
    pub created: u32,
    /// The entities destroyed, cascades included.
    pub destroyed: u32,
    /// The rows taken out of their place, one by one, by swap (a destruction, a move to
    /// another archetype or group).
    pub row_moves: u64,
    /// The archetypes emptied at once, their chunks to the reserve (a destruction in bulk of
    /// a whole archetype).
    pub cleared_archetypes: u32,
    /// The archetypes whose columns changed archetype without a copy (a marker added to or
    /// removed from a whole archetype).
    pub relabeled_archetypes: u32,
    /// The changes refused: a stale entity, a value refused, a check of the records, the
    /// authority of another machine, an identity already held.
    pub refused: u32,
}

impl ApplyReport {
    /// The two reports of two applications, added.
    pub(crate) fn merged(self, other: Self) -> Self {
        Self {
            records: self.records.saturating_add(other.records),
            created: self.created.saturating_add(other.created),
            destroyed: self.destroyed.saturating_add(other.destroyed),
            row_moves: self.row_moves.saturating_add(other.row_moves),
            cleared_archetypes: self
                .cleared_archetypes
                .saturating_add(other.cleared_archetypes),
            relabeled_archetypes: self
                .relabeled_archetypes
                .saturating_add(other.relabeled_archetypes),
            refused: self.refused.saturating_add(other.refused),
        }
    }
}

/// The entities that changed place in the application being made, for the observers of the
/// structure that ask for them (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 12): moved to another
/// archetype or group, or into the row of an entity that left. Written only once an observer
/// asked: a world where none asks writes no entry, and pays one test of a flag per move. The
/// keeper of the hierarchy, which every world holds, asks only while its table holds a node
/// (`keeper_rests`): a world without a tree writes no entry either.
#[derive(Default)]
pub(crate) struct MovedEntities {
    /// The observers registered that ask.
    askers: u32,
    /// Whether the keeper of the hierarchy, one of the askers, asks nothing for now.
    keeper_resting: bool,
    /// Whether a move writes its entity: some asker does not rest.
    writing: bool,
    entities: Vec<EntityHandle>,
}

impl MovedEntities {
    /// An observer asks for the list: from now on each move writes its entity.
    pub(crate) fn ask(&mut self) {
        self.askers = self.askers.saturating_add(1);
        self.follow_askers();
    }

    /// The keeper of the hierarchy rests (its table holds no node) or asks again: a move writes
    /// its entity while some other asker asks, or the keeper does.
    pub(crate) fn keeper_rests(&mut self, resting: bool) {
        self.keeper_resting = resting;
        self.follow_askers();
    }

    /// Whether a move writes its entity, from the askers.
    fn follow_askers(&mut self) {
        self.writing = self.askers > u32::from(self.keeper_resting);
    }

    /// `entity` changed place, written when an observer asks.
    pub(crate) fn note(&mut self, entity: EntityHandle) {
        if self.writing {
            self.entities.push(entity);
        }
    }

    /// Whether no entity is written.
    pub(crate) fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// The entities written, taken out with their room, for the observers to read.
    pub(crate) fn take(&mut self) -> Vec<EntityHandle> {
        core::mem::take(&mut self.entities)
    }

    /// The list `entities` given back, emptied, its room kept.
    pub(crate) fn give_back(&mut self, mut entities: Vec<EntityHandle>) {
        entities.clear();
        self.entities = entities;
    }

    /// The room of the list: what a test reads to know that no entry was ever written.
    #[cfg(test)]
    pub(crate) fn room(&self) -> usize {
        self.entities.capacity()
    }
}

/// What a plan refused, summed while it walks its writers and added to the tally of the world
/// once, where the plan ends (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 2): a plan that refuses
/// nothing writes nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PlanRefusals {
    /// The deferred changes refused (`deferred_refused`).
    refused: u64,
    /// The records refused for a value whose reference lies deeper than a path can name.
    values_refused: u64,
    /// The changes of an entity of another machine refused.
    authority_refused: u64,
    /// The records made while no row was said in a cut node, refused.
    rows_unsaid: u64,
}

impl PlanRefusals {
    /// Adds what the plan refused to `tally`, then forgets it: one comparison when it refused
    /// nothing.
    pub(crate) fn flush(&mut self, tally: &WorldTally) {
        if *self == Self::default() {
            return;
        }
        WorldTally::add(&tally.deferred_refused, self.refused);
        WorldTally::add(&tally.values_refused, self.values_refused);
        WorldTally::add(&tally.authority_refused, self.authority_refused);
        WorldTally::add(&tally.rows_unsaid, self.rows_unsaid);
        *self = Self::default();
    }
}

/// The queues of companions the plan filled in the lane of a block, and the count of those it
/// made there.
#[derive(Default)]
struct CompanionsFilled {
    /// The types whose queue took its first value from the plan.
    keys: Vec<ComponentKey>,
    /// The queues the plan made in the lane.
    made: usize,
}

impl CompanionsFilled {
    /// Names them in the log of the lane, `filled_values`, and gives the list a place for
    /// each queue made: they are emptied with the others; then empty, ready for the next
    /// block.
    fn name_in_lane(&mut self, log: &mut LaneLog) {
        if self.made > 0 {
            log.made_value_queues(core::mem::take(&mut self.made));
        }
        log.filled_values.append(&mut self.keys);
    }
}

/// What the world keeps of its applications between two, with its room.
#[derive(Default)]
pub(crate) struct ApplyState {
    /// The steps of each store of columns, by key, swapped with the cells at the end of a
    /// plan: their room goes back and forth.
    ops: Vec<Vec<StoreOp>>,
    /// The stores the last plan gave steps to.
    pub(crate) touched: Vec<ComponentKey>,
    touched_set: BitSet,
    /// The records of the application, for the log and the observers.
    pub(crate) records: Vec<StructureRecord>,
    /// The entities that changed place, for the observers that ask (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 12):
    /// filled by the plan and by the changes made at once.
    pub(crate) moved: MovedEntities,
    /// The entities an operation in bulk aims at, taken before any of them changes.
    list: Vec<EntityHandle>,
    /// The archetypes of the list, with the end of their entities in it.
    spans: Vec<(ArchetypeId, usize, bool)>,
    /// The types of the filter of an operation in bulk, resolved once.
    terms: Vec<FilterTerm>,
    cascade: Vec<EntityHandle>,
    /// The entities of a cascade of another machine, left as they are in `remote`.
    spared: Vec<EntityHandle>,
    doomed: BitSet,
    /// The types of links that hold a pair, in the order of their stable names, with the rule
    /// of each: found once per application, so that a destruction walks no type nothing links
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.18).
    occupied_links: Vec<(ComponentKey, OnTargetDestroyed)>,
    /// The keyed types that hold a value, found with them.
    occupied_keyed: Vec<ComponentKey>,
    /// The searches of the stores a destruction walks (`find_occupied_stores` past its first
    /// read), counted for the tests only.
    #[cfg(test)]
    store_finds: u64,
    /// The turns of the destructions over the stores of links and of keyed values, counted
    /// for the tests only.
    #[cfg(test)]
    store_turns: u64,
    /// The columns of the archetypes of a move, copied out of the graph.
    from_columns: Vec<ComponentKey>,
    to_columns: Vec<ComponentKey>,
    /// The types of a creation that ask for a companion, with their declaration, kept by its
    /// first walk so that the walk of the companions reads none again.
    asking: Vec<(ComponentKey, &'static ComponentDecl)>,
    /// The companions a creation adds (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 15), with the declaration of the
    /// type that asks.
    companions: Vec<(&'static ComponentDecl, ComponentKey)>,
    /// The dense types of a creation, companions included, sorted: the set its archetype is
    /// reached by at once (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 54).
    adding: Vec<ComponentKey>,
    /// The types a creation gives, one bit per type, only while it is read: a type given twice
    /// is refused when it is read (`003-architecture-crates-identites-et-stockage.md` precision 54). Empty between two creations.
    given: BitSet,
    /// The walks of the types of a creation in search of a type given twice, counted for the
    /// tests only.
    #[cfg(test)]
    double_walks: u64,
    /// The queues of companions the plan filled in the lane of the block being planned, and
    /// those it made there: named in the lane at the end of the block, for the application to
    /// empty them.
    filled: CompanionsFilled,
    /// The writers the plan applied: their queues are emptied by the node "entities and log".
    pub(crate) applied: Vec<u32>,
    /// Whether a plan waits for its node "entities and log".
    pub(crate) planned: bool,
    /// Where the last plan of application of the step open ended: its own version, or, when it
    /// stopped on its way, the version of the system of the first writer it did not reach.
    /// The changes of the nodes before it are applied, even if the step is abandoned, and their
    /// events ranged; an abandon keeps those nodes, and takes back the others (`011-api-publique.md` precision 24
    /// points 17 and 20). `None` out of a step, or before the first plan of the step.
    pub(crate) point_in_step: Option<u64>,
    /// What the plan running refused, for the tally of the world.
    pub(crate) refusals: PlanRefusals,
    pub(crate) report: ApplyReport,
    /// What the last call of `write_queued_now` applied, an error or not.
    pub(crate) last: ApplyReport,
    /// The room of its lists (`room`) when their bytes were last counted: an application that
    /// ends with another counts again, one that reallocated nothing counts nothing. The lists
    /// of the steps of the stores are apart: their bytes are a running sum
    /// (`WorldCells::apply_steps_bytes`), moved where they change (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
    /// precision 79 point 5).
    pub(crate) room_counted: usize,
    /// The counts of the bytes, for the tests of their cost.
    #[cfg(test)]
    pub(crate) held_counts: u32,
}

/// The room of the lists of a plan of application at the new keys of the types of a world
/// (`World::rekey`): a place for the steps of each store, by new key, and each set of bits or
/// list by type the world has too small.
pub(crate) struct ApplyRoom {
    ops: Vec<Vec<StoreOp>>,
    /// The set of the stores touched.
    touched: Option<BitSet>,
    /// The set of the types a creation gives.
    given: Option<BitSet>,
    /// The list of the queues of companions a block fills, a place per type.
    filled: Option<Vec<ComponentKey>>,
}

impl ApplyState {
    /// The room its lists need for `types` types at new keys, made by the first phase of
    /// `World::rekey`: `None` for a world that never applied deferred changes, whose first
    /// plan makes its lists as it would have; the set of the stores touched only when its own
    /// has less room.
    pub(crate) fn room_for(&self, types: usize) -> Option<ApplyRoom> {
        if self.ops.is_empty() {
            return None;
        }
        let room = |set: &BitSet| (set.capacity() < types).then(|| BitSet::with_capacity(types));
        Some(ApplyRoom {
            ops: (0..types).map(|_| Vec::new()).collect(),
            touched: room(&self.touched_set),
            given: room(&self.given),
            filled: (self.filled.keys.capacity() < types).then(|| Vec::with_capacity(types)),
        })
    }

    /// Follows the new keys of `map`, in the second phase of `World::rekey`: the steps of each
    /// store, empty out of an application, take the place of their type at its new key in the
    /// room `room_for` made, and each set of bits by type takes the one made beside, if any.
    /// The first application after it finds for each store the room it had, and allocates
    /// nothing more than before. Only exchanges: nothing that can fail, nothing allocated.
    pub(crate) fn rekey(&mut self, map: &KeyMap, room: ApplyRoom) {
        let ApplyRoom {
            ops,
            touched,
            given,
            filled,
        } = room;
        map.take_components(&mut self.ops, ops);
        if let Some(touched) = touched {
            self.touched_set = touched;
        }
        if let Some(given) = given {
            self.given = given;
        }
        if let Some(filled) = filled {
            self.filled.keys = filled;
        }
    }

    /// Drops what waits: a step left after a fault.
    pub(crate) fn clear(&mut self) {
        for ops in &mut self.ops {
            ops.clear();
        }
        self.touched.clear();
        self.touched_set.clear();
        self.doomed.clear();
        self.records.clear();
        self.moved.entities.clear();
        self.applied.clear();
        self.planned = false;
        self.report = ApplyReport::default();
    }

    /// Counts `n` changes refused, in the report of the application and in the refusals of
    /// the plan, added to the tally where the plan ends.
    fn count_refused(&mut self, n: u64) {
        self.report.refused = self
            .report
            .refused
            .saturating_add(t3dd_base::saturated_u32_of(n));
        self.refusals.refused = self.refusals.refused.saturating_add(n);
    }

    /// The room of the lists it keeps between two applications, the steps of each store apart
    /// (`WorldCells::apply_steps_bytes`): their capacities summed, a read per list, never a
    /// walk of the types. Moves when one of them reserves or reallocates.
    pub(crate) fn room(&self) -> usize {
        [
            self.ops.capacity(),
            self.touched.capacity(),
            self.records.capacity(),
            self.moved.entities.capacity(),
            self.list.capacity(),
            self.spans.capacity(),
            self.terms.capacity(),
            self.cascade.capacity(),
            self.spared.capacity(),
            self.occupied_links.capacity(),
            self.occupied_keyed.capacity(),
            self.from_columns.capacity(),
            self.to_columns.capacity(),
            self.asking.capacity(),
            self.companions.capacity(),
            self.adding.capacity(),
            self.filled.keys.capacity(),
            self.applied.capacity(),
            self.doomed.capacity(),
            self.touched_set.capacity(),
            self.given.capacity(),
        ]
        .iter()
        .fold(0_usize, |sum, &room| sum.wrapping_add(room))
    }

    /// Whether the bytes of its lists are to be counted again: their room moved since the last
    /// count.
    pub(crate) fn held_moved(&self) -> bool {
        self.room() != self.room_counted
    }

    /// The bytes of the lists of the steps of the stores, walked: what the running sum
    /// (`WorldCells::apply_steps_bytes`) is set to where the lists are exchanged whole (new
    /// keys), never at an application.
    pub(crate) fn steps_held(&self) -> u64 {
        self.ops
            .iter()
            .map(crate::held::held_by)
            .fold(0, u64::saturating_add)
    }

    /// The bytes it holds: every list it keeps between two applications, the steps of each
    /// store apart (`WorldCells::apply_steps_bytes`). A read per list, never a walk of the
    /// types.
    pub(crate) fn held(&self) -> u64 {
        use crate::held::room_of as bytes;
        let ops = bytes(&self.ops);
        let lists = [
            bytes(&self.touched),
            bytes(&self.records),
            bytes(&self.moved.entities),
            bytes(&self.list),
            bytes(&self.spans),
            bytes(&self.terms),
            bytes(&self.cascade),
            bytes(&self.spared),
            bytes(&self.occupied_links),
            bytes(&self.occupied_keyed),
            bytes(&self.from_columns),
            bytes(&self.to_columns),
            bytes(&self.asking),
            bytes(&self.companions),
            bytes(&self.adding),
            bytes(&self.filled.keys),
            bytes(&self.applied),
            // One bit per entry of each set of bits.
            self.doomed.capacity() / BYTE_BITS,
            self.touched_set.capacity() / BYTE_BITS,
            self.given.capacity() / BYTE_BITS,
        ];
        let total = lists
            .iter()
            .fold(ops, |sum, &bytes| sum.saturating_add(bytes));
        u64::try_from(total).unwrap_or(u64::MAX)
    }

    /// Gives back the room it keeps between two applications; returns the bytes given back.
    /// Nothing while a plan waits for its end: its steps and its records are still to come
    /// (`003-architecture-crates-identites-et-stockage.md` precision 23 point 9).
    pub(crate) fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        if self.planned {
            return 0;
        }
        let held = self.held();
        gone.empty(&mut self.ops);
        gone.empty(&mut self.touched);
        gone.empty_set(&mut self.touched_set);
        gone.empty(&mut self.records);
        gone.empty(&mut self.moved.entities);
        gone.empty(&mut self.list);
        gone.empty(&mut self.spans);
        gone.empty(&mut self.terms);
        gone.empty(&mut self.cascade);
        gone.empty(&mut self.spared);
        gone.empty(&mut self.occupied_links);
        gone.empty(&mut self.occupied_keyed);
        gone.empty_set(&mut self.doomed);
        gone.empty_set(&mut self.given);
        gone.empty(&mut self.from_columns);
        gone.empty(&mut self.to_columns);
        gone.empty(&mut self.asking);
        gone.empty(&mut self.companions);
        gone.empty(&mut self.adding);
        gone.empty(&mut self.filled.keys);
        gone.empty(&mut self.applied);
        held
    }
}

/// What a move of the plan pushes in its new row: the value recorded of a type (copied when
/// asked), in place of the one the row had, and the starting value of the companion added
/// with it.
#[derive(Clone, Copy, Default)]
struct Staged {
    value: Option<(ComponentKey, ValueAt, bool)>,
    /// Whether the row holds the type of `value` and it has a switch: its row moves with its
    /// switch and its mark, then takes the value, rather than being dropped and pushed again
    /// as at a birth (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22 (g)). A caller gives `held &&
    /// decl.toggle`; a change of group gives `decl.toggle` alone, the two being equal there:
    /// only a type the row holds changes its group. A type added gives `false`.
    keeps_switch: bool,
    companion: Option<(ComponentKey, ValueAt)>,
}

/// Queues, in the lane of `cx`, the starting value of the companion `companion` of the type
/// `asking` declares, for its store to push: the queue made at its first use in the lane, its
/// room kept from one application to the next; its first value since it was emptied, and the
/// queue when it is made, noted in `filled`. Returns where the value is.
fn queue_companion(
    cx: &LaneCx<'_>,
    cells: &WorldCells,
    asking: &ComponentDecl,
    companion: ComponentKey,
    filled: &mut CompanionsFilled,
) -> Result<ValueAt, EcsError> {
    let value = asking.ops().companion_value.ok_or(EcsError::WrongType)?;
    let make = cells.types.decl(companion)?.ops().queue;
    let cell = cx
        .lane
        .values
        .get(companion.index())
        .ok_or(EcsError::UnknownType)?;
    let mut queue = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
    let queue = match &mut *queue {
        Some(queue) => queue,
        empty => {
            filled.made = filled.made.saturating_add(1);
            empty.insert(make())
        }
    };
    let index = value(&mut |given| queue.push_source(given))?;
    if index == 0 {
        filled.keys.push(companion);
    }
    Ok(ValueAt {
        writer: cx.writer,
        lane: cx.lane_rank,
        index,
    })
}

/// The keys the plan reads and so replays at once: the stable identities, the types
/// `replace_recorded` (a value given is compared with the value held, `007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 11),
/// and, in a world in `remote`, the authority and the switch of the predicted entities.
#[derive(Clone, Copy)]
struct Inline<'a> {
    stable: Option<ComponentKey>,
    authority: Option<ComponentKey>,
    predicted: Option<ComponentKey>,
    /// Every key above, by key: one read per step (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 22 (g)).
    replayed: &'a BitSet,
}

impl Inline<'_> {
    /// Whether the steps of `key` are replayed at once.
    fn has(self, key: ComponentKey) -> bool {
        self.replayed.contains(key.index())
    }
}

/// The lane being applied.
struct LaneCx<'l> {
    system: SystemId,
    writer: u32,
    lane_rank: u32,
    lane: &'l Lane,
    items: &'l [Item],
    paths: &'l [FieldPath],
    pending: &'l [EntityHandle],
}

/// Where the plan reads the value an entity holds of a type: its row, or its keyed store.
#[derive(Clone, Copy)]
enum HeldAt {
    Row(Location),
    Keyed(EntityHandle),
}

/// The entity `handle` stands for: a pending entity of the lane takes its handle.
fn resolved(pending: &[EntityHandle], handle: EntityHandle) -> EntityHandle {
    match pending_rank(handle) {
        Some(rank) => pending
            .get(usize::try_from(rank).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or(EntityHandle::DANGLING),
        None => handle,
    }
}

/// The pending entities a record creates: the rank of the first, their count, and whether the
/// creation is valid; `None` for a record that creates nothing.
fn created(op: Op) -> Option<(u32, u32, bool)> {
    match op {
        Op::Create { pending, valid, .. } => Some((pending, 1, valid)),
        Op::CreateMany {
            pending, n, valid, ..
        } => Some((pending, n, valid)),
        _ => None,
    }
}

/// The queue of one type of a lane, held in exclusive mode while a replay reads it.
type HeldQueue<'a> = AtomicRefMut<'a, Option<Box<dyn ValueQueue>>>;

/// The queue of `key` among `values`, kept borrowed in `held` under `owner`: borrowed again only
/// when the owner changes, so that a run of values of one owner borrows once.
fn held_queue<'h, 'v: 'h, O: Copy + PartialEq>(
    held: &'h mut Option<(O, HeldQueue<'v>)>,
    owner: O,
    values: &'v [crate::deferred::lanes::ValueCell],
    key: ComponentKey,
) -> Result<&'h mut dyn ValueQueue, EcsError> {
    if held.as_ref().map(|(current, _)| *current) != Some(owner) {
        *held = None;
        let cell = values.get(key.index()).ok_or(EcsError::UnknownType)?;
        *held = Some((owner, cell.try_borrow_mut().map_err(|_| EcsError::Busy)?));
    }
    held.as_mut()
        .and_then(|(_, queue)| queue.as_deref_mut())
        .ok_or(EcsError::NoComponent)
}

/// What an inline replay reads: the lane being applied, and the sink of the store when the
/// world has sinks (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 4 (1)): a row the replay at once drops
/// goes to it, as a node of store hands it; its cell borrowed only by a step that drops a row.
struct LaneSource<'l> {
    lane: &'l Lane,
    paths: &'l [FieldPath],
    held: Option<(ComponentKey, HeldQueue<'l>)>,
    /// The cells of the world, the store replayed and whether the world has sinks.
    sinks: (&'l WorldCells, ComponentKey, bool),
    sink: Option<AtomicRefMut<'l, Option<crate::storage::SinkSlot>>>,
}

impl<'l> LaneSource<'l> {
    /// The queue of `key`, held; its pending entities were replaced when its block was planned.
    fn queue(&mut self, key: ComponentKey) -> Result<&mut dyn ValueQueue, EcsError> {
        held_queue(&mut self.held, key, &self.lane.values, key)
    }
}

impl ReplaySource for LaneSource<'_> {
    fn value(&mut self, key: ComponentKey, at: ValueAt) -> Result<&mut dyn Any, EcsError> {
        self.queue(key)?
            .slot_mut(at.index)
            .ok_or(EcsError::NoComponent)
    }

    fn copy(&mut self, key: ComponentKey, at: ValueAt) -> Result<&mut dyn Any, EcsError> {
        self.queue(key)?.copy_to_spare(at.index)
    }

    fn path(&self, at: ValueAt) -> Result<FieldPath, EcsError> {
        self.paths
            .get(usize::try_from(at.index).unwrap_or(usize::MAX))
            .copied()
            .ok_or(EcsError::NoSuchRow)
    }

    fn sink(&mut self) -> Result<Option<SinkParts<'_>>, EcsError> {
        if self.sink.is_none() {
            let (cells, key, any_sink) = self.sinks;
            self.sink = sink_of(cells, any_sink, key)?;
        }
        Ok(self
            .sink
            .as_mut()
            .and_then(|slot| slot.as_mut())
            .map(crate::storage::SinkSlot::parts))
    }
}

/// The sink of the store of `key` in `cells`, borrowed for a replay, when the world has sinks
/// (`any_sink`): none otherwise, and no borrow.
fn sink_of(
    cells: &WorldCells,
    any_sink: bool,
    key: ComponentKey,
) -> Result<Option<AtomicRefMut<'_, Option<crate::storage::SinkSlot>>>, EcsError> {
    if !any_sink {
        return Ok(None);
    }
    match cells.deferred.sinks.get(key.index()) {
        Some(cell) => {
            let slot = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
            Ok(slot.is_some().then_some(slot))
        }
        None => Ok(None),
    }
}

/// Takes the value of `entity` out of the keyed store of `key` and hands it to the sink of that
/// store, when it has one; drops it otherwise. Whether the entity had a value.
fn take_keyed(
    cells: &WorldCells,
    any_sink: bool,
    key: ComponentKey,
    entity: EntityHandle,
) -> Result<bool, EcsError> {
    let mut store = cells
        .keyed(key)?
        .try_borrow_mut()
        .map_err(|_| EcsError::Busy)?;
    let mut sink = sink_of(cells, any_sink, key)?;
    let Some(slot) = sink.as_mut().and_then(|slot| slot.as_mut()) else {
        return Ok(store.remove(entity));
    };
    slot.scratch.clear();
    let had = store.take_into(entity, &mut *slot.scratch)?;
    if had {
        slot.sink.as_sink().take_row(entity, &mut *slot.scratch, 0);
    }
    slot.scratch.clear();
    Ok(had)
}

/// Fixed (structure): what a refusal names when the system says it destroys no entity.
const DESTRUCTION: &str = "the destruction of an entity";

/// The plan of one application, with everything it holds.
struct Planner<'a> {
    cells: &'a WorldCells,
    /// The rules of the world: what the archetypes the plan makes are made with.
    rules: &'a EcsRules,
    change: Change<'a>,
    graph: AtomicRefMut<'a, ArchetypeGraph>,
    entities: AtomicRefMut<'a, EntityTable>,
    index: AtomicRefMut<'a, StableIndex>,
    st: &'a mut ApplyState,
    hooks: &'a mut Hooks,
    node: u32,
    inline: Inline<'a>,
    /// Whether a check of the records is plugged: read once.
    check: bool,
    /// The system of the first writer a plan stopped on its way did not reach: its node and
    /// those after it are taken back if the step is abandoned, and play their changes again.
    first_not_reached: Option<SystemId>,
    /// The archetype a destruction in bulk empties at once: its rows are not taken one by one.
    clearing: Option<ArchetypeId>,
    /// Whether the stores of links and of keyed values that hold something are found for this
    /// application (`find_occupied_stores`): false at its start, and again when the plan fills an
    /// empty one. Never kept from one application to the next, which immediate changes, a
    /// change of keys or a trim may come between.
    stores_found: bool,
    /// Whether the walk of the references refused a value of the record being planned (a
    /// reference deeper than a path can name): the record is refused when it is kept
    /// (`keeps`), after the check of the records.
    refusing: bool,
    /// The stable name of the system of the writer being planned: what a refused identity
    /// names as its author.
    writer_name: &'static str,
    /// Whether the records are checked against what their system says it reaches
    /// (`World::checks_reach`): read once.
    checks_reach: bool,
    /// Whether a step is open: an event ranged at the boundary is of the next one.
    in_step: bool,
    /// What the system of the writer being planned says it reaches, when it is checked.
    reach: Option<Arc<Reach>>,
}

/// Who ends an application planned and not finished (`World::end_application`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ending {
    /// `World::write_queued_now`: what it did is part of the report of that call.
    Queued,
    /// The boundary, before it runs the commands sent.
    Boundary,
    /// A step abandoned: ended whatever store fails.
    Abandoned,
}

impl World {
    /// The node of plan: plans every record waiting in the lanes of the writers whose round
    /// is written, in the order of the key, and leaves the steps of each store. `Busy` when a
    /// cell is borrowed elsewhere (a defect of ordering, never a race).
    ///
    /// A point where nothing waits has no plan (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §5): one read of
    /// `DeferredCells::waiting`, and the point ends. It closes the rounds begun and left
    /// empty by counting itself among the points passed, marks where the step is, and gives
    /// the observers the moves an earlier change left them; it borrows no cell, walks no
    /// writer, and its node "entities and log" ends at its first read.
    pub(crate) fn plan_application(&mut self) -> Result<(), EcsError> {
        if self.apply.planned {
            return Err(EcsError::Busy);
        }
        let deferred = &self.cells.deferred;
        // The mark, read before it is written: a point with nothing waiting writes nothing
        // shared. No task writes it meanwhile (the node is exclusive): taken down below by a
        // store, not an exchange.
        if !deferred.waiting.load(Ordering::Acquire) {
            deferred.pass_point();
            if self.step.is_some() {
                // Nothing of the nodes before it waits: an abandon keeps them.
                self.apply.point_in_step = Some(self.version);
            }
            self.notify_moves();
            return Ok(());
        }
        // Taken down at once: a block that leaves a record after it raises it again, for the
        // next point.
        deferred.waiting.store(false, Ordering::Release);
        let planned = self.plan_waiting();
        if planned.is_err() {
            // The writers the plan did not reach, or the whole of it stopped before any: what
            // they recorded waits for the next point.
            self.cells.deferred.waiting.store(true, Ordering::Release);
            // The room its lists took before it stopped, counted as at the end of a plan.
            if self.apply.held_moved() {
                self.note_apply_held();
            }
        }
        planned
    }

    /// `plan_application`, past the read that says something waits.
    fn plan_waiting(&mut self) -> Result<(), EcsError> {
        let node = self.step.map_or(0, |step| {
            t3dd_base::saturated_u32_of(self.version.saturating_sub(step.start.0))
        });
        let version = self.version;
        let checks_reach = self.checks_reach();
        let step_start = self.step.map(|step| step.start.0);
        let World {
            cells,
            rules,
            apply,
            hooks,
            ..
        } = self;
        let cells: &WorldCells = cells;
        apply.touched.clear();
        let types = cells.types.len();
        if apply.ops.len() < types {
            apply.ops.resize_with(types, Vec::new);
        }
        if apply.touched_set.capacity() < types {
            apply.touched_set = BitSet::with_capacity(types);
        }
        if apply.given.capacity() < types {
            apply.given = BitSet::with_capacity(types);
        }
        // A place per type: the queues of companions a block fills name each type once. A
        // list with that room already is left as it is.
        apply
            .filled
            .keys
            .reserve_exact(types.saturating_sub(apply.filled.keys.len()));
        apply.report = ApplyReport::default();
        let table = cells
            .deferred
            .writers
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let remote = matches!(rules.authority_check, AuthorityCheck::Remote);
        let inline = Inline {
            stable: cells.stable_key,
            authority: remote.then_some(cells.authority_key).flatten(),
            predicted: remote.then_some(cells.predicted_key).flatten(),
            replayed: if remote {
                &cells.replayed_remote
            } else {
                &cells.replayed
            },
        };
        let check = hooks.record_check.is_some();
        let mut planner = Planner {
            cells,
            rules,
            change: cells.stores.begin_change(version)?,
            graph: cells.archetypes_mut()?,
            entities: cells.entities_mut()?,
            index: cells.index_mut()?,
            st: apply,
            hooks,
            node,
            inline,
            check,
            first_not_reached: None,
            clearing: None,
            stores_found: false,
            refusing: false,
            writer_name: "",
            checks_reach,
            in_step: step_start.is_some(),
            reach: None,
        };
        let planned = planner.plan_writers(&table);
        let first_not_reached = planner.first_not_reached;
        drop(table);
        // Even a plan stopped on its way gives its steps to the stores: the rows it moved in
        // the layouts are moved in the columns too, by the nodes of the stores or by the end
        // of the application (`003-architecture-crates-identites-et-stockage.md` precision 23 point 1).
        let finished = planner.finish();
        apply.refusals.flush(&cells.tally);
        if let Some(start) = step_start
            && apply.planned
        {
            // Planned, even on its way: an abandon ends it, and keeps the nodes before it, but
            // for those of the writers it did not reach, which are taken back and play their
            // changes again (`011-api-publique.md` precision 24 point 20).
            let reached = first_not_reached.map_or(version, |system| {
                start.saturating_add(u64::from(system.0.0)).min(version)
            });
            apply.point_in_step = Some(reached);
        }
        planned.and(finished)
    }

    /// Ends the application planned and not finished, if any: each store replays the steps
    /// it has left, then the records go to the log and the observers. A store that fails keeps
    /// its steps for the next call and the application waits (`Busy` when a store is read
    /// elsewhere); for a step abandoned (`Ending::Abandoned`), the other stores are replayed all
    /// the same and the application ends. Ended by `write_queued_now` (`Ending::Queued`), what it
    /// did is added to the report `last_apply_report` reads before any observer is called: one
    /// that panics takes nothing from it.
    pub(crate) fn end_application(&mut self, by: Ending) -> Result<ApplyReport, EcsError> {
        if !self.apply.planned {
            return Ok(ApplyReport::default());
        }
        let touched = core::mem::take(&mut self.apply.touched);
        let mut replayed = Ok(());
        for &key in &touched {
            let outcome = self.cells.replay_store(key);
            if replayed.is_ok() {
                replayed = outcome;
            }
        }
        self.apply.touched = touched;
        if replayed.is_err() && by != Ending::Abandoned {
            return replayed.map(|()| ApplyReport::default());
        }
        let closed = self.close_application();
        if let Ok(report) = closed {
            if by == Ending::Queued {
                self.apply.last = self.apply.last.merged(report);
            }
            self.tell_application();
        }
        replayed.and(closed)
    }

    /// The node "entities and log": the records of the application written to the structure
    /// log and given to the observers, the queues of the writers applied emptied; returns what
    /// the application did.
    pub(crate) fn finish_application(&mut self) -> Result<ApplyReport, EcsError> {
        if !self.apply.planned {
            return Ok(ApplyReport::default());
        }
        let report = self.close_application()?;
        self.tell_application();
        Ok(report)
    }

    /// The first half of `finish_application`, for the application planned: the queues of the
    /// writers applied emptied and its report closed, the observers not called yet.
    fn close_application(&mut self) -> Result<ApplyReport, EcsError> {
        {
            let table = self
                .cells
                .deferred
                .writers
                .try_borrow()
                .map_err(|_| EcsError::Busy)?;
            for &id in &self.apply.applied {
                let Some(writer) = table.writers.get(usize::try_from(id).unwrap_or(usize::MAX))
                else {
                    continue;
                };
                let sent = writer.sent.load(Ordering::Acquire);
                // The room each lane reached, noted before it is emptied: the lanes are evened
                // when a mark rose (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 84).
                let mut marks = writer.marks();
                let mut rose = marks.as_ref().is_some_and(|(_, uneven)| *uneven);
                for lane in &writer.lanes {
                    if let Ok(mut log) = lane.log.try_borrow_mut() {
                        if let Some((marks, _)) = marks.as_mut() {
                            rose |= marks.note_lane(lane, &log);
                        }
                        lane.clear_filled(&mut log);
                        if !sent {
                            log.clear();
                        }
                    }
                }
                if rose && let Some((marks, _)) = &marks {
                    writer.raise_lanes(marks, self.types());
                }
                if !sent {
                    writer.state.store(round::IDLE, Ordering::Release);
                }
            }
        }
        self.apply.applied.clear();
        self.apply.planned = false;
        // The references the nodes of store left (a field the value had not): refused. Read
        // before it is exchanged: an application rarely leaves one.
        let skipped = &self.cells.deferred.refs_skipped;
        if skipped.load(Ordering::Acquire) > 0 {
            let skipped = skipped.swap(0, Ordering::AcqRel);
            self.apply.count_refused(skipped);
            self.apply.refusals.flush(&self.cells.tally);
        }
        self.apply.report.records = t3dd_base::saturated_u32(self.apply.records.len());
        Ok(self.apply.report)
    }

    /// The second half of `finish_application`: the records of the application closed go to
    /// the structure log and to the observers.
    fn tell_application(&mut self) {
        let mut records = core::mem::take(&mut self.apply.records);
        if !records.is_empty() {
            self.notify(&records, AppliedFrom::StepPoint);
        } else {
            // A change of group alone writes no record: its moves are said all the same.
            self.notify_moves();
        }
        records.clear();
        self.apply.records = records;
        // The bytes of the lists, counted again only when one changed its room: once per
        // application, in a step or out of one, never a walk otherwise.
        if self.apply.held_moved() {
            self.note_apply_held();
        }
    }
}

impl WorldCells {
    /// Moves the running sum of the bytes of the lists of the steps of the stores
    /// (`apply_steps_bytes`) by a list whose room went from `before` steps to `after`: nothing
    /// when it did not move. By the plan alone, in its exclusive node.
    fn steps_resized(&self, before: usize, after: usize) {
        if before == after {
            return;
        }
        let bytes = |steps: usize| crate::held::bytes_of(steps, size_of::<StoreOp>());
        let held = &self.apply_steps_bytes;
        let now = held.load(Ordering::Relaxed);
        held.store(
            now.saturating_add(bytes(after))
                .saturating_sub(bytes(before)),
            Ordering::Relaxed,
        );
    }

    /// The node of the store of `key`: replays the steps the last plan left it, then empties
    /// them, their room kept. Nothing to do costs one borrow.
    pub(crate) fn replay_store(&self, key: ComponentKey) -> Result<(), EcsError> {
        let cell = self
            .deferred
            .store_ops
            .get(key.index())
            .ok_or(EcsError::UnknownType)?;
        let mut ops = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        if ops.is_empty() {
            return Ok(());
        }
        let table = self
            .deferred
            .writers
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let sink = match self.deferred.sinks.get(key.index()) {
            Some(cell) => {
                let slot = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
                slot.is_some().then_some(slot)
            }
            None => None,
        };
        let mut source = NodeSource {
            table: &table,
            held: None,
            sink,
        };
        let version = self.deferred.version.load(Ordering::Acquire);
        let mut done = 0;
        let mut skipped = 0_u32;
        let replayed = self
            .stores
            .replay(key, version, &ops, &mut source, &mut done, &mut skipped);
        // The steps done leave, the others wait for the next replay: a replay that failed
        // resumes where it stopped, never from the start (`003-architecture-crates-identites-et-stockage.md` precision 23 point 1).
        ops.drain(..done);
        if skipped > 0 {
            self.deferred
                .refs_skipped
                .fetch_add(u64::from(skipped), Ordering::AcqRel);
        }
        replayed
    }

    /// The count of steps the last plan left the store of `key`: the cost a node of store
    /// gives its plan.
    pub(crate) fn store_steps(&self, key: ComponentKey) -> u32 {
        self.deferred
            .store_ops
            .get(key.index())
            .and_then(|cell| cell.try_borrow().ok())
            .map_or(0, |ops| t3dd_base::saturated_u32(ops.len()))
    }
}

/// What a node of store reads: the queues of its type in the lanes of every writer.
struct NodeSource<'s> {
    table: &'s WriterTable,
    held: Option<((u32, u32), HeldQueue<'s>)>,
    sink: Option<AtomicRefMut<'s, Option<crate::storage::SinkSlot>>>,
}

impl<'s> NodeSource<'s> {
    /// The lane of `at`.
    fn lane(&self, at: ValueAt) -> Result<&'s Lane, EcsError> {
        self.table
            .writers
            .get(usize::try_from(at.writer).unwrap_or(usize::MAX))
            .and_then(|writer| {
                writer
                    .lanes
                    .get(usize::try_from(at.lane).unwrap_or(usize::MAX))
            })
            .ok_or(EcsError::NoSuchRow)
    }

    /// The queue of `key` in the lane of `at`; its pending entities were replaced when its
    /// block was planned.
    fn queue(&mut self, key: ComponentKey, at: ValueAt) -> Result<&mut dyn ValueQueue, EcsError> {
        let lane = self.lane(at)?;
        held_queue(&mut self.held, (at.writer, at.lane), &lane.values, key)
    }
}

impl ReplaySource for NodeSource<'_> {
    fn value(&mut self, key: ComponentKey, at: ValueAt) -> Result<&mut dyn Any, EcsError> {
        self.queue(key, at)?
            .slot_mut(at.index)
            .ok_or(EcsError::NoComponent)
    }

    fn copy(&mut self, key: ComponentKey, at: ValueAt) -> Result<&mut dyn Any, EcsError> {
        self.queue(key, at)?.copy_to_spare(at.index)
    }

    fn path(&self, at: ValueAt) -> Result<FieldPath, EcsError> {
        let lane = self.lane(at)?;
        let log: AtomicRef<'_, LaneLog> = lane.log.try_borrow().map_err(|_| EcsError::Busy)?;
        log.paths
            .get(usize::try_from(at.index).unwrap_or(usize::MAX))
            .copied()
            .ok_or(EcsError::NoSuchRow)
    }

    fn sink(&mut self) -> Result<Option<SinkParts<'_>>, EcsError> {
        Ok(self
            .sink
            .as_mut()
            .and_then(|slot| slot.as_mut())
            .map(crate::storage::SinkSlot::parts))
    }
}

impl Planner<'_> {
    /// Plans every writer whose round is written, in the order of the systems, its blocks in
    /// order. A round left `OPEN` holds nothing (a record or a refusal writes it): it is not
    /// walked, and the point closes it by counting itself once every writer is reached.
    fn plan_writers(&mut self, table: &WriterTable) -> Result<(), EcsError> {
        for (at, &id) in table.order.iter().enumerate() {
            let Some(writer) = table.writers.get(usize::try_from(id).unwrap_or(usize::MAX)) else {
                continue;
            };
            if writer.state.load(Ordering::Acquire) != round::WRITTEN {
                continue;
            }
            let current = writer.round.load(Ordering::Acquire);
            let Ok(cases) = writer.cases.try_borrow() else {
                // This writer is not reached: it waits, written, for the next application, and
                // in a step abandoned its system and those after it are taken back (`011-api-publique.md` precision 24 point 20).
                self.first_not_reached = Some(writer.system);
                close_open_before(table, at);
                return Err(EcsError::Busy);
            };
            let (name, reach) = writer.round_said();
            self.writer_name = name;
            if self.checks_reach {
                self.reach = reach.cloned();
            }
            let mut outcome = Ok(());
            for case in cases.read_in_order() {
                if !case.written {
                    continue;
                }
                let Some(span) = case.value().copied() else {
                    outcome = outcome.and(Err(EcsError::Busy));
                    continue;
                };
                if span.round != current || span.start >= span.end {
                    continue;
                }
                // Past a failure, the blocks left are not planned: refused and counted.
                if outcome.is_err() {
                    self.refused_n(span.end - span.start);
                    continue;
                }
                outcome = match writer
                    .lanes
                    .get(usize::try_from(span.participant).unwrap_or(usize::MAX))
                {
                    Some(lane) => self.plan_block(
                        writer.system,
                        id,
                        span.participant,
                        lane,
                        (span.start, span.end),
                    ),
                    None => {
                        self.refused_n(span.end - span.start);
                        Err(EcsError::NoSuchRow)
                    }
                };
            }
            // Every record of the round counted, with those refused when they were written, and
            // apart those refused for a row not said, with the first system that made one.
            for lane in &writer.lanes {
                let Ok(log) = lane.log.try_borrow() else {
                    continue;
                };
                if log.refused > 0 {
                    self.refused_n(log.refused);
                }
                if log.rows_unsaid > 0 {
                    let refusals = &mut self.st.refusals;
                    refusals.rows_unsaid = refusals
                        .rows_unsaid
                        .saturating_add(u64::from(log.rows_unsaid));
                    // Kept once: the first system whose records were refused so.
                    let _first = self.cells.tally.rows_unsaid_first.set(name);
                }
            }
            // Applied even when the plan stopped in it: what was planned is never planned
            // again, what was not is dropped with its lanes, counted (`003-architecture-crates-identites-et-stockage.md` precision 23 point 1).
            writer.state.store(round::APPLIED, Ordering::Release);
            self.st.applied.push(id);
            if outcome.is_err() {
                // The writers left are not reached: they wait for the next application, never
                // refused; in a step abandoned, their systems are taken back and play them
                // again (`011-api-publique.md` precision 24 point 20). Those whose round is open count, read at the
                // points passed before this one, which is not counted.
                let points = self.cells.deferred.points();
                self.first_not_reached = table
                    .order
                    .iter()
                    .skip(at.saturating_add(1))
                    .filter_map(|&next| table.writers.get(usize::try_from(next).ok()?))
                    .find(|next| next.in_round(points))
                    .map(|next| next.system);
                close_open_before(table, at);
                return outcome;
            }
        }
        // Every writer reached: the rounds left open close.
        self.cells.deferred.pass_point();
        Ok(())
    }

    /// Plans the records `range` of `lane`, in the order of their key (sorted when the task
    /// closed the block); the handles of the entities it creates taken first, in order, so
    /// that a reference to one made in the block finds it.
    /// A block stopped on its way counts the records it did not plan (the failing one
    /// included) as refused.
    fn plan_block(
        &mut self,
        system: SystemId,
        writer: u32,
        lane_rank: u32,
        lane: &Lane,
        range: (u32, u32),
    ) -> Result<(), EcsError> {
        let mut planned = 0_u32;
        let outcome = self.plan_block_records(system, writer, lane_rank, lane, range, &mut planned);
        if outcome.is_err() {
            self.refused_n(range.1.saturating_sub(range.0).saturating_sub(planned));
            self.release_unplanned(lane, range, planned);
        }
        outcome
    }

    /// Gives back the handles the block reserved for its creations that were not planned
    /// (from the record that failed on): nothing will place them, and the index of an entity
    /// is never lost to a plan that stopped.
    fn release_unplanned(&mut self, lane: &Lane, (start, end): (u32, u32), planned: u32) {
        let (Ok(log), Ok(pending)) = (lane.log.try_borrow(), lane.pending.try_borrow()) else {
            return;
        };
        let from = usize::try_from(start.saturating_add(planned)).unwrap_or(usize::MAX);
        let to = usize::try_from(end).unwrap_or(usize::MAX);
        let Some(records) = log.records.get(from..to) else {
            return;
        };
        for record in records {
            let Some((first, count, _)) = created(record.op) else {
                continue;
            };
            for at in 0..count {
                let rank = usize::try_from(first.saturating_add(at)).unwrap_or(usize::MAX);
                let Some(&handle) = pending.get(rank) else {
                    continue;
                };
                // Only a handle still reserved: one placed belongs to its entity. Checked as
                // reserved just before, a refusal of its release would be a defect: said.
                if self.entities.locate(handle) == Err(EcsError::Reserved)
                    && self.entities.release(handle).is_err()
                {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "ecs.reserved_kept: a handle reserved by a stopped plan could not be given back"
                    );
                }
            }
        }
    }

    /// `plan_block`, counting in `planned` the records planned.
    fn plan_block_records(
        &mut self,
        system: SystemId,
        writer: u32,
        lane_rank: u32,
        lane: &Lane,
        (start, end): (u32, u32),
        planned: &mut u32,
    ) -> Result<(), EcsError> {
        let mut log = lane.log.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        let LaneLog {
            records,
            items,
            paths,
            next_pending,
            ..
        } = &mut *log;
        let start = usize::try_from(start).map_err(|_| EcsError::Full)?;
        let end = usize::try_from(end).map_err(|_| EcsError::Full)?;
        let records = records.get(start..end).ok_or(EcsError::NoSuchRow)?;
        let mut pending = lane.pending.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        let wanted = usize::try_from(*next_pending).map_err(|_| EcsError::Full)?;
        if pending.len() < wanted {
            pending.resize(wanted, EntityHandle::DANGLING);
        }
        for record in records.iter() {
            let Some((first, count, valid)) = created(record.op) else {
                continue;
            };
            for at in 0..count {
                let rank = usize::try_from(first.saturating_add(at)).map_err(|_| EcsError::Full)?;
                // The bound of the entities reached: this creation is refused and counted, the
                // plan goes on (`003-architecture-crates-identites-et-stockage.md` precision 23 point 1).
                let handle = if valid {
                    self.entities.reserve().unwrap_or(EntityHandle::DANGLING)
                } else {
                    EntityHandle::DANGLING
                };
                if let Some(slot) = pending.get_mut(rank) {
                    *slot = handle;
                }
            }
        }
        let cx = LaneCx {
            system,
            writer,
            lane_rank,
            lane,
            items: items.as_slice(),
            paths: paths.as_slice(),
            pending: pending.as_slice(),
        };
        let mut outcome = Ok(());
        let mut rest = records;
        while let Some(first) = rest.first() {
            let done = match first.op {
                // The events emitted one after the other, of one type and by one way, are ranged
                // together.
                Op::Emit {
                    event, declared, ..
                } => {
                    let group = rest
                        .iter()
                        .position(|record| !emits(record.op, event, declared))
                        .unwrap_or(rest.len());
                    let emitted = rest.get(..group).unwrap_or_default();
                    let (taken, result) = if self.may_emit(event, declared, emitted.len()) {
                        self.plan_emits(&cx, event, emitted)
                    } else {
                        (emitted.len(), Ok(()))
                    };
                    *planned = planned.saturating_add(t3dd_base::saturated_u32(taken));
                    outcome = result;
                    group
                }
                op => {
                    outcome = self.resolve_record(&cx, op).and_then(|refusing| {
                        self.refusing = refusing;
                        let planned = self.plan_record(&cx, op);
                        self.refusing = false;
                        planned
                    });
                    if outcome.is_ok() {
                        *planned += 1;
                    }
                    1
                }
            };
            if outcome.is_err() {
                break;
            }
            rest = rest.get(done..).unwrap_or_default();
        }
        // The queues of companions the plan filled first, emptied with the others, even when
        // the block stopped on its way: their values are in the lane.
        self.st.filled.name_in_lane(&mut log);
        outcome
    }

    /// Plans `group`, events of the type `event` emitted one after the other in the lane of
    /// `cx`: the queue of the lane borrowed once, the ring of the type once. Returns how many
    /// were planned, and the error that stopped the group, if one did.
    fn plan_emits(
        &mut self,
        cx: &LaneCx<'_>,
        event: EventKey,
        group: &[Record],
    ) -> (usize, Result<(), EcsError>) {
        let Some(cell) = cx.lane.events.get(event.index()) else {
            return (0, Err(EcsError::UnknownType));
        };
        let Ok(mut queue) = cell.try_borrow_mut() else {
            return (0, Err(EcsError::Busy));
        };
        match queue.as_deref_mut() {
            Some(queue) => {
                let version = self.change.version();
                let at = RangedAt::of(&self.cells.run_versions, self.in_step);
                let events = &self.cells.events;
                events.take_group(event, queue, group, version, at)
            }
            None => (group.len(), Ok(())),
        }
    }

    /// Replaces the pending entities held by the values `op` names, just before it is planned:
    /// each value is walked once, before anything reads it (a value copied many times, or read
    /// by a replay, is read after its record is planned). Whether the walk refused one of them
    /// (a reference deeper than a path can name): the record is then refused when it is kept
    /// (`keeps`). Nothing for a world without a type that may hold a reference. A reference to
    /// the pending entity of a creation refused afterwards (by the walk, the check of the
    /// records or the bound of the entities) keeps the handle reserved for it, given back with
    /// the refusal: a stale handle, as any handle of an entity destroyed.
    fn resolve_record(&self, cx: &LaneCx<'_>, op: Op) -> Result<bool, EcsError> {
        if !self.cells.deferred.any_references {
            return Ok(false);
        }
        match op {
            Op::Create { items, count, .. } | Op::CreateMany { items, count, .. } => {
                // A range out of the lane is refused by the plan of the record.
                let named = item_range(cx.items, items, count).unwrap_or(&[]);
                // The first value refused refuses the record: the others need no walk.
                for item in named {
                    if self.resolve_value(cx, item.key, item.index)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Op::Insert { key, index, .. }
            | Op::Relate { key, index, .. }
            | Op::InsertMatching { key, index, .. }
            | Op::Regroup { key, index, .. } => self.resolve_value(cx, key, index),
            _ => Ok(false),
        }
    }

    /// Replaces the pending entities held by the value `index` of the type `key` of the lane
    /// of `cx`, when the type may hold references: through the table of the freeze, one read
    /// per value entered, the parts that hold none never looked at (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md
    /// precision 34 point 12). Whether the walk refused the value.
    fn resolve_value(
        &self,
        cx: &LaneCx<'_>,
        key: ComponentKey,
        index: u32,
    ) -> Result<bool, EcsError> {
        let table = self.cells.types.reference_table();
        if !table.may_hold(key) {
            return Ok(false);
        }
        let Some(cell) = cx.lane.values.get(key.index()) else {
            return Ok(false);
        };
        let mut queue = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        Ok(queue
            .as_deref_mut()
            .and_then(|queue| queue.value_mut(index))
            .is_some_and(|value| {
                table
                    .map_references(key, value, &mut |handle| resolved(cx.pending, handle))
                    .is_err()
            }))
    }

    /// Counts one change refused for a value whose reference lies deeper than a path can name
    /// (`values_refused`), said in the journal as a refused identity is.
    fn value_refused(&mut self) {
        self.refused();
        let refusals = &mut self.st.refusals;
        refusals.values_refused = refusals.values_refused.saturating_add(1);
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            line = crate::deferred::VALUE_REFUSED_LINE,
            "a value holds a reference to an entity deeper than a path to a field can name; its change was refused"
        );
    }

    /// Counts `n` changes refused.
    fn refused_n(&mut self, n: u32) {
        self.st.count_refused(u64::from(n));
    }

    /// Counts one row taken out of its place.
    fn moved_one(&mut self) {
        self.st.report.row_moves = self.st.report.row_moves.saturating_add(1);
    }

    /// Counts one change refused.
    fn refused(&mut self) {
        self.refused_n(1);
    }

    /// Whether the check of the records keeps `record` of `system`.
    /// Then, a record kept whose value the walk of the references refused (`refusing`) is
    /// refused and counted (`value_refused`): the check of the records first, the refusal for
    /// the depth after.
    fn keeps(&mut self, system: SystemId, record: DeferredRecord) -> bool {
        let kept = !self.check
            || self
                .hooks
                .record_check
                .as_mut()
                .is_none_or(|check| check.check(system, &record) == RecordVerdict::Keep);
        if !kept {
            self.refused();
            return false;
        }
        if self.refusing {
            self.value_refused();
            return false;
        }
        true
    }

    /// Whether the check of the records keeps the change of `kind` to the component `key` of
    /// `entity`, asked by `system` (`keeps`).
    #[inline]
    fn keeps_change(
        &mut self,
        system: SystemId,
        kind: RecordKind,
        entity: EntityHandle,
        key: ComponentKey,
    ) -> bool {
        let record = DeferredRecord {
            kind,
            entity: Some(entity),
            key: Some(key),
        };
        self.keeps(system, record)
    }

    /// Where the entity `entity`, found at `location` (`None` when it is not live), is when a
    /// change of `kind` to its component `key` is admitted: refused and counted for an entity
    /// not live, left for an entity of another machine (`foreign`), then as the check of the
    /// records says (`keeps_change`); `None` for a change not admitted.
    #[inline]
    fn admitted(
        &mut self,
        system: SystemId,
        location: Option<Location>,
        kind: RecordKind,
        entity: EntityHandle,
        key: ComponentKey,
    ) -> Result<Option<Location>, EcsError> {
        let Some(location) = location else {
            self.refused();
            return Ok(None);
        };
        if self.foreign(location)? || !self.may_touch(key) {
            return Ok(None);
        }
        Ok(self
            .keeps_change(system, kind, entity, key)
            .then_some(location))
    }

    /// Where the live entity `entity` is; `None` for an entity that is not live.
    fn live(&self, entity: EntityHandle) -> Option<Location> {
        self.entities.locate(entity).ok()
    }

    /// Whether the live entity at `location` belongs to another machine and is not predicted
    /// here: what a world in `remote` refuses to change. One boolean read otherwise.
    fn foreign(&mut self, location: Location) -> Result<bool, EcsError> {
        let (Some(authority), true) = (
            self.inline.authority,
            matches!(self.rules.authority_check, AuthorityCheck::Remote),
        ) else {
            return Ok(false);
        };
        let archetype = self.graph.get(location.archetype)?;
        if !archetype.has(authority) {
            return Ok(false);
        }
        let predicted_here = match self.inline.predicted {
            Some(predicted) if archetype.has(predicted) => {
                self.change
                    .switch(predicted, location.archetype, location.row)?
            }
            _ => false,
        };
        let mut owner = None;
        self.change
            .read(authority, location.archetype, location.row, &mut |value| {
                owner = value_as::<Authority>(value).map(|authority| authority.owner);
            })?;
        let foreign = owner.is_some_and(|owner| owner != self.hooks.machine) && !predicted_here;
        if foreign {
            let refusals = &mut self.st.refusals;
            refusals.authority_refused = refusals.authority_refused.saturating_add(1);
            self.refused();
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                line = crate::deferred::AUTHORITY_REFUSED_LINE,
                "a change of an entity of another machine was refused"
            );
        }
        Ok(foreign)
    }

    /// Whether the live entity `entity`, at `location`, is left by a destruction: of another
    /// machine (`foreign`), or outside what the system says it destroys (`may_destroy`).
    fn left_alive(&mut self, entity: EntityHandle, location: Location) -> Result<bool, EcsError> {
        Ok(self.foreign(location)? || !self.may_destroy(entity, location)?)
    }

    /// Counts and says `n` changes refused because they reach `what`, which the declaration of
    /// the system does not name (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 24 point 36).
    #[cold]
    fn outside_reach(&mut self, what: &'static str, n: u32) {
        let refusals = &mut self.st.refusals;
        refusals.authority_refused = refusals.authority_refused.saturating_add(u64::from(n));
        self.refused_n(n);
        say_outside_reach(self.writer_name, what);
    }

    /// Whether the system may create, add or remove the type `key`: refused and counted
    /// otherwise. One test of an option where the records are not checked.
    #[inline]
    fn may_touch(&mut self, key: ComponentKey) -> bool {
        let Some(reach) = &self.reach else {
            return true;
        };
        if reach.touches(key) {
            return true;
        }
        self.outside_reach(self.cells.types.name_of(key), 1);
        false
    }

    /// Whether the system may create an entity of the values `items`: refused and counted once
    /// for the first type it may not touch.
    #[inline]
    fn may_create(&mut self, items: &[Item]) -> bool {
        self.reach.is_none() || items.iter().all(|item| self.may_touch(item.key))
    }

    /// Whether the system may emit `count` events of the type `event` this way: one that says
    /// what it touches emits by a declared outbox only; the others refused and counted.
    #[inline]
    fn may_emit(&mut self, event: EventKey, declared: bool, count: usize) -> bool {
        if declared
            || !self
                .reach
                .as_ref()
                .is_some_and(|reach| reach.says_touches())
        {
            return true;
        }
        let decl = self.cells.types.events().decl(event);
        let what = decl.map_or("", |decl| decl.desc.stable_name);
        self.outside_reach(what, t3dd_base::saturated_u32(count));
        false
    }

    /// Whether the system may destroy the live entity `entity`, at `location`: every type it
    /// carries is of `destroys_with`, or set by the engine itself. The dense types judged once
    /// per archetype (`Reach::destroys`); the keyed ones and the links it is the source of, out
    /// of the archetypes, read in the stores that hold something. For a system that only shows, no
    /// thing of the simulation is under it in the hierarchy either. Refused and counted otherwise.
    fn may_destroy(&mut self, entity: EntityHandle, location: Location) -> Result<bool, EcsError> {
        if !self
            .reach
            .as_ref()
            .is_some_and(|reach| reach.limits_destructions())
        {
            return Ok(true);
        }
        self.find_occupied_stores()?;
        let Some(reach) = &self.reach else {
            return Ok(true);
        };
        let cells = self.cells;
        let archetype = self.graph.get(location.archetype)?;
        let outside = if reach.destroys(&cells.types, location.archetype, archetype)? {
            let mut apart = None;
            for &key in &self.st.occupied_keyed {
                if !reach.destroys_type(&cells.types, key)
                    && cells
                        .keyed(key)?
                        .try_borrow()
                        .map_err(|_| EcsError::Busy)?
                        .value(entity)
                        .is_some()
                {
                    apart = Some(key);
                    break;
                }
            }
            for &(key, _) in &self.st.occupied_links {
                if apart.is_some() {
                    break;
                }
                // The one read of the head of its ring first: most entities have no link.
                if cells
                    .pairs(key)?
                    .try_borrow()
                    .map_err(|_| EcsError::Busy)?
                    .has_targets(entity)
                    && !reach.destroys_type(&cells.types, key)
                {
                    apart = Some(key);
                }
            }
            if apart.is_none() && reach.only_shows() {
                // What is under it loses its link: never a thing of the simulation.
                let (graph, entities) = (&self.graph, &self.entities);
                let _held = cells.any_under(entity, &mut |under| {
                    let Ok(at) = entities.locate(under) else {
                        return Ok(false);
                    };
                    apart = Reach::simulated(&cells.types, graph.get(at.archetype)?.by_name());
                    Ok(apart.is_some())
                })?;
            }
            if apart.is_none() {
                return Ok(true);
            }
            apart
        } else {
            reach.outside(&cells.types, archetype.by_name())
        };
        let what = outside.map_or(DESTRUCTION, |key| cells.types.name_of(key));
        self.outside_reach(what, 1);
        Ok(false)
    }

    /// Adds `op` to the steps of the store of `key`: replayed at once for a store the plan
    /// reads, which then says what it did of the references it was to set (nothing for a step
    /// left to the node of the store, which counts them itself).
    fn op(
        &mut self,
        cx: &LaneCx<'_>,
        key: ComponentKey,
        op: StoreOp,
    ) -> Result<RefTally, EcsError> {
        if self.inline.has(key) {
            let mut source = LaneSource {
                lane: cx.lane,
                paths: cx.paths,
                held: None,
                sinks: (self.cells, key, self.hooks.any_sink),
                sink: None,
            };
            return self.change.replay_now(key, op, &mut source);
        }
        let ops = self
            .st
            .ops
            .get_mut(key.index())
            .ok_or(EcsError::UnknownType)?;
        let before = ops.capacity();
        ops.push(op);
        // The one place these lists grow: their running sum follows.
        self.cells.steps_resized(before, ops.capacity());
        if self.st.touched_set.insert(key.index()) {
            self.st.touched.push(key);
        }
        Ok(RefTally::default())
    }

    /// The value at `index` of the queue of `key` in the lane, read through `f`.
    fn read_value<R>(
        cx: &LaneCx<'_>,
        key: ComponentKey,
        index: u32,
        f: impl FnOnce(&dyn ValueQueue, u32) -> Option<R>,
    ) -> Result<Option<R>, EcsError> {
        let queue = Self::queue_of(cx, key)?;
        Ok(queue.as_deref().and_then(|queue| f(queue, index)))
    }

    /// The group of the value at `index` of the group key `key`.
    fn group_value(
        &self,
        cx: &LaneCx<'_>,
        key: ComponentKey,
        index: u32,
    ) -> Result<u128, EcsError> {
        let group_of = self
            .cells
            .types
            .decl(key)?
            .ops()
            .group_of
            .ok_or(EcsError::WrongType)?;
        Self::read_value(cx, key, index, |queue, index| {
            queue.get(index).and_then(group_of)
        })?
        .ok_or(EcsError::WrongType)
    }

    /// Whether the value at `index` of the type `key`, of a type `replace_recorded`, changes the
    /// bits of the value its entity holds where `held` says: its row, in its store replayed at
    /// once, or its keyed store, which the plan keeps (an entity without a value there adds
    /// the type). A value given that cannot be read counts as changed.
    fn replaces_bits(
        &mut self,
        cx: &LaneCx<'_>,
        held: HeldAt,
        key: ComponentKey,
        index: u32,
    ) -> Result<bool, EcsError> {
        let decl = self.cells.types.decl(key)?;
        let queue = Self::queue_of(cx, key)?;
        let Some(given) = queue.as_deref().and_then(|queue| queue.value(index)) else {
            return Ok(true);
        };
        let given = BundleValue::Reflected(given);
        match held {
            HeldAt::Row(location) => {
                let mut changes = true;
                self.change
                    .read(key, location.archetype, location.row, &mut |held| {
                        changes = changes_bits(decl, held, &given);
                    })?;
                Ok(changes)
            }
            HeldAt::Keyed(entity) => {
                let store = self
                    .cells
                    .keyed(key)?
                    .try_borrow()
                    .map_err(|_| EcsError::Busy)?;
                Ok(replaces_held(decl, || store.value(entity), &given))
            }
        }
    }

    /// The queue of the values of `key` in the lane of `cx`, borrowed to read.
    fn queue_of<'l>(
        cx: &LaneCx<'l>,
        key: ComponentKey,
    ) -> Result<AtomicRef<'l, Option<Box<dyn ValueQueue>>>, EcsError> {
        cx.lane
            .values
            .get(key.index())
            .ok_or(EcsError::UnknownType)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)
    }

    /// The stable identity the value at `index` of `StableIdentity` holds.
    fn identity_value(
        cx: &LaneCx<'_>,
        key: ComponentKey,
        index: u32,
    ) -> Result<Option<t3dd_base::StableId>, EcsError> {
        Self::read_value(cx, key, index, |queue, index| {
            queue
                .value(index)
                .and_then(value_as::<StableIdentity>)
                .map(|identity| identity.0)
        })
    }

    /// The stable identity of the entity at `location`, read in its store (replayed at once).
    fn identity_at(&mut self, location: Location) -> Result<Option<t3dd_base::StableId>, EcsError> {
        let graph = &self.graph;
        let change = &mut self.change;
        crate::entity::world::identity_read(
            self.inline.stable,
            |key| Ok(graph.get(location.archetype)?.has(key)),
            |key, found| change.read(key, location.archetype, location.row, found),
        )
    }

    /// Plans one record.
    fn plan_record(&mut self, cx: &LaneCx<'_>, op: Op) -> Result<(), EcsError> {
        match op {
            Op::Create {
                pending,
                items,
                count,
                ..
            } => {
                let handle = resolved(cx.pending, pending_handle_of(pending));
                if handle == EntityHandle::DANGLING {
                    self.refused();
                    return Ok(());
                }
                let record = DeferredRecord {
                    kind: RecordKind::Create,
                    entity: None,
                    key: None,
                };
                let items = item_range(cx.items, items, count)?;
                if !self.may_create(items) || !self.keeps(cx.system, record) {
                    self.entities.release(handle)?;
                    return Ok(());
                }
                if self.gives_a_type_twice(items) || !self.create(cx, handle, items, false)? {
                    self.entities.release(handle)?;
                    self.refused();
                }
            }
            Op::CreateMany {
                pending,
                n,
                items,
                count,
                ..
            } => {
                let record = DeferredRecord {
                    kind: RecordKind::CreateMany,
                    entity: None,
                    key: None,
                };
                let items = item_range(cx.items, items, count)?;
                let kept = self.may_create(items) && self.keeps(cx.system, record);
                // The model judged once for all its copies.
                let twice = kept && self.gives_a_type_twice(items);
                for at in 0..n {
                    let handle =
                        resolved(cx.pending, pending_handle_of(pending.saturating_add(at)));
                    if handle == EntityHandle::DANGLING {
                        self.refused();
                        continue;
                    }
                    if !kept || twice || !self.create(cx, handle, items, true)? {
                        self.entities.release(handle)?;
                        if kept {
                            self.refused();
                        }
                    }
                }
            }
            Op::Destroy { entity } => {
                let entity = resolved(cx.pending, entity);
                let Some(location) = self.live(entity) else {
                    return Ok(());
                };
                if self.left_alive(entity, location)? {
                    return Ok(());
                }
                let record = DeferredRecord {
                    kind: RecordKind::Destroy,
                    entity: Some(entity),
                    key: None,
                };
                if self.keeps(cx.system, record) {
                    self.destroy(cx, entity)?;
                }
            }
            Op::Insert {
                target,
                key,
                index,
                copy,
            } => {
                let target = resolved(cx.pending, target);
                self.insert(cx, target, key, index, copy, RecordKind::Add)?;
            }
            Op::Regroup { entity, key, index } => {
                let entity = resolved(cx.pending, entity);
                self.insert(cx, entity, key, index, false, RecordKind::Regroup)?;
            }
            Op::Remove { entity, key } => {
                let entity = resolved(cx.pending, entity);
                let Some(location) = self.live(entity) else {
                    return Ok(());
                };
                if self.foreign(location)? || !self.may_touch(key) {
                    return Ok(());
                }
                if self.keeps_change(cx.system, RecordKind::Remove, entity, key) {
                    self.remove(cx, entity, location, key)?;
                }
            }
            Op::SetRef {
                entity,
                key,
                path,
                pending,
            } => {
                let entity = resolved(cx.pending, entity);
                let handle = resolved(cx.pending, pending_handle_of(pending));
                self.set_ref(cx, entity, key, path, handle)?;
            }
            Op::Relate {
                source,
                target,
                key,
                index,
            } => {
                let source = resolved(cx.pending, source);
                let target = resolved(cx.pending, target);
                self.relate(cx, source, target, key, index)?;
            }
            Op::Unrelate {
                source,
                target,
                key,
            } => {
                self.unrelate(cx, source, target, key)?;
            }
            Op::DestroyMatching { filter } => {
                let record = DeferredRecord {
                    kind: RecordKind::DestroyMatching,
                    entity: None,
                    key: None,
                };
                if self.keeps(cx.system, record) {
                    self.destroy_matching(cx, filter)?;
                }
            }
            Op::InsertMatching { filter, key, index } => {
                let record = DeferredRecord {
                    kind: RecordKind::AddMatching,
                    entity: None,
                    key: Some(key),
                };
                if self.may_touch(key) && self.keeps(cx.system, record) {
                    self.change_matching(cx, filter, key, Some(index))?;
                }
            }
            Op::RemoveMatching { filter, key } => {
                let record = DeferredRecord {
                    kind: RecordKind::RemoveMatching,
                    entity: None,
                    key: Some(key),
                };
                if self.may_touch(key) && self.keeps(cx.system, record) {
                    self.change_matching(cx, filter, key, None)?;
                }
            }
            // An event is planned with the events of its group (`plan_emits`); a command waits
            // for the boundary of the next step, in its lane.
            Op::Emit { .. } | Op::Send { .. } => {}
        }
        Ok(())
    }

    /// The record of `entity` for `key` and `kind`, at this node.
    fn record(&mut self, entity: EntityHandle, key: Option<ComponentKey>, kind: StructureKind) {
        self.st
            .records
            .push(StructureRecord::new(entity, key, kind, self.node));
    }

    /// Creates the entity of the reserved `handle` of the values `items` (copies of them
    /// when `copy`); whether it was created.
    fn create(
        &mut self,
        cx: &LaneCx<'_>,
        handle: EntityHandle,
        items: &[Item],
        copy: bool,
    ) -> Result<bool, EcsError> {
        let cells = self.cells;
        let mut group = 0;
        let mut identity = None;
        // A stable identity held already: counted and said with the creation, once nothing can
        // fail any more, so that a creation refused or failed says nothing of it.
        let mut identity_held = None;
        self.st.asking.clear();
        self.st.adding.clear();
        for item in items {
            let decl = cells.types.decl(item.key)?;
            if decl.relation.is_some() {
                return Ok(false);
            }
            if decl.companion.is_some() {
                self.st.asking.push((item.key, decl));
            }
            if Some(item.key) == self.inline.stable {
                if copy {
                    // One identity cannot be given to many entities.
                    return Ok(false);
                }
                let id = Self::identity_value(cx, item.key, item.index)?;
                match id.map(|id| (id, self.index.find(id))) {
                    Some((_, Some(holder))) => {
                        // The entity is born without it: the change refused is the identity.
                        identity_held = Some(holder);
                        continue;
                    }
                    Some((id, None)) => identity = Some(id),
                    None => return Ok(false),
                }
            }
            if decl.in_archetype() {
                self.st.adding.push(item.key);
                if decl.group_key {
                    group = self.group_value(cx, item.key, item.index)?;
                }
            }
        }
        // The companion of each type given that has one, when the creation gives none: in the
        // same row (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 15); the archetype of every type reached at once, none
        // made between (`003-architecture-crates-identites-et-stockage.md` precision 54).
        self.st.companions.clear();
        let ApplyState {
            asking,
            companions,
            adding,
            ..
        } = &mut *self.st;
        let archetype = arrive_adding(
            cells,
            self.rules,
            &mut self.change,
            &mut self.graph,
            EMPTY_ARCHETYPE,
            adding,
            (
                asking.iter().map(|&asked| Ok(asked)),
                |_: &mut Change<'_>, companion, decl| {
                    companions.push((decl, companion));
                    Ok(())
                },
            ),
        )?;
        let (row, slot) = self.change.place_row(archetype, group, handle)?;
        self.copy_columns(archetype, true)?;
        if let Some(slot) = slot {
            for at in 0..self.st.to_columns.len() {
                let key = self.st.to_columns[at];
                self.op(cx, key, StoreOp::Ensure { archetype, slot })?;
            }
        }
        for item in items {
            if Some(item.key) == self.inline.stable && identity.is_none() {
                continue;
            }
            let decl = cells.types.decl(item.key)?;
            let value = ValueAt {
                writer: cx.writer,
                lane: cx.lane_rank,
                index: item.index,
            };
            match decl.storage {
                Storage::Dense if cells.stores.has_store(item.key) => {
                    let op = if copy {
                        StoreOp::PushCopy {
                            archetype,
                            row,
                            value,
                        }
                    } else {
                        StoreOp::Push {
                            archetype,
                            row,
                            value,
                        }
                    };
                    self.op(cx, item.key, op)?;
                }
                Storage::Dense => {}
                Storage::Keyed => {
                    self.keyed_insert(cx, handle, item.key, item.index, copy)?;
                }
            }
        }
        for at in 0..self.st.companions.len() {
            let Some(&(asking, companion)) = self.st.companions.get(at) else {
                break;
            };
            if cells.stores.has_store(companion) {
                let value = queue_companion(cx, cells, asking, companion, &mut self.st.filled)?;
                self.op(
                    cx,
                    companion,
                    StoreOp::Push {
                        archetype,
                        row,
                        value,
                    },
                )?;
            }
        }
        self.entities
            .place_reserved(handle, Location { archetype, row })?;
        if let Some(id) = identity {
            self.index.insert(id, handle)?;
        }
        self.change.touch(self.graph.get(archetype)?.by_name());
        self.record(handle, None, StructureKind::Create);
        // Followed by the scope `all` whatever its types (`008-multijoueur-par-defaut-et-liens-entre-entites.md` precision 82 point 11 (b)).
        #[cfg(feature = "rollback")]
        if self.hooks.born.keeps() && self.reach.as_ref().is_some_and(|reach| reach.predicted()) {
            self.hooks.born.note(handle);
        }
        if let Some(holder) = identity_held {
            self.refused();
            self.cells
                .tally
                .identity_refused(handle, holder, self.writer_name);
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                line = crate::deferred::IDENTITY_REFUSED_LINE,
                "a stable identity already held was not given to a new entity"
            );
        }
        self.st.report.created = self.st.report.created.saturating_add(1);
        Ok(true)
    }

    /// Whether the values `items` of one creation give a type twice, dense or keyed: each type
    /// read noted by its bit until the first met again, then only the bits read taken off, so
    /// that the walk costs what the creation gives, never the count of the types of the world.
    fn gives_a_type_twice(&mut self, items: &[Item]) -> bool {
        #[cfg(test)]
        {
            self.st.double_walks += 1;
        }
        let given = &mut self.st.given;
        let read = items
            .iter()
            .position(|item| !given.insert(item.key.index()))
            .unwrap_or(items.len());
        for item in items.iter().take(read) {
            given.remove(item.key.index());
        }
        read < items.len()
    }

    /// Copies the columns of `archetype` into the scratch of the destination (`to`) or of the
    /// origin.
    fn copy_columns(&mut self, archetype: ArchetypeId, to: bool) -> Result<(), EcsError> {
        let columns = self.graph.get(archetype)?.columns();
        let scratch = if to {
            &mut self.st.to_columns
        } else {
            &mut self.st.from_columns
        };
        scratch.clear();
        scratch.extend_from_slice(columns);
        Ok(())
    }

    /// Gives `entity` the value `index` of the keyed type `key` (a copy of it when `copy`);
    /// whether it was added.
    fn keyed_insert(
        &mut self,
        cx: &LaneCx<'_>,
        entity: EntityHandle,
        key: ComponentKey,
        index: u32,
        copy: bool,
    ) -> Result<bool, EcsError> {
        let cells = self.cells;
        let (replaced, values) = lane_slot(cx, key, index, copy, |slot| {
            let mut store = cells
                .keyed(key)?
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            Ok((store.insert(entity, BundleValue::Moved(slot))?, store.len()))
        })?;
        // A value added to a store empty until now, and missing from the stores found: they
        // are found again.
        if self.stores_found && !replaced && values == 1 {
            self.stores_found = self.st.occupied_keyed.contains(&key);
        }
        self.change.touch(&[key]);
        Ok(!replaced)
    }

    /// Gives `target` the value `index` of `key` (a copy when `copy`): replaced in place, or a
    /// move to the archetype with it; a new value of a group key moves the row to its group.
    fn insert(
        &mut self,
        cx: &LaneCx<'_>,
        target: EntityHandle,
        key: ComponentKey,
        index: u32,
        copy: bool,
        kind: RecordKind,
    ) -> Result<(), EcsError> {
        let live = self.live(target);
        let Some(location) = self.admitted(cx.system, live, kind, target, key)? else {
            return Ok(());
        };
        self.insert_kept(
            cx,
            Insertion {
                target,
                location,
                key,
                index,
                copy,
                kind,
            },
        )
    }

    /// `insert`, the record kept.
    fn insert_kept(&mut self, cx: &LaneCx<'_>, insertion: Insertion) -> Result<(), EcsError> {
        let Insertion {
            target,
            location,
            key,
            index,
            copy,
            kind,
        } = insertion;
        let cells = self.cells;
        let decl = cells.types.decl(key)?;
        if decl.relation.is_some() {
            self.refused();
            return Ok(());
        }
        let regroup = matches!(kind, RecordKind::Regroup);
        if matches!(decl.storage, Storage::Keyed) {
            if regroup {
                self.refused();
                return Ok(());
            }
            let replaces = decl.replace_recorded
                && self.replaces_bits(cx, HeldAt::Keyed(target), key, index)?;
            if self.keyed_insert(cx, target, key, index, copy)? {
                self.record(target, Some(key), StructureKind::Add);
            } else if replaces {
                self.record(target, Some(key), StructureKind::Replace);
            }
            return Ok(());
        }
        let identity = if Some(key) == self.inline.stable {
            let Some(id) = Self::identity_value(cx, key, index)? else {
                self.refused();
                return Ok(());
            };
            if let Err(EcsError::IdentityTaken { existing }) = self.index.check_free(id, target) {
                self.cells
                    .tally
                    .identity_refused(target, existing, self.writer_name);
                self.refused();
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    line = crate::deferred::IDENTITY_REFUSED_LINE,
                    "a stable identity already held was not added"
                );
                return Ok(());
            }
            Some(id)
        } else {
            None
        };
        let had = self.graph.get(location.archetype)?.has(key);
        if regroup && (!had || !decl.group_key) {
            self.refused();
            return Ok(());
        }
        let has_store = cells.stores.has_store(key);
        let value = ValueAt {
            writer: cx.writer,
            lane: cx.lane_rank,
            index,
        };
        if had {
            if !has_store {
                return Ok(());
            }
            if let Some(id) = identity {
                if let Some(previous) = self.identity_at(location)? {
                    self.index.remove(previous, target);
                }
                self.index.insert(id, target)?;
            }
            // A type that records its replacements: its store is replayed at once, so the row
            // holds the value the records before gave; one test of the flag for any other.
            if decl.replace_recorded && self.replaces_bits(cx, HeldAt::Row(location), key, index)? {
                self.record(target, Some(key), StructureKind::Replace);
            }
            if decl.group_key {
                let group = self.group_value(cx, key, index)?;
                let current = self.change.group_at(location.archetype, location.row)?;
                if group != current {
                    self.move_row(
                        cx,
                        target,
                        location,
                        location.archetype,
                        group,
                        Staged {
                            value: Some((key, value, copy)),
                            keeps_switch: decl.toggle,
                            companion: None,
                        },
                    )?;
                    return Ok(());
                }
            }
            let op = if copy {
                StoreOp::AssignCopy {
                    archetype: location.archetype,
                    row: location.row,
                    value,
                }
            } else {
                StoreOp::Assign {
                    archetype: location.archetype,
                    row: location.row,
                    value,
                }
            };
            self.op(cx, key, op)?;
            self.change.touch(&[key]);
            return Ok(());
        }
        // The companion, when the entity has none: in the same move, to the same archetype of
        // arrival, none made between (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 15, `003-architecture-crates-identites-et-stockage.md` precision 54). One test of a field for a
        // type without one.
        let companion = cells.missing_companion(&self.graph, location.archetype, key, decl)?;
        let to = step_archetype_adding(
            cells,
            self.rules,
            &mut self.change,
            &mut self.graph,
            location.archetype,
            (key, companion),
        )?;
        let mut companion_value = None;
        if let Some(companion) = companion
            && cells.stores.has_store(companion)
        {
            let value = queue_companion(cx, cells, decl, companion, &mut self.st.filled)?;
            companion_value = Some((companion, value));
        }
        let group = if self.graph.get(to)?.group_key() == Some(key) {
            self.group_value(cx, key, index)?
        } else if self.graph.get(to)?.group_key().is_some() {
            self.change.group_at(location.archetype, location.row)?
        } else {
            0
        };
        let staged = Staged {
            value: has_store.then_some((key, value, copy)),
            keeps_switch: false,
            companion: companion_value,
        };
        self.move_row(cx, target, location, to, group, staged)?;
        if let Some(id) = identity {
            self.index.insert(id, target)?;
        }
        self.record(target, Some(key), StructureKind::Add);
        if let Some(companion) = companion {
            self.record(target, Some(companion), StructureKind::Add);
        }
        Ok(())
    }

    /// Removes the type `key` from `entity` at `location`.
    fn remove(
        &mut self,
        cx: &LaneCx<'_>,
        entity: EntityHandle,
        location: Location,
        key: ComponentKey,
    ) -> Result<(), EcsError> {
        let cells = self.cells;
        let decl = cells.types.decl(key)?;
        if decl.relation.is_some() {
            self.refused();
            return Ok(());
        }
        if matches!(decl.storage, Storage::Keyed) {
            let removed = take_keyed(cells, self.hooks.any_sink, key, entity)?;
            if removed {
                self.change.touch(&[key]);
                self.record(entity, Some(key), StructureKind::Remove);
            }
            return Ok(());
        }
        if !self.graph.get(location.archetype)?.has(key) {
            return Ok(());
        }
        if Some(key) == self.inline.stable
            && let Some(previous) = self.identity_at(location)?
        {
            self.index.remove(previous, entity);
        }
        let to = step_archetype(
            cells,
            self.rules,
            &mut self.change,
            &mut self.graph,
            location.archetype,
            key,
            false,
        )?;
        let group = if self.graph.get(to)?.group_key().is_some() {
            self.change.group_at(location.archetype, location.row)?
        } else {
            0
        };
        self.move_row(cx, entity, location, to, group, Staged::default())?;
        self.record(entity, Some(key), StructureKind::Remove);
        Ok(())
    }

    /// Moves `entity` from `location` to a row of the group `group` of `to` (the same
    /// archetype when only its group changes); `staged` says the type whose value recorded is
    /// pushed there in place of the one the row had, and the companion added with it. The
    /// entity that takes its old row is placed again.
    fn move_row(
        &mut self,
        cx: &LaneCx<'_>,
        entity: EntityHandle,
        location: Location,
        to: ArchetypeId,
        group: u128,
        staged: Staged,
    ) -> Result<(), EcsError> {
        let Staged {
            value: staged,
            keeps_switch,
            companion,
        } = staged;
        let from = location.archetype;
        self.copy_columns(from, false)?;
        self.copy_columns(to, true)?;
        let (row, slot) = self.change.place_row(to, group, entity)?;
        if let Some(slot) = slot {
            for at in 0..self.st.to_columns.len() {
                let key = self.st.to_columns[at];
                self.op(
                    cx,
                    key,
                    StoreOp::Ensure {
                        archetype: to,
                        slot,
                    },
                )?;
            }
        }
        let last = self.change.last_of(from, location.row)?;
        let staged_key = staged.filter(|_| !keeps_switch).map(|(key, _, _)| key);
        for at in 0..self.st.from_columns.len() {
            let key = self.st.from_columns[at];
            let kept = staged_key != Some(key) && self.graph.get(to)?.has(key);
            self.op(
                cx,
                key,
                StoreOp::Take {
                    from,
                    hole: location.row,
                    last,
                    to: kept.then_some((to, row)),
                    entity,
                },
            )?;
        }
        if let Some((key, value, copy)) = staged {
            let op = match (keeps_switch, copy) {
                (false, false) => StoreOp::Push {
                    archetype: to,
                    row,
                    value,
                },
                (false, true) => StoreOp::PushCopy {
                    archetype: to,
                    row,
                    value,
                },
                (true, false) => StoreOp::Assign {
                    archetype: to,
                    row,
                    value,
                },
                (true, true) => StoreOp::AssignCopy {
                    archetype: to,
                    row,
                    value,
                },
            };
            self.op(cx, key, op)?;
        }
        if let Some((key, value)) = companion {
            self.op(
                cx,
                key,
                StoreOp::Push {
                    archetype: to,
                    row,
                    value,
                },
            )?;
        }
        let moved = self.change.free_row(from, location.row, last)?;
        self.moved_one();
        self.change.touch(self.graph.get(from)?.by_name());
        self.change.touch(self.graph.get(to)?.by_name());
        relocate_moved(
            &mut self.entities,
            entity,
            Location { archetype: to, row },
            from,
            moved,
            &mut self.st.moved,
        )
    }

    /// Writes `handle` in the field at the path `path` of the component `key` of `entity`.
    fn set_ref(
        &mut self,
        cx: &LaneCx<'_>,
        entity: EntityHandle,
        key: ComponentKey,
        path: u32,
        handle: EntityHandle,
    ) -> Result<(), EcsError> {
        let live = self.live(entity);
        let Some(location) = self.admitted(cx.system, live, RecordKind::SetRef, entity, key)?
        else {
            return Ok(());
        };
        let decl = self.cells.types.decl(key)?;
        // A path that cannot lead to a reference to an entity of this type is refused here,
        // counted: the replay of the store never meets it (`003-architecture-crates-identites-et-stockage.md` precision 23 point 1).
        let field = cx
            .paths
            .get(usize::try_from(path).unwrap_or(usize::MAX))
            .copied();
        let Some(field) = field.filter(|field| leads_to_entity(decl.desc, field)) else {
            self.refused();
            return Ok(());
        };
        match decl.storage {
            Storage::Keyed => {
                let mut store = self
                    .cells
                    .keyed(key)?
                    .try_borrow_mut()
                    .map_err(|_| EcsError::Busy)?;
                // The write gives the reference it replaced, in one walk of the path: a type
                // that records its replacements records one only when it changes (`007-placement-hierarchie-replication-et-reflexion.md` precision 27
                // points 11 (b) and 22 (g)).
                let held = store
                    .value_mut(entity)
                    .and_then(|value| crate::storage::set_entity(value, &field, handle));
                drop(store);
                match held {
                    Some(held) => {
                        self.change.touch(&[key]);
                        if decl.replace_recorded && held != handle {
                            self.record(entity, Some(key), StructureKind::Replace);
                        }
                    }
                    None => self.refused(),
                }
            }
            Storage::Dense => {
                if !self.graph.get(location.archetype)?.has(key)
                    || !self.cells.stores.has_store(key)
                {
                    self.refused();
                    return Ok(());
                }
                let at = ValueAt {
                    writer: cx.writer,
                    lane: cx.lane_rank,
                    index: path,
                };
                // The version of the type rises when the replay writes it, never for a field
                // the value has not. A type that changes only through an application has its
                // store replayed at once, which says, in the one walk of the path that writes,
                // whether the reference changed: a replacement is recorded only then
                // (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 points 11 (b), 22 (c) and 22 (g)).
                let refs = self.op(
                    cx,
                    key,
                    StoreOp::SetRef {
                        archetype: location.archetype,
                        row: location.row,
                        path: at,
                        handle,
                    },
                )?;
                // A reference left by a store replayed at once is refused here, as the node
                // of a store counts the ones it leaves.
                self.refused_n(refs.skipped);
                if decl.replace_recorded && refs.changed > 0 {
                    self.record(entity, Some(key), StructureKind::Replace);
                }
            }
        }
        Ok(())
    }

    /// Links `source` to `target` by `key`, the payload `index`.
    fn relate(
        &mut self,
        cx: &LaneCx<'_>,
        source: EntityHandle,
        target: EntityHandle,
        key: ComponentKey,
        index: u32,
    ) -> Result<(), EcsError> {
        // Both ends live, or the link is refused.
        let live = self.live(source).filter(|_| self.live(target).is_some());
        if self
            .admitted(cx.system, live, RecordKind::Relate, source, key)?
            .is_none()
        {
            return Ok(());
        }
        let decl = self.cells.types.decl(key)?;
        let Some(link) = decl.relation else {
            self.refused();
            return Ok(());
        };
        let cells = self.cells;
        let (linked, pairs) = lane_slot(cx, key, index, false, |slot| {
            let mut store = cells
                .pairs(key)?
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            let linked = store.link(
                source,
                target,
                BundleValue::Moved(slot),
                link.targets,
                decl.ops().order_of,
            )?;
            Ok((linked, store.len()))
        })?;
        // A pair added to a store empty until now, and missing from the stores found: they are
        // found again.
        if self.stores_found && linked == Linked::New && pairs == 1 {
            self.stores_found = self
                .st
                .occupied_links
                .iter()
                .any(|&(listed, _)| listed == key);
        }
        self.change.touch(&[key]);
        if let Linked::ReplacedTarget(old) = linked {
            self.st.records.extend(
                link_records(source, old, key, StructureKind::Unrelate)
                    .map(|record| record.at_node(self.node)),
            );
        }
        if linked != Linked::Replaced {
            self.st.records.extend(
                link_records(source, target, key, StructureKind::Relate)
                    .map(|record| record.at_node(self.node)),
            );
        }
        Ok(())
    }

    /// Undoes the link of `source` to `target` by `key`.
    fn unrelate(
        &mut self,
        cx: &LaneCx<'_>,
        source: EntityHandle,
        target: EntityHandle,
        key: ComponentKey,
    ) -> Result<(), EcsError> {
        if let Some(location) = self.live(source)
            && self.foreign(location)?
        {
            return Ok(());
        }
        if !self.may_touch(key) || !self.keeps_change(cx.system, RecordKind::Unrelate, source, key)
        {
            return Ok(());
        }
        let unlinked = self
            .cells
            .pairs(key)?
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?
            .unlink(source, target);
        if unlinked {
            self.change.touch(&[key]);
            self.st.records.extend(
                link_records(source, target, key, StructureKind::Unrelate)
                    .map(|record| record.at_node(self.node)),
            );
        }
        Ok(())
    }

    /// Destroys `entity` and the cascade it causes: first the cascade found (the sources of
    /// the links that destroy their source, each entity once), then each destroyed in that
    /// order; the stores of links and of keyed values it can change found before, once per
    /// application.
    fn destroy(&mut self, cx: &LaneCx<'_>, entity: EntityHandle) -> Result<(), EcsError> {
        // Gone already (an earlier cascade): nothing to find.
        if self.live(entity).is_none() {
            return Ok(());
        }
        self.find_occupied_stores()?;
        self.destroy_found(cx, entity)
    }

    /// Finds the stores a destruction can change, once per application: the types of links
    /// that hold a pair, in the order of their stable names, with their rule, and the keyed
    /// types that hold a value. Every store of links and of keyed values is taken once, in
    /// exclusive mode, before anything changes: one borrowed elsewhere refuses the first
    /// destruction before it begins. The plan, exclusive for the whole application, holds no
    /// other borrow of them, so none refuses a later destruction or a cascade half-way
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.18). Only the plan fills a store meanwhile, by `relate` and
    /// `keyed_insert`, which call for the stores to be found again (all of them checked again)
    /// when one was empty and is missing from the lists; a store emptied meanwhile stays in
    /// the lists, a walk for nothing, and filled again needs no new search.
    fn find_occupied_stores(&mut self) -> Result<(), EcsError> {
        if self.stores_found {
            return Ok(());
        }
        #[cfg(test)]
        {
            self.st.store_finds += 1;
        }
        let cells = self.cells;
        let ApplyState {
            occupied_links,
            occupied_keyed,
            ..
        } = &mut *self.st;
        occupied_links.clear();
        occupied_keyed.clear();
        for &relation in cells.relations_by_name.iter() {
            let pairs = cells
                .pairs(relation)?
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            if pairs.len() != 0 {
                occupied_links.push((relation, cells.relation_rules.of(relation)));
            }
        }
        for &key in cells.keyed_keys.iter() {
            let values = cells
                .keyed(key)?
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            if values.len() != 0 {
                occupied_keyed.push(key);
            }
        }
        self.stores_found = true;
        Ok(())
    }

    /// `destroy` of the live `entity`, the stores it can change found.
    fn destroy_found(&mut self, cx: &LaneCx<'_>, entity: EntityHandle) -> Result<(), EcsError> {
        let end = usize::try_from(self.entities.end()).unwrap_or(usize::MAX);
        if self.st.doomed.capacity() < end {
            self.st.doomed = BitSet::with_capacity(end.next_power_of_two());
        }
        self.st.cascade.clear();
        self.st.spared.clear();
        self.st.doomed.insert(index_of(entity));
        self.st.cascade.push(entity);
        let collected = self.collect_cascade();
        let mut cascade = core::mem::take(&mut self.st.cascade);
        // A spared entity left the cascade (`DANGLING` in its place): `destroy_one` skips it.
        let outcome = collected.and_then(|()| {
            cascade
                .iter()
                .try_for_each(|&doomed| self.destroy_one(cx, doomed))
        });
        // The marks go whatever happened: an entity left marked would be skipped by every
        // later cascade.
        let ApplyState { doomed, spared, .. } = &mut *self.st;
        for entity in cascade.iter().chain(spared.iter()) {
            doomed.remove(index_of(*entity));
        }
        cascade.clear();
        self.st.cascade = cascade;
        outcome
    }

    /// Finds the cascade of the first entity of `cascade`: the sources of the links that
    /// destroy their source, each entity once. In `remote`, an entity of another machine is
    /// spared (refused and counted), and its own sources with it (`003-architecture-crates-identites-et-stockage.md` precision 23 point 2); so is
    /// one outside what the system says it destroys, where the records are checked.
    fn collect_cascade(&mut self) -> Result<(), EcsError> {
        let cells = self.cells;
        let mut next = 0;
        while let Some(&source_of_cascade) = self.st.cascade.get(next) {
            next += 1;
            if next > 1
                && let Some(location) = self.live(source_of_cascade)
                && self.left_alive(source_of_cascade, location)?
            {
                // Out of the cascade, its mark kept until the end with the others.
                self.st.spared.push(source_of_cascade);
                if let Some(slot) = self.st.cascade.get_mut(next - 1) {
                    *slot = EntityHandle::DANGLING;
                }
                continue;
            }
            let ApplyState {
                cascade,
                doomed,
                occupied_links,
                #[cfg(test)]
                store_turns,
                ..
            } = &mut *self.st;
            for &(relation, rule) in occupied_links.iter() {
                #[cfg(test)]
                {
                    *store_turns += 1;
                }
                if rule != OnTargetDestroyed::DestroySource {
                    continue;
                }
                cells
                    .pairs(relation)?
                    .try_borrow()
                    .map_err(|_| EcsError::Busy)?
                    .sources_of(source_of_cascade, &mut |source, _| {
                        if doomed.insert(index_of(source)) {
                            cascade.push(source);
                        }
                    });
            }
        }
        Ok(())
    }

    /// Destroys one entity of a cascade: its links cleaned, its keyed values and its identity
    /// removed, its row taken out (unless its archetype is being emptied at once), its index
    /// freed or held by a sink.
    fn destroy_one(&mut self, cx: &LaneCx<'_>, entity: EntityHandle) -> Result<(), EcsError> {
        let cells = self.cells;
        let Some(location) = self.live(entity) else {
            return Ok(());
        };
        // What the sinks say of its index, read before anything changes: a sink borrowed
        // elsewhere refuses the destruction whole (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82, draft). The
        // switches of its rows are read by the node of each store, at its replay, where the row
        // really is.
        let fate = if self.hooks.any_sink {
            let columns = self.graph.get(location.archetype)?.columns();
            self.hooks.sinks(self.cells).fate(columns, entity)?
        } else {
            IndexFate::Free
        };
        self.record(entity, None, StructureKind::Destroy);
        let node = self.node;
        // Only the stores that hold a pair or a value (`find_occupied_stores`).
        let ApplyState {
            records,
            occupied_links,
            occupied_keyed,
            #[cfg(test)]
            store_turns,
            ..
        } = &mut *self.st;
        // First every pair the entity is the source of, type by type in the order of the names.
        for &(relation, _) in occupied_links.iter() {
            #[cfg(test)]
            {
                *store_turns += 1;
            }
            let mut pairs = cells
                .pairs(relation)?
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            if !pairs.has_targets(entity) {
                continue;
            }
            pairs.unlink_source(entity, &mut |target| {
                push_unlinked(records, node, entity, target, relation);
            });
            self.change.touch(&[relation]);
        }
        // Then, type by type in the same order, the pairs that target it, in the order of the
        // ring of the target: the rule of the type applies (a source to destroy is in the
        // cascade already).
        for &(relation, rule) in occupied_links.iter() {
            #[cfg(test)]
            {
                *store_turns += 1;
            }
            let mut pairs = cells
                .pairs(relation)?
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            if !pairs.has_sources(entity) {
                continue;
            }
            pairs.release_target(entity, rule, &mut |source| {
                push_unlinked(records, node, source, entity, relation);
            });
            self.change.touch(&[relation]);
        }
        for &key in occupied_keyed.iter() {
            #[cfg(test)]
            {
                *store_turns += 1;
            }
            if take_keyed(cells, self.hooks.any_sink, key, entity)? {
                self.change.touch(&[key]);
            }
        }
        if let Some(id) = self.identity_at(location)? {
            self.index.remove(id, entity);
        }
        let archetype = location.archetype;
        if self.clearing != Some(archetype) {
            let last = self.change.last_of(archetype, location.row)?;
            self.op_per_column(
                cx,
                archetype,
                StoreOp::Take {
                    from: archetype,
                    hole: location.row,
                    last,
                    to: None,
                    entity,
                },
            )?;
            let moved = self.change.free_row(archetype, location.row, last)?;
            self.moved_one();
            if let Some(moved) = moved {
                self.entities.relocate(
                    moved.entity,
                    Location {
                        archetype,
                        row: moved.to,
                    },
                )?;
                self.st.moved.note(moved.entity);
            }
        }
        self.change.touch(self.graph.get(archetype)?.by_name());
        match fate {
            IndexFate::Free => self.entities.release(entity)?,
            IndexFate::Hold => self.entities.hold(entity)?,
        }
        if self.hooks.any_sink {
            self.hooks
                .sinks(self.cells)
                .note_death(entity, location.archetype, fate);
        }
        self.st.report.destroyed = self.st.report.destroyed.saturating_add(1);
        Ok(())
    }

    /// Adds the step `step` to the store of each column of `archetype`, in the order of its
    /// columns: the columns read in the graph one by one, never copied out of it.
    fn op_per_column(
        &mut self,
        cx: &LaneCx<'_>,
        archetype: ArchetypeId,
        step: StoreOp,
    ) -> Result<(), EcsError> {
        let mut at = 0;
        while let Some(&key) = self.graph.get(archetype)?.columns().get(at) {
            self.op(cx, key, step)?;
            at += 1;
        }
        Ok(())
    }

    /// Takes, before anything changes, the entities `filter` matches, in the order a query
    /// walks them: archetypes in their order of creation, rows in order. Each archetype whose
    /// every row matches by its types alone is marked whole.
    fn matching(&mut self, filter: &'static QueryFilter) -> Result<(), EcsError> {
        let cells = self.cells;
        let ApplyState {
            list, spans, terms, ..
        } = &mut *self.st;
        list.clear();
        spans.clear();
        terms.clear();
        // The filter resolved once: the key of each of its types, and where its values are.
        for (decls, with) in [(filter.with, true), (filter.without, false)] {
            for decl in decls {
                let Some(key) = cells.types.key_of_decl(decl) else {
                    // A type of another build: no entity has it.
                    if with {
                        return Ok(());
                    }
                    continue;
                };
                let decl = cells.types.decl(key)?;
                let place = if decl.in_archetype() {
                    TermPlace::Archetype
                } else if decl.relation.is_some() {
                    TermPlace::Links
                } else {
                    TermPlace::Keyed
                };
                terms.push(FilterTerm { key, with, place });
            }
        }
        let archetype_only = terms.iter().all(|term| term.place == TermPlace::Archetype);
        for (id, archetype) in self.graph.iter() {
            // An archetype without a row is passed first, its types unread.
            if self.change.rows_of(id)? == 0
                || !terms.iter().all(|term| {
                    term.place != TermPlace::Archetype || archetype.has(term.key) == term.with
                })
            {
                continue;
            }
            let start = list.len();
            self.change
                .rows_in_order(id, &mut |entity, _| list.push(entity))?;
            if !archetype_only {
                keep_outside_matches(cells, terms, list, start)?;
            }
            spans.push((id, list.len(), archetype_only));
        }
        Ok(())
    }

    /// Destroys every entity of `filter`, in the order a query walks them; a whole archetype
    /// is emptied at once (its chunks to the reserve, no row taken one by one) when nothing
    /// can keep one of its rows (a sink, the authority of another machine, the check of what
    /// the system says it destroys).
    fn destroy_matching(
        &mut self,
        cx: &LaneCx<'_>,
        filter: &'static QueryFilter,
    ) -> Result<(), EcsError> {
        self.matching(filter)?;
        if self.st.list.is_empty() {
            return Ok(());
        }
        let fast = !self.hooks.any_sink
            && !self.checks_reach
            && matches!(self.rules.authority_check, AuthorityCheck::Off);
        // The stores of links and of keyed values found, if not yet, for the whole list.
        self.find_occupied_stores()?;
        let list = core::mem::take(&mut self.st.list);
        let spans = core::mem::take(&mut self.st.spans);
        let mut start = 0;
        let mut outcome = Ok(());
        for &(archetype, end, whole) in &spans {
            let clear = fast && whole;
            if clear {
                self.clearing = Some(archetype);
            }
            for &entity in list.get(start..end).unwrap_or(&[]) {
                // Gone already (an earlier cascade), of another machine in `remote`, or outside
                // what the system says it destroys.
                let Some(location) = self.live(entity) else {
                    continue;
                };
                let step = self.left_alive(entity, location).and_then(|left| {
                    if left {
                        Ok(())
                    } else {
                        self.destroy_found(cx, entity)
                    }
                });
                if let Err(error) = step {
                    outcome = Err(error);
                    break;
                }
            }
            self.clearing = None;
            if outcome.is_err() {
                break;
            }
            if clear {
                outcome = self.clear_archetype(cx, archetype);
                if outcome.is_err() {
                    break;
                }
            }
            start = end;
        }
        self.st.list = list;
        self.st.spans = spans;
        outcome
    }

    /// Empties `archetype` at once: its layout and every column, without a move.
    fn clear_archetype(&mut self, cx: &LaneCx<'_>, archetype: ArchetypeId) -> Result<(), EcsError> {
        self.op_per_column(cx, archetype, StoreOp::Clear { archetype })?;
        self.change.clear_layout(archetype)?;
        self.st.report.cleared_archetypes = self.st.report.cleared_archetypes.saturating_add(1);
        Ok(())
    }

    /// Gives (`value`) or removes (`None`) the type `key` to or from every entity of `filter`,
    /// in the order a query walks them. A marker added to or removed from a whole archetype
    /// whose archetype of arrival is empty changes the archetype of its columns, without
    /// copying a row.
    fn change_matching(
        &mut self,
        cx: &LaneCx<'_>,
        filter: &'static QueryFilter,
        key: ComponentKey,
        value: Option<u32>,
    ) -> Result<(), EcsError> {
        self.matching(filter)?;
        let cells = self.cells;
        let decl = cells.types.decl(key)?;
        // A marker whose companion the entities may lack moves them one by one, with it.
        let marker =
            decl.in_archetype() && !cells.stores.has_store(key) && decl.companion.is_none();
        let fast = marker && matches!(self.rules.authority_check, AuthorityCheck::Off);
        let list = core::mem::take(&mut self.st.list);
        let spans = core::mem::take(&mut self.st.spans);
        let mut start = 0;
        let mut outcome = Ok(());
        for &(archetype, end, whole) in &spans {
            let entities = list.get(start..end).unwrap_or(&[]);
            start = end;
            if fast && whole && self.relabel(cx, archetype, key, value.is_some(), entities)? {
                continue;
            }
            for &entity in entities {
                let Some(location) = self.live(entity) else {
                    continue;
                };
                // In `remote`, an entity of another machine is left, refused and counted.
                match self.foreign(location) {
                    Ok(false) => {}
                    Ok(true) => continue,
                    Err(error) => {
                        outcome = Err(error);
                        break;
                    }
                }
                let step = match value {
                    Some(index) => self.insert_kept(
                        cx,
                        Insertion {
                            target: entity,
                            location,
                            key,
                            index,
                            copy: true,
                            kind: RecordKind::AddMatching,
                        },
                    ),
                    None => self.remove(cx, entity, location, key),
                };
                if let Err(error) = step {
                    outcome = Err(error);
                    break;
                }
            }
            if outcome.is_err() {
                break;
            }
        }
        self.st.list = list;
        self.st.spans = spans;
        outcome
    }

    /// The marker `key` added to (`add`) or removed from every entity of `archetype` by a swap
    /// of its layout and its columns with the archetype of arrival, when that one is empty;
    /// whether it was done so.
    fn relabel(
        &mut self,
        cx: &LaneCx<'_>,
        archetype: ArchetypeId,
        key: ComponentKey,
        add: bool,
        entities: &[EntityHandle],
    ) -> Result<bool, EcsError> {
        if self.graph.get(archetype)?.has(key) == add {
            return Ok(false);
        }
        let to = step_archetype(
            self.cells,
            self.rules,
            &mut self.change,
            &mut self.graph,
            archetype,
            key,
            add,
        )?;
        if to == archetype || self.change.rows_of(to)? != 0 {
            return Ok(false);
        }
        if self.graph.get(to)?.rows_per_chunk() != self.graph.get(archetype)?.rows_per_chunk() {
            return Ok(false);
        }
        self.change.swap_layouts(archetype, to)?;
        self.op_per_column(
            cx,
            archetype,
            StoreOp::Swap {
                a: archetype,
                b: to,
            },
        )?;
        let entities_table = &mut self.entities;
        let moved_list = &mut self.st.moved;
        let mut result = Ok(());
        self.change.rows_in_order(to, &mut |entity, row| {
            if result.is_ok() {
                result = entities_table.relocate(entity, Location { archetype: to, row });
                moved_list.note(entity);
            }
        })?;
        result?;
        let kind = if add {
            StructureKind::Add
        } else {
            StructureKind::Remove
        };
        for &entity in entities {
            self.record(entity, Some(key), kind);
        }
        self.change.touch(self.graph.get(archetype)?.by_name());
        self.change.touch(self.graph.get(to)?.by_name());
        self.change.touch(&[key]);
        self.st.report.relabeled_archetypes = self.st.report.relabeled_archetypes.saturating_add(1);
        Ok(true)
    }

    /// Ends the plan: the steps of each store go to the cells, for its node.
    fn finish(self) -> Result<(), EcsError> {
        let cells = self.cells;
        cells
            .deferred
            .version
            .store(self.change.version(), Ordering::Release);
        for &key in &self.st.touched {
            let cell = cells
                .deferred
                .store_ops
                .get(key.index())
                .ok_or(EcsError::UnknownType)?;
            let mut ops = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
            if let Some(mine) = self.st.ops.get_mut(key.index()) {
                let before = mine.capacity();
                core::mem::swap(&mut *ops, mine);
                mine.clear();
                // The list kept now may have another room: the running sum follows, nothing
                // counted again.
                cells.steps_resized(before, mine.capacity());
            }
        }
        self.st.touched_set.clear();
        self.st.planned = true;
        Ok(())
    }
}

/// Writes into `records` the two records of the pair of `source` to `target` of the link
/// `relation` unlinked, at the node `node`.
fn push_unlinked(
    records: &mut Vec<StructureRecord>,
    node: u32,
    source: EntityHandle,
    target: EntityHandle,
    relation: ComponentKey,
) {
    records.extend(
        link_records(source, target, relation, StructureKind::Unrelate)
            .map(|record| record.at_node(node)),
    );
}

/// Where the values of a type of a filter are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TermPlace {
    /// In the archetypes: one test of a bit per archetype.
    Archetype,
    /// A link: the entity is the source of a pair.
    Links,
    /// A keyed store.
    Keyed,
}

/// One type of a filter, resolved once per operation in bulk: its key, whether the entities
/// must have it (`with`) or lack it, and where its values are.
#[derive(Clone, Copy)]
struct FilterTerm {
    key: ComponentKey,
    with: bool,
    place: TermPlace,
}

/// Keeps, of the entities `list[start..]`, in their order, those that match the terms of
/// `terms` outside the archetypes (keyed types, links the entity is the source of): each
/// store borrowed once for the whole list, never once per entity.
fn keep_outside_matches(
    cells: &WorldCells,
    terms: &[FilterTerm],
    list: &mut Vec<EntityHandle>,
    start: usize,
) -> Result<(), EcsError> {
    for term in terms {
        if list.len() == start {
            break;
        }
        match term.place {
            TermPlace::Archetype => {}
            TermPlace::Links => {
                let pairs = cells
                    .pairs(term.key)?
                    .try_borrow()
                    .map_err(|_| EcsError::Busy)?;
                retain_from(list, start, |entity| pairs.has_targets(entity) == term.with);
            }
            TermPlace::Keyed => {
                let values = cells
                    .keyed(term.key)?
                    .try_borrow()
                    .map_err(|_| EcsError::Busy)?;
                retain_from(list, start, |entity| {
                    values.value(entity).is_some() == term.with
                });
            }
        }
    }
    Ok(())
}

/// Keeps, of the entities `list[start..]`, in their order, those `keeps` says, in place.
fn retain_from(list: &mut Vec<EntityHandle>, start: usize, keeps: impl Fn(EntityHandle) -> bool) {
    let mut kept = start;
    for at in start..list.len() {
        let entity = list[at];
        if keeps(entity) {
            list[kept] = entity;
            kept += 1;
        }
    }
    list.truncate(kept);
}

/// The value at `index` of the queue of `key` in the lane of `cx` (a copy of it when `copy`),
/// handed to `f`; its pending entities were replaced when its block was planned.
fn lane_slot<R>(
    cx: &LaneCx<'_>,
    key: ComponentKey,
    index: u32,
    copy: bool,
    f: impl FnOnce(&mut dyn Any) -> Result<R, EcsError>,
) -> Result<R, EcsError> {
    let cell = cx
        .lane
        .values
        .get(key.index())
        .ok_or(EcsError::UnknownType)?;
    let mut queue = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
    let queue = queue.as_deref_mut().ok_or(EcsError::NoComponent)?;
    let slot = if copy {
        queue.copy_to_spare(index)?
    } else {
        queue.slot_mut(index).ok_or(EcsError::NoComponent)?
    };
    f(slot)
}

/// The rounds left `OPEN` of the writers before the one at `at` in the order, closed: a plan
/// stopped at `at` passed them, the writers after it are not reached and stay as they are,
/// the point not being counted. Only when a plan stops.
#[cold]
fn close_open_before(table: &WriterTable, at: usize) {
    let passed = table
        .order
        .iter()
        .take(at)
        .filter_map(|&id| table.writers.get(usize::try_from(id).ok()?));
    for writer in passed {
        if writer.state.load(Ordering::Acquire) == round::OPEN {
            writer.state.store(round::IDLE, Ordering::Release);
        }
    }
}

/// The items `start..start + count` of a lane.
fn item_range(items: &[Item], start: u32, count: u32) -> Result<&[Item], EcsError> {
    let start = usize::try_from(start).map_err(|_| EcsError::Full)?;
    let end = start.saturating_add(usize::try_from(count).map_err(|_| EcsError::Full)?);
    items.get(start..end).ok_or(EcsError::NoSuchRow)
}

/// Whether `op` emits an event of the type `event` by the same way (`declared`).
fn emits(op: Op, event: EventKey, declared: bool) -> bool {
    matches!(op, Op::Emit { event: other, declared: way, .. } if other == event && way == declared)
}

#[cfg(test)]
mod store_walk_tests {
    use t3dd_tasks::NodeRank;

    use crate::deferred::{DeferredWriter, SystemId};
    use crate::entity::EntityHandle;
    use crate::registry::ComponentKey;
    use crate::{
        Component, ComponentDecl, ComponentSet, EcsError, OnTargetDestroyed, ReflectedValues,
        RelationDecl, RelationTargets, Storage, World,
    };

    /// A place: what every entity of the tests holds.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "walk.spot")]
    struct Spot(f32);

    impl Component for Spot {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Spot>();
    }

    /// Declares a link `$name` of the rule `$rule`.
    macro_rules! link {
        ($name:ident, $stable:literal, $rule:expr) => {
            #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
            #[reflect(name = $stable)]
            struct $name;

            impl Component for $name {
                const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<$name>()
                    .with_relation(RelationDecl::unordered(RelationTargets::Many, $rule));
            }
        };
    }

    link!(Ties, "walk.ties", OnTargetDestroyed::Remove);
    link!(Binds, "walk.binds", OnTargetDestroyed::DestroySource);
    link!(Grips, "walk.grips", OnTargetDestroyed::KeepDangling);

    /// Declares a keyed type `$name`.
    macro_rules! keyed {
        ($name:ident, $stable:literal) => {
            #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
            #[reflect(name = $stable)]
            struct $name(u32);

            impl Component for $name {
                const DECL: &'static ComponentDecl =
                    &ComponentDecl::of_cloneable::<$name>().with_storage(Storage::Keyed);
            }
        };
    }

    keyed!(Note, "walk.note");
    keyed!(Badge, "walk.badge");

    /// One type of link, the one the tests fill.
    static FEW: ComponentSet = ComponentSet {
        module: "walk",
        components: &[Spot::DECL, Ties::DECL],
    };

    /// The same, with two more types of links and two keyed types, all left empty.
    static MANY: ComponentSet = ComponentSet {
        module: "walk",
        components: &[
            Spot::DECL,
            Ties::DECL,
            Binds::DECL,
            Grips::DECL,
            Note::DECL,
            Badge::DECL,
        ],
    };

    /// The targets a source ties, each then destroyed by a record of its own.
    const TARGETS: usize = 8;

    /// A world of the types of `set`, on a machine of a cache of 128 KiB, with the key of
    /// `Ties`.
    fn world_of(set: &'static ComponentSet) -> Result<(World, ComponentKey), EcsError> {
        let world = crate::test_support::world_of_sets(&[set])?;
        let ties = world
            .types()
            .key_of_decl(Ties::DECL)
            .ok_or(EcsError::UnknownType)?;
        Ok((world, ties))
    }

    /// The searches of the stores of one application that destroys an entity, makes `write`
    /// on the only entity with a keyed value `Note` (whose key it is given) and its only pair,
    /// then destroys another one.
    fn finds_around(
        write: &mut dyn FnMut(&mut DeferredWriter<'_>, EntityHandle, EntityHandle, ComponentKey),
    ) -> Result<u64, EcsError> {
        let (mut world, ties) = world_of(&MANY)?;
        let holder = world.create_now(&mut ReflectedValues(&[
            (Spot::DECL, &Spot(0.0)),
            (Note::DECL, &Note(1)),
        ]))?;
        let mut made = [EntityHandle::DANGLING; 3];
        for entity in &mut made {
            *entity = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(1.0))]))?;
        }
        let [target, first, second] = made;
        world.relate_now(ties, holder, target, &Ties)?;
        let note = world
            .types()
            .key_of_decl(Note::DECL)
            .ok_or(EcsError::UnknownType)?;
        let writer = world.add_writer(SystemId(NodeRank(1)))?;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.destroy(first);
            write(deferred, holder, target, note);
            deferred.destroy(second);
        })?;
        let finds = world.apply.store_finds;
        let report = world.write_queued_now()?;
        assert_eq!(report.destroyed, 2);
        Ok(world.apply.store_finds - finds)
    }

    /// A write that replaces the only value of a keyed store, or the only pair of a store of
    /// links, between two destructions, fills no empty store: the stores are searched once.
    #[test]
    fn a_replacement_between_two_destructions_searches_the_stores_once() -> Result<(), EcsError> {
        let replace_value = finds_around(&mut |deferred, holder, _, _| {
            deferred.insert(holder, Note(2));
        })?;
        assert_eq!(replace_value, 1);
        let replace_pair = finds_around(&mut |deferred, holder, target, _| {
            deferred.relate(holder, target, Ties);
        })?;
        assert_eq!(replace_pair, 1);
        Ok(())
    }

    /// A store found holding something, emptied then filled again between two destructions,
    /// is in the stores found already: they are searched once.
    #[test]
    fn a_store_found_emptied_and_filled_again_searches_the_stores_once() -> Result<(), EcsError> {
        let value_again = finds_around(&mut |deferred, holder, _, note| {
            deferred.remove(holder, note);
            deferred.insert(holder, Note(2));
        })?;
        assert_eq!(value_again, 1);
        let pair_again = finds_around(&mut |deferred, holder, target, _| {
            deferred.unrelate::<Ties>(holder, target);
            deferred.relate(holder, target, Ties);
        })?;
        assert_eq!(pair_again, 1);
        Ok(())
    }

    /// The searches of the stores and the turns over them of one application that destroys,
    /// one by one, the `TARGETS` targets a source ties, in a world of the types of `set`.
    fn walks_of(set: &'static ComponentSet) -> Result<(u64, u64), EcsError> {
        let (mut world, ties) = world_of(set)?;
        let source = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(0.0))]))?;
        let mut targets = [EntityHandle::DANGLING; TARGETS];
        for target in &mut targets {
            *target = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(1.0))]))?;
            world.relate_now(ties, source, *target, &Ties)?;
        }
        let writer = world.add_writer(SystemId(NodeRank(1)))?;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            for &target in &targets {
                deferred.destroy(target);
            }
        })?;
        let (finds, turns) = (world.apply.store_finds, world.apply.store_turns);
        let report = world.write_queued_now()?;
        assert_eq!(report.destroyed, t3dd_base::saturated_u32(TARGETS));
        Ok((
            world.apply.store_finds - finds,
            world.apply.store_turns - turns,
        ))
    }

    /// N destructions of one application search the stores once, and walk only the one
    /// that holds something: as many turns whatever the count of types declared
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.18).
    #[test]
    fn destructions_walk_only_the_stores_that_hold_something() -> Result<(), EcsError> {
        let few = walks_of(&FEW)?;
        let many = walks_of(&MANY)?;
        assert_eq!(few.0, 1);
        assert_eq!(many, few);
        // Per target: the cascade looks at the one link, and the two walks of its pairs.
        assert_eq!(few.1, u64::try_from(3 * TARGETS).unwrap_or(u64::MAX));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::deferred::lanes::WriterId;
    use crate::{Component, ComponentSet, ReflectedValues, TypeRegistry};

    /// A position, which brings its companion `Mark`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "plan.spot")]
    struct Spot(f32);

    impl Component for Spot {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Spot>().with_companion::<Mark>();
    }

    /// The companion of `Spot`: its starting value queued by the plan.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "plan.mark")]
    struct Mark(u32);

    impl Component for Mark {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Mark>();
    }

    static PLAN_TYPES: ComponentSet = ComponentSet {
        module: "plan",
        components: &[Spot::DECL, Mark::DECL],
    };

    /// A world of the module `plan`, one lane, and `writers` writers in the order of their
    /// systems.
    fn plan_world(writers: u32) -> Result<(World, Vec<WriterId>), EcsError> {
        let mut world = crate::test_support::world_of_sets(&[&PLAN_TYPES])?;
        world.set_lanes(1)?;
        let writers = (1..=writers)
            .map(|rank| world.add_writer(SystemId(t3dd_tasks::NodeRank(rank))))
            .collect::<Result<_, _>>()?;
        Ok((world, writers))
    }

    /// A creation of many copies of one model is judged once for a type given twice, whatever
    /// its count of copies; each single creation once. The set of the types given is empty
    /// between two creations: only the bits read are taken off (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 54).
    #[test]
    fn a_model_of_many_copies_is_judged_once() -> Result<(), EcsError> {
        const COPIES: u32 = 16;
        let (mut world, writers) = plan_world(1)?;
        let writer = *writers.first().ok_or(EcsError::NoSuchRow)?;
        let walks = world.apply.double_walks;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.create_n(
                &mut ReflectedValues(&[(Spot::DECL, &Spot(1.0)), (Mark::DECL, &Mark(2))]),
                COPIES,
            );
            deferred.create(&mut ReflectedValues(&[(Spot::DECL, &Spot(3.0))]));
            deferred.create(&mut ReflectedValues(&[
                (Mark::DECL, &Mark(4)),
                (Mark::DECL, &Mark(5)),
            ]));
        })?;
        let report = world.write_queued_now()?;
        assert_eq!((report.created, report.refused), (COPIES + 1, 1));
        assert_eq!(world.apply.double_walks - walks, 3);
        assert!(world.apply.given.is_empty());
        Ok(())
    }

    /// A round of `writer` that records one creation.
    fn create_one(world: &mut World, writer: WriterId) -> Result<(), EcsError> {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.create(&mut ReflectedValues(&[(Spot::DECL, &Spot(1.0))]));
        })
    }

    /// Begins a round of `writer` and writes its block with nothing: left open.
    fn left_open(world: &mut World, writer: WriterId) -> Result<(), EcsError> {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |_| {})
    }

    /// A point of application with the table of the writers held elsewhere, that must have
    /// nothing waiting: it borrows not even that table, and begins no application.
    fn quiet_point_with_the_table_held(world: &mut World) -> Result<(), EcsError> {
        let cells = Arc::clone(&world.cells);
        let _held = cells
            .deferred
            .writers
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        world.plan_application()?;
        assert!(!world.apply.planned);
        Ok(())
    }

    /// A point of application whose plan stops in the first lane of `writer`, its log read
    /// elsewhere.
    fn plan_stopped_in(world: &mut World, writer: WriterId) -> Result<(), EcsError> {
        plan_stopped_while(world, writer, |live, plan| {
            let _read = live
                .lanes
                .first()
                .ok_or(EcsError::NoSuchRow)?
                .log
                .try_borrow()
                .map_err(|_| EcsError::Busy)?;
            plan();
            Ok(())
        })
    }

    /// A point of application whose plan stops before `writer`, its cases written elsewhere.
    fn plan_stopped_before(world: &mut World, writer: WriterId) -> Result<(), EcsError> {
        plan_stopped_while(world, writer, |live, plan| {
            let _written = live.cases.try_borrow_mut().map_err(|_| EcsError::Busy)?;
            plan();
            Ok(())
        })
    }

    /// A point of application refused busy while `hold` holds a part of `writer`: `hold` takes
    /// it, then calls the plan it is given, which must be refused.
    fn plan_stopped_while(
        world: &mut World,
        writer: WriterId,
        hold: impl FnOnce(&crate::deferred::lanes::Writer, &mut dyn FnMut()) -> Result<(), EcsError>,
    ) -> Result<(), EcsError> {
        let cells = Arc::clone(&world.cells);
        let table = cells
            .deferred
            .writers
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let mut planned = false;
        hold(table.live(writer)?, &mut || {
            assert_eq!(world.plan_application().err(), Some(EcsError::Busy));
            planned = true;
        })?;
        assert!(planned, "the plan is tried while the part is held");
        Ok(())
    }

    /// A step of base `start`, entered at its node 6, and four writers: left open, written,
    /// left open, written.
    fn four_rounds_in_a_step(start: u64) -> Result<(World, Vec<WriterId>), EcsError> {
        let (mut world, writers) = plan_world(4)?;
        world.open_step_untimed(crate::test_support::step_versions(start, 8))?;
        world.enter_node(crate::change::WorldVersion(start + 6))?;
        left_open(&mut world, writers[0])?;
        create_one(&mut world, writers[1])?;
        left_open(&mut world, writers[2])?;
        create_one(&mut world, writers[3])?;
        Ok((world, writers))
    }

    /// A point with nothing waiting has no plan: it borrows not even the table of the
    /// writers, held here elsewhere, without a round as with a round begun and left empty,
    /// and begins no application. A record makes the plan borrow it, and stop on it held:
    /// the record waits for the next point.
    #[test]
    fn a_point_with_nothing_waiting_has_no_plan() -> Result<(), EcsError> {
        let (mut world, writers) = plan_world(1)?;
        let writer = writers[0];
        let cells = Arc::clone(&world.cells);
        quiet_point_with_the_table_held(&mut world)?;
        left_open(&mut world, writer)?;
        quiet_point_with_the_table_held(&mut world)?;
        create_one(&mut world, writer)?;
        {
            let _held = cells
                .deferred
                .writers
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            assert_eq!(world.plan_application().err(), Some(EcsError::Busy));
        }
        assert_eq!(world.write_queued_now()?.created, 1);
        Ok(())
    }

    /// Whether the queue of `key` in the lane `lane` of `writer` holds a slot (a value, or the
    /// place of one a replay took), and whether the lane names queues to empty.
    fn lane_holds(
        cells: &WorldCells,
        writer: WriterId,
        lane: usize,
        key: ComponentKey,
    ) -> Result<(bool, bool), EcsError> {
        let table = cells
            .deferred
            .writers
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let lane = table
            .live(writer)?
            .lanes
            .get(lane)
            .ok_or(EcsError::NoSuchRow)?;
        let mut queue = lane
            .values
            .get(key.index())
            .ok_or(EcsError::UnknownType)?
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        let log = lane.log.try_borrow().map_err(|_| EcsError::Busy)?;
        Ok((
            queue
                .as_deref_mut()
                .is_some_and(|queue| queue.slot_mut(0).is_some()),
            !log.filled_values.is_empty() || !log.filled_events.is_empty(),
        ))
    }

    /// An application empties the queues a lane filled, that of the companion the plan
    /// filled included, and no other: a value in a queue of a lane that wrote nothing stays
    /// (put there by hand, as no writer can: a lane that wrote nothing is not touched).
    /// Nothing stays named from one application to the next.
    #[test]
    fn an_application_empties_only_the_queues_filled() -> Result<(), EcsError> {
        let (mut world, writers) = plan_world(1)?;
        world.set_lanes(2)?;
        let writer = writers[0];
        let cells = Arc::clone(&world.cells);
        let spot = cells.types.key_of::<Spot>().ok_or(EcsError::UnknownType)?;
        let mark = cells.types.key_of::<Mark>().ok_or(EcsError::UnknownType)?;
        {
            let table = cells
                .deferred
                .writers
                .try_borrow()
                .map_err(|_| EcsError::Busy)?;
            let lane = table
                .live(writer)?
                .lanes
                .get(1)
                .ok_or(EcsError::NoSuchRow)?;
            let mut queue = lane
                .values
                .get(spot.index())
                .ok_or(EcsError::UnknownType)?
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            let queue = queue.get_or_insert_with(crate::deferred::values::value_queue_for::<Spot>);
            (&mut **queue as &mut dyn Any)
                .downcast_mut::<crate::deferred::values::Values<Spot>>()
                .ok_or(EcsError::WrongType)?
                .push(Spot(9.0))?;
        }
        for _ in 0..2 {
            create_one(&mut world, writer)?;
            assert_eq!(lane_holds(&cells, writer, 0, spot)?, (true, true));
            // The plan queues the companion: the queue of `Mark` is full until the end.
            world.plan_application()?;
            assert_eq!(lane_holds(&cells, writer, 0, mark)?, (true, true));
            assert_eq!(world.end_application(Ending::Boundary)?.created, 1);
            assert_eq!(lane_holds(&cells, writer, 0, spot)?, (false, false));
            assert_eq!(lane_holds(&cells, writer, 0, mark)?, (false, false));
            assert_eq!(lane_holds(&cells, writer, 1, spot)?, (true, false));
        }
        Ok(())
    }

    /// An application counts the bytes of its lists only when one changed its room, once, at
    /// its end, out of a step as in one, and the lists of the steps of the stores, exchanged at
    /// each plan, follow by their running sum: after a burst, small applications count nothing
    /// more and `world.status` stays right. Faults caught: every application walking all its
    /// lists; the two lists of steps of a store of different rooms after a burst counted again
    /// at every plan; an application out of a step leaving the status behind (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
    /// precision 79 point 5).
    #[test]
    fn an_application_counts_its_lists_only_when_they_grew() -> Result<(), EcsError> {
        const BURST: usize = 100;
        const SMALL: usize = 3;
        let (mut world, writers) = plan_world(1)?;
        let writer = *writers.first().ok_or(EcsError::NoSuchRow)?;
        let count = |world: &World| world.apply.held_counts;
        // The bytes the world says against those its lists hold, walked.
        let right = |world: &World| {
            assert_eq!(
                world.cells.apply_held.load(Ordering::Relaxed),
                world.apply.held()
            );
            assert_eq!(
                world.cells.apply_steps_bytes.load(Ordering::Relaxed),
                world.apply.steps_held()
            );
        };
        let created = |world: &mut World, n: usize| -> Result<(), EcsError> {
            world.begin_writes(writer, 1)?;
            world.write_deferred(writer, 0, 0, &mut |deferred| {
                for _ in 0..n {
                    deferred.create(&mut ReflectedValues(&[(Spot::DECL, &Spot(1.0))]));
                }
            })?;
            world.write_queued_now().map(|_| ())
        };
        let counts = count(&world);
        created(&mut world, BURST)?;
        // The lists grew: counted once, at the end of the application, out of a step.
        assert_eq!(count(&world), counts + 1);
        right(&world);
        world.status()?;
        assert_eq!(count(&world), counts + 1, "the status counts nothing");
        // Small applications after the burst: the two lists of steps of the store, of different
        // rooms, exchanged at each plan.
        for _ in 0..2 {
            created(&mut world, SMALL)?;
        }
        let warm = count(&world);
        for _ in 0..6 {
            created(&mut world, SMALL)?;
            assert_eq!(count(&world), warm, "no list reallocated: no count");
            right(&world);
        }
        Ok(())
    }

    /// A plan stopped on its way leaves the writers it did not reach waiting: the next point
    /// applies them.
    #[test]
    fn a_plan_stopped_leaves_the_writers_left_waiting() -> Result<(), EcsError> {
        let (mut world, writers) = plan_world(2)?;
        for &writer in &writers {
            create_one(&mut world, writer)?;
        }
        plan_stopped_in(&mut world, writers[0])?;
        // The record of the first writer refused, that of the second applied next.
        assert_eq!(world.end_application(Ending::Boundary)?.refused, 1);
        assert_eq!(world.write_queued_now()?.created, 1);
        assert_eq!(world.status()?.entities, 1);
        Ok(())
    }

    /// A point with something waiting applies the writers whose round is written, and closes
    /// the round another left open without walking it: that writer begins again at once.
    #[test]
    fn a_full_point_closes_the_rounds_left_open() -> Result<(), EcsError> {
        let (mut world, writers) = plan_world(2)?;
        left_open(&mut world, writers[0])?;
        create_one(&mut world, writers[1])?;
        assert_eq!(world.begin_writes(writers[0], 1), Err(EcsError::Busy));
        assert_eq!(world.write_queued_now()?.created, 1);
        world.begin_writes(writers[0], 1)?;
        Ok(())
    }

    /// A plan stopped on its way, in a step: the round left open before the writer it stopped
    /// in is closed, as the plan passed it; the one after is not reached and stays open, and
    /// the systems taken back if the step is abandoned start from its own (`011-api-publique.md` precision 24
    /// point 20), not from the next written.
    #[test]
    fn a_plan_stopped_resumes_from_the_first_round_open_it_did_not_reach() -> Result<(), EcsError> {
        let start = 10;
        let (mut world, writers) = four_rounds_in_a_step(start)?;
        plan_stopped_in(&mut world, writers[1])?;
        // The third writer's system, of rank 3: the first not reached.
        assert_eq!(world.apply.point_in_step, Some(start + 3));
        world.begin_writes(writers[0], 1)?;
        assert_eq!(world.begin_writes(writers[2], 1), Err(EcsError::Busy));
        Ok(())
    }

    /// A plan stopped before a writer whose cases it cannot read: that writer is not reached,
    /// its records wait, and the systems taken back if the step is abandoned start from its
    /// own (`011-api-publique.md` precision 24 point 20); the round left open before it is closed, the one after it
    /// stays open.
    #[test]
    fn a_plan_stopped_before_a_writer_resumes_from_it() -> Result<(), EcsError> {
        let start = 10;
        let (mut world, writers) = four_rounds_in_a_step(start)?;
        plan_stopped_before(&mut world, writers[1])?;
        // The second writer's system, of rank 2.
        assert_eq!(world.apply.point_in_step, Some(start + 2));
        world.begin_writes(writers[0], 1)?;
        for &waiting in &writers[1..] {
            assert_eq!(world.begin_writes(waiting, 1), Err(EcsError::Busy));
        }
        Ok(())
    }

    /// The room of the lists of the queues filled in the first lane of `writer`: of values,
    /// and of events.
    fn room(world: &World, writer: WriterId) -> Result<(usize, usize), EcsError> {
        let table = world
            .cells
            .deferred
            .writers
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let lane = table
            .live(writer)?
            .lanes
            .first()
            .ok_or(EcsError::NoSuchRow)?;
        let log = lane.log.try_borrow().map_err(|_| EcsError::Busy)?;
        Ok((log.filled_values.capacity(), log.filled_events.capacity()))
    }

    /// The lists of the queues filled have room for the queues made in the lane, not per type
    /// of the world. No room before any queue is made. After a round, room for some (the
    /// first room a list is given already passes two); the same at the next round, which
    /// makes none. After a trim, which shrinks the room to the count of the queues made, a
    /// place still for the queue of `Spot` made by the system and for that of `Mark` made by
    /// the plan: this last line is what sees a queue made and not counted. What a trim gives
    /// back is tried by `the_room_of_the_queues_filled_follows_the_queues_kept`.
    #[test]
    fn the_lists_of_the_queues_filled_hold_a_place_per_queue_made() -> Result<(), EcsError> {
        let (mut world, writers) = plan_world(1)?;
        let writer = writers[0];
        assert_eq!(room(&world, writer)?, (0, 0));
        create_one(&mut world, writer)?;
        assert_eq!(world.write_queued_now()?.created, 1);
        let made = room(&world, writer)?;
        assert!(made.0 >= 2 && made.1 == 0, "{made:?}");
        create_one(&mut world, writer)?;
        assert_eq!(world.write_queued_now()?.created, 1);
        assert_eq!(room(&world, writer)?, made);
        world.cells.deferred.trim(&mut RoomToFree::default());
        let trimmed = room(&world, writer)?;
        assert!(trimmed.0 >= 2, "{trimmed:?}");
        Ok(())
    }

    /// A type of component of the tests, of the name `$name`, holding a number.
    macro_rules! test_component {
        ($ty:ident, $name:literal) => {
            #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
            #[reflect(name = $name)]
            struct $ty(u32);

            impl Component for $ty {
                const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<$ty>();
            }
        };
    }

    /// A type of event of the tests, of the name `$name`, holding a number.
    macro_rules! test_event {
        ($ty:ident, $name:literal) => {
            #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
            #[reflect(name = $name)]
            struct $ty(u32);

            impl crate::Event for $ty {
                const DECL: &'static crate::EventDecl = &crate::EventDecl::of::<$ty>();
            }
        };
    }

    // Five types and two events of the module `early`, as many of the module `late`: queues
    // a rekey forgets, and queues made after it.
    test_component!(Ash, "early.ash");
    test_component!(Dust, "early.dust");
    test_component!(Soot, "early.soot");
    test_component!(Smoke, "early.smoke");
    test_component!(Ember, "early.ember");
    test_event!(Puff, "early.puff");
    test_event!(Crack, "early.crack");
    test_component!(Glow, "late.glow");
    test_component!(Hue, "late.hue");
    test_component!(Tint, "late.tint");
    test_component!(Shade, "late.shade");
    test_component!(Haze, "late.haze");
    test_event!(Chime, "late.chime");
    test_event!(Bell, "late.bell");

    static EARLY_EVENTS: crate::ResourceSet = crate::ResourceSet {
        module: "early",
        resources: &[],
        events: &[<Puff as crate::Event>::DECL, <Crack as crate::Event>::DECL],
    };

    static LATE_EVENTS: crate::ResourceSet = crate::ResourceSet {
        module: "late",
        resources: &[],
        events: &[<Chime as crate::Event>::DECL, <Bell as crate::Event>::DECL],
    };

    static EARLY_TYPES: ComponentSet = ComponentSet {
        module: "early",
        components: &[Ash::DECL, Dust::DECL, Soot::DECL, Smoke::DECL, Ember::DECL],
    };

    static LATE_TYPES: ComponentSet = ComponentSet {
        module: "late",
        components: &[Glow::DECL, Hue::DECL, Tint::DECL, Shade::DECL, Haze::DECL],
    };

    /// The world takes the types of the module `early` alone, or of `late` alone, forgetting
    /// the others, then a round of `writer` makes the queues of its five types and its two
    /// events, each value aimed at no entity.
    fn rekey_and_fill(world: &mut World, writer: WriterId, early: bool) -> Result<(), EcsError> {
        let mut registry = TypeRegistry::new();
        if early {
            registry.declare(&EARLY_TYPES);
            registry.declare_resources(&EARLY_EVENTS);
        } else {
            registry.declare(&LATE_TYPES);
            registry.declare_resources(&LATE_EVENTS);
        }
        world.rekey(&registry.freeze()?)?;
        let nowhere = EntityHandle::DANGLING;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            if early {
                deferred.insert(nowhere, Ash(1));
                deferred.insert(nowhere, Dust(1));
                deferred.insert(nowhere, Soot(1));
                deferred.insert(nowhere, Smoke(1));
                deferred.insert(nowhere, Ember(1));
                deferred.emit(Puff(1));
                deferred.emit(Crack(1));
            } else {
                deferred.insert(nowhere, Glow(1));
                deferred.insert(nowhere, Hue(1));
                deferred.insert(nowhere, Tint(1));
                deferred.insert(nowhere, Shade(1));
                deferred.insert(nowhere, Haze(1));
                deferred.emit(Chime(1));
                deferred.emit(Bell(1));
            }
        })?;
        // Dropped, not applied: the queues stay made in the lane, and no event reaches the
        // world, which would keep its type from being forgotten.
        world.drop_deferred();
        Ok(())
    }

    /// The room of the lists of the queues filled follows the queues the lane keeps: at least
    /// the five queues of values and the two of events made; rekeys that forget them, each
    /// followed by a system that makes as many others, leave it as it was, rekey after rekey,
    /// the count of the queues made being reset at each (many rekeys: whatever the first room
    /// a list is given, a count never reset would pass it). A last rekey forgets every queue
    /// and keeps the room: a trim then gives it back. The one thing supposed of `Vec`:
    /// `shrink_to` gives room back, as the standard library does.
    #[test]
    fn the_room_of_the_queues_filled_follows_the_queues_kept() -> Result<(), EcsError> {
        const REKEYS: usize = 6;
        let (mut world, writers) = plan_world(1)?;
        let writer = writers[0];
        rekey_and_fill(&mut world, writer, true)?;
        let first = room(&world, writer)?;
        assert!(first.0 >= 5 && first.1 >= 2, "{first:?}");
        for rekey in 1..REKEYS {
            rekey_and_fill(&mut world, writer, rekey % 2 == 0)?;
            assert_eq!(room(&world, writer)?, first, "rekey {rekey}");
        }
        world.rekey(&TypeRegistry::new().freeze()?)?;
        assert_eq!(room(&world, writer)?, first);
        world.cells.deferred.trim(&mut RoomToFree::default());
        let trimmed = room(&world, writer)?;
        assert!(trimmed.0 < first.0 && trimmed.1 < first.1, "{trimmed:?}");
        Ok(())
    }

    /// A step abandoned leaves nothing waiting: the next point is quiet, and borrows not even
    /// the table of the writers, held here elsewhere. The round of one writer dropped alone
    /// leaves the mark raised: the other writer still waits, and the next point applies it.
    #[test]
    fn a_step_abandoned_leaves_the_next_point_quiet() -> Result<(), EcsError> {
        let (mut world, writers) = plan_world(2)?;
        for &writer in &writers {
            create_one(&mut world, writer)?;
        }
        world.drop_deferred();
        quiet_point_with_the_table_held(&mut world)?;
        for &writer in &writers {
            create_one(&mut world, writer)?;
        }
        world.cells.deferred.drop_round(writers[0])?;
        assert_eq!(world.write_queued_now()?.created, 1);
        assert_eq!(world.status()?.entities, 1);
        Ok(())
    }

    #[test]
    fn held_counts_every_list_and_trim_waits_for_the_plan() {
        const N: usize = 100;
        let mut state = ApplyState::default();
        state.ops.push(Vec::with_capacity(N));
        state.touched.reserve(N);
        state.records.reserve(N);
        state.moved.entities.reserve(N);
        state.list.reserve(N);
        state.spans.reserve(N);
        state.terms.reserve(N);
        state.cascade.reserve(N);
        state.spared.reserve(N);
        state.occupied_links.reserve(N);
        state.occupied_keyed.reserve(N);
        state.from_columns.reserve(N);
        state.to_columns.reserve(N);
        state.asking.reserve(N);
        state.companions.reserve(N);
        state.adding.reserve(N);
        state.filled.keys.reserve(N);
        state.applied.reserve(N);
        state.doomed = BitSet::with_capacity(8 * N);
        state.touched_set = BitSet::with_capacity(8 * N);
        state.given = BitSet::with_capacity(8 * N);
        // Every list it keeps is counted, each at least `N` entries of its own size, the lists
        // of the steps apart (their running sum).
        let steps = u64::try_from(N * size_of::<StoreOp>()).unwrap_or(u64::MAX);
        assert!(state.steps_held() >= steps);
        let handle = size_of::<EntityHandle>();
        let key = size_of::<ComponentKey>();
        let least = N
            * (key
                + size_of::<StructureRecord>()
                + 2 * handle
                + size_of::<(ComponentKey, OnTargetDestroyed)>()
                + key
                + size_of::<(ArchetypeId, usize, bool)>()
                + size_of::<FilterTerm>()
                + 2 * handle
                + 2 * key
                + size_of::<(ComponentKey, &ComponentDecl)>()
                + size_of::<(&ComponentDecl, ComponentKey)>()
                + 2 * key
                + size_of::<u32>()
                + 3);
        let held = state.held();
        assert!(
            held >= u64::try_from(least).unwrap_or(u64::MAX),
            "{held} < {least}"
        );
        // A plan waiting for its end keeps its room.
        state.planned = true;
        assert_eq!(state.trim(&mut RoomToFree::default()), 0);
        assert!(state.list.capacity() >= N);
        state.planned = false;
        // All of it goes back, and is counted.
        assert_eq!(state.trim(&mut RoomToFree::default()), held);
        assert_eq!(state.held(), 0);
    }
}
