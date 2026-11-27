//! The table of the native objects: their slots, reserved at the opening, never grown
//! (`docs/design/gpu.md` §3.12; invariants 1, 5 and 7 of §10; P11, P27 and P28 of the audit).
//!
//! The caller never holds a native object: it holds a [`NativeSlot`] (rank, generation, device
//! tag). Each slot of the table has, in one word, its generation and its status (vacant,
//! reserved, live, retiring, being released, waiting for its empty descriptor, exhausted); the
//! epoch noted at its retirement; the count of the objects that name it (its dependants); the
//! slot it names itself, if any; and its link in the stack of free slots.
//!
//! - A free slot is taken from a stack without a lock: one word of 64 bits, rank and a tag
//!   against reuse ([`NativeTable::reserve`]). The caller writes the object in its storage, then
//!   publishes the slot ([`Reservation::publish`]): the publication follows the write.
//! - The encoding, in an open guard, reads a published slot's word and refuses one that is not
//!   live or not of that generation ([`NativeTable::resolve`]).
//! - A retirement marks the slot, adds one to `R`, then reads `E` and notes it
//!   ([`NativeTable::retire`]).
//! - A release is accepted only once `K ≥ r` and no object names this one; an object that has a
//!   case in a binding table is released in two steps: its empty descriptor is written first,
//!   and the object goes only once the point noted after that write is reached
//!   ([`NativeTable::release`]). Only then does its storage give the object back, its
//!   generation move, and the slot go back on the stack.
//!
//! This module holds the metadata only. The storage of the objects is beside it, indexed by
//! the same rank: what is written between [`NativeTable::reserve`] and
//! [`Reservation::publish`], read after [`NativeTable::resolve`], and given back in the call
//! [`NativeTable::release`] makes once its proof holds.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use crate::BridgeError;
use crate::device::{DeviceId, DeviceTag};
use crate::epoch::{EpochGuard, Epochs};

/// Fixed (format): the bits of the slot word under the generation: the status, then the mark of
/// an object that has a case in a binding table.
const STATUS_MASK: u64 = 0b111;

/// Fixed (format): the bit of the slot word that says the object has a case in a binding table,
/// and is released in two steps.
const CASE_BIT: u64 = 0b1000;

/// Fixed (format): where the generation starts in the slot word, and where the tag starts in the
/// word of the free stack: the high 32 bits.
const HIGH_HALF: u32 = u32::BITS;

/// Fixed (format): the rank that says "none": the end of the free stack, or no slot named. The
/// capacity of a table stays below it.
const NO_RANK: u32 = u32::MAX;

/// Fixed (format): the epoch word of a slot whose retirement has not noted its epoch yet; no
/// epoch below the first is ever noted (see `crate::epoch`).
const NOT_NOTED: u64 = 0;

/// The status of a slot, in the low bits of its word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    /// Free, on the stack.
    Vacant,
    /// Taken by a creation not yet published.
    Reserved,
    /// Published: its object may be named.
    Live,
    /// Marked by a retirement: refused to every new batch.
    Retiring,
    /// Held by one release, for the time of its checks.
    Releasing,
    /// Its object has a case whose empty descriptor is to be written.
    NullPending,
    /// Its empty descriptor is written; the object goes once the noted point is reached.
    NullWritten,
    /// Its generations are spent: never taken again.
    Exhausted,
}

/// Fixed (format): every status, at the index of its value in the word; the eight values the
/// status bits hold.
const STATUSES: [Status; 8] = [
    Status::Vacant,
    Status::Reserved,
    Status::Live,
    Status::Retiring,
    Status::Releasing,
    Status::NullPending,
    Status::NullWritten,
    Status::Exhausted,
];

// The status bits name every status, and each status sits at its own value.
const _: () = assert!(STATUSES.len() as u64 == STATUS_MASK + 1);
const _: () = {
    let mut index = 0;
    while index < STATUSES.len() {
        assert!(STATUSES[index] as usize == index);
        index += 1;
    }
};

impl Status {
    #[inline]
    fn of(word: u64) -> Self {
        // The mask keeps the index inside the table of the statuses.
        STATUSES[(word & STATUS_MASK) as usize]
    }
}

/// The word of a slot: its generation, its status and its case mark.
#[inline]
fn word(generation: u32, status: Status, has_case: bool) -> u64 {
    (u64::from(generation) << HIGH_HALF) | status as u64 | if has_case { CASE_BIT } else { 0 }
}

#[inline]
fn generation_of(word: u64) -> u32 {
    // The generation is the high half: the shift leaves 32 bits.
    (word >> HIGH_HALF) as u32
}

#[inline]
fn has_case(word: u64) -> bool {
    word & CASE_BIT != 0
}

/// The word of the free stack: the rank on top and a tag that changes at every change of the
/// top, so that a rank taken and given back between a read and a swap fails the swap.
#[inline]
fn stack_word(tag: u32, rank: u32) -> u64 {
    (u64::from(tag) << HIGH_HALF) | u64::from(rank)
}

#[inline]
fn stack_parts(word: u64) -> (u32, u32) {
    // Two halves of 32 bits each.
    ((word >> HIGH_HALF) as u32, word as u32)
}

/// The rank of `index`, which the capacity keeps below [`NO_RANK`].
#[inline]
fn rank_of(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(NO_RANK)
}

/// A slot of a native object: its rank in the table, its generation and the tag of its device.
/// Its fields are the boundary's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeSlot {
    rank: u32,
    generation: u32,
    device: DeviceTag,
}

impl NativeSlot {
    /// The rank of the slot, the index of its object's storage.
    #[inline]
    pub(crate) fn rank(self) -> usize {
        self.rank as usize
    }
}

/// The metadata of one slot.
#[derive(Debug)]
struct Slot {
    /// Generation, status, case mark.
    state: AtomicU64,
    /// The epoch its retirement noted, or [`NOT_NOTED`].
    retired_at: AtomicU64,
    /// The point noted once its empty descriptor is written.
    null_point: AtomicU64,
    /// The objects that name this one.
    dependants: AtomicU32,
    /// The rank of the slot this object names, or [`NO_RANK`].
    holds: AtomicU32,
    /// The next free slot under this one on the stack.
    next_free: AtomicU32,
}

/// The table of the native objects of one device.
#[derive(Debug)]
pub struct NativeTable {
    epochs: Arc<Epochs>,
    device: DeviceId,
    slots: Box<[Slot]>,
    /// The free stack: tag and rank of its top.
    free: AtomicU64,
    /// The slots whose generations are spent.
    exhausted: AtomicU64,
}

/// Why a release did not give the object back: nothing was freed, the request stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotYet {
    /// The epoch noted at the retirement is not closed and reached (`K < r`), or not noted yet.
    Epoch,
    /// Objects still name this one.
    Dependants,
    /// The point noted after the empty descriptor was written is not reached.
    NullPoint,
    /// Another release of the same slot is under way.
    Busy,
}

/// What a release refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseRefusal {
    /// Not yet: the request stays, to be tried again.
    NotYet(NotYet),
    /// Never: the slot is of another device, stale, or not retiring.
    Refused(BridgeError),
}

/// What an accepted step of a release did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseStep {
    /// The object was given back and the slot is free.
    Freed,
    /// The object has a case: the caller writes its empty descriptor, then calls
    /// [`NativeTable::null_written`]; the object goes at a later release.
    WriteNull,
}

impl NativeTable {
    /// A table of `capacity` slots for the device of `epochs` (`gpu.objects.*`), all free.
    /// Allocates once, at the opening; refused if empty or past what a rank can count.
    pub fn new(epochs: Arc<Epochs>, capacity: usize) -> Result<Self, BridgeError> {
        if capacity == 0 || rank_of(capacity) == NO_RANK {
            return Err(BridgeError::InvalidDescription);
        }
        let slots = (0..capacity)
            .map(|index| Slot {
                state: AtomicU64::new(word(0, Status::Vacant, false)),
                retired_at: AtomicU64::new(NOT_NOTED),
                null_point: AtomicU64::new(0),
                dependants: AtomicU32::new(0),
                holds: AtomicU32::new(NO_RANK),
                next_free: AtomicU32::new(if index + 1 < capacity {
                    rank_of(index + 1)
                } else {
                    NO_RANK
                }),
            })
            .collect();
        Ok(Self {
            device: epochs.device(),
            epochs,
            slots,
            free: AtomicU64::new(stack_word(0, 0)),
            exhausted: AtomicU64::new(0),
        })
    }

    /// The device of the table.
    #[inline]
    pub fn device(&self) -> DeviceId {
        self.device
    }

    /// The number of slots.
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// The slots whose generations are spent, never taken again.
    pub fn exhausted(&self) -> u64 {
        self.exhausted.load(Ordering::Relaxed)
    }

    /// Takes a free slot for a creation. When the object to create names another (a resource
    /// placed in a heap, a view of a resource), `holds` is that object: it is held from now on,
    /// so that it cannot be given back while the creation reads it, and refused if it is not
    /// live (P11, P13). Refused when every slot is taken (`gpu.table_full`).
    pub fn reserve(&self, holds: Option<NativeSlot>) -> Result<Reservation<'_>, BridgeError> {
        let held = holds.map(|slot| self.hold(slot)).transpose()?;
        let Some(rank) = self.pop() else {
            if let Some(held) = held {
                self.let_go(held);
            }
            return Err(BridgeError::TableFull);
        };
        // The slot is this caller's alone until it is published: `Relaxed`.
        let slot = &self.slots[rank as usize];
        let generation = generation_of(slot.state.load(Ordering::Relaxed));
        slot.state
            .store(word(generation, Status::Reserved, false), Ordering::Relaxed);
        Ok(Reservation {
            table: self,
            rank,
            generation,
            held,
            published: false,
        })
    }

    /// Counts one more dependant on `slot`, then checks it live: in this order, so that a
    /// release, which marks the slot before reading the dependants, sees either the count or
    /// the mark (both operations sequentially consistent).
    fn hold(&self, slot: NativeSlot) -> Result<u32, BridgeError> {
        let target = self.slot_of(slot)?;
        target.dependants.fetch_add(1, Ordering::SeqCst);
        let word = target.state.load(Ordering::SeqCst);
        let refusal = if generation_of(word) != slot.generation {
            Some(BridgeError::StaleHandle)
        } else if Status::of(word) != Status::Live {
            Some(BridgeError::NotLive)
        } else {
            None
        };
        if let Some(refusal) = refusal {
            self.let_go(slot.rank);
            return Err(refusal);
        }
        Ok(slot.rank)
    }

    /// Counts one dependant less on the slot of rank `rank`. `Release`: what the dependant did
    /// with the object it named happens before a release that reads the count.
    fn let_go(&self, rank: u32) {
        self.slots[rank as usize]
            .dependants
            .fetch_sub(1, Ordering::Release);
    }

    /// The metadata of `slot`, once its device is this table's.
    #[inline]
    fn slot_of(&self, slot: NativeSlot) -> Result<&Slot, BridgeError> {
        if slot.device != self.device.tag() {
            return Err(BridgeError::WrongDevice);
        }
        self.slots
            .get(slot.rank as usize)
            .ok_or(BridgeError::StaleHandle)
    }

    /// Resolves a slot named by a batch, in the batch's open guard (P68): of this device, of
    /// the live generation, live. Gives the rank of its storage. The guard is opened before the
    /// read of the word, which the proof of the epochs asks.
    ///
    /// Cost: two comparisons of devices, one atomic read, two comparisons.
    #[inline]
    pub fn resolve(&self, guard: &EpochGuard, slot: NativeSlot) -> Result<usize, BridgeError> {
        if guard.device() != self.device {
            return Err(BridgeError::WrongDevice);
        }
        let word = self.slot_of(slot)?.state.load(Ordering::SeqCst);
        if generation_of(word) != slot.generation {
            return Err(BridgeError::StaleHandle);
        }
        if Status::of(word) != Status::Live {
            return Err(BridgeError::NotLive);
        }
        Ok(slot.rank())
    }

    /// Retires the object of `slot`, from any thread (P28): marks it, adds one to `R`, then
    /// notes the epoch, in that order. A slot of another device, stale, or already retiring is
    /// refused, and nothing is marked.
    pub fn retire(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        self.retire_mark(slot)?;
        self.epochs.count_retirement();
        self.retire_note(slot);
        Ok(())
    }

    /// The first step of a retirement: the mark.
    pub(crate) fn retire_mark(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        let target = self.slot_of(slot)?;
        let live = target.state.load(Ordering::SeqCst);
        if generation_of(live) != slot.generation {
            return Err(BridgeError::StaleHandle);
        }
        if Status::of(live) != Status::Live {
            return Err(match Status::of(live) {
                Status::Vacant | Status::Reserved | Status::Exhausted => BridgeError::StaleHandle,
                _ => BridgeError::AlreadyRetiring,
            });
        }
        let marked = word(slot.generation, Status::Retiring, has_case(live));
        target
            .state
            .compare_exchange(live, marked, Ordering::SeqCst, Ordering::Relaxed)
            .map(|_| ())
            // Only a retirement moves a live word: another one came first.
            .map_err(|_| BridgeError::AlreadyRetiring)
    }

    /// The third step of a retirement: reads `E` and notes it as `r`. `Release` on the note: it
    /// publishes one value, read with `Acquire` by the release; the proof rests on the reading
    /// of `E`, which is sequentially consistent.
    pub(crate) fn retire_note(&self, slot: NativeSlot) {
        let epoch = self.epochs.current();
        self.slots[slot.rank()]
            .retired_at
            .store(epoch, Ordering::Release);
    }

    /// Tries to give back the object of `slot`, at the service point (P27). Accepted only once
    /// the epoch noted at its retirement is closed and the GPU reached its snapshot (`K ≥ r`),
    /// and once no object names it. Then `give_back` is called with the rank, and gives the
    /// object back from its storage; the slot's generation moves, the object it named is let
    /// go, and the slot goes back on the stack.
    ///
    /// An object with a case goes in two steps: the first accepted call answers
    /// [`ReleaseStep::WriteNull`]; once the empty descriptor is written and
    /// [`NativeTable::null_written`] has noted its point, a later call asks `point_reached`
    /// whether that point is reached, and only then gives the object back.
    pub fn release(
        &self,
        slot: NativeSlot,
        point_reached: &dyn Fn(u64) -> bool,
        give_back: &mut dyn FnMut(usize),
    ) -> Result<ReleaseStep, ReleaseRefusal> {
        let target = self.slot_of(slot).map_err(ReleaseRefusal::Refused)?;
        let before = target.state.load(Ordering::SeqCst);
        if generation_of(before) != slot.generation {
            return Err(ReleaseRefusal::Refused(BridgeError::StaleHandle));
        }
        match Status::of(before) {
            Status::Retiring | Status::NullPending | Status::NullWritten => {}
            Status::Releasing => return Err(ReleaseRefusal::NotYet(NotYet::Busy)),
            _ => return Err(ReleaseRefusal::Refused(BridgeError::NotLive)),
        }
        let retired_at = target.retired_at.load(Ordering::Acquire);
        if retired_at == NOT_NOTED || self.epochs.reached() < retired_at {
            return Err(ReleaseRefusal::NotYet(NotYet::Epoch));
        }
        let case = has_case(before);
        let releasing = word(slot.generation, Status::Releasing, case);
        if target
            .state
            .compare_exchange(before, releasing, Ordering::SeqCst, Ordering::Relaxed)
            .is_err()
        {
            return Err(ReleaseRefusal::NotYet(NotYet::Busy));
        }
        if target.dependants.load(Ordering::SeqCst) != 0 {
            target.state.store(before, Ordering::SeqCst);
            return Err(ReleaseRefusal::NotYet(NotYet::Dependants));
        }
        if case {
            match Status::of(before) {
                Status::NullWritten => {
                    if !point_reached(target.null_point.load(Ordering::Acquire)) {
                        target.state.store(before, Ordering::SeqCst);
                        return Err(ReleaseRefusal::NotYet(NotYet::NullPoint));
                    }
                }
                _ => {
                    target.state.store(
                        word(slot.generation, Status::NullPending, case),
                        Ordering::SeqCst,
                    );
                    return Ok(ReleaseStep::WriteNull);
                }
            }
        }
        give_back(slot.rank());
        self.free_slot(slot);
        Ok(ReleaseStep::Freed)
    }

    /// Notes that the empty descriptor of `slot`'s case is written, and the point after which
    /// its object may go. Refused unless the slot waits for it.
    pub fn null_written(&self, slot: NativeSlot, point: u64) -> Result<(), BridgeError> {
        let target = self.slot_of(slot)?;
        let pending = word(slot.generation, Status::NullPending, true);
        // `Release` on the point: published before the status that a release reads first.
        target.null_point.store(point, Ordering::Release);
        target
            .state
            .compare_exchange(
                pending,
                word(slot.generation, Status::NullWritten, true),
                Ordering::SeqCst,
                Ordering::Relaxed,
            )
            .map(|_| ())
            .map_err(|_| BridgeError::NotLive)
    }

    /// Frees the slot of a released object: lets go of the object it named, moves its
    /// generation, and puts it back on the stack, unless its generations are spent.
    fn free_slot(&self, slot: NativeSlot) {
        let target = &self.slots[slot.rank()];
        // The slot is held by this release: `Relaxed` reads what this table wrote under it.
        let held = target.holds.swap(NO_RANK, Ordering::Relaxed);
        if held != NO_RANK {
            self.let_go(held);
        }
        target.retired_at.store(NOT_NOTED, Ordering::Relaxed);
        match slot.generation.checked_add(1) {
            Some(next) => {
                target
                    .state
                    .store(word(next, Status::Vacant, false), Ordering::SeqCst);
                self.push(slot.rank);
            }
            None => {
                target.state.store(
                    word(slot.generation, Status::Exhausted, false),
                    Ordering::SeqCst,
                );
                self.exhausted.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Takes the top of the free stack.
    ///
    /// `Acquire` on the reading and the swap: they pair with the `Release` of the swap that put
    /// the rank on the stack, so that its link to the next slot, written before, is seen.
    fn pop(&self) -> Option<u32> {
        let mut top = self.free.load(Ordering::Acquire);
        loop {
            let (tag, rank) = stack_parts(top);
            if rank == NO_RANK {
                return None;
            }
            let next = self.slots[rank as usize].next_free.load(Ordering::Relaxed);
            match self.free.compare_exchange_weak(
                top,
                stack_word(tag.wrapping_add(1), next),
                Ordering::Acquire,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(rank),
                Err(now) => top = now,
            }
        }
    }

    /// Puts `rank` on top of the free stack. `Release` on the swap: the link written before is
    /// seen by the next taker; `Relaxed` on the reading, which only builds the link.
    fn push(&self, rank: u32) {
        let mut top = self.free.load(Ordering::Relaxed);
        loop {
            let (tag, below) = stack_parts(top);
            self.slots[rank as usize]
                .next_free
                .store(below, Ordering::Relaxed);
            match self.free.compare_exchange_weak(
                top,
                stack_word(tag.wrapping_add(1), rank),
                Ordering::Release,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(now) => top = now,
            }
        }
    }
}

/// A slot taken for a creation, not yet published. Given back to the stack, with the object it
/// held let go, if it dies unpublished (the creation failed).
#[derive(Debug)]
#[must_use = "a reservation dropped gives its slot back"]
pub struct Reservation<'t> {
    table: &'t NativeTable,
    rank: u32,
    generation: u32,
    held: Option<u32>,
    published: bool,
}

impl Reservation<'_> {
    /// The rank of the slot: the index where the creation writes its object, before
    /// publishing.
    #[inline]
    pub fn rank(&self) -> usize {
        self.rank as usize
    }

    /// Publishes the slot, once its object is written in its storage: from now on, a batch may
    /// name it. `has_case`: the object has a case in a binding table, and is released in two
    /// steps.
    ///
    /// `Release` on the word: the write of the object happens before any reading of the word
    /// that sees it live (invariant 5).
    pub fn publish(mut self, has_case: bool) -> NativeSlot {
        let slot = &self.table.slots[self.rank as usize];
        slot.holds
            .store(self.held.unwrap_or(NO_RANK), Ordering::Relaxed);
        slot.state.store(
            word(self.generation, Status::Live, has_case),
            Ordering::Release,
        );
        self.published = true;
        NativeSlot {
            rank: self.rank,
            generation: self.generation,
            device: self.table.device.tag(),
        }
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if self.published {
            return;
        }
        if let Some(held) = self.held {
            self.table.let_go(held);
        }
        let slot = &self.table.slots[self.rank as usize];
        slot.state.store(
            word(self.generation, Status::Vacant, false),
            Ordering::Relaxed,
        );
        self.table.push(self.rank);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::epoch::tests::{TestValues, epochs, submit};
    use crate::epoch::{BatchKind, KeptObjects, KeptVerifyError, interleavings};
    use crate::queue::QueueTimelines;
    use crate::test_support::Must;
    use crate::test_support::RaiseOnDrop;
    use std::sync::Barrier;

    const NEVER: &dyn Fn(u64) -> bool = &|_| false;
    const ALWAYS: &dyn Fn(u64) -> bool = &|_| true;

    fn table(capacity: usize) -> (Arc<Epochs>, NativeTable) {
        let epochs = epochs(1, 8);
        let table = NativeTable::new(Arc::clone(&epochs), capacity).must();
        (epochs, table)
    }

    fn create(table: &NativeTable) -> NativeSlot {
        table.reserve(None).must().publish(false)
    }

    /// Services until `K` passes every epoch open now, the GPU done with everything.
    fn settle(epochs: &Epochs, values: &TestValues<'_>) {
        for _ in 0..3 {
            values.finish_all();
            epochs.service(values).must();
        }
    }

    fn release(table: &NativeTable, slot: NativeSlot) -> Result<ReleaseStep, ReleaseRefusal> {
        table.release(slot, ALWAYS, &mut |_| {})
    }

    #[test]
    fn slots_are_taken_until_the_table_is_full_and_come_back_once_released() {
        let (epochs, table) = table(2);
        let timelines = QueueTimelines::new(1);
        let values = TestValues::new(&timelines);
        let first = create(&table);
        let second = create(&table);
        assert_ne!(first.rank, second.rank);
        assert_eq!(table.reserve(None).map(|_| ()), Err(BridgeError::TableFull));
        table.retire(first).must();
        settle(&epochs, &values);
        assert_eq!(release(&table, first), Ok(ReleaseStep::Freed));
        let third = create(&table);
        assert_eq!(third.rank, first.rank);
        assert_eq!(third.generation, first.generation + 1);
    }

    #[test]
    fn a_reservation_dropped_gives_its_slot_back() {
        let (_epochs, table) = table(1);
        drop(table.reserve(None).must());
        assert!(table.reserve(None).is_ok());
    }

    /// `double_retire_is_refused`: a second retirement is refused, and so is a stale slot, and
    /// nothing is marked twice.
    #[test]
    fn double_retire_is_refused() {
        let (epochs, table) = table(1);
        let timelines = QueueTimelines::new(1);
        let values = TestValues::new(&timelines);
        let slot = create(&table);
        table.retire(slot).must();
        let retirements = epochs.retirements();
        assert_eq!(table.retire(slot), Err(BridgeError::AlreadyRetiring));
        assert_eq!(epochs.retirements(), retirements);
        settle(&epochs, &values);
        assert_eq!(release(&table, slot), Ok(ReleaseStep::Freed));
        assert_eq!(table.retire(slot), Err(BridgeError::StaleHandle));
        let again = create(&table);
        assert_eq!(table.retire(slot), Err(BridgeError::StaleHandle));
        assert!(table.retire(again).is_ok());
    }

    /// `wrong_device_is_refused`: a slot of one device is refused by the table of another,
    /// and so is a guard of another device.
    #[test]
    fn wrong_device_is_refused() {
        let (epochs_a, table_a) = table(1);
        let (epochs_b, table_b) = table(1);
        let slot = create(&table_a);
        let guard_a = epochs_a.open(BatchKind::Frame);
        let guard_b = epochs_b.open(BatchKind::Frame);
        assert_eq!(
            table_b.resolve(&guard_a, slot),
            Err(BridgeError::WrongDevice)
        );
        // A slot of this table, in the guard of another device's batch.
        assert_eq!(
            table_a.resolve(&guard_b, slot),
            Err(BridgeError::WrongDevice)
        );
        assert_eq!(table_b.retire(slot), Err(BridgeError::WrongDevice));
        assert_eq!(
            table_b.reserve(Some(slot)).map(|_| ()),
            Err(BridgeError::WrongDevice)
        );
        assert_eq!(
            release(&table_b, slot),
            Err(ReleaseRefusal::Refused(BridgeError::WrongDevice))
        );
        assert_eq!(table_a.resolve(&guard_a, slot), Ok(slot.rank()));
    }

    /// `release_refused_while_batch_open`: an object is not given back while a batch of the
    /// epoch of its retirement, or of the one before, is open, then while the GPU has not
    /// reached what they submitted.
    #[test]
    fn release_refused_while_batch_open() {
        let (epochs, table) = table(1);
        let timelines = QueueTimelines::new(1);
        let values = TestValues::new(&timelines);
        let slot = create(&table);
        let guard = epochs.open(BatchKind::Frame);
        assert!(table.resolve(&guard, slot).is_ok());
        table.retire(slot).must();
        for _ in 0..4 {
            epochs.service(&values).must();
            assert_eq!(
                release(&table, slot),
                Err(ReleaseRefusal::NotYet(NotYet::Epoch))
            );
        }
        // The batch is submitted, then its guard closes; the GPU has not finished it.
        submit(&timelines, 0);
        drop(guard);
        for _ in 0..4 {
            epochs.service(&values).must();
            assert_eq!(
                release(&table, slot),
                Err(ReleaseRefusal::NotYet(NotYet::Epoch))
            );
        }
        values.finish_all();
        epochs.service(&values).must();
        assert_eq!(release(&table, slot), Ok(ReleaseStep::Freed));
    }

    /// `heap_kept_while_resource_placed`: a heap named by a resource placed in it is not given
    /// back while the resource lives, and a resource cannot be placed in a heap that retires.
    #[test]
    fn heap_kept_while_resource_placed() {
        let (epochs, table) = table(3);
        let timelines = QueueTimelines::new(1);
        let values = TestValues::new(&timelines);
        let heap = create(&table);
        let placed = table.reserve(Some(heap)).must().publish(false);
        table.retire(heap).must();
        settle(&epochs, &values);
        assert_eq!(
            release(&table, heap),
            Err(ReleaseRefusal::NotYet(NotYet::Dependants))
        );
        assert_eq!(
            table.reserve(Some(heap)).map(|_| ()),
            Err(BridgeError::NotLive)
        );
        table.retire(placed).must();
        settle(&epochs, &values);
        assert_eq!(release(&table, placed), Ok(ReleaseStep::Freed));
        assert_eq!(release(&table, heap), Ok(ReleaseStep::Freed));
    }

    /// `view_keeps_its_resource`: a resource named by a view is not given back while the view
    /// lives; a creation whose reservation fails lets its resource go.
    #[test]
    fn view_keeps_its_resource() {
        let (epochs, table) = table(2);
        let timelines = QueueTimelines::new(1);
        let values = TestValues::new(&timelines);
        let resource = create(&table);
        let view = table.reserve(Some(resource)).must().publish(true);
        // The table is full: a second view is refused and holds nothing.
        assert_eq!(
            table.reserve(Some(resource)).map(|_| ()),
            Err(BridgeError::TableFull)
        );
        table.retire(resource).must();
        settle(&epochs, &values);
        assert_eq!(
            release(&table, resource),
            Err(ReleaseRefusal::NotYet(NotYet::Dependants))
        );
        table.retire(view).must();
        settle(&epochs, &values);
        assert_eq!(release(&table, view), Ok(ReleaseStep::WriteNull));
        table.null_written(view, 0).must();
        assert_eq!(release(&table, view), Ok(ReleaseStep::Freed));
        assert_eq!(release(&table, resource), Ok(ReleaseStep::Freed));
    }

    /// `null_descriptor_before_destroy`: an object with a case is given back only after its
    /// empty descriptor is written and the point noted after that write is reached; the object
    /// is never given back before.
    #[test]
    fn null_descriptor_before_destroy() {
        let (epochs, table) = table(1);
        let timelines = QueueTimelines::new(1);
        let values = TestValues::new(&timelines);
        let view = table.reserve(None).must().publish(true);
        table.retire(view).must();
        settle(&epochs, &values);
        let given = std::cell::Cell::new(0);
        let mut give = |_: usize| given.set(given.get() + 1);
        assert_eq!(
            table.release(view, ALWAYS, &mut give),
            Ok(ReleaseStep::WriteNull)
        );
        // The null is not written yet: the same answer again, nothing given back.
        assert_eq!(
            table.release(view, ALWAYS, &mut give),
            Ok(ReleaseStep::WriteNull)
        );
        table.null_written(view, 7).must();
        assert_eq!(
            table.release(view, NEVER, &mut give),
            Err(ReleaseRefusal::NotYet(NotYet::NullPoint))
        );
        assert_eq!(given.get(), 0);
        let seen = std::cell::Cell::new(0);
        let reached = |point: u64| {
            seen.set(point);
            true
        };
        assert_eq!(
            table.release(view, &reached, &mut give),
            Ok(ReleaseStep::Freed)
        );
        assert_eq!((given.get(), seen.get()), (1, 7));
    }

    #[test]
    fn spent_generations_retire_the_slot_for_good() {
        let (epochs, table) = table(1);
        let timelines = QueueTimelines::new(1);
        let values = TestValues::new(&timelines);
        let mut slot = create(&table);
        // Moves the slot to its last generation.
        table.slots[0]
            .state
            .store(word(u32::MAX, Status::Live, false), Ordering::SeqCst);
        slot.generation = u32::MAX;
        table.retire(slot).must();
        settle(&epochs, &values);
        assert_eq!(release(&table, slot), Ok(ReleaseStep::Freed));
        assert_eq!(table.exhausted(), 1);
        assert_eq!(table.reserve(None).map(|_| ()), Err(BridgeError::TableFull));
    }

    /// Every interleaving of an encoding (open its guard, resolve, keep the object until its
    /// batch is submitted and closed), a retirement in its three steps, four service points and
    /// release tries: the object is never given back while the batch that resolved it is open,
    /// nor before the GPU finished it.
    #[test]
    fn retirement_against_encoding_in_every_interleaving() {
        // Actor 0, the encoding: open (3 steps), resolve, submit, close.
        // Actor 1, the retirement: mark, count, note.
        // Actor 2, the service point: service then release, three times; the GPU finishes all
        // it was given at each service.
        interleavings::each(&[6, 3, 3], &mut |schedule| {
            let (epochs, table) = table(1);
            let timelines = QueueTimelines::new(1);
            let values = TestValues::new(&timelines);
            let slot = create(&table);
            let mut encoder = 0;
            let mut read = 0;
            let mut guard = None;
            let mut resolved = false;
            let mut submitted_value = None;
            let mut retirer = 0;
            let mut freed = false;
            for &actor in schedule {
                match actor {
                    0 => {
                        match encoder {
                            0 => read = epochs.open_read(),
                            1 => epochs.open_count(read, BatchKind::Frame),
                            2 => {
                                // A failed confirmation takes the count back; the encoding
                                // then names nothing.
                                if epochs.open_confirm(read, BatchKind::Frame) {
                                    guard = Some(epochs.guard(read, BatchKind::Frame));
                                }
                            }
                            3 => {
                                if let Some(guard) = &guard {
                                    resolved = table.resolve(guard, slot).is_ok();
                                }
                            }
                            4 => {
                                if guard.is_some() {
                                    submitted_value = Some(submit(&timelines, 0));
                                }
                            }
                            _ => guard = None,
                        }
                        encoder += 1;
                    }
                    1 => {
                        match retirer {
                            0 => table.retire_mark(slot).must(),
                            1 => epochs.count_retirement(),
                            _ => table.retire_note(slot),
                        }
                        retirer += 1;
                    }
                    _ => {
                        values.finish_all();
                        epochs.service(&values).must();
                        freed |= release(&table, slot) == Ok(ReleaseStep::Freed);
                    }
                }
                if freed && resolved {
                    // The batch that named the object is closed and the GPU finished it.
                    assert!(guard.is_none(), "{schedule:?}");
                    let done = values.completed[0].get();
                    assert!(
                        submitted_value.is_some_and(|value| done >= value),
                        "{schedule:?}"
                    );
                }
            }
        });
    }

    /// `resubmit_crossing_release_never_frees_early`, on the boundary's part: a kept form is
    /// checked in the guard of the batch that executes it again, crossing a retirement suspended
    /// between each of its three steps, a closure and a release, in every interleaving. Either
    /// the check sees the retirement and the form is thrown away, or the object is not given
    /// back before the GPU finished the batch that executed the form.
    #[test]
    fn resubmit_crossing_release_never_frees_early() {
        interleavings::each(&[4, 3, 3], &mut |schedule| {
            let (epochs, table) = table(1);
            let timelines = QueueTimelines::new(1);
            let values = TestValues::new(&timelines);
            let slot = create(&table);
            let kept = {
                let guard = epochs.open(BatchKind::Background);
                KeptObjects::new(&guard, &table, &[slot]).must()
            };
            let mut step = 0;
            let mut guard = None;
            let mut executed = false;
            let mut submitted_value = None;
            let mut retirer = 0;
            let mut freed = false;
            for &actor in schedule {
                match actor {
                    0 => {
                        match step {
                            0 => guard = Some(epochs.open(BatchKind::Frame)),
                            1 => {
                                if let Some(guard) = &guard {
                                    executed = kept.verify(guard, &table).is_ok();
                                }
                            }
                            2 => {
                                if executed {
                                    submitted_value = Some(submit(&timelines, 0));
                                }
                            }
                            _ => guard = None,
                        }
                        step += 1;
                    }
                    1 => {
                        match retirer {
                            0 => table.retire_mark(slot).must(),
                            1 => epochs.count_retirement(),
                            _ => table.retire_note(slot),
                        }
                        retirer += 1;
                    }
                    _ => {
                        values.finish_all();
                        epochs.service(&values).must();
                        freed |= release(&table, slot) == Ok(ReleaseStep::Freed);
                    }
                }
                if freed && executed {
                    assert!(guard.is_none(), "{schedule:?}");
                    let done = values.completed[0].get();
                    assert!(
                        submitted_value.is_some_and(|value| done >= value),
                        "{schedule:?}"
                    );
                }
            }
        });
    }

    #[test]
    fn a_kept_form_naming_a_released_object_is_stale() {
        let (epochs, table) = table(2);
        let timelines = QueueTimelines::new(1);
        let values = TestValues::new(&timelines);
        let slot = create(&table);
        let kept = {
            let guard = epochs.open(BatchKind::Background);
            KeptObjects::new(&guard, &table, &[slot]).must()
        };
        table.retire(slot).must();
        settle(&epochs, &values);
        assert_eq!(release(&table, slot), Ok(ReleaseStep::Freed));
        // The slot is taken again by another object: the generation tells them apart.
        let _other = create(&table);
        let guard = epochs.open(BatchKind::Frame);
        assert_eq!(
            kept.verify(&guard, &table),
            Err(KeptVerifyError::Stale(crate::epoch::KeptStale))
        );
    }

    /// The pin of a dependant against a release, in every interleaving: either the creation
    /// sees the mark and refuses, or the release sees the count and waits.
    #[test]
    fn holding_against_release_in_every_interleaving() {
        // Actor 0: the creation of a placed resource: hold the heap (count, then check), then
        // publish or give up. Actor 1: retire the heap, then release it twice.
        interleavings::each(&[1, 3], &mut |schedule| {
            let (epochs, table) = table(2);
            let timelines = QueueTimelines::new(1);
            let values = TestValues::new(&timelines);
            let heap = create(&table);
            let mut placed = None;
            let mut freed = false;
            let mut second = 0;
            for &actor in schedule {
                if actor == 0 {
                    placed = table.reserve(Some(heap)).ok().map(|r| r.publish(false));
                } else {
                    match second {
                        0 => table.retire(heap).must(),
                        _ => {
                            settle(&epochs, &values);
                            freed |= release(&table, heap) == Ok(ReleaseStep::Freed);
                        }
                    }
                    second += 1;
                }
                assert!(!(freed && placed.is_some()), "{schedule:?}");
            }
        });
    }

    /// `native_table_concurrent_create_encode_release`, on the metadata: creations, encodings
    /// and releases on real threads, many rounds, no lock. Each slot's storage is played by a
    /// word written before the publication and poisoned when the object is given back; an
    /// encoding that resolved a slot reads it under its open guard and never finds it poisoned
    /// nor of another generation.
    #[test]
    fn native_table_concurrent_create_encode_release() {
        const CAPACITY: usize = 64;
        const ROUNDS: usize = 3_000;
        const ENCODERS: usize = 3;
        const POISON: u64 = u64::MAX;
        let (epochs, table) = table(CAPACITY);
        let storage: Vec<AtomicU64> = (0..CAPACITY).map(|_| AtomicU64::new(POISON)).collect();
        let live: Vec<AtomicU64> = (0..CAPACITY).map(|_| AtomicU64::new(POISON)).collect();
        let stop = std::sync::atomic::AtomicBool::new(false);
        let start = Barrier::new(ENCODERS + 1);
        let pack =
            |slot: NativeSlot| (u64::from(slot.generation) << HIGH_HALF) | u64::from(slot.rank);
        std::thread::scope(|scope| {
            for _ in 0..ENCODERS {
                scope.spawn(|| {
                    start.wait();
                    while !stop.load(Ordering::Acquire) {
                        let guard = epochs.open(BatchKind::Frame);
                        for (index, named) in live.iter().enumerate() {
                            let packed = named.load(Ordering::Acquire);
                            if packed == POISON {
                                continue;
                            }
                            let slot = NativeSlot {
                                rank: rank_of(index),
                                generation: generation_of(packed),
                                device: table.device().tag(),
                            };
                            if let Ok(rank) = table.resolve(&guard, slot) {
                                // The object stays for the life of the guard.
                                assert_eq!(storage[rank].load(Ordering::Acquire), packed);
                                std::hint::spin_loop();
                                assert_eq!(storage[rank].load(Ordering::Acquire), packed);
                            }
                        }
                        drop(guard);
                    }
                });
            }
            // The creator, retirer and service point.
            let timelines = QueueTimelines::new(1);
            let values = TestValues::new(&timelines);
            let mut held: Vec<NativeSlot> = Vec::new();
            let mut retired: Vec<NativeSlot> = Vec::new();
            let _stop = RaiseOnDrop(&stop);
            start.wait();
            for round in 0..ROUNDS {
                if let Ok(reservation) = table.reserve(None) {
                    let rank = reservation.rank();
                    let generation = generation_of(table.slots[rank].state.load(Ordering::Relaxed));
                    let packed = (u64::from(generation) << HIGH_HALF) | rank as u64;
                    storage[rank].store(packed, Ordering::Release);
                    let slot = reservation.publish(false);
                    assert_eq!(pack(slot), packed);
                    live[rank].store(packed, Ordering::Release);
                    held.push(slot);
                }
                if round % 3 == 0 && !held.is_empty() {
                    let slot = held.remove(round % held.len());
                    live[slot.rank()].store(POISON, Ordering::Release);
                    table.retire(slot).must();
                    retired.push(slot);
                }
                values.finish_all();
                epochs.service(&values).must();
                retired.retain(|&slot| {
                    let freed = table.release(slot, ALWAYS, &mut |rank| {
                        storage[rank].store(POISON, Ordering::Release);
                    });
                    freed != Ok(ReleaseStep::Freed)
                });
            }
        });
    }
}
