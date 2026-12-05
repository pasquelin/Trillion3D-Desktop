//! The table of the native objects: their slots, of a capacity and of ranks fixed at the opening,
//! never grown nor moved, their memory made by chunks (`docs/design/gpu.md` §3.12; invariants 1, 5
//! and 7 of §10; P11, P27 and P28 of the audit; amendment 20 line 9 (b)).
//!
//! The slots are made by chunks of `gpu.objects.table_chunk_slots`: the directory of the chunks,
//! one pointer each, and the first chunk at the opening, its slots on the free stack. A creation
//! that finds the free stack empty takes a whole chunk, off the image, by one atomic update
//! bounded at the chunks of the directory (each taker its own index, never two on one; the
//! update given up when the free stack is no longer empty), makes it, publishes it
//! (`OnceLock::set`, never contended: the index is its own), chains its slots but one on the free
//! stack and takes that one: no thread waits for another. A creation that finds every chunk taken
//! reads the free stack again and takes from it if it is no longer empty. The one refusal while a
//! slot is left (`gpu.table_full`): every chunk taken, the free stack empty when read again, and
//! chunks taken by other creations not chained yet, at most one by each other creation under way:
//! at most (creations at once − 1) chunks of free slots.
//! A rank exists once its chunk is published; the encoding reads a slot by one multiplication,
//! no division, two indexed reads and one `OnceLock::get`, one atomic read, without a lock, a wait
//! or an allocation. The closing lets go of the chunks made.
//!
//! The caller never holds a native object: it holds a [`NativeSlot`] (rank, generation, device
//! tag). Each slot of the table has, in one word, its generation and its status (vacant,
//! reserved, live, retiring, being released, between the two steps of its release, exhausted); the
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
//! - A release is accepted only once `K ≥ r` and no object names this one. An object that has a
//!   case in a binding table, or that is in the residency set, is released in two steps: the
//!   caller makes the first (writes the empty descriptor of the case, or takes the allocation out
//!   of the residency set) and notes the point after which it holds; the object goes only once
//!   that point is reached ([`NativeTable::release`]). Only then does its storage give the object
//!   back, its generation move, and the slot go back on the stack.
//!
//! **What a slot holds, without any `unsafe`** (invariant 5): an
//! `ArcSwapOption` of `arc-swap`, beside the words. The creation stores the object, then
//! publishes the slot; the encoding reads it ([`NativeTable::read`]) through a [`NativeRead`]
//! that borrows the batch's guard, is neither `Clone` nor `Send`, never gives an `Arc` and so
//! dies before its epoch closes; the accepted release takes it out (`swap(None)`), at the
//! service point, where its last count falls.
//!
//! **The rules of use of `arc-swap` on the path of the encoding** (invariant 5, (a) to (c)):
//! a thread's first read makes its node, by one allocation: [`prime_this_thread`] makes it, off
//! the image, on every worker; a read is held for one native call only, never more than
//! [`ARC_SWAP_FAST_SLOTS`] at a time on one thread, past which `arc-swap` would touch the
//! object's shared count; no `load_full`, no `Arc` kept.

use core::marker::PhantomData;
use core::num::NonZeroUsize;
use core::ops::Deref;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use arc_swap::{ArcSwapOption, Guard};

use crate::BridgeError;
use crate::device::{DeviceId, DeviceTag};
use crate::epoch::{EpochGuard, Epochs};

/// Fixed (standard): the reads a thread may hold at once without touching the shared count of
/// the objects read: `DEBT_SLOT_CNT` of `arc-swap` 1.9.5 (`src/debt/fast.rs`, read), not readable
/// at run time. Past it, a read adds to the object's count, a write shared between the cores;
/// `encode_never_touches_the_shared_count` checks the value at every change of version.
#[cfg(test)]
const ARC_SWAP_FAST_SLOTS: usize = 8;

/// Makes, on the calling thread, what its first use would make on the path of an image: the
/// node `arc-swap` gives each thread at its first read, by one allocation (`LocalNode::with`,
/// `src/debt/list.rs` of `arc-swap` 1.9.5); and the first page of the thread's pool of objects
/// to release later, which the system allocates at the first object put in it (the boundary
/// opens a pool around each call that gives such an object). Called once on every worker of
/// frame and of service, off the image, before the thread encodes (invariant 5 (a)); a thread
/// that ends gives its node to the next one.
pub fn prime_this_thread() {
    static PRIMER: ArcSwapOption<()> = ArcSwapOption::const_empty();
    drop(PRIMER.load());
    crate::autorelease::prime_page();
}

/// Fixed (format): the bits of the slot word under the generation: the status, then the mark of
/// an object released in two steps.
const STATUS_MASK: u64 = 0b111;

/// Fixed (format): the bit of the slot word that says the object is released in two steps: it has
/// a case in a binding table, or it is in the residency set.
const TWO_STEPS_BIT: u64 = 0b1000;

/// Fixed (format): the bit of the slot word that says the object may be named by a batch (P180):
/// at its publication, or once the service point made it resident and committed the residency
/// set (a resource of its own allocation). Read with the word the encoding reads already.
const READY_BIT: u64 = 0b1_0000;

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
    /// Its object is released in two steps, and the first is to be made.
    FirstStepPending,
    /// The first step is made; the object goes once the noted point is reached.
    FirstStepDone,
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
    Status::FirstStepPending,
    Status::FirstStepDone,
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

/// The word of a slot: its generation, its status and its mark of two steps.
#[inline]
fn word(generation: u32, status: Status, two_steps: bool) -> u64 {
    (u64::from(generation) << HIGH_HALF) | status as u64 | if two_steps { TWO_STEPS_BIT } else { 0 }
}

#[inline]
fn generation_of(word: u64) -> u32 {
    // The generation is the high half: the shift leaves 32 bits.
    (word >> HIGH_HALF) as u32
}

#[inline]
fn two_steps(word: u64) -> bool {
    word & TWO_STEPS_BIT != 0
}

/// Whether `word` is the word of a live object of `generation`: refused as stale if of another
/// generation, as not live if not published or retiring.
#[inline]
fn check_live(word: u64, generation: u32) -> Result<(), BridgeError> {
    if generation_of(word) != generation {
        return Err(BridgeError::StaleHandle);
    }
    if Status::of(word) != Status::Live {
        return Err(BridgeError::NotLive);
    }
    Ok(())
}

/// One word of two halves of 32 bits, `high` in the high half: the word of the free stack (a tag
/// that changes at every change of the top, so that a rank taken and given back between a read
/// and a swap fails the swap, and the rank on top), a packed slot (its generation and its rank),
/// a link of a chain of readback slots (its ring and its slot).
#[inline]
pub(crate) fn two_halves(high: u32, low: u32) -> u64 {
    (u64::from(high) << HIGH_HALF) | u64::from(low)
}

/// The two halves of a word made by [`two_halves`]: the high, then the low.
#[inline]
pub(crate) fn halves_of(word: u64) -> (u32, u32) {
    // Two halves of 32 bits each.
    ((word >> HIGH_HALF) as u32, word as u32)
}

/// The rank of `index`, which the capacity keeps below [`NO_RANK`]; [`NO_RANK`], past every
/// table, for an index past what a rank counts.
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

    /// The tag of the device of the slot.
    #[inline]
    pub(crate) fn device(self) -> DeviceTag {
        self.device
    }

    /// The rank and the generation in one word, the generation in the high half.
    #[inline]
    pub(crate) fn packed(self) -> u64 {
        two_halves(self.generation, self.rank)
    }
}

/// Where a view whose case waits for residency stands, at the service point (P180).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewWait {
    /// Live, and its resource resident: its case is written.
    Ready,
    /// Not yet published, or its resource not yet resident: it waits for the next service point.
    NotYet,
    /// Retired or given back: its case is left as it is.
    Gone,
}

/// One slot: its metadata, and the object it holds.
#[derive(Debug)]
struct Slot<T> {
    /// Generation, status, mark of two steps.
    state: AtomicU64,
    /// The epoch its retirement noted, or [`NOT_NOTED`].
    retired_at: AtomicU64,
    /// The point noted once the first step of its release is made.
    step_point: AtomicU64,
    /// The objects that name this one.
    dependants: AtomicU32,
    /// The rank of the slot this object names, or [`NO_RANK`].
    holds: AtomicU32,
    /// The next free slot under this one on the stack.
    next_free: AtomicU32,
    /// The next slot under this one on the stack of the slots published since the last service
    /// point.
    pending_next: AtomicU32,
    /// The object it holds.
    object: ArcSwapOption<T>,
}

impl<T> Slot<T> {
    /// A slot never taken, `next_free` under it on the free stack.
    fn vacant(next_free: u32) -> Self {
        Self {
            state: AtomicU64::new(word(0, Status::Vacant, false)),
            retired_at: AtomicU64::new(NOT_NOTED),
            step_point: AtomicU64::new(0),
            dependants: AtomicU32::new(0),
            holds: AtomicU32::new(NO_RANK),
            next_free: AtomicU32::new(next_free),
            pending_next: AtomicU32::new(NO_RANK),
            object: ArcSwapOption::empty(),
        }
    }
}

/// How a rank finds its chunk and its place in it, without a division on the path of an image:
/// `rank / slots` is `⌊rank × ⌈2^64 / slots⌉ / 2^64⌋` for every rank of 32 bits, [`NO_RANK`]
/// included, and every count of slots from 1 to 2^32 inclusive (Lemire, Kaser and Kurz, « Faster remainder
/// by direct computation », 2019, theorem 1, with F = 64 and N = 32:
/// `⌈2^64 / slots⌉ × slots − 2^64 < slots ≤ 2^32`); the place in the chunk is the rank less the
/// first rank of its chunk. A table's chunks hold at most its capacity, below [`NO_RANK`].
#[derive(Debug, Clone, Copy)]
struct ChunkSplit {
    /// The slots of a chunk.
    slots: usize,
    /// `⌈2^64 / slots⌉`, made once at the opening; 2^64 itself for chunks of one slot.
    inverse: u128,
}

impl ChunkSplit {
    /// The split for chunks of `slots` slots, from 1 to 2^32 inclusive (the range of the
    /// theorem; a table's chunks hold at most its capacity, below [`NO_RANK`]).
    fn new(slots: usize) -> Self {
        Self {
            slots,
            inverse: (1_u128 << u64::BITS).div_ceil(slots as u128),
        }
    }

    /// The chunk of `rank` and its place in it: one multiplication of 64 bits by 65, one
    /// multiplication and one subtraction.
    #[inline]
    fn split(self, rank: u32) -> (usize, usize) {
        let chunk = ((u128::from(rank) * self.inverse) >> u64::BITS) as usize;
        (chunk, rank as usize - chunk * self.slots)
    }
}

/// The place of a chunk of slots in the directory of a table: empty until the chunk is made.
type ChunkPlace<T> = OnceLock<Box<[Slot<T>]>>;

/// What a creation that found the free stack empty got from [`NativeTable::make_chunk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Making {
    /// A chunk taken, made and chained: its first rank, the caller's.
    Made(u32),
    /// A chunk is left, but the free stack is no longer empty: take from it.
    StackRefilled,
    /// Every chunk is taken.
    NoneLeft,
}

/// The table of the native objects of one device: the metadata of each slot, and the object it
/// holds, by chunks.
#[derive(Debug)]
pub(crate) struct NativeTable<T> {
    epochs: Arc<Epochs>,
    device: DeviceId,
    /// The slots it may hold: fixed at the opening, never grown.
    capacity: usize,
    /// The slots of a chunk, and how a rank finds its chunk; the last chunk holds what is left of
    /// the capacity.
    split: ChunkSplit,
    /// The directory of the chunks, one place each, made at the opening; a chunk once made, never
    /// moved nor let go before the table.
    chunks: Box<[ChunkPlace<T>]>,
    /// The chunks taken by a making: their index given once each.
    chunks_taken: AtomicUsize,
    /// The top of the stack of the slots published since the service point last took them,
    /// linked by `Slot::pending_next`, or [`NO_RANK`].
    pending: AtomicU32,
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
    /// The point noted after the first step of a release in two steps is not reached.
    StepPoint,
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
pub(crate) enum ReleaseStep {
    /// The object was given back and the slot is free.
    Freed,
    /// The object is released in two steps: the caller makes the first, then calls
    /// [`NativeTable::first_step_done`]; the object goes at a later release.
    FirstStep,
}

impl<T> NativeTable<T> {
    /// A table of `capacity` slots for the device of `epochs` (`gpu.objects.*`), all free, made
    /// by chunks of `chunk_slots` (`gpu.objects.table_chunk_slots`; one chunk for the whole table
    /// when it is the larger): its directory and its first chunk at the opening, the next ones by
    /// the creations that need them. Refused if empty or past what a rank can count.
    pub(crate) fn new(
        epochs: Arc<Epochs>,
        capacity: usize,
        chunk_slots: NonZeroUsize,
    ) -> Result<Self, BridgeError> {
        if capacity == 0 || rank_of(capacity) == NO_RANK {
            return Err(BridgeError::InvalidDescription);
        }
        let chunk_slots = chunk_slots.get().min(capacity);
        let table = Self {
            device: epochs.device(),
            epochs,
            capacity,
            split: ChunkSplit::new(chunk_slots),
            chunks: (0..capacity.div_ceil(chunk_slots))
                .map(|_| OnceLock::new())
                .collect(),
            chunks_taken: AtomicUsize::new(0),
            pending: AtomicU32::new(NO_RANK),
            free: AtomicU64::new(two_halves(0, NO_RANK)),
            exhausted: AtomicU64::new(0),
        };
        // The first chunk, its first rank given back to the stack: the table opens with every
        // slot of its first chunk free.
        if let Making::Made(first) = table.make_chunk() {
            table.push(first);
        }
        Ok(table)
    }

    /// Takes the next chunk, if one is left and the free stack is still empty, read again just
    /// before each try of the update (`try_update` on the chunks taken: each taker its own index,
    /// never two on one), makes it, publishes it, chains every rank of it but the first on the free
    /// stack in one compare-and-swap, and gives that first rank, which keeps no link. Off the
    /// image: one allocation, of a chunk. No thread waits for another.
    fn make_chunk(&self) -> Making {
        let count = self.chunks.len();
        // Tests only: where a test stops this thread to order a race; nothing in the delivered
        // code.
        #[cfg(test)]
        tests::before_taking();
        let taking = self
            .chunks_taken
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |taken| {
                let stack_empty = halves_of(self.free.load(Ordering::Relaxed)).1 == NO_RANK;
                (taken < count && stack_empty).then_some(taken + 1)
            });
        let index = match taking {
            Ok(index) => index,
            Err(taken) if taken < count => return Making::StackRefilled,
            Err(_) => return Making::NoneLeft,
        };
        let first = index * self.split.slots;
        let length = self.split.slots.min(self.capacity - first);
        let last = first + length - 1;
        let chunk: Box<[Slot<T>]> = (first..=last)
            .map(|rank| {
                Slot::vacant(if rank > first && rank < last {
                    rank_of(rank + 1)
                } else {
                    NO_RANK
                })
            })
            .collect();
        // The index is this caller's alone: the place is empty, `set` never fails. It publishes
        // the chunk with `Release`, before any rank of it is pushed.
        if self.chunks[index].set(chunk).is_err() {
            unreachable!("a chunk index is given once");
        }
        if length > 1 {
            self.push_chain(rank_of(first + 1), rank_of(last));
        }
        Making::Made(rank_of(first))
    }

    /// The slot of rank `rank`, once its chunk is made: the chunk and the place in it by a
    /// multiplication ([`ChunkSplit::split`], no division), two indexed reads and one atomic
    /// read; none past the table, whose last chunk holds only the slots left of its capacity.
    #[inline]
    fn slot(&self, rank: u32) -> Option<&Slot<T>> {
        let (chunk, within) = self.split.split(rank);
        self.chunks.get(chunk)?.get()?.get(within)
    }

    /// The slot of rank `rank`, a rank this table gave: on the free stack, reserved, published or
    /// named by a slot it gave, so of a chunk made.
    #[inline]
    fn at(&self, rank: u32) -> &Slot<T> {
        match self.slot(rank) {
            Some(slot) => slot,
            None => unreachable!("a rank the table gave is in a chunk made"),
        }
    }

    /// The device of the table.
    #[inline]
    pub(crate) fn device(&self) -> DeviceId {
        self.device
    }

    /// `R`, the retire counter of the table's epochs.
    #[inline]
    pub(crate) fn retirements(&self) -> u64 {
        self.epochs.retirements()
    }

    /// The number of slots.
    pub(crate) fn capacity(&self) -> usize {
        self.capacity
    }

    /// The chunks made, for the tests.
    #[cfg(test)]
    pub(crate) fn chunks_made(&self) -> usize {
        self.chunks
            .iter()
            .filter(|chunk| chunk.get().is_some())
            .count()
    }

    /// Keeps every object of the table until the end of the process: a count of each is taken
    /// and never given back. Gives how many of them `counts` says hold something of their own (a
    /// native object), the others kept but not counted. For the destruction of a device while the
    /// GPU works (P4); never on the path of an image.
    pub(crate) fn keep_all(&self, counts: impl Fn(&T) -> bool) -> usize {
        let mut kept = 0;
        let made = self.chunks.iter().filter_map(OnceLock::get);
        for slot in made.flat_map(|chunk| chunk.iter()) {
            if let Some(object) = slot.object.load_full() {
                if counts(&object) {
                    kept += 1;
                }
                let _kept: *const T = Arc::into_raw(object);
            }
        }
        kept
    }

    /// The slots whose generations are spent, never taken again.
    pub(crate) fn exhausted(&self) -> u64 {
        self.exhausted.load(Ordering::Relaxed)
    }

    /// Takes a free slot for a creation. When the object to create names another (a resource
    /// placed in a heap, a view of a resource), `holds` is that object: it is held from now on,
    /// so that it cannot be given back while the creation reads it, and refused if it is not
    /// live (P11, P13). Refused (`gpu.table_full`) when every chunk is taken and the free stack,
    /// read again after, is empty: every slot is taken, or chunks taken by other creations are not
    /// chained yet, which no creation waits for, at most one by each: at most (creations at once −
    /// 1) chunks of free slots (the one refusal while a slot is left, see the module).
    pub(crate) fn reserve(
        &self,
        holds: Option<NativeSlot>,
    ) -> Result<Reservation<'_, T>, BridgeError> {
        let held = holds.map(|slot| self.hold(slot)).transpose()?;
        let Some(rank) = self.pop() else {
            if let Some(held) = held {
                self.let_go(held);
            }
            return Err(BridgeError::TableFull);
        };
        // The slot is this caller's alone until it is published: `Relaxed`.
        let slot = self.at(rank);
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
        if let Err(refusal) = check_live(target.state.load(Ordering::SeqCst), slot.generation) {
            self.let_go(slot.rank);
            return Err(refusal);
        }
        Ok(slot.rank)
    }

    /// Counts one dependant less on the slot of rank `rank`. `Release`: what the dependant did
    /// with the object it named happens before a release that reads the count.
    fn let_go(&self, rank: u32) {
        self.at(rank).dependants.fetch_sub(1, Ordering::Release);
    }

    /// The metadata of `slot`, once its device is this table's.
    #[inline]
    fn slot_of(&self, slot: NativeSlot) -> Result<&Slot<T>, BridgeError> {
        if slot.device != self.device.tag() {
            return Err(BridgeError::WrongDevice);
        }
        self.slot(slot.rank).ok_or(BridgeError::StaleHandle)
    }

    /// Resolves a slot named by a batch, in the batch's open guard (P68): of this device, of
    /// the live generation, live. Gives the rank of its storage. The guard is opened before the
    /// read of the word, which the proof of the epochs asks.
    ///
    /// Cost: two comparisons of devices, one atomic read, two comparisons.
    #[inline]
    pub(crate) fn resolve(
        &self,
        guard: &EpochGuard,
        slot: NativeSlot,
    ) -> Result<usize, BridgeError> {
        self.resolve_word(guard, slot).map(|_| slot.rank())
    }

    /// [`NativeTable::resolve`], with the slot found and its word read.
    #[inline]
    fn resolve_word(
        &self,
        guard: &EpochGuard,
        slot: NativeSlot,
    ) -> Result<(&Slot<T>, u64), BridgeError> {
        if guard.device() != self.device {
            return Err(BridgeError::WrongDevice);
        }
        let target = self.slot_of(slot)?;
        let word = target.state.load(Ordering::SeqCst);
        check_live(word, slot.generation)?;
        Ok((target, word))
    }

    /// The slot of this table packed by [`NativeSlot::packed`], if its rank is inside the table.
    pub(crate) fn slot_of_packed(&self, packed: u64) -> Option<NativeSlot> {
        let (generation, rank) = halves_of(packed);
        self.slot(rank).map(|_| NativeSlot {
            rank,
            generation,
            device: self.device.tag(),
        })
    }

    /// Where the view packed in `view` stands for the write of its case (P180): of its
    /// generation, reserved (not yet published) or live; and the resource it names, resident.
    /// Two atomic reads, three for a live view; `SeqCst` on the word, which orders after the
    /// `Release` of the publication (and so of the slot it names) and of `mark_ready`.
    pub(crate) fn view_wait(&self, view: u64) -> ViewWait {
        let (generation, rank) = halves_of(view);
        let Some(slot) = self.slot(rank) else {
            return ViewWait::Gone;
        };
        let word = slot.state.load(Ordering::SeqCst);
        if generation_of(word) != generation {
            return ViewWait::Gone;
        }
        match Status::of(word) {
            Status::Reserved => ViewWait::NotYet,
            Status::Live => {
                let resource = slot.holds.load(Ordering::Relaxed);
                let resident = self
                    .slot(resource)
                    .is_some_and(|named| named.state.load(Ordering::SeqCst) & READY_BIT != 0);
                if resident {
                    ViewWait::Ready
                } else {
                    ViewWait::NotYet
                }
            }
            _ => ViewWait::Gone,
        }
    }

    /// Whether the object of `slot` may be named by a batch (F11 `is_ready`, P180): live, of its
    /// generation, and resident. One atomic read.
    pub(crate) fn is_ready(&self, slot: NativeSlot) -> Result<bool, BridgeError> {
        let word = self.slot_of(slot)?.state.load(Ordering::Acquire);
        check_live(word, slot.generation)?;
        Ok(word & READY_BIT != 0)
    }

    /// Reads the object of `slot` for one native call of a batch, in the batch's open guard:
    /// resolved as [`NativeTable::resolve`] does, then read from its slot by one `load()` of
    /// `arc-swap`, which, in the common case, borrows the object without touching its shared
    /// count. The read borrows the guard: it dies before the guard closes.
    #[inline]
    pub(crate) fn read<'g>(
        &self,
        guard: &'g EpochGuard,
        slot: NativeSlot,
    ) -> Result<NativeRead<'g, T>, BridgeError> {
        // The word is read `SeqCst`, which orders after the `Release` of `mark_ready`, after the
        // commit of the residency set that holds the object (P180): no read of more.
        let (target, word) = self.resolve_word(guard, slot)?;
        if word & READY_BIT == 0 {
            return Err(BridgeError::NotResidentYet);
        }
        let read = target.object.load();
        // A live slot holds its object: it is stored before the publication and taken out only
        // by an accepted release, after the slot stopped being live.
        if read.is_none() {
            return Err(BridgeError::NotLive);
        }
        Ok(NativeRead {
            read,
            _guard: PhantomData,
        })
    }

    /// The object of the slot of rank `rank`, for the service point alone, which is the one
    /// caller that takes objects out: a read held for the time of `act`; none past the table.
    pub(crate) fn with_object<R>(&self, rank: usize, act: impl FnOnce(Option<&T>) -> R) -> R {
        match self.slot(rank_of(rank)) {
            Some(slot) => act(slot.object.load().as_deref()),
            None => act(None),
        }
    }

    /// Takes the stack of the slots published since the last call, for the service point.
    /// `Acquire` on the swap: it pairs with the `Release` of the publication that pushed each
    /// rank, whose link is then seen.
    pub(crate) fn take_published(&self) -> Published {
        Published(self.pending.swap(NO_RANK, Ordering::Acquire))
    }

    /// Walks a stack taken by [`NativeTable::take_published`]: `act` receives each rank once.
    /// The links stay as they are until a slot of the stack is published again, which needs its
    /// release, which only the service point that walks makes.
    pub(crate) fn walk(&self, published: Published, act: &mut dyn FnMut(usize)) {
        let mut rank = published.0;
        while rank != NO_RANK {
            let next = self.at(rank).pending_next.load(Ordering::Relaxed);
            act(rank as usize);
            rank = next;
        }
    }

    /// Says the object of the slot of rank `rank` may be named by a batch: the service point made
    /// it resident and committed the residency set (P180). One `fetch_or` of the bit on the word;
    /// `Release`: pairs with the read of the word. A slot retired keeps the bit until its release
    /// writes its next word (once no view names it), and no batch names a retired slot.
    pub(crate) fn mark_ready(&self, rank: usize) {
        if let Some(slot) = self.slot(rank_of(rank)) {
            slot.state.fetch_or(READY_BIT, Ordering::Release);
        }
    }

    /// Pushes `rank` on the stack of the published slots. `Release`: the link and the object
    /// are seen by the service point that takes the stack.
    fn push_published(&self, rank: u32) {
        let mut top = self.pending.load(Ordering::Relaxed);
        loop {
            self.at(rank).pending_next.store(top, Ordering::Relaxed);
            match self.pending.compare_exchange_weak(
                top,
                rank,
                Ordering::Release,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(now) => top = now,
            }
        }
    }

    /// Retires the object of `slot`, from any thread (P28): marks it, adds one to `R`, then
    /// notes the epoch, in that order. A slot of another device, stale, or already retiring is
    /// refused, and nothing is marked.
    pub(crate) fn retire(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        self.retire_mark(slot)?;
        self.epochs.count_retirement();
        self.retire_note(slot);
        Ok(())
    }

    /// The first step of a retirement: the mark.
    pub(crate) fn retire_mark(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        let target = self.slot_of(slot)?;
        let mut live = target.state.load(Ordering::SeqCst);
        if generation_of(live) != slot.generation {
            return Err(BridgeError::StaleHandle);
        }
        if Status::of(live) != Status::Live {
            return Err(match Status::of(live) {
                Status::Vacant | Status::Reserved | Status::Exhausted => BridgeError::StaleHandle,
                _ => BridgeError::AlreadyRetiring,
            });
        }
        loop {
            // The ready bit stays: a view still names the object, and its case waits for it.
            let marked =
                word(slot.generation, Status::Retiring, two_steps(live)) | (live & READY_BIT);
            match target
                .state
                .compare_exchange(live, marked, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return Ok(()),
                // The service point raised the ready bit meanwhile: the word is still live.
                Err(now) if now == live | READY_BIT => live = now,
                // Only a retirement moves a live word otherwise: another one came first.
                Err(_) => return Err(BridgeError::AlreadyRetiring),
            }
        }
    }

    /// The third step of a retirement: reads `E` and notes it as `r`. `Release` on the note: it
    /// publishes one value, read with `Acquire` by the release; the proof rests on the reading
    /// of `E`, which is sequentially consistent.
    pub(crate) fn retire_note(&self, slot: NativeSlot) {
        let epoch = self.epochs.current();
        self.at(slot.rank)
            .retired_at
            .store(epoch, Ordering::Release);
    }

    /// Tries to give back the object of `slot`, at the service point (P27). Accepted only once
    /// the epoch noted at its retirement is closed and the GPU reached its snapshot (`K ≥ r`),
    /// and once no object names it. Then `give_back` is called with the rank, and gives the
    /// object back from its storage; the slot's generation moves, the object it named is let
    /// go, and the slot goes back on the stack. The object is taken out of its slot and given
    /// to `give_back`, at the service point: its last count falls there, never on a worker.
    ///
    /// An object released in two steps: the first accepted call answers
    /// [`ReleaseStep::FirstStep`]; once the caller made the first step and
    /// [`NativeTable::first_step_done`] has noted its point, a later call asks `point_reached`
    /// whether that point is reached, and only then gives the object back.
    pub(crate) fn release(
        &self,
        slot: NativeSlot,
        point_reached: &dyn Fn(u64) -> bool,
        give_back: &mut dyn FnMut(usize, Option<Arc<T>>),
    ) -> Result<ReleaseStep, ReleaseRefusal> {
        let target = self.slot_of(slot).map_err(ReleaseRefusal::Refused)?;
        let before = target.state.load(Ordering::SeqCst);
        if generation_of(before) != slot.generation {
            return Err(ReleaseRefusal::Refused(BridgeError::StaleHandle));
        }
        match Status::of(before) {
            Status::Retiring | Status::FirstStepPending | Status::FirstStepDone => {}
            Status::Releasing => return Err(ReleaseRefusal::NotYet(NotYet::Busy)),
            _ => return Err(ReleaseRefusal::Refused(BridgeError::NotLive)),
        }
        let retired_at = target.retired_at.load(Ordering::Acquire);
        if retired_at == NOT_NOTED || self.epochs.reached() < retired_at {
            return Err(ReleaseRefusal::NotYet(NotYet::Epoch));
        }
        let in_two = two_steps(before);
        let releasing = word(slot.generation, Status::Releasing, in_two);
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
        if in_two {
            match Status::of(before) {
                Status::FirstStepDone => {
                    if !point_reached(target.step_point.load(Ordering::Acquire)) {
                        target.state.store(before, Ordering::SeqCst);
                        return Err(ReleaseRefusal::NotYet(NotYet::StepPoint));
                    }
                }
                _ => {
                    target.state.store(
                        word(slot.generation, Status::FirstStepPending, in_two),
                        Ordering::SeqCst,
                    );
                    return Ok(ReleaseStep::FirstStep);
                }
            }
        }
        give_back(slot.rank(), target.object.swap(None));
        self.free_slot(slot);
        Ok(ReleaseStep::Freed)
    }

    /// Gives back the slot of an object no batch ever named and nothing names (`docs/design/gpu.md`
    /// amendment 21 line 1): the anchor of a heap made and never made resident, which never had
    /// its placer. Live, of this device and of its generation, never retired, with no dependant:
    /// its generation moves and it goes back on the stack, as an accepted release does, without
    /// an epoch, since no batch can have named it. A reader that loaded its object before keeps
    /// its own count, and reads a generation moved (`gpu.stale_handle`). Refused, nothing changed:
    /// another device (`gpu.wrong_device`), stale (`gpu.stale_handle`), not live
    /// (`gpu.use_after_destroy`), retiring or being released (`gpu.already_retiring`), named by
    /// another object (`gpu.usage_mismatch`). For [`crate::BridgeDevice::give_back_new_heap`]
    /// alone; off the image.
    pub(crate) fn give_never_named(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        let target = self.slot_of(slot)?;
        let live = target.state.load(Ordering::SeqCst);
        check_live(live, slot.generation)?;
        // The slot held for the release, as `release` holds it: a retirement meanwhile fails its
        // own compare-and-swap.
        let releasing = word(slot.generation, Status::Releasing, two_steps(live));
        if target
            .state
            .compare_exchange(live, releasing, Ordering::SeqCst, Ordering::Relaxed)
            .is_err()
        {
            return Err(BridgeError::AlreadyRetiring);
        }
        if target.dependants.load(Ordering::SeqCst) != 0 {
            target.state.store(live, Ordering::SeqCst);
            return Err(BridgeError::UsageMismatch);
        }
        drop(target.object.swap(None));
        self.free_slot(slot);
        Ok(())
    }

    /// Notes that the first step of the release of `slot` is made, and the point after which its
    /// object may go. Refused unless the slot waits for it.
    pub(crate) fn first_step_done(&self, slot: NativeSlot, point: u64) -> Result<(), BridgeError> {
        let target = self.slot_of(slot)?;
        let pending = word(slot.generation, Status::FirstStepPending, true);
        // `Release` on the point: published before the status that a release reads first.
        target.step_point.store(point, Ordering::Release);
        target
            .state
            .compare_exchange(
                pending,
                word(slot.generation, Status::FirstStepDone, true),
                Ordering::SeqCst,
                Ordering::Relaxed,
            )
            .map(|_| ())
            .map_err(|_| BridgeError::NotLive)
    }

    /// Frees the slot of a released object: lets go of the object it named, moves its
    /// generation, and puts it back on the stack, unless its generations are spent.
    fn free_slot(&self, slot: NativeSlot) {
        let target = self.at(slot.rank);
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

    /// Takes the top of the free stack; the stack empty, the first rank of the next chunk, made
    /// here ([`NativeTable::make_chunk`]). Every chunk taken, it reads the stack again and takes
    /// from it if another creation chained a chunk since; none only if it is still empty: every
    /// chunk is then made and chained, or still being made by other creations, at most one by
    /// each, so at most (creations at once − 1) chunks of free slots are left.
    ///
    /// `Acquire` on the reading and the swap: they pair with the `Release` of the swap that put
    /// the rank on the stack, so that its link to the next slot, written before, is seen, and so
    /// that its chunk, published before, is seen.
    fn pop(&self) -> Option<u32> {
        let mut top = self.free.load(Ordering::Acquire);
        loop {
            let (tag, rank) = halves_of(top);
            if rank == NO_RANK {
                match self.make_chunk() {
                    Making::Made(first) => return Some(first),
                    Making::StackRefilled => top = self.free.load(Ordering::Acquire),
                    Making::NoneLeft => {
                        top = self.free.load(Ordering::Acquire);
                        if halves_of(top).1 == NO_RANK {
                            return None;
                        }
                    }
                }
                continue;
            }
            let next = self.at(rank).next_free.load(Ordering::Relaxed);
            match self.free.compare_exchange_weak(
                top,
                two_halves(tag.wrapping_add(1), next),
                Ordering::Acquire,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(rank),
                Err(now) => top = now,
            }
        }
    }

    /// Puts `rank` on top of the free stack.
    fn push(&self, rank: u32) {
        self.push_chain(rank, rank);
    }

    /// Puts the chain of ranks from `head` to `tail`, linked by their `next_free`, on top of the
    /// free stack, in one compare-and-swap. `Release` on the swap: the links written before are
    /// seen by the next taker; `Relaxed` on the reading, which only builds the last link.
    fn push_chain(&self, head: u32, tail: u32) {
        let tail = self.at(tail);
        let mut top = self.free.load(Ordering::Relaxed);
        loop {
            let (tag, below) = halves_of(top);
            tail.next_free.store(below, Ordering::Relaxed);
            match self.free.compare_exchange_weak(
                top,
                two_halves(tag.wrapping_add(1), head),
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
pub(crate) struct Reservation<'t, T> {
    table: &'t NativeTable<T>,
    rank: u32,
    generation: u32,
    held: Option<u32>,
    published: bool,
}

impl<T> Reservation<'_, T> {
    /// The rank of the slot, for the tests.
    #[cfg(test)]
    pub(crate) fn rank(&self) -> usize {
        self.rank as usize
    }

    /// The slot this reservation publishes.
    pub(crate) fn slot(&self) -> NativeSlot {
        NativeSlot {
            rank: self.rank,
            generation: self.generation,
            device: self.table.device.tag(),
        }
    }

    /// Stores `object` in the slot and publishes it: from now on, a batch may name it.
    /// `two_steps`: the object is released in two steps (it has a case in a binding table, or it
    /// is in the residency set).
    /// `resident`: the object goes into the residency set at the next service point, which takes
    /// the published slots.
    ///
    /// The object is stored first, then the word is written with `Release`: the store happens
    /// before any reading of the word that sees the slot live (invariant 5).
    pub(crate) fn publish(mut self, object: Arc<T>, two_steps: bool, resident: bool) -> NativeSlot {
        let slot = self.table.at(self.rank);
        slot.object.store(Some(object));
        slot.holds
            .store(self.held.unwrap_or(NO_RANK), Ordering::Relaxed);
        // Ready at once unless it waits for the residency set (P180).
        let ready = if resident { 0 } else { READY_BIT };
        slot.state.store(
            word(self.generation, Status::Live, two_steps) | ready,
            Ordering::Release,
        );
        self.published = true;
        if resident {
            self.table.push_published(self.rank);
        }
        self.slot()
    }
}

impl<T> Drop for Reservation<'_, T> {
    fn drop(&mut self) {
        if self.published {
            return;
        }
        if let Some(held) = self.held {
            self.table.let_go(held);
        }
        let slot = self.table.at(self.rank);
        slot.state.store(
            word(self.generation, Status::Vacant, false),
            Ordering::Relaxed,
        );
        self.table.push(self.rank);
    }
}

/// The slots published since a service point, linked from the top of their stack.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Published(u32);

impl Published {
    /// Whether no slot was published.
    pub(crate) fn is_empty(self) -> bool {
        self.0 == NO_RANK
    }
}

/// A read of a native object for one native call of a batch: it borrows the batch's guard, so
/// it dies before the guard closes, and so before its epoch closes (invariant 5 (c)). It is
/// neither `Clone` nor `Send`, and never gives an `Arc`.
pub(crate) struct NativeRead<'g, T> {
    read: Guard<Option<Arc<T>>>,
    /// The guard it borrows, and a raw pointer that keeps it on its thread.
    _guard: PhantomData<(&'g EpochGuard, *const ())>,
}

impl<T> Deref for NativeRead<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        // Checked at the read: a live slot holds its object, and the read keeps it.
        match self.read.as_deref() {
            Some(object) => object,
            None => unreachable!("a read is made only of a slot that holds its object"),
        }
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
    use core::sync::atomic::AtomicU64;
    use std::sync::Barrier;

    const NEVER: &dyn Fn(u64) -> bool = &|_| false;
    const ALWAYS: &dyn Fn(u64) -> bool = &|_| true;

    /// The object of test: its identity, and whether its release gave it back.
    #[derive(Debug)]
    struct Probe {
        packed: u64,
        released: std::sync::atomic::AtomicBool,
    }

    type TestTable = NativeTable<Probe>;

    fn probe(packed: u64) -> Arc<Probe> {
        Arc::new(Probe {
            packed,
            released: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// The slots of a chunk of the tables of the tests: a few, so that the tests cross chunks.
    const CHUNK: NonZeroUsize = match NonZeroUsize::new(4) {
        Some(slots) => slots,
        None => NonZeroUsize::MIN,
    };

    fn table(capacity: usize) -> (Arc<Epochs>, TestTable) {
        let epochs = epochs(1, 8);
        let table = NativeTable::new(Arc::clone(&epochs), capacity, CHUNK).must();
        (epochs, table)
    }

    fn create(table: &TestTable) -> NativeSlot {
        table.reserve(None).must().publish(probe(0), false, false)
    }

    /// Services until `K` passes every epoch open now, the GPU done with everything.
    fn settle(epochs: &Epochs, values: &TestValues<'_>) {
        for _ in 0..3 {
            values.finish_all();
            epochs.service(values).must();
        }
    }

    fn release(table: &TestTable, slot: NativeSlot) -> Result<ReleaseStep, ReleaseRefusal> {
        table.release(slot, ALWAYS, &mut |_, _| {})
    }

    /// `kept_objects_count_only_what_holds_a_native_object`: every object is kept, only those the
    /// caller says hold something of their own are counted.
    #[test]
    fn kept_objects_count_only_what_holds_a_native_object() {
        let (_epochs, table) = table(3);
        let kept: Vec<_> = [1, 0, 1]
            .into_iter()
            .map(|packed| {
                table
                    .reserve(None)
                    .must()
                    .publish(probe(packed), false, false)
            })
            .collect();
        assert_eq!(table.keep_all(|probe| probe.packed != 0), 2);
        for slot in kept {
            let object = table.at(slot.rank).object.load_full().must();
            assert_eq!(
                Arc::strong_count(&object),
                3,
                "kept: the table's count, the kept one, this read's"
            );
        }
    }

    #[test]
    fn slots_are_taken_until_the_table_is_full_and_come_back_once_released() {
        let (epochs, table) = table(2);
        let timelines = QueueTimelines::new(1, 0);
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
        let timelines = QueueTimelines::new(1, 0);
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

    /// The table's part of `wrong_device_is_refused` (the device's test): a slot of one device
    /// is refused by the table of another, and so is a guard of another device.
    #[test]
    fn the_table_refuses_slots_and_guards_of_another_device() {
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
        let timelines = QueueTimelines::new(1, 0);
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

    /// The table's part of `heap_kept_while_resource_placed` (the device's test): a heap named by
    /// a resource placed in it is not given back while the resource lives, and a resource cannot
    /// be placed in a heap that retires.
    #[test]
    fn a_heap_anchor_is_held_by_what_is_placed_in_it() {
        let (epochs, table) = table(3);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        let heap = create(&table);
        let placed = table
            .reserve(Some(heap))
            .must()
            .publish(probe(1), false, false);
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
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        let resource = create(&table);
        let view = table
            .reserve(Some(resource))
            .must()
            .publish(probe(1), true, false);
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
        assert_eq!(release(&table, view), Ok(ReleaseStep::FirstStep));
        table.first_step_done(view, 0).must();
        assert_eq!(release(&table, view), Ok(ReleaseStep::Freed));
        assert_eq!(release(&table, resource), Ok(ReleaseStep::Freed));
    }

    /// A resource made ready, then retired while a view made meanwhile names it, stays ready for
    /// that view: its case is written at the next service point, never left neutral (P180).
    #[test]
    fn a_retired_resource_stays_ready_for_its_view() {
        let (_epochs, table) = table(2);
        let resource = table.reserve(None).must().publish(probe(0), true, true);
        let view = table.reserve(Some(resource)).must();
        let packed = view.slot().packed();
        table.walk(table.take_published(), &mut |rank| table.mark_ready(rank));
        // The view not yet published: it waits.
        assert_eq!(table.view_wait(packed), ViewWait::NotYet);
        table.retire(resource).must();
        let view = view.publish(probe(1), true, false);
        assert_eq!(table.view_wait(view.packed()), ViewWait::Ready);
    }

    /// `null_descriptor_before_destroy`: an object with a case is given back only after its
    /// empty descriptor is written and the point noted after that write is reached; the object
    /// is never given back before.
    #[test]
    fn null_descriptor_before_destroy() {
        let (epochs, table) = table(1);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        let view = table.reserve(None).must().publish(probe(1), true, false);
        table.retire(view).must();
        settle(&epochs, &values);
        let given = std::cell::Cell::new(0);
        let mut give = |_: usize, object: Option<Arc<Probe>>| {
            assert!(object.is_some());
            given.set(given.get() + 1);
        };
        assert_eq!(
            table.release(view, ALWAYS, &mut give),
            Ok(ReleaseStep::FirstStep)
        );
        // The null is not written yet: the same answer again, nothing given back.
        assert_eq!(
            table.release(view, ALWAYS, &mut give),
            Ok(ReleaseStep::FirstStep)
        );
        table.first_step_done(view, 7).must();
        assert_eq!(
            table.release(view, NEVER, &mut give),
            Err(ReleaseRefusal::NotYet(NotYet::StepPoint))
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

    /// `a_rank_finds_its_chunk_without_a_division`: for chunks of one slot, of a few, of the
    /// default, of a count that is no power of two, and of the largest a table holds, the chunk
    /// and the place [`ChunkSplit::split`] gives are those of a division, at the first ranks, on
    /// each side of a bound of a chunk, at the last ranks a table names and at [`NO_RANK`], the
    /// rank past every table, and at a million ranks spread over the whole range. Fault seen
    /// failing: the inverse rounded down, a rank at the bound of a chunk falls in the chunk
    /// before.
    #[test]
    fn a_rank_finds_its_chunk_without_a_division() {
        /// The ranks spread over the whole range, and the stride between two of them.
        const SPREAD: usize = 1 << 20;
        const STRIDE: usize = (NO_RANK as usize) / SPREAD;
        let largest = NO_RANK as usize - 1;
        for slots in [1, 2, 3, 7, 64, 1_000, 1_024, 65_537, 1_048_576, largest] {
            let split = ChunkSplit::new(slots);
            let check = |rank: usize| {
                assert_eq!(
                    split.split(rank_of(rank)),
                    (rank / slots, rank % slots),
                    "rank {rank}, chunks of {slots}"
                );
            };
            let bounds = (1..64_usize)
                .map(|chunk| chunk.saturating_mul(slots))
                .filter(|&bound| bound <= largest)
                .flat_map(|bound| [bound - 1, bound, (bound + 1).min(largest)]);
            let spread = (0..SPREAD).map(|step| step * STRIDE + step % slots.min(STRIDE));
            (0..4_096)
                .chain(bounds)
                .chain(largest - 4_096..=NO_RANK as usize)
                .chain(spread)
                .for_each(check);
        }
    }

    std::thread_local! {
        /// What this thread runs where [`NativeTable::make_chunk`] is about to take a chunk.
        static BEFORE_TAKING: core::cell::RefCell<Option<Box<dyn FnMut()>>> =
            const { core::cell::RefCell::new(None) };
    }

    /// Runs the stop set on this thread, if any, before a chunk is taken.
    pub(super) fn before_taking() {
        BEFORE_TAKING.with_borrow_mut(|stop| {
            if let Some(stop) = stop {
                stop();
            }
        });
    }

    /// `a_creation_takes_a_chunk_chained_while_it_found_none_left` (`docs/design/gpu.md`
    /// amendment 20 line 9 (b)): the race played in order on a table of two chunks of two slots,
    /// the first taken: a creation finds the free stack empty and stops before taking a chunk;
    /// another takes the last chunk and chains it; the first resumes, finds every chunk taken,
    /// reads the free stack again and takes the slot chained. Fault seen failing: the free stack
    /// not read again (`gpu.table_full` while a slot is on the stack).
    #[test]
    fn a_creation_takes_a_chunk_chained_while_it_found_none_left() {
        /// The slots of a chunk.
        const SLOTS: NonZeroUsize = match NonZeroUsize::new(2) {
            Some(slots) => slots,
            None => NonZeroUsize::MIN,
        };
        let epochs = epochs(1, 8);
        let table: TestTable = NativeTable::new(Arc::clone(&epochs), 2 * SLOTS.get(), SLOTS).must();
        let first: Vec<usize> = (0..SLOTS.get()).map(|_| create(&table).rank()).collect();
        assert_eq!(first, [0, 1]);
        let (stopped, on_stop) = std::sync::mpsc::channel::<()>();
        let (resume, on_resume) = std::sync::mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let late = scope.spawn(|| {
                BEFORE_TAKING.with_borrow_mut(|stop| {
                    *stop = Some(Box::new(move || {
                        stopped.send(()).must();
                        on_resume.recv().must();
                    }));
                });
                table.reserve(None).map(|reservation| reservation.rank())
            });
            on_stop.recv().must();
            let maker = table.reserve(None).must();
            assert_eq!(maker.rank(), 2, "the last chunk made by the other creation");
            resume.send(()).must();
            assert_eq!(
                late.join().must(),
                Ok(3),
                "the slot chained while it found none left"
            );
            drop(maker);
        });
    }

    /// Whether every chunk of `table` is taken by a making, done or under way.
    fn every_chunk_taken(table: &TestTable) -> bool {
        table.chunks_taken.load(Ordering::Relaxed) == table.chunks.len()
    }

    /// Creations by `threads` threads at once, without a barrier between them, at most `each` by
    /// each thread, a thread stopping at its first refusal, `taken` slots already taken: a refusal
    /// is admitted only with every chunk taken and at most `threads − 1` chunks of slots left (the
    /// one refusal while a slot is left, see the module): the slots not counted yet are those of
    /// the other threads, at most a chunk each (one making). Whether the free stack was empty at
    /// the refusal is not seen from here: a chunk chained by another thread just after it lands on
    /// the stack before any check. Gives every rank taken.
    fn create_together(table: &TestTable, threads: usize, each: usize, taken: usize) -> Vec<usize> {
        let counted = AtomicUsize::new(taken);
        let counted = &counted;
        let most_left = (threads - 1) * table.split.slots;
        std::thread::scope(|scope| {
            let made: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(move || {
                        let mut ranks = Vec::with_capacity(each);
                        for _ in 0..each {
                            match table.reserve(None) {
                                Ok(reservation) => {
                                    ranks.push(reservation.publish(probe(0), false, false).rank());
                                    counted.fetch_add(1, Ordering::SeqCst);
                                }
                                Err(refusal) => {
                                    let left = table.capacity() - counted.load(Ordering::SeqCst);
                                    assert_eq!(refusal, BridgeError::TableFull);
                                    assert!(
                                        every_chunk_taken(table),
                                        "a creation refused while a chunk is left"
                                    );
                                    assert!(
                                        left <= most_left,
                                        "{left} slots left at a refusal, past {most_left}"
                                    );
                                    break;
                                }
                            }
                        }
                        ranks
                    })
                })
                .collect();
            made.into_iter()
                .flat_map(|thread| thread.join().must())
                .collect()
        })
    }

    /// Creates on this thread until the table refuses, which it does only full, and gives every
    /// rank taken.
    fn create_until_full(table: &TestTable) -> Vec<usize> {
        let mut ranks = Vec::new();
        while let Ok(reservation) = table.reserve(None) {
            ranks.push(reservation.publish(probe(0), false, false).rank());
        }
        ranks
    }

    /// `the_table_makes_its_chunks_on_demand` (§6, §10 invariant 5; `docs/design/gpu.md`
    /// amendment 20 line 9 (b)): a table of four chunks and two slots more makes one chunk at its
    /// opening, still one after `table_chunk_slots` creations, two after one more; four threads
    /// that create together across the bounds of the chunks left take distinct ranks; every rank
    /// is given once and a creation past the last chunk is refused (`gpu.table_full`), every
    /// chunk made. Fault seen failing: every chunk made at the opening.
    #[test]
    fn the_table_makes_its_chunks_on_demand() {
        /// The threads that create together, and the creations of each.
        const THREADS: usize = 4;
        const EACH: usize = 3;
        let capacity = 4 * CHUNK.get() + 2;
        let (_epochs, table) = table(capacity);
        assert_eq!(table.chunks_made(), 1, "one chunk at the opening");
        let mut ranks: Vec<usize> = (0..CHUNK.get()).map(|_| create(&table).rank()).collect();
        assert_eq!(table.chunks_made(), 1, "the first chunk holds its slots");
        ranks.push(create(&table).rank());
        assert_eq!(
            table.chunks_made(),
            2,
            "a creation past it makes the second"
        );
        ranks.extend(create_together(&table, THREADS, EACH, ranks.len()));
        ranks.extend(create_until_full(&table));
        ranks.sort_unstable();
        assert_eq!(ranks, (0..capacity).collect::<Vec<_>>(), "every rank once");
        assert_eq!(table.chunks_made(), capacity.div_ceil(CHUNK.get()));
        assert_eq!(table.reserve(None).err(), Some(BridgeError::TableFull));
    }

    /// `a_table_refuses_no_creation_while_a_chunk_is_left` (`docs/design/gpu.md` amendment 20
    /// line 9 (b)): tables of chunks of two slots, filled by eight threads at once, without a
    /// barrier, two thousand times: a creation is refused (`gpu.table_full`) only once every
    /// chunk is taken and with at most seven chunks of slots left, every rank is given once, and
    /// the full table refuses. Faults seen failing: a creation that finds the stack filled again
    /// while chunks are left is refused (refused with a chunk left); a making that chains none of
    /// its slots (34 slots left at a refusal, past 14). The refusal without reading the free stack
    /// again is checked by `a_creation_takes_a_chunk_chained_while_it_found_none_left`, whose
    /// window is not seen from outside the table.
    #[test]
    fn a_table_refuses_no_creation_while_a_chunk_is_left() {
        /// The threads that create together.
        const THREADS: usize = 8;
        /// The slots of a chunk: few, so that the makings meet.
        const SLOTS: NonZeroUsize = match NonZeroUsize::new(2) {
            Some(slots) => slots,
            None => NonZeroUsize::MIN,
        };
        /// The creations of each thread, per table.
        const EACH: usize = 8;
        /// The tables filled: enough for the race to be met.
        const ROUNDS: usize = 2_000;
        let capacity = THREADS * EACH;
        for round in 0..ROUNDS {
            let epochs = epochs(1, 8);
            let table: TestTable = NativeTable::new(Arc::clone(&epochs), capacity, SLOTS).must();
            let mut ranks = create_together(&table, THREADS, capacity, 0);
            ranks.extend(create_until_full(&table));
            ranks.sort_unstable();
            assert_eq!(ranks, (0..capacity).collect::<Vec<_>>(), "round {round}");
            assert_eq!(table.reserve(None).err(), Some(BridgeError::TableFull));
        }
    }

    #[test]
    fn spent_generations_retire_the_slot_for_good() {
        let (epochs, table) = table(1);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        let mut slot = create(&table);
        // Moves the slot to its last generation.
        table
            .at(0)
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
            let timelines = QueueTimelines::new(1, 0);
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
            let timelines = QueueTimelines::new(1, 0);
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
        let timelines = QueueTimelines::new(1, 0);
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
            let timelines = QueueTimelines::new(1, 0);
            let values = TestValues::new(&timelines);
            let heap = create(&table);
            let mut placed = None;
            let mut freed = false;
            let mut second = 0;
            for &actor in schedule {
                if actor == 0 {
                    placed = table
                        .reserve(Some(heap))
                        .ok()
                        .map(|reservation| reservation.publish(probe(1), false, false));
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

    /// `native_table_concurrent_create_encode_release`: creations, encodings and releases on real
    /// threads, many rounds, no lock. An encoding that reads a slot under its open guard finds
    /// the object of that generation, and never one its release gave back while the read lives.
    #[test]
    fn native_table_concurrent_create_encode_release() {
        const CAPACITY: usize = 64;
        const ROUNDS: usize = 3_000;
        const ENCODERS: usize = 3;
        const POISON: u64 = u64::MAX;
        let (epochs, table) = table(CAPACITY);
        let live: Vec<AtomicU64> = (0..CAPACITY).map(|_| AtomicU64::new(POISON)).collect();
        let stop = std::sync::atomic::AtomicBool::new(false);
        let start = Barrier::new(ENCODERS + 1);
        std::thread::scope(|scope| {
            for _ in 0..ENCODERS {
                scope.spawn(|| {
                    prime_this_thread();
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
                            if let Ok(read) = table.read(&guard, slot) {
                                assert_eq!(read.packed, packed);
                                std::hint::spin_loop();
                                assert!(!read.released.load(Ordering::Acquire));
                            }
                        }
                        drop(guard);
                    }
                });
            }
            // The creator, retirer and service point.
            let timelines = QueueTimelines::new(1, 0);
            let values = TestValues::new(&timelines);
            let mut held: Vec<NativeSlot> = Vec::new();
            let mut retired: Vec<NativeSlot> = Vec::new();
            let _stop = RaiseOnDrop(&stop);
            start.wait();
            for round in 0..ROUNDS {
                if let Ok(reservation) = table.reserve(None) {
                    let rank = reservation.rank();
                    let generation =
                        generation_of(table.at(rank_of(rank)).state.load(Ordering::Relaxed));
                    let packed = two_halves(generation, rank_of(rank));
                    let slot = reservation.publish(probe(packed), false, false);
                    assert_eq!(slot.packed(), packed);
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
                    let freed = table.release(slot, ALWAYS, &mut |_, object| {
                        if let Some(object) = object {
                            object.released.store(true, Ordering::Release);
                        }
                    });
                    freed != Ok(ReleaseStep::Freed)
                });
            }
        });
    }

    /// `encode_never_touches_the_shared_count`: a thread holds up to `ARC_SWAP_FAST_SLOTS` reads
    /// at once without changing the count of any object read; one more read does change it. The
    /// second half checks the constant against the library, at every change of its version.
    #[test]
    fn encode_never_touches_the_shared_count() {
        let (epochs, table) = table(ARC_SWAP_FAST_SLOTS + 1);
        prime_this_thread();
        let objects: Vec<Arc<Probe>> = (0..=ARC_SWAP_FAST_SLOTS)
            .map(|index| probe(index as u64))
            .collect();
        let slots: Vec<NativeSlot> = objects
            .iter()
            .map(|object| {
                table
                    .reserve(None)
                    .must()
                    .publish(Arc::clone(object), false, false)
            })
            .collect();
        // Each object: the test's count and the table's.
        let counted = |object: &Arc<Probe>| Arc::strong_count(object);
        let guard = epochs.open(BatchKind::Frame);
        let reads: Vec<_> = slots[..ARC_SWAP_FAST_SLOTS]
            .iter()
            .map(|&slot| table.read(&guard, slot).must())
            .collect();
        assert!(
            objects[..ARC_SWAP_FAST_SLOTS]
                .iter()
                .all(|object| counted(object) == 2)
        );
        let one_more = table.read(&guard, slots[ARC_SWAP_FAST_SLOTS]).must();
        assert_eq!(counted(&objects[ARC_SWAP_FAST_SLOTS]), 3);
        drop(one_more);
        drop(reads);
        assert!(objects.iter().all(|object| counted(object) == 2));
    }

    /// `native_read_is_neither_send_nor_clone` (invariant 5 (c)): a read of
    /// the table cannot leave its thread nor be copied, so it dies with the call that holds it,
    /// before its guard. Checked when the test compiles: each line below is ambiguous, and so
    /// refused by the compiler, if the read has the trait.
    #[test]
    fn native_read_is_neither_send_nor_clone() {
        trait AmbiguousIfSend<A> {
            fn checked() {}
        }
        impl<T: ?Sized> AmbiguousIfSend<()> for T {}
        impl<T: ?Sized + Send> AmbiguousIfSend<u8> for T {}
        trait AmbiguousIfClone<A> {
            fn checked() {}
        }
        impl<T> AmbiguousIfClone<()> for T {}
        impl<T: Clone> AmbiguousIfClone<u8> for T {}
        <NativeRead<'static, Probe> as AmbiguousIfSend<_>>::checked();
        <NativeRead<'static, Probe> as AmbiguousIfClone<_>>::checked();
    }

    /// `a_primed_thread_reads_without_allocating` (invariant 5 (a)): on a new thread, primed, the
    /// first read of the table allocates nothing. (Unprimed, it allocates the thread's node of
    /// `arc-swap`, unless a thread that ended left one to take again.)
    #[test]
    fn a_primed_thread_reads_without_allocating() {
        let (epochs, table) = table(1);
        let slot = create(&table);
        let counted = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    prime_this_thread();
                    let guard = epochs.open(BatchKind::Frame);
                    allocation_counter::measure(|| {
                        drop(table.read(&guard, slot).must());
                    })
                    .count_total
                })
                .join()
                .must()
        });
        assert_eq!(counted, 0);
    }
}
