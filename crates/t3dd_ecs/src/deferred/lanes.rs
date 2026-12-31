//! Where the deferred changes wait (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8): in the world, not in the state
//! of the systems, so that the nodes of application and the boundary of the next step reach
//! them. Per system that writes (`Writer`), one lane per participant of the scheduler — a
//! storage, not a reduction: the order is never read in the lanes — and an output ranged by
//! block, where the batch that treats a block writes where its records are. The node of plan
//! reads the cases in the order of the blocks, and in each case the records in the order the
//! task wrote them: nothing to sort nor to merge (a block written out of the order of its rows
//! is sorted alone, on its rows).

use crate::held::held_by;
use crate::room_to_free::RoomToFree;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use atomic_refcell::{AtomicRefCell, AtomicRefMut};
use t3dd_base::{FieldPath, RawHandle};
use t3dd_tasks::BlockOutput;

use crate::deferred::hooks::SystemId;
use crate::deferred::plan::Ending;
use crate::deferred::reach::Reach;
use crate::deferred::sent::SentQueue;
use crate::deferred::values::{ValueQueue, raise_room};
use crate::deferred::writer::QueryFilter;
use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::event::{EventKey, EventValues};
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ComponentKey, KeyMap};
use crate::stage::GraphSlot;
use crate::storage::StoreOp;

/// A writer registered with a world (`World::add_writer`): its rank in the table of writers,
/// and the generation of that place, which moves when its writer is retired: an identity kept
/// by an old node, or through the low-level writes, is found stale (`ecs.stale`), never
/// another's writer (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 24 point 13).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct WriterId(pub(crate) u32, pub(crate) u32);

/// Fixed (structure): the system of a writer retired (`World::retire_writers`): a rank no graph
/// gives, its place free for the next writer.
const RETIRED: SystemId = SystemId(t3dd_tasks::NodeRank(u32::MAX));

/// Fixed (format): the generation a pending entity is written with in a field of a value, past
/// that of `EntityHandle::DANGLING` (index `u32::MAX`, generation 1): a pending entity of rank
/// `r` reads `(u32::MAX, r + PENDING_GENERATION_BASE)`, which the table never hands out.
const PENDING_GENERATION_BASE: u32 = 2;

/// The handle that stands for the pending entity of rank `rank` of a lane, in a record or in
/// a field of a value, until it is replaced at the application.
pub(crate) fn pending_handle(rank: u32) -> Result<EntityHandle, EcsError> {
    let generation = rank
        .checked_add(PENDING_GENERATION_BASE)
        .and_then(core::num::NonZeroU32::new)
        .ok_or(EcsError::Full)?;
    Ok(EntityHandle::from_raw(RawHandle::new(u32::MAX, generation)))
}

/// The handle of the pending entity of rank `rank`, `EntityHandle::DANGLING` past the
/// ranks a handle holds.
pub(crate) fn pending_handle_of(rank: u32) -> EntityHandle {
    pending_handle(rank).unwrap_or(EntityHandle::DANGLING)
}

/// The rank of the pending entity `handle` stands for, if it stands for one.
pub(crate) fn pending_rank(handle: EntityHandle) -> Option<u32> {
    let raw = handle.raw();
    if raw.index() != u32::MAX {
        return None;
    }
    raw.generation().get().checked_sub(PENDING_GENERATION_BASE)
}

/// Fixed (format): the most sections of a creation batch: the local references of a batch take
/// the indexes just under `u32::MAX` (which the pending entities of the lanes take), one per
/// section, so that neither kind is ever taken for the other (`003-architecture-crates-identites-et-stockage.md` precision 23 point 4); the upper
/// bound of `ecs.entity.max` reads it.
pub(crate) const MOST_SECTIONS: u32 = 1 << 16;

/// The index of the local references of the section 0 of a creation batch.
const LOCAL_TOP: u32 = u32::MAX - 1;

/// The handle that stands for the row `row` of the section `section` of a creation batch, in
/// a field of a value, until the row takes its handle: its section and its row, never a rank
/// that depends on how the batch is filled.
pub(crate) fn local_handle(section: u32, row: u32) -> Result<EntityHandle, EcsError> {
    if section >= MOST_SECTIONS {
        return Err(EcsError::Full);
    }
    let generation = row
        .checked_add(1)
        .and_then(core::num::NonZeroU32::new)
        .ok_or(EcsError::Full)?;
    Ok(EntityHandle::from_raw(RawHandle::new(
        LOCAL_TOP - section,
        generation,
    )))
}

/// The section and the row a local reference of a creation batch stands for, if it is one.
pub(crate) fn local_place(handle: EntityHandle) -> Option<(u32, u32)> {
    let raw = handle.raw();
    let section = LOCAL_TOP.checked_sub(raw.index())?;
    (section < MOST_SECTIONS).then(|| (section, raw.generation().get() - 1))
}

/// A value of a creation: its type and its rank in the queue of its type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Item {
    pub(crate) key: ComponentKey,
    pub(crate) index: u32,
}

/// One deferred record, of a fixed size: the row of the block the task was at, its rank among
/// the records of the block, and what it does.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Record {
    pub(crate) row: u32,
    pub(crate) seq: u32,
    pub(crate) op: Op,
}

/// What a record does. An entity aimed at may stand for a pending entity of the lane
/// (`pending_handle`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Op {
    /// An entity created, of the values `items..items + count` of the lane; `valid` false
    /// when a value was refused at the record (the creation is refused at the plan).
    Create {
        pending: u32,
        items: u32,
        count: u32,
        valid: bool,
    },
    /// `n` entities created from the model `items..items + count`, the pending entities
    /// `pending..pending + n`.
    CreateMany {
        pending: u32,
        n: u32,
        items: u32,
        count: u32,
        valid: bool,
    },
    /// An entity destroyed.
    Destroy { entity: EntityHandle },
    /// The value `index` of the type `key` given to `target`; a copy of it when `copy`.
    Insert {
        target: EntityHandle,
        key: ComponentKey,
        index: u32,
        copy: bool,
    },
    /// The type `key` removed from `entity`.
    Remove {
        entity: EntityHandle,
        key: ComponentKey,
    },
    /// The pending entity `pending` written in the field at the path `path` of the lane, in
    /// the component `key` of `entity`.
    SetRef {
        entity: EntityHandle,
        key: ComponentKey,
        path: u32,
        pending: u32,
    },
    /// `source` linked to `target` by `key`, the payload `index`.
    Relate {
        source: EntityHandle,
        target: EntityHandle,
        key: ComponentKey,
        index: u32,
    },
    /// The link of `source` to `target` by `key` undone.
    Unrelate {
        source: EntityHandle,
        target: EntityHandle,
        key: ComponentKey,
    },
    /// Every entity of `filter` destroyed.
    DestroyMatching { filter: &'static QueryFilter },
    /// A copy of the value `index` of the type `key` given to every entity of `filter`.
    InsertMatching {
        filter: &'static QueryFilter,
        key: ComponentKey,
        index: u32,
    },
    /// The type `key` removed from every entity of `filter`.
    RemoveMatching {
        filter: &'static QueryFilter,
        key: ComponentKey,
    },
    /// `entity` moved to the group of the value `index` of its group key `key`.
    Regroup {
        entity: EntityHandle,
        key: ComponentKey,
        index: u32,
    },
    /// The arguments `index` of the command of the queue `slot` sent.
    Send { slot: u32, index: u32 },
    /// The event `index` of the type `event` emitted; `declared` when the emission is among the
    /// accesses of the system.
    Emit {
        event: EventKey,
        index: u32,
        declared: bool,
    },
}

/// What one lane holds besides the values: the records, the values of the creations, the
/// paths of the fields, the queues of the commands sent, and the count of its pending
/// entities.
#[derive(Default)]
pub(crate) struct LaneLog {
    pub(crate) records: Vec<Record>,
    pub(crate) items: Vec<Item>,
    pub(crate) paths: Vec<FieldPath>,
    pub(crate) commands: Vec<SentQueue>,
    pub(crate) next_pending: u32,
    /// The changes refused when they were recorded (a type of another build, a value refused,
    /// a pending entity of another block, a row not said in a cut node): counted at the plan.
    pub(crate) refused: u32,
    /// The records made while no row was said, in a cut node (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35
    /// point 1 (d)): refused, counted in `refused` too (a creation by the plan, which refuses
    /// it), and on their own by the plan (`WorldStatus::rows_unsaid`).
    pub(crate) rows_unsaid: u32,
    /// The queue of the last command sent: tried first by the next.
    pub(crate) last_command: usize,
    /// The types whose queue of values in the lane took its first value since the lane's
    /// queues were last emptied (`Lane::clear_filled`): the queues to empty, and only they.
    pub(crate) filled_values: Vec<ComponentKey>,
    /// The same, for the queues of events.
    pub(crate) filled_events: Vec<EventKey>,
    /// The queues of values made in the lane, kept by a trim, counted again at a rekey: the
    /// list `filled_values` always has a place for each.
    made_values: usize,
    /// The same, for the queues of events and `filled_events`.
    made_events: usize,
}

impl LaneLog {
    /// Notes that the queue of values of `key` took the value of rank `index`: its first,
    /// since the queue was emptied, when the rank is zero.
    pub(crate) fn filled_value(&mut self, key: ComponentKey, index: u32) {
        if index == 0 {
            self.filled_values.push(key);
        }
    }

    /// The same, for the queue of events of `event`.
    pub(crate) fn filled_event(&mut self, event: EventKey, index: u32) {
        if index == 0 {
            self.filled_events.push(event);
        }
    }

    /// Notes `made` queues of values just made in the lane, where the queue itself allocates:
    /// its list of the queues filled has room for every queue made, grown as the other lists
    /// of the lane grow (by doubling, a few times for many queues). A list names a queue made
    /// once at most, so its room is never short: naming a queue filled never allocates in the
    /// task of a system.
    pub(crate) fn made_value_queues(&mut self, made: usize) {
        note_made(&mut self.filled_values, &mut self.made_values, made);
    }

    /// The same, for a queue of events just made.
    pub(crate) fn made_event_queue(&mut self) {
        note_made(&mut self.filled_events, &mut self.made_events, 1);
    }

    /// Empties the lane but its queues of values and of events (`Lane::clear_filled`), its
    /// capacities kept.
    pub(crate) fn clear(&mut self) {
        self.records.clear();
        self.items.clear();
        self.paths.clear();
        for queue in &mut self.commands {
            queue.clear();
        }
        self.next_pending = 0;
        self.refused = 0;
        self.rows_unsaid = 0;
    }

    /// The bytes the lane holds.
    fn held(&self) -> u64 {
        let bytes = [
            held_by(&self.records),
            held_by(&self.items),
            held_by(&self.paths),
            held_by(&self.commands),
            held_by(&self.filled_values),
            held_by(&self.filled_events),
        ];
        bytes
            .into_iter()
            .chain(self.commands.iter().map(SentQueue::held))
            .fold(0, u64::saturating_add)
    }

    /// Gives back the room of the records, the items, the paths and the arguments of the
    /// commands, and that of the lists of the queues filled past a place per queue made; the
    /// list of the queues of commands stays. Returns the bytes given back: what it held before
    /// less what it holds after, never what it keeps.
    fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        let before = self.held();
        gone.empty(&mut self.records);
        gone.empty(&mut self.items);
        gone.empty(&mut self.paths);
        for queue in &mut self.commands {
            queue.trim(gone);
        }
        // The lists of the queues filled keep a place per queue made, as the cells keep the
        // queues made (`DeferredCells::trim`), and never less than their length; the room past
        // it is given back.
        gone.shrink(&mut self.filled_values, self.made_values);
        gone.shrink(&mut self.filled_events, self.made_events);
        before.saturating_sub(self.held())
    }
}

/// Counts `more` queues made into `made`, and gives `list` room for that count, growing it as
/// `Vec::reserve` does: nothing when it has that room.
fn note_made<T>(list: &mut Vec<T>, made: &mut usize, more: usize) {
    *made = made.saturating_add(more);
    list.reserve(made.saturating_sub(list.len()));
}

/// The queues made in `cells`: the cells that hold one.
fn queues_made<T>(cells: &mut [AtomicRefCell<Option<T>>]) -> usize {
    cells
        .iter_mut()
        .filter_map(|cell| cell.get_mut().as_ref())
        .count()
}

/// The queue of the values of one type in a lane, made at its first use.
pub(crate) type ValueCell = AtomicRefCell<Option<Box<dyn ValueQueue>>>;

/// The queue of the events of one type in a lane, made at its first use.
pub(crate) type EventCell = AtomicRefCell<Option<Box<dyn EventValues>>>;

/// Empties the queue of `cell` by `clear`, for `clear_filled`; returns whether the queue
/// stays named: a cell that does not exist is forgotten, one borrowed elsewhere is kept for
/// the next call, an emptied one is forgotten.
fn clear_queue<Q: ?Sized>(
    cell: Option<&AtomicRefCell<Option<Box<Q>>>>,
    clear: impl FnOnce(&mut Q),
) -> bool {
    let Some(cell) = cell else {
        return false;
    };
    let Ok(mut queue) = cell.try_borrow_mut() else {
        return true;
    };
    if let Some(queue) = queue.as_mut() {
        clear(queue);
    }
    false
}

/// One lane: the records of one participant for one system, and a cell per type of value and
/// per type of event, made at their first use.
pub(crate) struct Lane {
    pub(crate) log: AtomicRefCell<LaneLog>,
    pub(crate) values: Box<[ValueCell]>,
    pub(crate) events: Box<[EventCell]>,
    /// The handles of the pending entities of the lane, by rank, given at the plan.
    pub(crate) pending: AtomicRefCell<Vec<EntityHandle>>,
}

impl Lane {
    /// An empty lane for `types` types of components and `events` types of events. Its lists
    /// of the queues filled have no room yet: they take it as queues are made
    /// (`LaneLog::made_value_queues`), two bytes per queue made and the slack of a growing
    /// list, none per type left unused.
    fn new(types: usize, events: usize) -> Self {
        let LaneCells { values, events } = LaneCells::new(types, events);
        Self {
            log: AtomicRefCell::new(LaneLog::default()),
            values,
            events,
            pending: AtomicRefCell::new(Vec::new()),
        }
    }

    /// Empties the queues of values and of events that took a value since they were last
    /// emptied, those `log` names, their capacities kept: what the application took is gone.
    /// The queues of the other types are not borrowed: a lane that wrote nothing costs the
    /// test of two empty lists. A queue borrowed elsewhere, which an exclusive node never
    /// meets, stays named, for the next call.
    pub(crate) fn clear_filled(&self, log: &mut LaneLog) {
        log.filled_values
            .retain(|key| clear_queue(self.values.get(key.index()), |queue| queue.clear()));
        log.filled_events
            .retain(|event| clear_queue(self.events.get(event.index()), |queue| queue.clear()));
    }

    /// The bytes the lane holds.
    fn held(&self) -> u64 {
        let mut bytes = self.log.try_borrow().map_or(0, |log| log.held());
        for cell in self.values.iter() {
            if let Ok(queue) = cell.try_borrow()
                && let Some(queue) = queue.as_ref()
            {
                bytes = bytes.saturating_add(queue.held());
            }
        }
        for cell in self.events.iter() {
            if let Ok(queue) = cell.try_borrow()
                && let Some(queue) = queue.as_ref()
            {
                bytes = bytes.saturating_add(queue.held());
            }
        }
        let pending = self
            .pending
            .try_borrow()
            .map_or(0, |pending| held_by(&pending));
        bytes.saturating_add(pending)
    }
}

/// Where the records of one block are: the lane of the participant that treated it, and the
/// range of its records there.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BlockSpan {
    /// The round of the writer that wrote the case: a case of an older round is stale, and one
    /// never written holds the round 0, which no writer plays.
    pub(crate) round: u64,
    pub(crate) participant: u32,
    pub(crate) start: u32,
    pub(crate) end: u32,
    /// The row the task was at, and the rank of its next record, when it closed the block:
    /// a second writer of the block goes on from there, the key staying unique.
    pub(crate) row: u32,
    pub(crate) seq: u32,
    /// The first pending entity of the block: a second writer of the block may aim at those
    /// the first created.
    pub(crate) pending: u32,
}

/// The state of the round of a writer.
pub(crate) mod round {
    /// Fixed (structure): no record waits, the state a writer starts in.
    pub(crate) const IDLE: u32 = 0;
    /// Fixed (structure): its records wait for the next point of application.
    pub(crate) const WRITTEN: u32 = 1;
    /// Fixed (structure): its records are applied; the commands it sent wait for the boundary.
    pub(crate) const APPLIED: u32 = 2;
    /// Fixed (structure): a round begun, nothing recorded in it yet. Open until the next point
    /// of application that is quiet or whose plan reaches every writer; past it, at rest, as
    /// `IDLE` (`Writer::in_round`), without the point walking it. A plan stopped on its way
    /// closes, one by one, those before the writer it stopped at, and leaves open those after.
    /// The fourth state, after `IDLE`, `WRITTEN` and `APPLIED`.
    pub(crate) const OPEN: u32 = 3;
}

/// A system that writes deferred changes: its lanes, its cases, its round. A writer is the
/// one of a node of one graph, found by (graph, rank): two graphs bound at once never share
/// one (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 24 point 12).
pub(crate) struct Writer {
    pub(crate) system: SystemId,
    /// The graph of its node.
    pub(crate) graph: GraphSlot,
    /// The stable name of the system of its node, set again at each preparation that names
    /// it; empty for a writer only ever added by hand (`World::add_writer`), which never
    /// replaces a name a preparation gave.
    pub(crate) name: &'static str,
    /// The generation of its place: one more each time its writer is retired.
    pub(crate) generation: u32,
    pub(crate) lanes: Vec<Lane>,
    pub(crate) cases: AtomicRefCell<BlockOutput<BlockSpan>>,
    /// The number of the round, one more at each `begin_writes`: wide enough never to come
    /// back to a number played.
    pub(crate) round: AtomicU64,
    /// `round::IDLE`, `OPEN`, `WRITTEN` or `APPLIED`.
    pub(crate) state: AtomicU32,
    /// The count of the points of application passed (`DeferredCells::points_passed`) when
    /// its round was begun: a round left `OPEN` is open only while no point passed since (and
    /// no plan stopped past it, which closes it itself, `round::OPEN`).
    pub(crate) opened: AtomicU64,
    /// Whether a command was sent this round: its lanes wait for the boundary.
    pub(crate) sent: AtomicBool,
    /// The room of the largest of each list among its lanes, which every lane is raised to
    /// (`Writer::raise_lanes`): borrowed by the node of application alone.
    pub(crate) marks: AtomicRefCell<LaneMarks>,
    /// What its system says its changes reach, from the preparation that named it; `None` for a
    /// writer only ever added by hand, whose records are not checked against anything.
    pub(crate) reach: Option<Arc<Reach>>,
    /// The number of a round that waited while its rank was prepared again, the name of the
    /// system that wrote it and what it says it reaches: its records are judged by it and said
    /// under its name, never by the declaration of another.
    waiting_said: Option<(u64, &'static str, Option<Arc<Reach>>)>,
}

/// The room of the largest of each list, and of each queue of values, among the lanes of a
/// writer (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 84): what every lane is raised to, so that a task of the
/// system run by a participant that never wrote as much (the share of the blocks between the
/// participants changes from one step to the next) finds the room it needs. A mark only rises
/// with what a lane held; a trim of the lanes forgets the marks.
#[derive(Default)]
pub(crate) struct LaneMarks {
    records: usize,
    items: usize,
    paths: usize,
    pending: usize,
    /// By type, the room of its queues of values.
    values: Vec<(ComponentKey, usize)>,
    /// Whether a lane may be below the marks without any rising: lanes added, keys given anew.
    uneven: bool,
}

impl LaneMarks {
    /// Raises `mark` to `room`; whether it rose.
    #[inline]
    fn note(mark: &mut usize, room: usize) -> bool {
        let rose = room > *mark;
        if rose {
            *mark = room;
        }
        rose
    }

    /// Notes the room of the lists of `log` and of `pending`; whether a mark rose.
    #[inline]
    fn note_lists(&mut self, log: &LaneLog, pending: usize) -> bool {
        let records = Self::note(&mut self.records, log.records.capacity());
        let items = Self::note(&mut self.items, log.items.capacity());
        let paths = Self::note(&mut self.paths, log.paths.capacity());
        let handles = Self::note(&mut self.pending, pending);
        records | items | paths | handles
    }

    /// Notes the room `lane` reached this round, read in its log `log` before it is
    /// emptied: its lists, and the queues of values it filled; whether a mark rose. A lane that
    /// wrote nothing reached nothing: one test. Otherwise four comparisons, and one per queue
    /// it filled.
    #[inline]
    pub(crate) fn note_lane(&mut self, lane: &Lane, log: &LaneLog) -> bool {
        if log.records.is_empty() {
            return false;
        }
        let pending = if log.next_pending > 0 {
            lane.pending
                .try_borrow()
                .map_or(0, |pending| pending.capacity())
        } else {
            0
        };
        let mut rose = self.note_lists(log, pending);
        for &key in &log.filled_values {
            let room = lane
                .values
                .get(key.index())
                .and_then(|cell| cell.try_borrow().ok())
                .and_then(|queue| queue.as_ref().map(|queue| queue.room()))
                .unwrap_or(0);
            rose |= self.note_values(key, room);
        }
        rose
    }

    /// Notes the room of a queue of values of `key`; whether its mark rose. A type met for the
    /// first time takes a place in the marks: out of the tasks of the systems.
    #[inline]
    fn note_values(&mut self, key: ComponentKey, room: usize) -> bool {
        match self.values.iter_mut().find(|(held, _)| *held == key) {
            Some((_, mark)) => Self::note(mark, room),
            None => {
                self.values.push((key, room));
                true
            }
        }
    }
}

impl Writer {
    /// The marks of its lanes, by the node of application alone (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 84),
    /// and whether a lane may be below them without any rising (lanes added, keys given
    /// anew), which `raise_lanes` then evens: taken once.
    pub(crate) fn marks(&self) -> Option<(AtomicRefMut<'_, LaneMarks>, bool)> {
        let mut marks = self.marks.try_borrow_mut().ok()?;
        let uneven = core::mem::take(&mut marks.uneven);
        Some((marks, uneven))
    }

    /// Raises every lane to `marks`, a queue of values made where a lane has none: when a mark
    /// rose, or lanes were added. The share of the blocks between the participants changes from
    /// one step to the next: without it, a participant that never wrote as much grows its lane
    /// in the task of the system (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 84). By the node of application.
    #[cold]
    #[inline(never)]
    pub(crate) fn raise_lanes(&self, marks: &LaneMarks, types: &FrozenTypes) {
        for lane in &self.lanes {
            if let Ok(mut pending) = lane.pending.try_borrow_mut() {
                raise_room(&mut pending, marks.pending);
            }
            let Ok(mut log) = lane.log.try_borrow_mut() else {
                continue;
            };
            raise_room(&mut log.records, marks.records);
            raise_room(&mut log.items, marks.items);
            raise_room(&mut log.paths, marks.paths);
            for &(key, room) in &marks.values {
                let Some(cell) = lane.values.get(key.index()) else {
                    continue;
                };
                let Ok(mut queue) = cell.try_borrow_mut() else {
                    continue;
                };
                if queue.is_none() {
                    let Ok(decl) = types.decl(key) else {
                        continue;
                    };
                    *queue = Some((decl.ops().queue)());
                    log.made_value_queues(1);
                }
                if let Some(queue) = queue.as_mut() {
                    queue.reserve_room(room);
                }
            }
        }
    }

    /// Its state, read once: a round left `OPEN` that a point closed reads `IDLE`. `points` is
    /// the count of the points passed (`DeferredCells::points_passed`).
    fn state_at(&self, points: u64) -> u32 {
        match self.state.load(Ordering::Acquire) {
            round::OPEN if self.opened.load(Ordering::Acquire) != points => round::IDLE,
            state => state,
        }
    }

    /// Whether its round is open: records that wait for a point of application, or a round
    /// begun since the last point with nothing recorded yet.
    pub(crate) fn in_round(&self, points: u64) -> bool {
        matches!(self.state_at(points), round::WRITTEN | round::OPEN)
    }

    /// The name of the system that wrote its round, and what it says it reaches.
    pub(crate) fn round_said(&self) -> (&'static str, Option<&Arc<Reach>>) {
        match &self.waiting_said {
            Some((round, name, reach)) if *round == self.round.load(Ordering::Acquire) => {
                (*name, reach.as_ref())
            }
            _ => (self.name, self.reach.as_ref()),
        }
    }

    /// Whether it waits for something: its round open (`in_round`), or the boundary for the
    /// commands it sent.
    pub(crate) fn waits(&self, points: u64) -> bool {
        match self.state_at(points) {
            round::WRITTEN | round::OPEN => true,
            round::APPLIED => self.sent.load(Ordering::Acquire),
            _ => false,
        }
    }

    /// Whether it is at rest, with nothing in its lanes: `IDLE`, or a round left empty that a
    /// point closed.
    fn at_rest(&self, points: u64) -> bool {
        self.state_at(points) == round::IDLE
    }
}

/// The table of the writers of a world, and their order by system.
#[derive(Default)]
pub(crate) struct WriterTable {
    pub(crate) writers: Vec<Writer>,
    /// The writers in the order of their systems: the order of application.
    pub(crate) order: Vec<u32>,
    /// The lanes of each writer: the participants of the scheduler.
    pub(crate) lanes: u32,
}

impl WriterTable {
    /// The writer `id` names, if it still lives: `UnknownType` past the table, `Stale` when
    /// it was retired or its place given to another. One comparison: a retirement moves the
    /// generation of the place.
    pub(crate) fn live(&self, id: WriterId) -> Result<&Writer, EcsError> {
        let writer = self.writers.get(id.index()).ok_or(EcsError::UnknownType)?;
        if writer.generation != id.1 {
            return Err(EcsError::Stale);
        }
        Ok(writer)
    }

    /// The place and the generation of the writer of the node of rank `system` of the graph
    /// `graph`, if one is registered.
    fn find(&self, graph: GraphSlot, system: SystemId) -> Option<(usize, u32)> {
        self.writers
            .iter()
            .enumerate()
            .find(|(_, writer)| writer.system == system && writer.graph == graph)
            .map(|(at, writer)| (at, writer.generation))
    }
}

/// What the world holds of the deferred changes, shared with the nodes.
pub(crate) struct DeferredCells {
    pub(crate) writers: AtomicRefCell<WriterTable>,
    /// The steps of each store of columns left by the last plan, by key: replayed by its node.
    pub(crate) store_ops: Box<[AtomicRefCell<Vec<StoreOp>>]>,
    /// The sink of the removed rows of each store, by key.
    pub(crate) sinks: Box<[AtomicRefCell<Option<crate::storage::SinkSlot>>]>,
    /// Whether the values of any type may hold a reference to an entity (read of the freeze,
    /// `FrozenTypes::may_hold_references`): a block of a world without any is not walked for
    /// its pending entities.
    pub(crate) any_references: bool,
    /// The version the last plan was made at: the rows its nodes of store push are marked at
    /// it.
    pub(crate) version: core::sync::atomic::AtomicU64,
    /// The references to set the nodes of store left since the last end of an application:
    /// the value had no such field (an enumeration in another variant, a list too short).
    pub(crate) refs_skipped: core::sync::atomic::AtomicU64,
    /// Whether something waits for the next point of application: raised by a block that left
    /// a record or a refusal in its lane (`write_deferred`), taken down by the plan that reads
    /// it, raised again by a plan stopped on its way, and taken down by a step abandoned that
    /// emptied every lane (`World::drop_deferred`). Down, the point has nothing to apply: it
    /// reads this mark, counts itself among the points passed, marks where the step is when
    /// one is open, and gives the observers the moves an earlier change left them, without a
    /// plan (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §5).
    pub(crate) waiting: AtomicBool,
    /// The count of the points of application passed: a quiet point, or a plan that reached
    /// every writer. Each closes the rounds begun before it and left empty
    /// (`Writer::in_round`), without a walk of them. Written by the plan alone, in its
    /// exclusive node.
    pub(crate) points_passed: AtomicU64,
    /// Whether a step was abandoned while the table of the writers was lent to the drain of the
    /// commands sent: the drain then stops, and drops what waits as it gives the table back
    /// (`World::drop_deferred`).
    pub(crate) drop_owed: AtomicBool,
}

/// Whether a value of any type of `types` may hold a reference to an entity, read of the
/// freeze: one look per type, at the creation of a world or at a rekey.
fn any_references(types: &FrozenTypes) -> bool {
    types.keys().any(|key| types.may_hold_references(key))
}

impl DeferredCells {
    /// The cells of a world of the types `types`.
    pub(crate) fn new(types: &FrozenTypes) -> Self {
        let any_references = any_references(types);
        let types = types.len();
        Self {
            writers: AtomicRefCell::new(WriterTable::default()),
            store_ops: (0..types).map(|_| AtomicRefCell::new(Vec::new())).collect(),
            sinks: (0..types).map(|_| AtomicRefCell::new(None)).collect(),
            any_references,
            version: core::sync::atomic::AtomicU64::new(0),
            refs_skipped: core::sync::atomic::AtomicU64::new(0),
            waiting: AtomicBool::new(false),
            points_passed: AtomicU64::new(0),
            drop_owed: AtomicBool::new(false),
        }
    }

    /// Drops every record and every command that waits in the lanes of the writers of `table`,
    /// the table of these cells, every writer put at rest. With every lane emptied nothing waits
    /// for a point of application any more, no record, no refusal to count, no round written: the
    /// next point is quiet.
    pub(crate) fn drop_rounds(&self, table: &WriterTable) {
        let mut emptied = true;
        for writer in &table.writers {
            for lane in &writer.lanes {
                if let Ok(mut log) = lane.log.try_borrow_mut() {
                    log.clear();
                    lane.clear_filled(&mut log);
                } else {
                    emptied = false;
                }
            }
            writer.state.store(round::IDLE, Ordering::Release);
            writer.sent.store(false, Ordering::Release);
        }
        if emptied {
            self.waiting.store(false, Ordering::Release);
        }
    }

    /// The count of the points of application passed (`points_passed`).
    pub(crate) fn points(&self) -> u64 {
        self.points_passed.load(Ordering::Acquire)
    }

    /// Counts one more point passed: the rounds left `OPEN` before it close. By the plan
    /// alone, in its exclusive node: a load and a store.
    pub(crate) fn pass_point(&self) {
        let points = self.points();
        self.points_passed
            .store(points.wrapping_add(1), Ordering::Release);
    }

    /// The bytes the lanes and the steps of the stores hold.
    pub(crate) fn held(&self) -> u64 {
        let lanes = self.writers.try_borrow().map_or(0, |table| {
            table
                .writers
                .iter()
                .flat_map(|writer| writer.lanes.iter())
                .map(Lane::held)
                .fold(0, u64::saturating_add)
        });
        self.store_ops
            .iter()
            .filter_map(|ops| ops.try_borrow().ok())
            .map(|ops| held_by(&ops))
            .fold(lanes, u64::saturating_add)
    }

    /// Gives back the room of the lanes of the writers that wait for nothing (`World::trim`,
    /// in the service batch); returns the bytes given back.
    pub(crate) fn trim(&self, gone: &mut RoomToFree) -> u64 {
        let Ok(table) = self.writers.try_borrow() else {
            return 0;
        };
        let mut given_back = 0_u64;
        let points = self.points();
        for writer in &table.writers {
            if !writer.at_rest(points) {
                continue;
            }
            // The room given back is forgotten by the marks: the lanes grow again to what the
            // steps after the trim need.
            if let Ok(mut marks) = writer.marks.try_borrow_mut() {
                *marks = LaneMarks::default();
            }
            for lane in &writer.lanes {
                if let Ok(mut log) = lane.log.try_borrow_mut() {
                    given_back = given_back.saturating_add(log.trim(gone));
                }
                for cell in lane.values.iter() {
                    if let Ok(mut queue) = cell.try_borrow_mut()
                        && let Some(queue) = queue.as_mut()
                    {
                        given_back = given_back.saturating_add(queue.trim(gone));
                    }
                }
                for cell in lane.events.iter() {
                    if let Ok(mut queue) = cell.try_borrow_mut()
                        && let Some(queue) = queue.as_mut()
                    {
                        given_back = given_back.saturating_add(queue.trim(gone));
                    }
                }
                if let Ok(mut pending) = lane.pending.try_borrow_mut() {
                    given_back = given_back.saturating_add(gone.empty(&mut pending));
                }
            }
        }
        for ops in self.store_ops.iter() {
            if let Ok(mut ops) = ops.try_borrow_mut()
                && ops.is_empty()
            {
                given_back = given_back.saturating_add(gone.empty(&mut ops));
            }
        }
        given_back
    }
}

/// What the deferred changes of a world hold by key, at the new keys of its types, before it
/// takes the place of its own (`DeferredCells::rekeyed`).
pub(crate) struct RekeyedDeferred {
    store_ops: Box<[AtomicRefCell<Vec<StoreOp>>]>,
    sinks: Box<[AtomicRefCell<Option<crate::storage::SinkSlot>>]>,
    /// Whether the values of any type of the new types may hold a reference to an entity.
    any_references: bool,
    /// The empty cells of the values and of the events of each lane of each writer, in the
    /// order of the table and of the lanes: they take the queues of that lane.
    lanes: Vec<LaneCells>,
    /// What the system of each writer says it reaches, at the new keys, in the order of the
    /// table.
    reaches: Vec<Option<Arc<Reach>>>,
}

/// The cells of the values and of the events of a lane, one per type, empty.
struct LaneCells {
    values: Box<[ValueCell]>,
    events: Box<[EventCell]>,
}

impl LaneCells {
    /// The cells of a lane for `types` types of components and `events` types of events.
    fn new(types: usize, events: usize) -> Self {
        Self {
            values: (0..types).map(|_| AtomicRefCell::new(None)).collect(),
            events: (0..events).map(|_| AtomicRefCell::new(None)).collect(),
        }
    }
}

impl DeferredCells {
    /// Whether a deferred change waits: a writer whose records wait for an application, or
    /// whose commands wait for the boundary, or a store with steps a plan left it. A table
    /// borrowed elsewhere counts as waiting: an exclusive call meets one only from a command
    /// the drain of the sent commands runs, which holds the table (`World::drain_sent_commands`).
    pub(crate) fn pending(&self) -> bool {
        let Ok(table) = self.writers.try_borrow() else {
            return true;
        };
        let points = self.points();
        let waits = table.writers.iter().any(|writer| writer.waits(points));
        waits
            || self
                .store_ops
                .iter()
                .any(|ops| ops.try_borrow().map_or(true, |ops| !ops.is_empty()))
    }

    /// The tables by key of `types` (the steps of the stores, the sinks), whether a value of one
    /// of them may hold a reference, and the cells of the values and of the events of each lane, empty, made
    /// beside the world for its types given new keys (`World::rekey`): its first phase, which
    /// changes nothing. Out of a frame: one allocation per table, and a fixed few per lane.
    pub(crate) fn rekeyed(
        &self,
        types: &FrozenTypes,
        map: &KeyMap,
    ) -> Result<RekeyedDeferred, EcsError> {
        let components = types.len();
        let events = types.events().len();
        let table = self.writers.try_borrow().map_err(|_| EcsError::Busy)?;
        let lanes = table
            .writers
            .iter()
            .flat_map(|writer| writer.lanes.iter())
            .map(|_| LaneCells::new(components, events))
            .collect();
        let reaches = table
            .writers
            .iter()
            .map(|writer| {
                let reach = writer.reach.as_deref();
                reach.map(|reach| Arc::new(reach.rekeyed(map)))
            })
            .collect();
        Ok(RekeyedDeferred {
            store_ops: (0..components)
                .map(|_| AtomicRefCell::new(Vec::new()))
                .collect(),
            sinks: (0..components).map(|_| AtomicRefCell::new(None)).collect(),
            any_references: any_references(types),
            lanes,
            reaches,
        })
    }

    /// Takes the tables `rekeyed` made: the steps of each store (empty, their room kept), the
    /// sink of each store and the queues of the values and of the events of each lane (empty,
    /// their room kept) moved to their new keys; whether a value holds a reference read of the
    /// new types. The writers stay, with their places, generations and lanes: a graph prepared
    /// again finds the writer of each of its nodes by (graph, rank). The second phase of
    /// `World::rekey`, only exchanges.
    pub(crate) fn take_rekeyed(&mut self, rekeyed: RekeyedDeferred, map: &KeyMap) {
        let RekeyedDeferred {
            store_ops,
            sinks,
            any_references,
            lanes,
            reaches,
        } = rekeyed;
        map.take_components(&mut self.store_ops, store_ops);
        map.take_components(&mut self.sinks, sinks);
        self.any_references = any_references;
        let table = self.writers.get_mut();
        for (writer, reach) in table.writers.iter_mut().zip(reaches) {
            writer.reach = reach;
            let marks = writer.marks.get_mut();
            marks
                .values
                .retain_mut(|(key, _)| match map.component(*key) {
                    Some(new) => {
                        *key = new;
                        true
                    }
                    None => false,
                });
            marks.uneven = true;
        }
        let old_lanes = table
            .writers
            .iter_mut()
            .flat_map(|writer| writer.lanes.iter_mut());
        for (lane, made) in old_lanes.zip(lanes) {
            map.take_components(&mut lane.values, made.values);
            map.take_events(&mut lane.events, made.events);
            // The lists of the queues filled name the queues they still name at their new keys,
            // in place. Their room stays: a rekey keeps or forgets the queues made, never
            // makes one, so it stays at least their count, counted again here, so that the
            // queues made after it take the places of those forgotten.
            let log = lane.log.get_mut();
            log.made_values = queues_made(&mut lane.values);
            log.made_events = queues_made(&mut lane.events);
            log.filled_values
                .retain_mut(|key| match map.component(*key) {
                    Some(new) => {
                        *key = new;
                        true
                    }
                    None => false,
                });
            log.filled_events
                .retain_mut(|event| match map.event(*event) {
                    Some(new) => {
                        *event = new;
                        true
                    }
                    None => false,
                });
        }
    }

    /// Whether any store has a sink of removed rows; a sink borrowed elsewhere counts.
    pub(crate) fn any_sink(&self) -> bool {
        self.sinks
            .iter()
            .any(|slot| slot.try_borrow().map_or(true, |slot| slot.is_some()))
    }
}

impl DeferredCells {
    /// The writer of the node of rank `system` of the graph `graph`, if one is registered:
    /// what a node of a system checks when it is bound (lot L6a). `Busy` while the table is
    /// borrowed.
    pub(crate) fn writer_of(
        &self,
        graph: GraphSlot,
        system: SystemId,
    ) -> Result<Option<WriterId>, EcsError> {
        if system == RETIRED {
            return Ok(None);
        }
        let table = self.writers.try_borrow().map_err(|_| EcsError::Busy)?;
        Ok(table
            .find(graph, system)
            .and_then(|(at, generation)| Some(WriterId(u32::try_from(at).ok()?, generation))))
    }

    /// Drops the round of `writer` alone: what it recorded since its `begin_writes`, the other
    /// writers untouched (a system run alone that failed, lot L6a). Out of an application.
    /// The mark of what waits (`waiting`) stays as it is: another writer may wait still, and
    /// a mark left raised costs the next point a plan, never a change.
    pub(crate) fn drop_round(&self, writer: WriterId) -> Result<(), EcsError> {
        let table = self.writers.try_borrow().map_err(|_| EcsError::Busy)?;
        let writer = table.live(writer)?;
        for lane in &writer.lanes {
            let mut log = lane.log.try_borrow_mut().map_err(|_| EcsError::Busy)?;
            log.clear();
            lane.clear_filled(&mut log);
        }
        writer.sent.store(false, Ordering::Release);
        writer.state.store(round::IDLE, Ordering::Release);
        Ok(())
    }
}

impl World {
    /// Registers a system that writes deferred changes, of rank `system` in the graph 0: its
    /// lanes, one per participant (`set_lanes`), and its output by block. Out of a step, when a
    /// graph is bound; a system registered again keeps its writer. The API of low level of the
    /// graph 0; `prepare_systems` (lot L6a) registers the writers of any graph.
    pub fn add_writer(&mut self, system: SystemId) -> Result<WriterId, EcsError> {
        self.add_graph_writer(GraphSlot::default(), system, "", None)
    }

    /// Registers the writer of the node of rank `system` of the graph `graph`, the system of
    /// stable name `name`, which says it reaches `reach`, as `add_writer`.
    pub(crate) fn add_graph_writer(
        &mut self,
        graph: GraphSlot,
        system: SystemId,
        name: &'static str,
        reach: Option<Arc<Reach>>,
    ) -> Result<WriterId, EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let types = self.cells.types.len();
        let events = self.cells.types.events().len();
        let mut table = self
            .cells
            .deferred
            .writers
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        let points = self.cells.deferred.points();
        // The rank of a writer retired is no rank of a graph.
        if system == RETIRED {
            return Err(EcsError::Full);
        }
        if let Some((found, generation)) = table.find(graph, system) {
            let index = u32::try_from(found).map_err(|_| EcsError::Full)?;
            // A name given replaces the one kept; a writer asked again by hand
            // (`World::add_writer`, no name) keeps the name its preparation gave, and what its
            // system says it reaches.
            if !name.is_empty()
                && let Some(writer) = table.writers.get_mut(found)
            {
                let before = (
                    core::mem::replace(&mut writer.name, name),
                    core::mem::replace(&mut writer.reach, reach),
                );
                if writer.waits(points) {
                    let round = writer.round.load(Ordering::Acquire);
                    // Prepared twice meanwhile: the first kept is the one that wrote.
                    if writer
                        .waiting_said
                        .as_ref()
                        .is_none_or(|(kept, ..)| *kept != round)
                    {
                        writer.waiting_said = Some((round, before.0, before.1));
                    }
                }
            }
            return Ok(WriterId(index, generation));
        }
        let lanes = table.lanes.max(1);
        let mut writer = Writer {
            system,
            graph,
            name,
            generation: 0,
            lanes: (0..lanes).map(|_| Lane::new(types, events)).collect(),
            cases: AtomicRefCell::new(BlockOutput::with_capacity(0, BlockSpan::default)),
            round: AtomicU64::new(0),
            state: AtomicU32::new(round::IDLE),
            opened: AtomicU64::new(0),
            sent: AtomicBool::new(false),
            marks: AtomicRefCell::new(LaneMarks::default()),
            reach,
            waiting_said: None,
        };
        // The place of a writer retired is taken first: the table never grows past the writers
        // the graphs name at once.
        let (id, generation) = match table
            .writers
            .iter()
            .position(|writer| writer.system == RETIRED)
        {
            Some(free) => {
                let id = u32::try_from(free).map_err(|_| EcsError::Full)?;
                let mut generation = 0;
                if let Some(slot) = table.writers.get_mut(free) {
                    // The place given back keeps the generation its retirement moved: an
                    // identity kept of the writer before is stale.
                    generation = slot.generation;
                    writer.generation = generation;
                    *slot = writer;
                }
                (id, generation)
            }
            None => {
                let id = crate::registry::detached::push_ranked(&mut table.writers, writer)?;
                (id, 0)
            }
        };
        let WriterTable { writers, order, .. } = &mut *table;
        let at = order.partition_point(|&other| {
            writers
                .get(usize::try_from(other).unwrap_or(usize::MAX))
                .is_some_and(|other| (other.system, other.graph) < (system, graph))
        });
        order.insert(at, id);
        Ok(WriterId(id, generation))
    }

    /// Retires the writers of the graph `graph` whose system `keep` refuses, when they wait for
    /// nothing (no record to apply, no command sent for the boundary): the graph prepared no
    /// longer names them (`prepare_systems`, lot L6a). A retired writer gives its lanes back
    /// and leaves the order of application; its place in the table stays, so that the identity
    /// of every other writer, held by the nodes of the graphs still bound, never changes, and
    /// the next writer registered takes it. A writer that still waits stays, and goes at a
    /// later preparation. Out of a step.
    pub(crate) fn retire_writers(
        &mut self,
        graph: GraphSlot,
        keep: impl Fn(SystemId) -> bool,
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let mut table = self
            .cells
            .deferred
            .writers
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        let points = self.cells.deferred.points();
        let WriterTable { writers, order, .. } = &mut *table;
        for (at, writer) in writers.iter_mut().enumerate() {
            if writer.system == RETIRED
                || writer.graph != graph
                || keep(writer.system)
                || writer.waits(points)
            {
                continue;
            }
            writer.system = RETIRED;
            // Every identity kept of it is stale from now: the low-level writes and the nodes
            // compare the generation alone.
            writer.generation = writer.generation.wrapping_add(1);
            writer.lanes = Vec::new();
            writer.reach = None;
            writer.waiting_said = None;
            *writer.cases.get_mut() = BlockOutput::with_capacity(0, BlockSpan::default);
            writer.state.store(round::IDLE, Ordering::Release);
            let id = u32::try_from(at).map_err(|_| EcsError::Full)?;
            order.retain(|&other| other != id);
        }
        Ok(())
    }

    /// Gives every writer `participants` lanes: the participants of the scheduler read at
    /// start, one more when the rule of the workers adds one; a lane is never taken back.
    /// Out of a step.
    pub fn set_lanes(&mut self, participants: u32) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let types = self.cells.types.len();
        let events = self.cells.types.events().len();
        let mut table = self
            .cells
            .deferred
            .writers
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        table.lanes = table.lanes.max(participants);
        let wanted = usize::try_from(table.lanes).map_err(|_| EcsError::Full)?;
        for writer in table
            .writers
            .iter_mut()
            .filter(|writer| writer.system != RETIRED)
        {
            while writer.lanes.len() < wanted {
                writer.lanes.push(Lane::new(types, events));
                writer.marks.get_mut().uneven = true;
            }
        }
        Ok(())
    }

    /// Drops every deferred change that waits, and every command sent: a step left after a
    /// fault (`abandon_step`). The lanes keep their capacity. A plan already made has moved
    /// the rows of the layouts and of the table of the entities: its stores are replayed and
    /// its records written first, so that the world stays whole. Called by a command the drain
    /// of the commands sent runs, which holds the table of the writers, it leaves the drain to
    /// drop them as it ends (`DeferredCells::drop_owed`).
    pub(crate) fn drop_deferred(&mut self) {
        if self.end_application(Ending::Abandoned).is_err() {
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "world.apply_unfinished: the application a failed step had planned could not end"
            );
        }
        let deferred = &self.cells.deferred;
        match deferred.writers.try_borrow() {
            Ok(table) => deferred.drop_rounds(&table),
            Err(_) => deferred.drop_owed.store(true, Ordering::Release),
        }
        for ops in self.cells.deferred.store_ops.iter() {
            if let Ok(mut ops) = ops.try_borrow_mut() {
                ops.clear();
            }
        }
        self.apply.clear();
    }
}
