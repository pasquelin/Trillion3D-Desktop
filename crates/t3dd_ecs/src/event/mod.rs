//! The events of a world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.10, EX-11, Q-7). Lot L5.
//!
//! A type of event has, per world, a **ring of queues by step**: one queue per step kept,
//! `ecs.events.retention_steps` steps (2 by default: the step of the emission and the next),
//! each with its capacity kept. A system emits through its deferred writer (`EventOutbox`), in
//! its lane, with the key of order of the deferred changes; at the node of plan, the lanes are
//! copied into the queue of the step in the order of the key. A reader (`EventInbox`) keeps
//! its cursor: it sees each event once, from the node after the point of application where it
//! was ranged, as long as its queue is kept; past that, the event is lost and the reader knows
//! it (a count of losses per reader). No allocation in a steady state, no synchronous call.
//! `world.event.add` (`World::add_event`) ranges an event in the queue of the step at node 1,
//! before those of the systems. An event of presentation has, with the option `rollback`, a
//! stable key beside it (`presentation`, lot L10b).

pub(crate) mod presentation;

use core::any::{Any, TypeId};
use core::marker::PhantomData;
use core::sync::atomic::{AtomicU64, Ordering};

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_base::{StableId, TickIndex};
use t3dd_collections::{AtomicBitSet, WORD_BITS, WordOnes};
use t3dd_reflect::{Reflect, Reflected, TypeDesc};

use crate::deferred::lanes::{Op, Record};
use crate::deferred::{DeferredWriter, HeldEvents};
use crate::entity::world::{StorageShare, World, WorldCells};
#[cfg(feature = "rollback")]
use crate::event::presentation::PresentationKey;
use crate::event::presentation::{LaneSources, QueueKeys, RangedAt, SourceRanks};
use crate::registry::error::EcsError;
use crate::registry::{KeyMap, KeyTable};
use crate::resource::table::{Declared, FrozenTable};
use crate::room_to_free::RoomToFree;

/// A type of event: a reflected type with its declaration.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an event",
    note = "derive `Event` on it, or write its `EventDecl`"
)]
pub trait Event: Reflected {
    /// The declaration of the type.
    const DECL: &'static EventDecl;
}

/// The declaration of a type of event: its reflection and what the world makes for it.
#[derive(Clone, Copy)]
pub struct EventDecl {
    /// The reflection of the type: stable name `module.event`.
    pub desc: &'static TypeDesc,
    /// Whether it is an event of presentation (`#[event(presentation)]`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/010-grands-mondes-interface-effets-et-son.md
    /// §3.22.5): a fact a system `predicted` may emit (the birth of an effect, a sound), which
    /// its consumer plays once.
    pub presentation: bool,
    ops: EventOps,
}

/// The functions made for one type of event.
#[derive(Clone, Copy)]
struct EventOps {
    type_id: fn() -> TypeId,
    size: usize,
    /// The ring of the type, of the steps given, with keys for an event of presentation.
    ring: fn(u32, bool) -> Box<dyn EventRing>,
}

impl EventDecl {
    /// The declaration of `E`.
    pub const fn of<E: Reflected>() -> Self {
        Self {
            desc: E::TYPE_DESC,
            presentation: false,
            ops: EventOps {
                type_id: TypeId::of::<E>,
                size: size_of::<E>(),
                ring: Ring::<E>::boxed,
            },
        }
    }

    /// An event of presentation.
    pub const fn presentation(self) -> Self {
        Self {
            presentation: true,
            ..self
        }
    }

    /// The bytes of one event.
    pub const fn value_bytes(&self) -> usize {
        self.ops.size
    }

    /// The identity of the type in this binary.
    pub(crate) fn value_type(&self) -> TypeId {
        (self.ops.type_id)()
    }

    /// The ring of the type in a world, of `steps` queues.
    fn ring(&self, steps: u32) -> Box<dyn EventRing> {
        (self.ops.ring)(steps, self.presentation)
    }
}

impl core::fmt::Debug for EventDecl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EventDecl")
            .field("type", &self.desc.stable_name)
            .field("presentation", &self.presentation)
            .finish()
    }
}

/// The key of a type of event in a build: local to it, as a key of type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct EventKey(pub(crate) u16);

impl EventKey {
    /// The rank of the key.
    pub(crate) fn index(self) -> usize {
        usize::from(self.0)
    }

    /// The raw number of the key.
    pub const fn raw(self) -> u16 {
        self.0
    }
}

/// The types of events of a build, frozen with the types of components.
#[derive(Clone, Default, Debug)]
pub struct FrozenEvents {
    table: FrozenTable<EventDecl>,
}

impl Declared for EventDecl {
    fn desc(&self) -> &'static TypeDesc {
        self.desc
    }

    fn value_type(&self) -> TypeId {
        EventDecl::value_type(self)
    }

    fn same_declaration(&self, other: &Self) -> bool {
        self.presentation == other.presentation
    }
}

impl FrozenEvents {
    /// The events of `entries` (declaration, module), in this order: the same type or the
    /// same name twice is refused, naming both modules.
    pub(crate) fn new(entries: Vec<(&'static EventDecl, &'static str)>) -> Result<Self, EcsError> {
        Ok(Self {
            table: FrozenTable::new(entries)?,
        })
    }

    /// The count of types of events.
    pub fn len(&self) -> usize {
        self.table.len()
    }

    /// Whether no type of event is declared.
    pub fn is_empty(&self) -> bool {
        self.table.len() == 0
    }

    /// The key of `E` in this build.
    pub fn key_of<E: Event>(&self) -> Option<EventKey> {
        self.table.rank_of(TypeId::of::<E>()).map(EventKey)
    }

    /// The descriptions of the declarations, in order.
    pub(crate) fn descs(&self) -> impl Iterator<Item = &'static TypeDesc> + '_ {
        self.table.decls().map(Declared::desc)
    }

    /// The key of the type named `name`, by its stable name or a former name.
    pub(crate) fn key_by_name(&self, name: &str) -> Option<EventKey> {
        self.table.rank_by_name(name).map(EventKey)
    }

    /// The declaration of the type of `key`.
    pub fn decl(&self, key: EventKey) -> Option<&'static EventDecl> {
        self.table.decl(key.index())
    }

    /// The module that declared the type of `key`.
    pub fn module(&self, key: EventKey) -> Option<&'static str> {
        self.table.module(key.index())
    }

    /// Every key, in order.
    pub fn keys(&self) -> impl Iterator<Item = EventKey> + '_ {
        self.table.ranks().map(EventKey)
    }

    /// The stable name of the type of event of `key` when `new` forgets it
    /// (`FrozenTable::forgotten_in`).
    pub(crate) fn forgotten_in(&self, key: EventKey, new: &Self) -> Option<&'static str> {
        self.table.forgotten_in(usize::from(key.0), &new.table)
    }

    /// The key in `new` of each type of event of `self`, by key, and the key in `self` of each
    /// of `new` (`FrozenTypes::key_map_to`).
    pub(crate) fn key_table_to(&self, new: &Self) -> Result<KeyTable<EventKey>, EcsError> {
        self.table.ranks_in(&new.table)?.keyed(EventKey)
    }
}

/// The events of one type a lane recorded, in the order of their records.
pub(crate) trait EventValues: Any + Send + Sync {
    /// Empties the queue, its capacity kept.
    fn clear(&mut self);
    /// The bytes the queue holds.
    fn held(&self) -> u64;
    /// Gives back the capacity of the queue; returns the bytes given back.
    fn trim(&mut self, gone: &mut RoomToFree) -> u64;
}

/// The events of `E` a lane recorded.
pub(crate) struct EventQueue<E> {
    rows: Vec<Option<E>>,
    sources: LaneSources,
}

impl<E: Reflected> EventQueue<E> {
    /// An empty queue, boxed, which keeps the sources of the events when they are of
    /// presentation (`presentation`).
    pub(crate) fn boxed(presentation: bool) -> Box<dyn EventValues> {
        Box::new(Self {
            rows: Vec::new(),
            sources: LaneSources::new(presentation),
        })
    }

    /// Pushes `value`, which comes from `source`; returns its rank.
    pub(crate) fn push(&mut self, value: E, source: Option<StableId>) -> Result<u32, EcsError> {
        let rank = crate::registry::detached::push_ranked(&mut self.rows, Some(value))?;
        self.sources.push(source);
        Ok(rank)
    }
}

impl<E: Reflected> EventValues for EventQueue<E> {
    fn clear(&mut self) {
        self.rows.clear();
        self.sources.clear();
    }

    fn held(&self) -> u64 {
        crate::held::held_by(&self.rows).saturating_add(self.sources.held())
    }

    fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        let rows = gone.empty(&mut self.rows);
        rows.saturating_add(self.sources.trim(gone))
    }
}

/// The ring of the queues by step of one type of event, behind `Any`.
pub(crate) trait EventRing: Any + Send + Sync {
    /// Moves the events of the lane queue `lane` that `records` emitted, one group of
    /// `Op::Emit` of this type, into the queue of the step `at`, in their order: one cast for
    /// the group. Returns how many were moved, and the error that stopped the group, if one
    /// did.
    fn take_group(
        &mut self,
        lane: &mut dyn EventValues,
        records: &[Record],
        at: RangedAt,
    ) -> (usize, Result<(), EcsError>);
    /// Ranges an event made from `value` (of the type, or of the carrier of its kind) in the
    /// queue of the step `at`; returns its number.
    fn add_reflected(&mut self, value: &dyn Reflect, at: RangedAt) -> Result<u64, EcsError>;
    /// The step ends: the oldest queue is emptied and becomes the queue of the next step.
    /// Returns whether a turn to come still moves something: false once every queue is empty
    /// and starts at the next number, a ring a turn leaves as it is.
    fn next_step(&mut self) -> bool;
    /// The step `at` opens: the events ranged at the boundary take their keys in it
    /// (`SourceRanks::key_boundary`).
    #[cfg(feature = "rollback")]
    fn key_boundary(&mut self, at: RangedAt);
    /// Adds a reader owned by `owner`, in a place given back if there is one; returns its rank
    /// and its generation.
    fn add_reader(
        &mut self,
        name: &'static str,
        owner: ReaderOwner,
    ) -> Result<(u32, u32), EcsError>;
    /// The live reader named `name` owned by `owner`, its rank and its generation.
    fn owned_reader(&self, name: &'static str, owner: ReaderOwner) -> Option<(u32, u32)>;
    /// Gives back the place of each reader owned by a node of the graph `graph` that `keep`
    /// does not keep (its rank in the graph, its name): it reads no more, and is listed no
    /// more.
    fn retire_graph_readers(&mut self, graph: u8, keep: &dyn Fn(u32, &'static str) -> bool);
    /// Whether the reader of rank `rank` lives with the generation `generation`.
    fn reader_lives(&self, rank: u32, generation: u32) -> bool;
    /// Puts the cursor of the reader of rank `rank` back to `cursor`, but no further than the
    /// oldest event kept, and never past where it is, while it lives with the generation
    /// `generation`: a run dropped reads again what it had read, a loss it counted is never
    /// counted again, and one it did not read yet is still counted (`011-api-publique.md` precision 24 point 18).
    fn give_back(&self, rank: u32, generation: u32, cursor: u64);
    /// Steps are about to be played again by the graph `graph`: its readers read what comes from now
    /// on, and the ring keeps where that starts.
    #[cfg(feature = "rollback")]
    fn replay_begins(&mut self, graph: u8);
    /// The steps were played again up to `last`: each reader of the graph `graph`, which did not play
    /// them, leaves what they ranged. One that had not read the step before its own reads, in its
    /// place, what `last` ranged anew.
    #[cfg(feature = "rollback")]
    fn replay_ends(&mut self, graph: u8, last: TickIndex);
    /// Calls `f` with each event kept from `cursor` on, with its place, `most` at most; returns
    /// the number after the last read and the events lost before the first kept.
    fn read(
        &self,
        cursor: u64,
        most: usize,
        f: &mut dyn FnMut(EventPlace, &dyn Reflect),
    ) -> (u64, u64);
    /// The readers, their names and their losses.
    fn readers(&self, f: &mut dyn FnMut(&'static str, u64));
    /// The events kept, by step, from the oldest.
    fn lengths(&self, f: &mut dyn FnMut(usize));
    /// The events lost by every reader.
    fn lost(&self) -> u64;
    /// The bytes the ring holds.
    fn held(&self) -> u64;
    /// Gives back the room of its queues past their events; returns the bytes given back.
    fn trim(&mut self, gone: &mut RoomToFree) -> u64;
}

/// The place of a ring in a table made beside the world for its types given new keys, which
/// the ring of a type kept takes (`EventCells::rekeyed`): it holds nothing and allocates
/// nothing, and is dropped by the exchange before anything reads it.
struct KeptPlace;

impl EventRing for KeptPlace {
    fn take_group(
        &mut self,
        _lane: &mut dyn EventValues,
        _records: &[Record],
        _at: RangedAt,
    ) -> (usize, Result<(), EcsError>) {
        (0, Err(EcsError::UnknownType))
    }

    fn add_reflected(&mut self, _value: &dyn Reflect, _at: RangedAt) -> Result<u64, EcsError> {
        Err(EcsError::UnknownType)
    }

    fn next_step(&mut self) -> bool {
        false
    }

    #[cfg(feature = "rollback")]
    fn key_boundary(&mut self, _at: RangedAt) {}

    fn add_reader(
        &mut self,
        _name: &'static str,
        _owner: ReaderOwner,
    ) -> Result<(u32, u32), EcsError> {
        Err(EcsError::UnknownType)
    }

    fn owned_reader(&self, _name: &'static str, _owner: ReaderOwner) -> Option<(u32, u32)> {
        None
    }

    fn retire_graph_readers(&mut self, _graph: u8, _keep: &dyn Fn(u32, &'static str) -> bool) {}

    fn reader_lives(&self, _rank: u32, _generation: u32) -> bool {
        false
    }

    fn give_back(&self, _rank: u32, _generation: u32, _cursor: u64) {}

    #[cfg(feature = "rollback")]
    fn replay_begins(&mut self, _graph: u8) {}

    #[cfg(feature = "rollback")]
    fn replay_ends(&mut self, _graph: u8, _last: TickIndex) {}

    fn read(
        &self,
        cursor: u64,
        _most: usize,
        _f: &mut dyn FnMut(EventPlace, &dyn Reflect),
    ) -> (u64, u64) {
        (cursor, 0)
    }

    fn readers(&self, _f: &mut dyn FnMut(&'static str, u64)) {}

    fn lengths(&self, _f: &mut dyn FnMut(usize)) {}

    fn lost(&self) -> u64 {
        0
    }

    fn held(&self) -> u64 {
        0
    }

    fn trim(&mut self, _gone: &mut RoomToFree) -> u64 {
        0
    }
}

/// Who owns a reader of events.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReaderOwner {
    /// No one: its place is given back, for the next reader.
    Free,
    /// Who called `World::add_event_reader`: it lives as long as the world.
    Direct,
    /// The inbox of the node of rank `rank` of the graph `graph` (`World::prepare_systems`):
    /// retired when a preparation of that graph no longer names it.
    Node {
        /// The graph of the world (`GraphSlot`).
        graph: u8,
        /// The rank of the node in it.
        rank: u32,
    },
}

/// One reader of a type of event: its cursor (the number of the next event it reads) and its
/// losses. Written by the one task that reads, read by the commands. Its generation moves when
/// its place is given to another reader, so that an inbox of the reader before reads `Stale`.
struct Reader {
    name: &'static str,
    owner: ReaderOwner,
    generation: u32,
    cursor: AtomicU64,
    lost: AtomicU64,
}

/// Where an event kept by a world is among those of its type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct EventPlace {
    /// Its number since the world was made.
    pub(crate) number: u64,
    /// The step of the track it is of.
    pub(crate) step: TickIndex,
    /// Its rank among the events of its step.
    pub(crate) rank: u64,
}

/// The queue of one step.
struct StepQueue<E> {
    /// The step of the track its events are of, written with them.
    step: TickIndex,
    /// The number of its first event.
    first: u64,
    values: Vec<E>,
    /// The key of each event, for a type of presentation.
    keys: QueueKeys,
}

/// The ring of `E`.
pub(crate) struct Ring<E> {
    queues: Vec<StepQueue<E>>,
    /// The queue of the step being built.
    head: usize,
    /// The number of the next event.
    next: u64,
    readers: Vec<Reader>,
    /// The events the readers retired had lost: the total of the losses never goes down.
    retired_lost: u64,
    /// The turns left before every queue is empty and starts at `next`, counted from the last
    /// event ranged: a ring at zero turns to nothing, and is left out of the turn.
    turns_left: usize,
    /// The ranks of the events of the step by source, for a type of presentation.
    ranks: SourceRanks,
    /// The number of the first event ranged by steps played again (`EventRing::replay_begins`).
    #[cfg(feature = "rollback")]
    replayed_from: u64,
}

impl<E: Reflected> Ring<E> {
    /// A ring of `steps` queues, boxed, with keys for a type of presentation (`presentation`).
    fn boxed(steps: u32, presentation: bool) -> Box<dyn EventRing> {
        Box::new(Self::new(
            usize::try_from(steps.max(1)).unwrap_or(1),
            presentation,
        ))
    }

    /// A ring of `steps` queues, empty, with keys for a type of presentation (`presentation`).
    fn new(steps: usize, presentation: bool) -> Self {
        Self {
            queues: (0..steps)
                .map(|_| StepQueue {
                    step: TickIndex(0),
                    first: 0,
                    values: Vec::new(),
                    keys: QueueKeys::default(),
                })
                .collect(),
            head: 0,
            next: 0,
            readers: Vec::new(),
            retired_lost: 0,
            turns_left: 0,
            ranks: SourceRanks::new(presentation),
            #[cfg(feature = "rollback")]
            replayed_from: 0,
        }
    }

    /// Pushes `value`, without a source, in the queue of the step `at`.
    fn push(&mut self, value: E, at: RangedAt) -> Result<u64, EcsError> {
        let queue = self.queues.get_mut(self.head).ok_or(EcsError::Full)?;
        queue.step = at.step;
        queue.values.push(value);
        queue.keys.push(&mut self.ranks, None, at);
        self.turns_left = self.queues.len();
        let number = self.next;
        self.next = self.next.saturating_add(1);
        Ok(number)
    }

    /// The reader of rank `rank`, while it lives with the generation `generation`: retired,
    /// or its place given to another, it is not found.
    fn live_reader(&self, rank: u32, generation: u32) -> Option<&Reader> {
        let reader = self.readers.get(usize::try_from(rank).ok()?)?;
        (reader.owner != ReaderOwner::Free && reader.generation == generation).then_some(reader)
    }

    /// The oldest number kept: the first of the queue after the head, the oldest one (a queue
    /// not used yet starts at zero, so that nothing reads as lost before the ring turned).
    fn oldest(&self) -> u64 {
        let oldest = (self.head + 1) % self.queues.len().max(1);
        self.queues
            .get(oldest)
            .map_or(self.next, |queue| queue.first)
    }

    /// Calls `f` with each event from `cursor` on, `most` at most, typed, called directly, with
    /// its number, its queue and its rank there; the number after the last read, the events
    /// lost, and the events read (counted once per queue).
    fn read_places<F: FnMut(u64, &E, &StepQueue<E>, usize)>(
        &self,
        cursor: u64,
        most: usize,
        mut f: F,
    ) -> (u64, u64, usize) {
        let oldest = self.oldest();
        let lost = oldest.saturating_sub(cursor);
        let start = cursor.max(oldest);
        let steps = self.queues.len();
        let mut read = 0_usize;
        for step in 1..=steps {
            let Some(queue) = self.queues.get((self.head + step) % steps.max(1)) else {
                continue;
            };
            // The events before `start` are skipped by rank, not walked.
            let skip = usize::try_from(start.saturating_sub(queue.first)).unwrap_or(usize::MAX);
            let Some(values) = queue.values.get(skip..) else {
                continue;
            };
            let values = values.get(..most - read).unwrap_or(values);
            read = read.saturating_add(values.len());
            let mut number = start.max(queue.first);
            for (at, value) in (skip..).zip(values) {
                f(number, value, queue, at);
                number = number.saturating_add(1);
            }
        }
        let next = if read < most {
            self.next
        } else {
            start.saturating_add(u64::try_from(read).unwrap_or(u64::MAX))
        };
        (next, lost, read)
    }
}

impl<E: Reflected> EventRing for Ring<E> {
    fn held(&self) -> u64 {
        self.queues.iter().fold(self.ranks.held(), |sum, queue| {
            sum.saturating_add(crate::held::held_by(&queue.values))
                .saturating_add(queue.keys.held())
        })
    }

    fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        let before = self.held();
        for queue in &mut self.queues {
            gone.shrink(&mut queue.values, 0);
            queue.keys.trim(gone);
        }
        self.ranks.trim(gone);
        before.saturating_sub(self.held())
    }

    fn take_group(
        &mut self,
        lane: &mut dyn EventValues,
        records: &[Record],
        at: RangedAt,
    ) -> (usize, Result<(), EcsError>) {
        let Some(lane) = (lane as &mut dyn Any).downcast_mut::<EventQueue<E>>() else {
            return (0, Err(EcsError::WrongType));
        };
        let Some(queue) = self.queues.get_mut(self.head) else {
            return (0, Err(EcsError::Full));
        };
        queue.step = at.step;
        queue.values.reserve(records.len());
        queue.keys.reserve(&self.ranks, records.len());
        let mut taken = 0_usize;
        let mut outcome = Ok(());
        for record in records {
            let found = match record.op {
                Op::Emit { index, .. } => usize::try_from(index).ok().and_then(|index| {
                    let value = lane.rows.get_mut(index).and_then(Option::take)?;
                    Some((index, value))
                }),
                _ => None,
            };
            let Some((index, value)) = found else {
                outcome = Err(EcsError::WrongType);
                break;
            };
            queue.values.push(value);
            queue
                .keys
                .push(&mut self.ranks, Some((&lane.sources, index)), at);
            taken += 1;
        }
        if taken > 0 {
            self.next = self
                .next
                .saturating_add(u64::try_from(taken).unwrap_or(u64::MAX));
            self.turns_left = self.queues.len();
        }
        (taken, outcome)
    }

    fn add_reflected(&mut self, value: &dyn Reflect, at: RangedAt) -> Result<u64, EcsError> {
        let value = crate::registry::detached::made_from_reflected::<E>(value)?;
        self.push(value, at)
    }

    fn next_step(&mut self) -> bool {
        let steps = self.queues.len().max(1);
        self.head = (self.head + 1) % steps;
        let next = self.next;
        if let Some(queue) = self.queues.get_mut(self.head) {
            queue.values.clear();
            queue.keys.clear();
            queue.first = next;
        }
        self.ranks.turn();
        self.turns_left = self.turns_left.saturating_sub(1);
        self.turns_left > 0
    }

    #[cfg(feature = "rollback")]
    fn key_boundary(&mut self, at: RangedAt) {
        if let Some(queue) = self.queues.get_mut(self.head) {
            self.ranks.key_boundary(&mut queue.keys, at);
        }
    }

    fn add_reader(
        &mut self,
        name: &'static str,
        owner: ReaderOwner,
    ) -> Result<(u32, u32), EcsError> {
        let next = self.next;
        if let Some((at, reader)) = self
            .readers
            .iter_mut()
            .enumerate()
            .find(|(_, reader)| reader.owner == ReaderOwner::Free)
        {
            reader.name = name;
            reader.owner = owner;
            reader.generation = reader.generation.wrapping_add(1);
            *reader.cursor.get_mut() = next;
            *reader.lost.get_mut() = 0;
            let rank = u32::try_from(at).map_err(|_| EcsError::Full)?;
            return Ok((rank, reader.generation));
        }
        let rank = u32::try_from(self.readers.len()).map_err(|_| EcsError::Full)?;
        self.readers.push(Reader {
            name,
            owner,
            generation: 0,
            cursor: AtomicU64::new(next),
            lost: AtomicU64::new(0),
        });
        Ok((rank, 0))
    }

    fn owned_reader(&self, name: &'static str, owner: ReaderOwner) -> Option<(u32, u32)> {
        let (at, reader) = self
            .readers
            .iter()
            .enumerate()
            .find(|(_, reader)| reader.owner == owner && reader.name == name)?;
        Some((u32::try_from(at).ok()?, reader.generation))
    }

    fn retire_graph_readers(&mut self, graph: u8, keep: &dyn Fn(u32, &'static str) -> bool) {
        for reader in &mut self.readers {
            if let ReaderOwner::Node { graph: owned, rank } = reader.owner
                && owned == graph
                && !keep(rank, reader.name)
            {
                reader.owner = ReaderOwner::Free;
                // Its losses stay in the total.
                self.retired_lost = self.retired_lost.saturating_add(*reader.lost.get_mut());
            }
        }
    }

    fn reader_lives(&self, rank: u32, generation: u32) -> bool {
        self.live_reader(rank, generation).is_some()
    }

    fn read(
        &self,
        cursor: u64,
        most: usize,
        f: &mut dyn FnMut(EventPlace, &dyn Reflect),
    ) -> (u64, u64) {
        let (next, lost, _) = self.read_places(cursor, most, |number, value, queue, at| {
            let place = EventPlace {
                number,
                step: queue.step,
                rank: u64::try_from(at).unwrap_or(u64::MAX),
            };
            f(place, value);
        });
        (next, lost)
    }

    fn give_back(&self, rank: u32, generation: u32, cursor: u64) {
        if let Some(reader) = self.live_reader(rank, generation) {
            reader
                .cursor
                .fetch_min(cursor.max(self.oldest()), Ordering::AcqRel);
        }
    }

    #[cfg(feature = "rollback")]
    fn replay_begins(&mut self, graph: u8) {
        self.replayed_from = self.next;
        for reader in &mut self.readers {
            if matches!(reader.owner, ReaderOwner::Node { graph: owned, .. } if owned == graph) {
                *reader.cursor.get_mut() = self.next;
            }
        }
    }

    #[cfg(feature = "rollback")]
    fn replay_ends(&mut self, graph: u8, last: TickIndex) {
        let from = self.replayed_from;
        if from == self.next {
            return;
        }
        let anew = self
            .queues
            .iter()
            .find(|queue| queue.step == last && queue.first >= from && !queue.values.is_empty())
            .map_or(self.next, |queue| queue.first);
        for reader in &mut self.readers {
            if matches!(reader.owner, ReaderOwner::Node { graph: owned, .. } if owned == graph) {
                let cursor = reader.cursor.get_mut();
                *cursor = if *cursor < from { anew } else { self.next };
            }
        }
    }

    fn readers(&self, f: &mut dyn FnMut(&'static str, u64)) {
        for reader in self
            .readers
            .iter()
            .filter(|reader| reader.owner != ReaderOwner::Free)
        {
            f(reader.name, reader.lost.load(Ordering::Relaxed));
        }
    }

    fn lengths(&self, f: &mut dyn FnMut(usize)) {
        let steps = self.queues.len();
        for step in 1..=steps {
            if let Some(queue) = self.queues.get((self.head + step) % steps.max(1)) {
                f(queue.values.len());
            }
        }
    }

    fn lost(&self) -> u64 {
        self.readers
            .iter()
            .filter(|reader| reader.owner != ReaderOwner::Free)
            .map(|reader| reader.lost.load(Ordering::Relaxed))
            .fold(self.retired_lost, u64::saturating_add)
    }
}

/// The rings of a world, one per type of event.
pub(crate) struct EventCells {
    pub(crate) rings: Box<[AtomicRefCell<Box<dyn EventRing>>]>,
    /// The latest version an event was ranged at, of any type: a step that only emits events
    /// has written something (`World::written_in`).
    ranged: AtomicU64,
    /// One bit per ring, by key: set when the ring ranges an event, cleared by the turn that
    /// leaves it with nothing to move. The turn of a step reads only the rings marked.
    turning: AtomicBitSet,
    /// The borrows of a ring that ranged a group of events emitted: what a test reads.
    #[cfg(test)]
    group_borrows: AtomicU64,
    /// The rings a turn of a step borrowed: what a test reads.
    #[cfg(test)]
    turned: AtomicU64,
}

impl EventCells {
    /// The rings of the events of `events`, each of `steps` queues.
    pub(crate) fn new(events: &FrozenEvents, steps: u32) -> Self {
        Self {
            rings: events
                .table
                .decls()
                .map(|decl| AtomicRefCell::new(decl.ring(steps)))
                .collect(),
            ranged: AtomicU64::new(0),
            turning: AtomicBitSet::with_capacity(events.len()),
            #[cfg(test)]
            group_borrows: AtomicU64::new(0),
            #[cfg(test)]
            turned: AtomicU64::new(0),
        }
    }

    /// Marks the ring of `event` as one the turns of the steps move, from now on: written only
    /// if it is not set yet.
    fn mark_turning(&self, event: EventKey) {
        self.turning.raise_if_down(event.index(), Ordering::Relaxed);
    }

    /// The ring of the type `event`, to read.
    fn ring(&self, event: EventKey) -> Result<AtomicRef<'_, Box<dyn EventRing>>, EcsError> {
        self.rings
            .get(event.index())
            .ok_or(EcsError::UnknownType)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)
    }

    /// The ring of the type `event`, to write.
    fn ring_mut(&self, event: EventKey) -> Result<AtomicRefMut<'_, Box<dyn EventRing>>, EcsError> {
        self.rings
            .get(event.index())
            .ok_or(EcsError::UnknownType)?
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)
    }

    /// Moves the events of the lane queue `lane` of the type `event` that `records` emitted
    /// (consecutive `Op::Emit` of that type) into its queue of the step, at the version
    /// `version` of the node of plan, in the step `at`: one borrow of the ring and one mark of
    /// the version for the group. Returns how many were moved, and the error that stopped the
    /// group, if one did.
    pub(crate) fn take_group(
        &self,
        event: EventKey,
        lane: &mut dyn EventValues,
        records: &[Record],
        version: u64,
        at: RangedAt,
    ) -> (usize, Result<(), EcsError>) {
        let mut ring = match self.ring_mut(event) {
            Ok(ring) => ring,
            Err(error) => return (0, Err(error)),
        };
        #[cfg(test)]
        self.group_borrows.fetch_add(1, Ordering::Relaxed);
        let (taken, outcome) = ring.take_group(lane, records, at);
        if taken > 0 {
            self.ranged.fetch_max(version, Ordering::AcqRel);
            self.mark_turning(event);
        }
        (taken, outcome)
    }

    /// The latest version an event was ranged at.
    pub(crate) fn ranged(&self) -> u64 {
        self.ranged.load(Ordering::Acquire)
    }

    /// The bytes the rings hold.
    pub(crate) fn held(&self) -> u64 {
        self.sum_over_rings(|ring| ring.held())
    }

    /// The sum of `of` over the rings free to read; one borrowed elsewhere counts for nothing.
    fn sum_over_rings(&self, of: impl Fn(&dyn EventRing) -> u64) -> u64 {
        self.rings
            .iter()
            .filter_map(|ring| ring.try_borrow().ok().map(|ring| of(&**ring)))
            .fold(0, u64::saturating_add)
    }

    /// Gives back the room of the queues past their events (the step `trim`); returns the
    /// bytes given back.
    pub(crate) fn trim(&self, gone: &mut RoomToFree) -> u64 {
        self.rings
            .iter()
            .filter_map(|ring| ring.try_borrow_mut().ok())
            .map(|mut ring| ring.trim(gone))
            .fold(0, u64::saturating_add)
    }

    /// The step ends: every ring marked turns; one a turn leaves with nothing to move is no
    /// longer marked. A ring never marked, or emptied by its turns, is not read: its turn would
    /// leave it as it is. Marks are only cleared here, under `&mut World` once the plan has
    /// run, so no mark is set at the same time: clearing a bit after the word was read loses
    /// none.
    pub(crate) fn next_step(&self) {
        for (at, word) in self.turning.words().iter().enumerate() {
            let mut done = 0_u64;
            for low in WordOnes::new(word.load(Ordering::Relaxed), 0) {
                let index = at * WORD_BITS + low;
                let Some(ring) = self.rings.get(index) else {
                    continue;
                };
                #[cfg(test)]
                self.turned.fetch_add(1, Ordering::Relaxed);
                // A ring borrowed elsewhere keeps its mark, for the next turn.
                if let Ok(mut ring) = ring.try_borrow_mut()
                    && !ring.next_step()
                {
                    done |= 1_u64 << low;
                }
            }
            if done != 0 {
                word.lower(done, Ordering::Relaxed);
            }
        }
    }

    /// The track opens the step `at`: the events of presentation ranged at the boundary take
    /// their keys in it. The rings marked alone are read, none when no event is kept.
    #[cfg(feature = "rollback")]
    pub(crate) fn key_boundary(&self, at: RangedAt) {
        for (word, bits) in self.turning.words().iter().enumerate() {
            for index in WordOnes::new(bits.load(Ordering::Relaxed), word * WORD_BITS) {
                // No system runs as a step opens: no ring is borrowed.
                if let Some(ring) = self.rings.get(index)
                    && let Ok(mut ring) = ring.try_borrow_mut()
                {
                    ring.key_boundary(at);
                }
            }
        }
    }

    /// Steps are about to be played again by the graph `graph` (`EventRing::replay_begins`).
    #[cfg(feature = "rollback")]
    pub(crate) fn replay_begins(&self, graph: u8) {
        self.each_ring(|ring| ring.replay_begins(graph));
    }

    /// The steps were played again up to `last` (`EventRing::replay_ends`).
    #[cfg(feature = "rollback")]
    pub(crate) fn replay_ends(&self, graph: u8, last: TickIndex) {
        self.each_ring(|ring| ring.replay_ends(graph, last));
    }

    /// Calls `f` with each ring, the world out of a step: no ring is borrowed.
    #[cfg(feature = "rollback")]
    fn each_ring(&self, mut f: impl FnMut(&mut dyn EventRing)) {
        for ring in &self.rings {
            if let Ok(mut ring) = ring.try_borrow_mut() {
                f(&mut **ring);
            }
        }
    }

    /// The reader named `name` of the inbox of the node `rank` of the graph `graph`, for the
    /// type `event`: the one it had, its cursor kept, or a new one that reads from now.
    pub(crate) fn node_reader(
        &self,
        event: EventKey,
        name: &'static str,
        graph: u8,
        rank: u32,
    ) -> Result<EventReaderId, EcsError> {
        let owner = ReaderOwner::Node { graph, rank };
        let mut ring = self.ring_mut(event)?;
        let (rank, generation) = match ring.owned_reader(name, owner) {
            Some(found) => found,
            None => ring.add_reader(name, owner)?,
        };
        Ok(EventReaderId {
            event,
            rank,
            generation,
        })
    }

    /// Puts the cursor of `reader` back to `cursor`, no further than the oldest event kept,
    /// while it lives: what a run dropped had read is read again, and its losses, never given
    /// back, are counted once (`011-api-publique.md` precision 24 points 15 to 17).
    pub(crate) fn give_back_reader(
        &self,
        reader: EventReaderId,
        cursor: u64,
    ) -> Result<(), EcsError> {
        self.ring(reader.event)?
            .give_back(reader.rank, reader.generation, cursor);
        Ok(())
    }

    /// Whether `reader` still lives: retired, or its place given to another, it does not.
    pub(crate) fn reader_lives(&self, reader: EventReaderId) -> Result<bool, EcsError> {
        Ok(self
            .ring(reader.event)?
            .reader_lives(reader.rank, reader.generation))
    }

    /// Retires the readers of the nodes of the graph `graph` that `keep` does not keep (the
    /// type, the rank of the node, the name).
    pub(crate) fn retire_graph_readers(
        &self,
        graph: u8,
        keep: &dyn Fn(EventKey, u32, &'static str) -> bool,
    ) -> Result<(), EcsError> {
        for (at, ring) in self.rings.iter().enumerate() {
            let event = EventKey(u16::try_from(at).map_err(|_| EcsError::Full)?);
            ring.try_borrow_mut()
                .map_err(|_| EcsError::Busy)?
                .retire_graph_readers(graph, &|rank, name| keep(event, rank, name));
        }
        Ok(())
    }

    /// The events lost by every reader of every type.
    pub(crate) fn lost(&self) -> u64 {
        self.sum_over_rings(|ring| ring.lost())
    }

    /// Whether the ring of `key` still holds an event: a ring borrowed elsewhere, which an
    /// exclusive call never meets, counts as holding.
    pub(crate) fn holds(&self, key: EventKey) -> bool {
        let mut held = false;
        match self.ring(key) {
            Ok(ring) => ring.lengths(&mut |length| held |= length > 0),
            Err(_) => held = true,
        }
        held
    }

    /// The rings of the types of events of `new` the world does not have, each of `steps`
    /// queues, made beside the world for its types given new keys by `map` (`World::rekey`):
    /// its first phase, which changes nothing; a type kept has an empty place, which its own
    /// ring takes; once the world judged what it holds of a type forgotten
    /// (`WorldCells::refuse_held_gone`).
    pub(crate) fn rekeyed(
        &self,
        new: &FrozenEvents,
        map: &KeyMap,
        steps: u32,
    ) -> Result<RekeyedEvents, EcsError> {
        let turning = AtomicBitSet::with_capacity(new.len());
        let rings = new
            .table
            .decls()
            .zip(map.events_from())
            .enumerate()
            .map(|(at, (decl, from))| {
                let ring: Box<dyn EventRing> = match from {
                    Some(before) => {
                        // A ring kept keeps its mark, at its new key.
                        if self.is_turning(*before) {
                            turning.raise_if_down(at, Ordering::Relaxed);
                        }
                        Box::new(KeptPlace)
                    }
                    None => decl.ring(steps),
                };
                AtomicRefCell::new(ring)
            })
            .collect();
        Ok(RekeyedEvents { rings, turning })
    }

    /// Whether the ring of `event` is marked for the turns of the steps.
    fn is_turning(&self, event: EventKey) -> bool {
        self.turning.is_up(event.index(), Ordering::Relaxed)
    }

    /// Takes the rings `rekeyed` made, each ring of a type kept, its events and its readers,
    /// moved to its new key, and their marks: the second phase of `World::rekey`, only
    /// exchanges.
    pub(crate) fn take_rekeyed(&mut self, rekeyed: RekeyedEvents, map: &KeyMap) {
        map.take_events(&mut self.rings, rekeyed.rings);
        self.turning = rekeyed.turning;
    }
}

/// The rings of the events at the new keys of a world and their marks, before they take the
/// place of its own (`EventCells::rekeyed`).
pub(crate) struct RekeyedEvents {
    rings: Box<[AtomicRefCell<Box<dyn EventRing>>]>,
    turning: AtomicBitSet,
}

/// A reader of a type of event (`World::add_event_reader`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EventReaderId {
    event: EventKey,
    rank: u32,
    generation: u32,
}

/// What a system reads events through: its cursor, the ring of its type borrowed in shared
/// mode. It sees each event once; a loss is counted against it.
pub struct EventInbox<'w, E> {
    ring: AtomicRef<'w, Ring<E>>,
    rank: usize,
    _event: PhantomData<fn() -> E>,
}

impl<E: Event> EventInbox<'_, E> {
    /// Calls `f` with each event the reader has not seen, in the order they were ranged;
    /// returns how many. Events lost since the last read are counted against the reader.
    pub fn for_each(&mut self, mut f: impl FnMut(&E)) -> u32 {
        self.read_new(|value, _, _| f(value))
    }

    /// `for_each`, `f` called with the stable key of each event too: the same each time the step
    /// of the event is simulated again, so that what plays it (a sound, an effect) plays it
    /// once. `WrongType` for an event that is not of presentation, which has no key: nothing is
    /// read then.
    #[cfg(feature = "rollback")]
    pub fn for_each_keyed(
        &mut self,
        mut f: impl FnMut(PresentationKey, &E),
    ) -> Result<u32, EcsError> {
        self.ring.ranks.keyed()?;
        let event = E::DECL.desc.stable_name;
        Ok(self.read_new(|value, keys, at| {
            if let Some(key) = keys.get(at, event) {
                f(key, value);
            }
        }))
    }

    /// Calls `f` with each event the reader has not seen, the keys of its queue and its rank
    /// there, then moves the cursor past them; returns how many.
    fn read_new(&mut self, mut f: impl FnMut(&E, &QueueKeys, usize)) -> u32 {
        let Some(reader) = self.ring.readers.get(self.rank) else {
            return 0;
        };
        let cursor = reader.cursor.load(Ordering::Acquire);
        let (next, lost, seen) =
            self.ring
                .read_places(cursor, usize::MAX, |_, value, queue, at| {
                    f(value, &queue.keys, at)
                });
        reader.cursor.store(next, Ordering::Release);
        if lost > 0 {
            reader.lost.fetch_add(lost, Ordering::Relaxed);
        }
        t3dd_base::saturated_u32(seen)
    }

    /// The cursor of the reader, before any read: what a run that took the inbox gives back
    /// if it is dropped. One read, the ring already borrowed.
    pub(crate) fn cursor(&self) -> Option<u64> {
        let reader = self.ring.readers.get(self.rank)?;
        Some(reader.cursor.load(Ordering::Acquire))
    }

    /// The events this reader lost so far.
    pub fn lost(&self) -> u64 {
        self.ring
            .readers
            .get(self.rank)
            .map_or(0, |reader| reader.lost.load(Ordering::Relaxed))
    }
}

/// What a system emits events through: its deferred writer, so that its events keep the key
/// of order of its changes. It keeps the key of `E`, found once, and the queue of `E` in the
/// lane, borrowed at the first event and given back with the outbox.
pub struct EventOutbox<'a, 'w, E> {
    writer: &'a mut DeferredWriter<'w>,
    key: Option<EventKey>,
    queue: Option<HeldEvents<'w, E>>,
    /// Whether the build of the system declared the emission: what a system that says what it
    /// touches may emit (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 24 point 36).
    declared: bool,
}

impl<'a, 'w, E: Event> EventOutbox<'a, 'w, E> {
    /// The outbox of `writer`.
    pub fn new(writer: &'a mut DeferredWriter<'w>) -> Self {
        let key = writer.event_key::<E>();
        Self::with_key(writer, key)
    }

    /// The outbox of `writer`, for the key `key` of `E` already found (`None`: every event
    /// refused).
    pub(crate) fn with_key(writer: &'a mut DeferredWriter<'w>, key: Option<EventKey>) -> Self {
        Self {
            writer,
            key,
            queue: None,
            declared: false,
        }
    }

    /// The outbox a system asked as a parameter, for the key `key` of `E`: its emission is among
    /// the accesses of the system.
    pub(crate) fn declared(writer: &'a mut DeferredWriter<'w>, key: EventKey) -> Self {
        Self {
            declared: true,
            ..Self::with_key(writer, Some(key))
        }
    }

    /// Emits `value`.
    pub fn send(&mut self, value: E) {
        self.emit(None, value);
    }

    /// Emits `value`, which comes from `source`, the stable identity of an entity or of an
    /// object: with the option `rollback`, an event of presentation takes it in its key
    /// (`EventInbox::for_each_keyed`). Everywhere else the source is left, at no cost.
    pub fn send_from(&mut self, source: StableId, value: E) {
        self.emit(Some(source), value);
    }

    /// Emits `value`, from `source` if it says one.
    fn emit(&mut self, source: Option<StableId>, value: E) {
        self.writer
            .emit_held(self.key, &mut self.queue, value, source, self.declared);
    }
}

impl StorageShare {
    /// The inbox of `reader`, for the events of `E`: `Busy` when its ring is being written.
    pub fn event_inbox<E: Event>(
        &self,
        reader: EventReaderId,
    ) -> Result<EventInbox<'_, E>, EcsError> {
        event_inbox(&self.cells.events, reader)
    }

    /// The readers of the type `event` and the lengths of its queues, as
    /// `World::event_readers`: what `world.event.list` reads at node 2.
    pub fn event_readers(
        &self,
        event: EventKey,
        readers: &mut dyn FnMut(&'static str, u64),
        lengths: &mut dyn FnMut(usize),
    ) -> Result<(), EcsError> {
        self.cells.event_readers(event, readers, lengths)
    }
}

impl World {
    /// Adds a reader of the events of `E` named `name` (a system): it sees the events ranged
    /// from now on. Out of a step. A name is held once per type of event
    /// (`ecs.event_reader_name_taken`): it is what finds the reader again after new keys
    /// (`World::event_reader`). A refusal changes nothing.
    pub fn add_event_reader<E: Event>(
        &mut self,
        name: &'static str,
    ) -> Result<EventReaderId, EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let event = self
            .cells
            .types
            .events()
            .key_of::<E>()
            .ok_or(EcsError::UnknownType)?;
        let mut ring = self.cells.events.ring_mut(event)?;
        if ring.owned_reader(name, ReaderOwner::Direct).is_some() {
            return Err(EcsError::EventReaderNameTaken {
                event: E::DECL.desc.stable_name,
                name,
            });
        }
        let (rank, generation) = ring.add_reader(name, ReaderOwner::Direct)?;
        Ok(EventReaderId {
            event,
            rank,
            generation,
        })
    }

    /// The reader of the events of `E` named `name` that `add_event_reader` added, if the world
    /// has one: what finds it again once the types of the world are given new keys
    /// (`World::rekey`), which keeps it, its cursor and its losses; its former identifier is
    /// refused only when the key of its type changed, and never reads another type. Out of a
    /// step: `None` while one is open. Linear in the readers of `E`.
    pub fn event_reader<E: Event>(&self, name: &'static str) -> Option<EventReaderId> {
        if self.step.is_some() {
            return None;
        }
        let event = self.cells.types.events().key_of::<E>()?;
        let (rank, generation) = self
            .cells
            .events
            .ring(event)
            .ok()?
            .owned_reader(name, ReaderOwner::Direct)?;
        Some(EventReaderId {
            event,
            rank,
            generation,
        })
    }

    /// The inbox of `reader`, for the events of `E`.
    pub fn event_inbox<E: Event>(
        &self,
        reader: EventReaderId,
    ) -> Result<EventInbox<'_, E>, EcsError> {
        event_inbox(&self.cells.events, reader)
    }

    /// Ranges an event of the type `event` made from `value` in the queue of the step, at node
    /// 1, before those of the systems (`world.event.add`): returns its number. Its bounds are
    /// checked; nothing is ranged on a refusal.
    pub fn add_event(&mut self, event: EventKey, value: &dyn Reflect) -> Result<u64, EcsError> {
        let events = &self.cells.events;
        let at = RangedAt::of(&self.cells.run_versions, self.step.is_some());
        let number = events.ring_mut(event)?.add_reflected(value, at)?;
        events.ranged.fetch_max(self.version, Ordering::AcqRel);
        events.mark_turning(event);
        Ok(number)
    }

    /// Calls `f` with each event of the type `event` kept from `cursor` on, with its number,
    /// without consuming anything for the systems (`world.event.read`): returns the cursor
    /// after the last, and the events lost before the first kept.
    pub fn read_events(
        &self,
        event: EventKey,
        cursor: u64,
        f: &mut dyn FnMut(u64, &dyn Reflect),
    ) -> Result<(u64, u64), EcsError> {
        self.cells
            .read_events(event, cursor, usize::MAX, &mut |place, value| {
                f(place.number, value);
            })
    }

    /// Calls `f` with the name and the losses of each reader of the type `event`, then gives
    /// the length of each queue kept, from the oldest (`world.event.list`): what the cells give
    /// (`WorldCells::event_readers`), on the world as on a share.
    pub fn event_readers(
        &self,
        event: EventKey,
        readers: &mut dyn FnMut(&'static str, u64),
        lengths: &mut dyn FnMut(usize),
    ) -> Result<(), EcsError> {
        self.cells.event_readers(event, readers, lengths)
    }
}

impl WorldCells {
    /// Calls `f` with each event of the type `event` kept from `cursor` on, `most` at most, with
    /// its place: the cursor after the last read, and the events lost before the first kept.
    /// Read in shared mode, on the world and on a share alike (`world.event.read`).
    pub(crate) fn read_events(
        &self,
        event: EventKey,
        cursor: u64,
        most: usize,
        f: &mut dyn FnMut(EventPlace, &dyn Reflect),
    ) -> Result<(u64, u64), EcsError> {
        Ok(self.events.ring(event)?.read(cursor, most, f))
    }

    /// Calls `f` with the name and the losses of each reader of the type `event`, then gives
    /// the length of each queue kept, from the oldest: read in shared mode, on the world and on
    /// a share alike (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 2).
    pub(crate) fn event_readers(
        &self,
        event: EventKey,
        readers: &mut dyn FnMut(&'static str, u64),
        lengths: &mut dyn FnMut(usize),
    ) -> Result<(), EcsError> {
        let ring = self.events.ring(event)?;
        ring.readers(readers);
        ring.lengths(lengths);
        Ok(())
    }
}

/// The inbox of `reader` in `events`.
fn event_inbox<E: Event>(
    events: &EventCells,
    reader: EventReaderId,
) -> Result<EventInbox<'_, E>, EcsError> {
    let ring = events.ring(reader.event)?;
    // A reader retired, or its place given to another: `Stale`, never another's cursor.
    if !ring.reader_lives(reader.rank, reader.generation) {
        return Err(EcsError::Stale);
    }
    let ring = AtomicRef::filter_map(ring, |ring| (&**ring as &dyn Any).downcast_ref::<Ring<E>>())
        .ok_or(EcsError::WrongType)?;
    Ok(EventInbox {
        ring,
        rank: usize::try_from(reader.rank).map_err(|_| EcsError::Full)?,
        _event: PhantomData,
    })
}

#[cfg(test)]
mod tests {
    use t3dd_reflect::Reflect;
    use t3dd_tasks::NodeRank;

    use super::*;
    use crate::change::NodeSet;
    use crate::change::step::next_test_time;
    use crate::deferred::SystemId;
    use crate::registry::frozen::TypeRegistry;
    use crate::registry::rules::{EcsRules, small_test_facts};
    use crate::resource::ResourceSet;

    /// An event of the tests.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Event)]
    #[reflect(name = "unit.tick")]
    struct Tick(u64);

    /// Another event of the tests.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Event)]
    #[reflect(name = "unit.tock")]
    struct Tock(u64);

    /// A third event of the tests.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Event)]
    #[reflect(name = "unit.tack")]
    struct Tack(u64);

    static UNIT_EVENTS: ResourceSet = ResourceSet {
        module: "unit",
        resources: &[],
        events: &[
            <Tick as Event>::DECL,
            <Tock as Event>::DECL,
            <Tack as Event>::DECL,
        ],
    };

    /// The events of the tests, in another order: other keys.
    static UNIT_EVENTS_MOVED: ResourceSet = ResourceSet {
        module: "unit",
        resources: &[],
        events: &[
            <Tack as Event>::DECL,
            <Tock as Event>::DECL,
            <Tick as Event>::DECL,
        ],
    };

    /// The types of `set`, frozen.
    fn types_of(set: &'static ResourceSet) -> Result<crate::FrozenTypes, EcsError> {
        let mut registry = TypeRegistry::new();
        registry.declare_resources(set);
        registry.freeze()
    }

    /// A ring marked for the turns keeps its mark at its new key, and the others stay unmarked.
    #[test]
    fn a_ring_given_a_new_key_keeps_its_mark() -> Result<(), EcsError> {
        let old = types_of(&UNIT_EVENTS)?;
        let new = types_of(&UNIT_EVENTS_MOVED)?;
        let map = old.key_map_to(&new)?;
        let tick = old.events().key_of::<Tick>().ok_or(EcsError::UnknownType)?;
        let moved = new.events().key_of::<Tick>().ok_or(EcsError::UnknownType)?;
        assert_ne!(tick, moved);
        let mut cells = EventCells::new(old.events(), 2);
        cells
            .ring_mut(tick)?
            .add_reflected(&Tick(1), RangedAt::default())?;
        cells.mark_turning(tick);
        let rekeyed = cells.rekeyed(new.events(), &map, 2)?;
        cells.take_rekeyed(rekeyed, &map);
        let marked: Vec<EventKey> = new
            .events()
            .keys()
            .filter(|&key| cells.is_turning(key))
            .collect();
        assert_eq!(marked, [moved]);
        Ok(())
    }

    /// Plays one step of `world`, adding a `Tick` in it when `tick` says so.
    fn play_step(world: &mut World, tick: bool) -> Result<(), EcsError> {
        let step = crate::change::VersionRange::after(world.version(), 2);
        let start = step.start;
        world.open_step(step, next_test_time(world))?;
        world.enter_node(start.next())?;
        if tick {
            let event = world
                .types()
                .events()
                .key_of::<Tick>()
                .ok_or(EcsError::UnknownType)?;
            world.add_event(event, &Tick(start.0))?;
        }
        world.written_in(step, &NodeSet::with_capacity(0));
        Ok(())
    }

    /// The rings the turns of the steps of `world` borrowed so far.
    fn turned(world: &World) -> u64 {
        world.cells.events.turned.load(Ordering::Relaxed)
    }

    /// The turn of a step reads only the rings that ranged an event, as long as they hold one:
    /// of three types, one receives, and only its ring turns, until its event is out of the
    /// retention (two steps); then no ring turns, and the event kept no longer is lost.
    #[test]
    fn a_turn_reads_only_the_rings_that_hold_events() -> Result<(), EcsError> {
        let mut world = world()?;
        let late = world.add_event_reader::<Tick>("unit.late")?;
        let early = world.add_event_reader::<Tick>("unit.early")?;
        play_step(&mut world, true)?;
        assert_eq!(turned(&world), 1);
        // Kept for the step after its own.
        assert_eq!(world.event_inbox::<Tick>(early)?.for_each(|_| {}), 1);
        // Still held, it turns once more, out of the retention.
        play_step(&mut world, false)?;
        assert_eq!(turned(&world), 2);
        let mut inbox = world.event_inbox::<Tick>(late)?;
        assert_eq!(inbox.for_each(|_| {}), 0);
        assert_eq!(inbox.lost(), 1);
        drop(inbox);
        // Nothing held: no ring turns.
        play_step(&mut world, false)?;
        assert_eq!(turned(&world), 2);
        // A new event marks its ring again.
        play_step(&mut world, true)?;
        assert_eq!(turned(&world), 3);
        assert_eq!(world.event_inbox::<Tick>(early)?.for_each(|_| {}), 1);
        Ok(())
    }

    /// A world of the events of the tests.
    fn world() -> Result<World, EcsError> {
        let types = types_of(&UNIT_EVENTS)?;
        let rules = EcsRules::with_rules(small_test_facts());
        World::new(&types, &rules)
    }

    /// The events emitted one after the other, of one type, are ranged in one borrow of their
    /// ring, in the order they were emitted: three groups, three borrows, for six events.
    #[test]
    fn events_emitted_in_a_row_are_ranged_by_group() -> Result<(), EcsError> {
        let mut world = world()?;
        let ticks = world.add_event_reader::<Tick>("unit.ticks")?;
        let tocks = world.add_event_reader::<Tock>("unit.tocks")?;
        let writer = world.add_writer(SystemId(NodeRank(1)))?;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            for at in 0..3 {
                deferred.emit(Tick(at));
            }
            deferred.emit(Tock(7));
            for at in 3..5 {
                deferred.emit(Tick(at));
            }
        })?;
        world.write_queued_now()?;
        assert_eq!(world.cells.events.group_borrows.load(Ordering::Relaxed), 3);
        let mut seen = Vec::new();
        world
            .event_inbox::<Tick>(ticks)?
            .for_each(|tick| seen.push(tick.0));
        assert_eq!(seen, [0, 1, 2, 3, 4]);
        let mut heard = Vec::new();
        world
            .event_inbox::<Tock>(tocks)?
            .for_each(|tock| heard.push(tock.0));
        assert_eq!(heard, [7]);
        Ok(())
    }

    /// Whether the queue of the events of `E` in the first lane of `writer` is borrowed.
    fn events_held<E: Event>(world: &World, writer: crate::WriterId) -> Result<bool, EcsError> {
        let key = world
            .types()
            .events()
            .key_of::<E>()
            .ok_or(EcsError::UnknownType)?;
        let table = world
            .cells
            .deferred
            .writers
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let lane = table.live(writer)?.lanes.first().ok_or(EcsError::Full)?;
        let cell = lane.events.get(key.index()).ok_or(EcsError::UnknownType)?;
        Ok(cell.try_borrow().is_err())
    }

    /// An outbox searches the key of its type once, at its construction, and borrows its queue
    /// in the lane once, at its first event, until it is dropped: an outbox given a key that
    /// names no type refuses its events, where a search at each event would find the key of
    /// `Tick`; and the events of an outbox all arrive, in their order.
    #[test]
    fn an_outbox_keeps_its_key_and_its_queue() -> Result<(), EcsError> {
        let mut world = world()?;
        let ticks = world.add_event_reader::<Tick>("unit.ticks")?;
        let writer = world.add_writer(SystemId(NodeRank(1)))?;
        world.begin_writes(writer, 1)?;
        let mut held = Vec::new();
        world.cells.write_deferred(writer, 0, 0, &mut |deferred| {
            let mut lost = EventOutbox::<Tick>::with_key(deferred, Some(EventKey(u16::MAX)));
            lost.send(Tick(9));
            drop(lost);
            let mut outbox = EventOutbox::<Tick>::new(deferred);
            held.push(events_held::<Tick>(&world, writer));
            outbox.send(Tick(1));
            held.push(events_held::<Tick>(&world, writer));
            outbox.send(Tick(2));
            drop(outbox);
            held.push(events_held::<Tick>(&world, writer));
        })?;
        assert_eq!(
            held.into_iter().collect::<Result<Vec<_>, _>>()?,
            [false, true, false]
        );
        assert_eq!(world.write_queued_now()?.refused, 1);
        let mut seen = Vec::new();
        world
            .event_inbox::<Tick>(ticks)?
            .for_each(|tick| seen.push(tick.0));
        assert_eq!(seen, [1, 2]);
        Ok(())
    }

    /// Pushes the events numbered `from..to`, each holding its number.
    fn push(ring: &mut Ring<Tick>, from: u64, to: u64) -> Result<(), EcsError> {
        for number in from..to {
            assert_eq!(ring.push(Tick(number), RangedAt::default())?, number);
        }
        Ok(())
    }

    /// What a read from `cursor` gives: each number with the value it holds, the number after
    /// the last, the losses and the count read.
    fn read(ring: &Ring<Tick>, cursor: u64) -> (Vec<(u64, u64)>, u64, u64, usize) {
        let mut seen = Vec::new();
        let (next, lost, count) = ring.read_places(cursor, usize::MAX, |number, tick, _, _| {
            seen.push((number, tick.0));
        });
        (seen, next, lost, count)
    }

    /// A read from a cursor inside a queue numbers each event from it, across the queues; a
    /// cursor older than the oldest kept counts the losses, the read starting at the oldest.
    #[test]
    fn a_read_numbers_its_events_and_counts_its_losses() -> Result<(), EcsError> {
        let mut ring = Ring::<Tick>::new(2, false);
        push(&mut ring, 0, 3)?;
        ring.next_step();
        push(&mut ring, 3, 5)?;
        let pairs = |range: core::ops::Range<u64>| range.map(|n| (n, n)).collect::<Vec<_>>();
        assert_eq!(read(&ring, 1), (pairs(1..5), 5, 0, 4));
        // The queue of the first step is emptied: from 1, the events 1 and 2 are lost.
        ring.next_step();
        push(&mut ring, 5, 6)?;
        assert_eq!(read(&ring, 1), (pairs(3..6), 6, 2, 3));
        assert_eq!(read(&ring, 4), (pairs(4..6), 6, 0, 2));
        assert_eq!(read(&ring, 6), (Vec::new(), 6, 0, 0));
        Ok(())
    }
}
