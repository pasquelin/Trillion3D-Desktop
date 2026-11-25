//! The events of a world (docs/design/ecs.md §3.10, EX-11, Q-7). Lot L5.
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
//! before those of the systems.

use core::any::{Any, TypeId};
use core::marker::PhantomData;
use core::sync::atomic::{AtomicU64, Ordering};

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_collections::FastMap;
use t3dd_reflect::{Reflect, Reflected, TypeDesc};

use crate::deferred::DeferredWriter;
use crate::entity::world::{StorageShare, World};
use crate::registry::error::EcsError;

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
    ops: EventOps,
}

/// The functions made for one type of event.
#[derive(Clone, Copy)]
struct EventOps {
    type_id: fn() -> TypeId,
    size: usize,
    ring: fn(u32) -> Box<dyn EventRing>,
}

impl EventDecl {
    /// The declaration of `E`.
    pub const fn of<E: Reflected>() -> Self {
        Self {
            desc: E::TYPE_DESC,
            ops: EventOps {
                type_id: TypeId::of::<E>,
                size: size_of::<E>(),
                ring: Ring::<E>::boxed,
            },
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
}

impl core::fmt::Debug for EventDecl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EventDecl")
            .field("type", &self.desc.stable_name)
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
    entries: Vec<(&'static EventDecl, &'static str)>,
    by_type: FastMap<TypeId, EventKey>,
}

impl FrozenEvents {
    /// The events of `entries` (declaration, module), in this order.
    pub(crate) fn new(entries: Vec<(&'static EventDecl, &'static str)>) -> Result<Self, EcsError> {
        let mut by_type = FastMap::default();
        for (rank, &(decl, module)) in entries.iter().enumerate() {
            let key = EventKey(u16::try_from(rank).map_err(|_| EcsError::Full)?);
            // The same type or the same name twice: refused, naming both modules.
            let first = by_type
                .get(&decl.value_type())
                .map(|first: &EventKey| usize::from(first.0))
                .or_else(|| {
                    entries
                        .iter()
                        .take(rank)
                        .position(|(other, _)| other.desc.stable_name == decl.desc.stable_name)
                });
            if let Some(first) = first {
                return Err(EcsError::DuplicateType {
                    name: decl.desc.stable_name,
                    first: entries.get(first).map_or("", |(_, module)| module),
                    second: module,
                });
            }
            by_type.insert(decl.value_type(), key);
        }
        Ok(Self { entries, by_type })
    }

    /// The count of types of events.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no type of event is declared.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The key of `E` in this build.
    pub fn key_of<E: Event>(&self) -> Option<EventKey> {
        self.by_type.get(&TypeId::of::<E>()).copied()
    }

    /// The declaration of the type of `key`.
    pub fn decl(&self, key: EventKey) -> Option<&'static EventDecl> {
        self.entries.get(key.index()).map(|(decl, _)| *decl)
    }

    /// The module that declared the type of `key`.
    pub fn module(&self, key: EventKey) -> Option<&'static str> {
        self.entries.get(key.index()).map(|(_, module)| *module)
    }

    /// Every key, in order.
    pub fn keys(&self) -> impl Iterator<Item = EventKey> + '_ {
        (0..self.entries.len()).filter_map(|at| u16::try_from(at).ok().map(EventKey))
    }
}

/// The events of one type a lane recorded, in the order of their records.
pub(crate) trait EventValues: Any + Send + Sync {
    /// Empties the queue, its capacity kept.
    fn clear(&mut self);
    /// The bytes the queue holds.
    fn held(&self) -> u64;
    /// Gives back the capacity of the queue; returns the bytes given back.
    fn trim(&mut self) -> u64;
}

/// The events of `E` a lane recorded.
pub(crate) struct EventQueue<E> {
    rows: Vec<Option<E>>,
}

impl<E: Reflected> EventQueue<E> {
    /// An empty queue, boxed.
    pub(crate) fn boxed() -> Box<dyn EventValues> {
        Box::new(Self { rows: Vec::new() })
    }

    /// Pushes `value`; returns its rank.
    pub(crate) fn push(&mut self, value: E) -> Result<u32, EcsError> {
        let rank = u32::try_from(self.rows.len()).map_err(|_| EcsError::Full)?;
        self.rows.push(Some(value));
        Ok(rank)
    }
}

impl<E: Reflected> EventValues for EventQueue<E> {
    fn clear(&mut self) {
        self.rows.clear();
    }

    fn held(&self) -> u64 {
        let bytes = self.rows.capacity().saturating_mul(size_of::<Option<E>>());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }

    fn trim(&mut self) -> u64 {
        let held = self.held();
        self.rows = Vec::new();
        held
    }
}

/// The ring of the queues by step of one type of event, behind `Any`.
pub(crate) trait EventRing: Any + Send + Sync {
    /// Moves the event `index` of the lane queue `lane` into the queue of the step.
    fn take_from(&mut self, lane: &mut dyn EventValues, index: u32) -> Result<(), EcsError>;
    /// Ranges an event made from `value` (of the type, or of the carrier of its kind) in the
    /// queue of the step; returns its number.
    fn add_reflected(&mut self, value: &dyn Reflect) -> Result<u64, EcsError>;
    /// The step ends: the oldest queue is emptied and becomes the queue of the next step.
    fn next_step(&mut self);
    /// Adds a reader; returns its rank.
    fn add_reader(&mut self, name: &'static str) -> Result<u32, EcsError>;
    /// Calls `f` with each event kept from `cursor` on, with its number; returns the number
    /// after the last and the events lost before the first kept.
    fn read(&self, cursor: u64, f: &mut dyn FnMut(u64, &dyn Reflect)) -> (u64, u64);
    /// The readers, their names and their losses.
    fn readers(&self, f: &mut dyn FnMut(&'static str, u64));
    /// The events kept, by step, from the oldest.
    fn lengths(&self, f: &mut dyn FnMut(usize));
    /// The events lost by every reader.
    fn lost(&self) -> u64;
    /// The bytes the ring holds.
    fn held(&self) -> u64;
    /// Gives back the room of its queues past their events; returns the bytes given back.
    fn trim(&mut self) -> u64;
}

/// One reader of a type of event: its cursor (the number of the next event it reads) and its
/// losses. Written by the one task that reads, read by the commands.
struct Reader {
    name: &'static str,
    cursor: AtomicU64,
    lost: AtomicU64,
}

/// The queue of one step.
struct StepQueue<E> {
    /// The number of its first event.
    first: u64,
    values: Vec<E>,
}

/// The ring of `E`.
pub(crate) struct Ring<E> {
    queues: Vec<StepQueue<E>>,
    /// The queue of the step being built.
    head: usize,
    /// The number of the next event.
    next: u64,
    readers: Vec<Reader>,
}

impl<E: Reflected> Ring<E> {
    /// A ring of `steps` queues, boxed.
    fn boxed(steps: u32) -> Box<dyn EventRing> {
        let steps = usize::try_from(steps.max(1)).unwrap_or(1);
        Box::new(Self {
            queues: (0..steps)
                .map(|_| StepQueue {
                    first: 0,
                    values: Vec::new(),
                })
                .collect(),
            head: 0,
            next: 0,
            readers: Vec::new(),
        })
    }

    /// Pushes `value` in the queue of the step.
    fn push(&mut self, value: E) -> Result<u64, EcsError> {
        let queue = self.queues.get_mut(self.head).ok_or(EcsError::Full)?;
        queue.values.push(value);
        let number = self.next;
        self.next = self.next.saturating_add(1);
        Ok(number)
    }

    /// The oldest number kept: the first of the queue after the head, the oldest one (a queue
    /// not used yet starts at zero, so that nothing reads as lost before the ring turned).
    fn oldest(&self) -> u64 {
        let oldest = (self.head + 1) % self.queues.len().max(1);
        self.queues
            .get(oldest)
            .map_or(self.next, |queue| queue.first)
    }

    /// Calls `f` with each event from `cursor` on, typed; the number after the last and the
    /// events lost.
    fn read_typed(&self, cursor: u64, f: &mut dyn FnMut(u64, &E)) -> (u64, u64) {
        let oldest = self.oldest();
        let lost = oldest.saturating_sub(cursor);
        let start = cursor.max(oldest);
        let steps = self.queues.len();
        for step in 1..=steps {
            let Some(queue) = self.queues.get((self.head + step) % steps.max(1)) else {
                continue;
            };
            // The events before `start` are skipped by rank, not walked.
            let skip = usize::try_from(start.saturating_sub(queue.first)).unwrap_or(usize::MAX);
            for (rank, value) in queue.values.iter().enumerate().skip(skip) {
                let number = queue
                    .first
                    .saturating_add(u64::try_from(rank).unwrap_or(u64::MAX));
                f(number, value);
            }
        }
        (self.next, lost)
    }
}

impl<E: Reflected> EventRing for Ring<E> {
    fn held(&self) -> u64 {
        let bytes = self.queues.iter().fold(0_usize, |sum, queue| {
            sum.saturating_add(queue.values.capacity().saturating_mul(size_of::<E>()))
        });
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }

    fn trim(&mut self) -> u64 {
        let before = self.held();
        for queue in &mut self.queues {
            queue.values.shrink_to_fit();
        }
        before.saturating_sub(self.held())
    }

    fn take_from(&mut self, lane: &mut dyn EventValues, index: u32) -> Result<(), EcsError> {
        let value = (lane as &mut dyn Any)
            .downcast_mut::<EventQueue<E>>()
            .and_then(|queue| queue.rows.get_mut(usize::try_from(index).ok()?))
            .and_then(Option::take)
            .ok_or(EcsError::WrongType)?;
        self.push(value).map(|_| ())
    }

    fn add_reflected(&mut self, value: &dyn Reflect) -> Result<u64, EcsError> {
        let value = crate::registry::detached::made_from_reflected::<E>(value)?;
        self.push(value)
    }

    fn next_step(&mut self) {
        let steps = self.queues.len().max(1);
        self.head = (self.head + 1) % steps;
        let next = self.next;
        if let Some(queue) = self.queues.get_mut(self.head) {
            queue.values.clear();
            queue.first = next;
        }
    }

    fn add_reader(&mut self, name: &'static str) -> Result<u32, EcsError> {
        let rank = u32::try_from(self.readers.len()).map_err(|_| EcsError::Full)?;
        self.readers.push(Reader {
            name,
            cursor: AtomicU64::new(self.next),
            lost: AtomicU64::new(0),
        });
        Ok(rank)
    }

    fn read(&self, cursor: u64, f: &mut dyn FnMut(u64, &dyn Reflect)) -> (u64, u64) {
        self.read_typed(cursor, &mut |number, value| f(number, value))
    }

    fn readers(&self, f: &mut dyn FnMut(&'static str, u64)) {
        for reader in &self.readers {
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
            .map(|reader| reader.lost.load(Ordering::Relaxed))
            .fold(0, u64::saturating_add)
    }
}

/// The rings of a world, one per type of event.
pub(crate) struct EventCells {
    pub(crate) rings: Box<[AtomicRefCell<Box<dyn EventRing>>]>,
    /// The latest version an event was ranged at, of any type: a step that only emits events
    /// has written something (`World::written_in`).
    ranged: AtomicU64,
}

impl EventCells {
    /// The rings of the events of `events`, each of `steps` queues.
    pub(crate) fn new(events: &FrozenEvents, steps: u32) -> Self {
        Self {
            rings: events
                .entries
                .iter()
                .map(|(decl, _)| AtomicRefCell::new((decl.ops.ring)(steps)))
                .collect(),
            ranged: AtomicU64::new(0),
        }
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

    /// Moves the event `index` of the lane queue `lane` of the type `event` into its queue of
    /// the step, at the version `version` of the node of plan.
    pub(crate) fn take_from(
        &self,
        event: EventKey,
        lane: &mut dyn EventValues,
        index: u32,
        version: u64,
    ) -> Result<(), EcsError> {
        self.ring_mut(event)?.take_from(lane, index)?;
        self.ranged.fetch_max(version, Ordering::AcqRel);
        Ok(())
    }

    /// The latest version an event was ranged at.
    pub(crate) fn ranged(&self) -> u64 {
        self.ranged.load(Ordering::Acquire)
    }

    /// The bytes the rings hold.
    pub(crate) fn held(&self) -> u64 {
        self.rings
            .iter()
            .filter_map(|ring| ring.try_borrow().ok())
            .map(|ring| ring.held())
            .fold(0, u64::saturating_add)
    }

    /// Gives back the room of the queues past their events (the step `trim`); returns the
    /// bytes given back.
    pub(crate) fn trim(&self) -> u64 {
        self.rings
            .iter()
            .filter_map(|ring| ring.try_borrow_mut().ok())
            .map(|mut ring| ring.trim())
            .fold(0, u64::saturating_add)
    }

    /// The step ends: every ring turns.
    pub(crate) fn next_step(&self) {
        for ring in self.rings.iter() {
            if let Ok(mut ring) = ring.try_borrow_mut() {
                ring.next_step();
            }
        }
    }

    /// The events lost by every reader of every type.
    pub(crate) fn lost(&self) -> u64 {
        self.rings
            .iter()
            .filter_map(|ring| ring.try_borrow().ok().map(|ring| ring.lost()))
            .fold(0, u64::saturating_add)
    }
}

/// A reader of a type of event (`World::add_event_reader`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EventReaderId {
    event: EventKey,
    rank: u32,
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
        let Some(reader) = self.ring.readers.get(self.rank) else {
            return 0;
        };
        let cursor = reader.cursor.load(Ordering::Acquire);
        let mut seen = 0_u32;
        let (next, lost) = self.ring.read_typed(cursor, &mut |_, value| {
            seen = seen.saturating_add(1);
            f(value);
        });
        reader.cursor.store(next, Ordering::Release);
        if lost > 0 {
            reader.lost.fetch_add(lost, Ordering::Relaxed);
        }
        seen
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
/// of order of its changes.
pub struct EventOutbox<'a, 'w, E> {
    writer: &'a mut DeferredWriter<'w>,
    _event: PhantomData<fn() -> E>,
}

impl<'a, 'w, E: Event> EventOutbox<'a, 'w, E> {
    /// The outbox of `writer`.
    pub fn new(writer: &'a mut DeferredWriter<'w>) -> Self {
        Self {
            writer,
            _event: PhantomData,
        }
    }

    /// Emits `value`.
    pub fn send(&mut self, value: E) {
        self.writer.emit(value);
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
}

impl World {
    /// Adds a reader of the events of `E` named `name` (a system): it sees the events ranged
    /// from now on. Out of a step.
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
        let rank = self.cells.events.ring_mut(event)?.add_reader(name)?;
        Ok(EventReaderId { event, rank })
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
        let number = events.ring_mut(event)?.add_reflected(value)?;
        events.ranged.fetch_max(self.version, Ordering::AcqRel);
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
        Ok(self.cells.events.ring(event)?.read(cursor, f))
    }

    /// Calls `f` with the name and the losses of each reader of the type `event`, then gives
    /// the length of each queue kept, from the oldest (`world.event.list`).
    pub fn event_readers(
        &self,
        event: EventKey,
        readers: &mut dyn FnMut(&'static str, u64),
        lengths: &mut dyn FnMut(usize),
    ) -> Result<(), EcsError> {
        let ring = self.cells.events.ring(event)?;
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
    let ring = AtomicRef::filter_map(ring, |ring| (&**ring as &dyn Any).downcast_ref::<Ring<E>>())
        .ok_or(EcsError::WrongType)?;
    Ok(EventInbox {
        ring,
        rank: usize::try_from(reader.rank).map_err(|_| EcsError::Full)?,
        _event: PhantomData,
    })
}
