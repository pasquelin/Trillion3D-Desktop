//! The table of the native objects: their slots, of a capacity and of ranks fixed at the opening,
//! never grown nor moved, flat (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/008-gpu-duree-de-vie-rendre-apres-le-co.md` §3.12; invariants 1, 5 and 7 of §10; P11,
//! P27 and P28 of the audit; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4 (e)).
//!
//! **Flat, and nothing at the opening that follows the capacity but the places of the objects.**
//! The words of the slots read off the image are arrays of atomics asked of the allocator at zero
//! (`t3dd_alloc::zeroed_atomics_u64`, `zeroed_atomics_u32`), a page given only once a slot of it is
//! touched. Which ranks are free is a [`RankStock`] (`t3dd_collections`): a counter of the fresh
//! ranks and a stack of the ranks given back, nothing pushed at the opening, and no refusal while a
//! rank is free at the instant of the refusal. What the read of a name in the image touches, the
//! word of the slot and its object, sits side by side in one flat array of places, so that a read
//! touches one line of memory and checks one index: the word at zero (a free slot of generation 1,
//! the generation being held less one) and an empty `ArcSwapOption`, written at the opening (16
//! bytes a slot, one write each, no compare-and-swap), the one part that follows the capacity and
//! is written (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`). A slot is found by its rank by one indexed read,
//! without a lock, a wait, a division or an allocation. The closing lets go of the objects of the
//! ranks served only, the fresh ranks never taken holding nothing: their places are given back to
//! the allocator without a visit.
//!
//! The caller never holds a native object: it holds a [`NativeSlot`] (rank, generation, device
//! tag). Each slot of the table has, in one word, its generation and its status (vacant,
//! reserved, live, retiring, being released, between the two steps of its release, exhausted); the
//! epoch noted at its retirement; the count of the objects that name it (its dependants); the
//! slot it names itself, if any; and its link in the stack of the slots published since the last
//! service point.
//!
//! - A free slot is taken from the stock of ranks ([`NativeTable::reserve`]). The caller writes
//!   the object in its storage, then publishes the slot ([`Reservation::publish`]): the
//!   publication follows the write.
//! - The encoding, in an open guard, reads a published slot's word and refuses one that is not
//!   live or not of that generation ([`NativeTable::resolve`]).
//! - A retirement marks the slot, adds one to `R`, then reads `E` and notes it
//!   ([`NativeTable::retire`]).
//! - A release is accepted only once `K ≥ r` and no object names this one. An object that has a
//!   case in a binding table, or that is in the residency set, is released in two steps: the
//!   caller makes the first (writes the empty descriptor of the case, or takes the allocation out
//!   of the residency set) and notes the point after which it holds; the object goes only once
//!   that point is reached ([`NativeTable::release`]). Only then does its storage give the object
//!   back, its generation move, and the rank go back to the stock; a slot whose generations are
//!   spent never goes back.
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
use core::mem::{ManuallyDrop, size_of};
use core::ops::Deref;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use arc_swap::{ArcSwapOption, Guard};
use t3dd_alloc::{ZeroedRefused, zeroed_atomics_u32, zeroed_atomics_u64};
use t3dd_collections::RankStock;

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

/// Fixed (format): the bit of the slot word that says the object is retired by the boundary
/// alone, never by the caller ([`NativeTable::retire`] refuses it): the texture of a layer a
/// surface inscribed (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2). Written at the publication, read
/// with the word a retirement reads already.
const OWNED_BIT: u64 = 0b10_0000;

/// Fixed (format): the rank that says "none": the end of the stack of the published slots, or no
/// slot named. The capacity of a table stays below it.
const NO_RANK: u32 = u32::MAX;

/// Fixed (format): the epoch word of a slot whose retirement has not noted its epoch yet; no
/// epoch below the first is ever noted (see `crate::epoch`).
const NOT_NOTED: u64 = 0;

/// The status of a slot, in the low bits of its word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    /// Free: never taken, or given back to the stock of ranks. A word at zero.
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

// The status bits name every status, and each status sits at its own value; a free slot is the
// status at zero, so that a word at zero is a free slot.
const _: () = assert!(STATUSES.len() as u64 == STATUS_MASK + 1);
const _: () = assert!(Status::Vacant as u64 == 0);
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

/// The word of a slot: its generation held less one in the high half, so that a word at zero is
/// a free slot of generation 1; its status and its mark of two steps in the low half.
#[inline]
fn word(generation: u32, status: Status, two_steps: bool) -> u64 {
    t3dd_base::word_of_halves(0, generation.wrapping_sub(1))
        | status as u64
        | if two_steps { TWO_STEPS_BIT } else { 0 }
}

/// The generation in a word: its high half plus one, an addition and no load.
#[inline]
fn generation_of(word: u64) -> u32 {
    t3dd_base::high_half(word).wrapping_add(1)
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

/// A rank of 32 bits as an index of the arrays: never truncated on the targets of Metal, whose
/// pointers have 64 bits.
#[inline]
fn index_of(rank: u32) -> usize {
    rank as usize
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
        index_of(self.rank)
    }

    /// The tag of the device of the slot.
    #[inline]
    pub(crate) fn device(self) -> DeviceTag {
        self.device
    }

    /// The rank and the generation in one word, the generation in the high half: what a slot is
    /// named by where a word is kept, read back by `BridgeDevice::slot_of_packed`.
    #[inline]
    pub fn packed(self) -> u64 {
        t3dd_base::word_of_pair([self.generation, self.rank])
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

/// What the read of a name in the image touches of a slot, side by side on one line of memory:
/// its word and its object, aligned on their size so that a place never straddles two lines.
#[repr(C, align(16))]
struct Place<T> {
    /// Its generation less one, its status, its marks of two steps and of readiness. Written at
    /// zero at the opening: a word at zero is a free slot of generation 1.
    state: AtomicU64,
    /// The object it holds, written empty at the opening. Never dropped by the array: the
    /// closing takes the object out of the ranks served only (see `Drop`); a place never served
    /// holds nothing, and so leaves nothing behind.
    object: ManuallyDrop<ArcSwapOption<T>>,
}

impl<T> Place<T> {
    /// A free place of generation 1, holding nothing.
    fn vacant() -> Self {
        Self {
            state: AtomicU64::new(0),
            object: ManuallyDrop::new(ArcSwapOption::empty()),
        }
    }
}

// A place is aligned on its size: it never straddles two lines of memory.
const _: () = assert!(core::mem::align_of::<Place<()>>() == size_of::<Place<()>>());

/// The time the places of the tables of the native objects of this process took to be written and
/// closed, since the last [`take_table_time`], in nanoseconds: what the measure of the opening of
/// `t3dd_gpu_metal` subtracts from each opening, so that its allowance is the one part of the
/// boundary's table that follows the capacity and is written, its places, measured where they are
/// made (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6). Its other arrays, asked of the allocator at
/// zero, and its stock of ranks are not counted: a cost of theirs that follows the capacity still
/// fails the measure. Under the option `table-measure`, asked by the tests of other crates alone;
/// written off the image only.
#[cfg(feature = "table-measure")]
static TABLE_TIME_NS: AtomicU64 = AtomicU64::new(0);

/// Adds the time since `began` to [`TABLE_TIME_NS`].
#[cfg(feature = "table-measure")]
fn count_table_time(began: std::time::Instant) {
    let nanos = u64::try_from(began.elapsed().as_nanos()).unwrap_or(u64::MAX);
    TABLE_TIME_NS.fetch_add(nanos, Ordering::Relaxed);
}

/// The time the places of the tables of the native objects of this process took to be written and
/// closed since the last call, and the count set back to zero: the places written, the objects
/// they still held let go and their array freed; nothing else of a table counted.
/// Under the option `table-measure`, for the measure of the opening of `t3dd_gpu_metal` alone.
#[cfg(feature = "table-measure")]
pub fn take_table_time() -> std::time::Duration {
    std::time::Duration::from_nanos(TABLE_TIME_NS.swap(0, Ordering::Relaxed))
}

/// The table of the native objects of one device: per slot, its place (its word and its object,
/// side by side) and its other words, each in a flat array indexed by the rank.
pub(crate) struct NativeTable<T> {
    epochs: Arc<Epochs>,
    device: DeviceId,
    /// Per slot: what the read of a name touches, its word and its object side by side, written
    /// at the opening: the one part that follows the capacity and is written.
    places: Box<[Place<T>]>,
    /// Per slot: the epoch its retirement noted, or [`NOT_NOTED`]. Made at zero.
    retired_at: Box<[AtomicU64]>,
    /// Per slot: the point noted once the first step of its release is made. Made at zero.
    step_points: Box<[AtomicU64]>,
    /// Per slot: the objects that name it. Made at zero.
    dependants: Box<[AtomicU32]>,
    /// Per slot: the rank of the slot its object names, or [`NO_RANK`]. Written by the
    /// publication before any read: its zero is never read.
    holds: Box<[AtomicU32]>,
    /// Per slot: the next slot under it on the stack of the slots published since the last
    /// service point. Written by the push before any read: its zero is never read.
    pending_next: Box<[AtomicU32]>,
    /// Which slots are free: a fresh rank was never written by anyone, its zeros come from the
    /// allocation, made before the table is shared.
    ranks: RankStock,
    /// The top of the stack of the slots published since the service point last took them,
    /// linked by `pending_next`, or [`NO_RANK`].
    pending: AtomicU32,
    /// The slots whose generations are spent.
    exhausted: AtomicU64,
}

impl<T> core::fmt::Debug for NativeTable<T> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("NativeTable")
            .field("device", &self.device)
            .field("capacity", &self.places.len())
            .field("ranks", &self.ranks)
            .field("exhausted", &self.exhausted)
            .finish_non_exhaustive()
    }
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

/// The refusal of the memory of an array of the table: a memory missing
/// (`gpu.processor_memory_refused`), never a refusal of Metal.
fn memory_refused(refused: ZeroedRefused) -> BridgeError {
    BridgeError::ProcessorMemoryRefused {
        bytes: refused.bytes,
    }
}

/// `capacity` free places, their memory asked without stopping the process when it is missing:
/// a refusal is a memory missing (`gpu.processor_memory_refused`), as for the arrays at zero.
/// Under the option `table-measure`, their time is counted ([`take_table_time`]).
fn vacant_places<T>(capacity: usize) -> Result<Box<[Place<T>]>, BridgeError> {
    #[cfg(feature = "table-measure")]
    let began = std::time::Instant::now();
    let mut places = Vec::new();
    if places.try_reserve_exact(capacity).is_err() {
        let bytes =
            u64::try_from(capacity.saturating_mul(size_of::<Place<T>>())).unwrap_or(u64::MAX);
        return Err(BridgeError::ProcessorMemoryRefused { bytes });
    }
    places.extend((0..capacity).map(|_| Place::vacant()));
    let places = places.into_boxed_slice();
    #[cfg(feature = "table-measure")]
    count_table_time(began);
    Ok(places)
}

impl<T> NativeTable<T> {
    /// A table of `capacity` slots for the device of `epochs` (`gpu.objects.*`), all free: its
    /// places written, each its word at zero and its object empty; its other words asked of the
    /// allocator at zero; its stock of ranks with nothing pushed. Refused if empty or past what a
    /// rank can count (`gpu.invalid_description`), or if the memory of its places, of an array of
    /// words or of its stock of ranks is refused (`gpu.processor_memory_refused`).
    pub(crate) fn new(epochs: Arc<Epochs>, capacity: usize) -> Result<Self, BridgeError> {
        let ranks = rank_of(capacity);
        if capacity == 0 || ranks == NO_RANK {
            return Err(BridgeError::InvalidDescription);
        }
        Ok(Self {
            device: epochs.device(),
            epochs,
            places: vacant_places(capacity)?,
            retired_at: zeroed_atomics_u64(capacity).map_err(memory_refused)?,
            step_points: zeroed_atomics_u64(capacity).map_err(memory_refused)?,
            dependants: zeroed_atomics_u32(capacity).map_err(memory_refused)?,
            holds: zeroed_atomics_u32(capacity).map_err(memory_refused)?,
            pending_next: zeroed_atomics_u32(capacity).map_err(memory_refused)?,
            ranks: RankStock::new(ranks).map_err(memory_refused)?,
            pending: AtomicU32::new(NO_RANK),
            exhausted: AtomicU64::new(0),
        })
    }

    /// The place of the slot of rank `rank`, if inside the table: one checked index into the
    /// places, the look-up the read of a name makes (counted under the tests, so that a second
    /// look-up on the way of a read is seen; nothing counted in a build of delivery).
    #[inline]
    fn place(&self, rank: u32) -> Option<&Place<T>> {
        #[cfg(all(test, debug_assertions))]
        tests::count_place_lookup();
        self.places.get(index_of(rank))
    }

    /// The index of the slot of rank `rank`, if inside the table: one comparison with the
    /// capacity, no read of the memory of the table. Every array of the table holds the
    /// capacity: an index it gives is inside each of them.
    #[inline]
    fn index(&self, rank: u32) -> Option<usize> {
        #[cfg(all(test, debug_assertions))]
        tests::count_place_lookup();
        let index = index_of(rank);
        (index < self.places.len()).then_some(index)
    }

    /// The index of the slot of rank `rank`, a rank this table gave: taken, published, or named
    /// by a slot it gave, so inside the table.
    #[inline]
    fn at(&self, rank: u32) -> usize {
        match self.index(rank) {
            Some(index) => index,
            None => unreachable!("a rank the table gave is inside it"),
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
        self.places.len()
    }

    /// The ranks ever served once: the ranks below it are the only ones that ever held an
    /// object (the stock serves its fresh ranks in order).
    fn served(&self) -> usize {
        index_of(self.ranks.fresh_taken())
    }

    /// Keeps every object of the table until the end of the process: a count of each is taken
    /// and never given back. Gives how many of them `counts` says hold something of their own (a
    /// native object), the others kept but not counted. For the destruction of a device while the
    /// GPU works (P4); never on the path of an image. Visits the ranks served only.
    pub(crate) fn keep_all(&self, counts: impl Fn(&T) -> bool) -> usize {
        let mut kept = 0;
        for place in &self.places[..self.served()] {
            if let Some(object) = place.object.load_full() {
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
    /// live (P11, P13). Refused (`gpu.table_full`) only when every slot is held at the instant
    /// of the refusal: the stock of ranks refuses no rank while one is free.
    pub(crate) fn reserve(
        &self,
        holds: Option<NativeSlot>,
    ) -> Result<Reservation<'_, T>, BridgeError> {
        let held = holds.map(|slot| self.hold(slot)).transpose()?;
        let Some(rank) = self.ranks.take() else {
            if let Some(held) = held {
                self.let_go(held);
            }
            return Err(BridgeError::TableFull);
        };
        // The slot is this caller's alone until it is published: `Relaxed`. A rank given back
        // was given with `Release` and taken with `Acquire` by the stock, so its last word is
        // seen; a fresh rank holds the zeros of its allocation, made before the table was
        // shared.
        let state = &self.places[self.at(rank)].state;
        let generation = generation_of(state.load(Ordering::Relaxed));
        state.store(word(generation, Status::Reserved, false), Ordering::Relaxed);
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
        self.dependants[target].fetch_add(1, Ordering::SeqCst);
        if let Err(refusal) = check_live(
            self.places[target].state.load(Ordering::SeqCst),
            slot.generation,
        ) {
            self.let_go(slot.rank);
            return Err(refusal);
        }
        Ok(slot.rank)
    }

    /// Counts one dependant less on the slot of rank `rank`. `Release`: what the dependant did
    /// with the object it named happens before a release that reads the count.
    fn let_go(&self, rank: u32) {
        self.dependants[self.at(rank)].fetch_sub(1, Ordering::Release);
    }

    /// `gpu.wrong_device` for a slot of another device: the one comparison every resolution of a
    /// slot starts with.
    #[inline]
    fn own(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        if slot.device == self.device.tag() {
            Ok(())
        } else {
            Err(BridgeError::WrongDevice)
        }
    }

    /// The index of the slot of `slot`, once its device is this table's: for the arrays beside the
    /// places.
    #[inline]
    fn slot_of(&self, slot: NativeSlot) -> Result<usize, BridgeError> {
        self.own(slot)?;
        self.index(slot.rank).ok_or(BridgeError::StaleHandle)
    }

    /// The place of `slot`, once its device is this table's, whatever its generation and its
    /// status: one checked index.
    #[inline]
    fn place_of(&self, slot: NativeSlot) -> Result<&Place<T>, BridgeError> {
        self.own(slot)?;
        self.place(slot.rank).ok_or(BridgeError::StaleHandle)
    }

    /// Whether `slot` is of this device and of the generation of its rank now, whatever the status
    /// of its object (live, retiring, being released): `gpu.wrong_device`, `gpu.stale_handle`
    /// otherwise. What the check of the declared accesses asks of a resource a submission names,
    /// which may be retired after its batch named it (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 13 (d)). One
    /// atomic read.
    pub(crate) fn same_generation(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        let word = self.place_of(slot)?.state.load(Ordering::Acquire);
        if generation_of(word) == slot.generation {
            Ok(())
        } else {
            Err(BridgeError::StaleHandle)
        }
    }

    /// Resolves a slot named by a batch, in the batch's open guard (P68): of this device, of
    /// the live generation, live. Gives the rank of its storage. The guard is opened before the
    /// read of the word, which the proof of the epochs asks.
    ///
    /// Cost: two comparisons of devices, one comparison with the capacity, one atomic read, two
    /// comparisons.
    #[inline]
    pub(crate) fn resolve(
        &self,
        guard: &EpochGuard,
        slot: NativeSlot,
    ) -> Result<usize, BridgeError> {
        self.resolve_word(guard, slot).map(|_| slot.rank())
    }

    /// [`NativeTable::resolve`], with the place of the slot and its word read: the place found
    /// by one checked index, its word and its object on one line of memory.
    #[inline]
    fn resolve_word(
        &self,
        guard: &EpochGuard,
        slot: NativeSlot,
    ) -> Result<(&Place<T>, u64), BridgeError> {
        if guard.device() != self.device {
            return Err(BridgeError::WrongDevice);
        }
        let place = self.place_of(slot)?;
        let word = place.state.load(Ordering::SeqCst);
        check_live(word, slot.generation)?;
        Ok((place, word))
    }

    /// The slot of this table packed by [`NativeSlot::packed`], if its rank is inside the table.
    pub(crate) fn slot_of_packed(&self, packed: u64) -> Option<NativeSlot> {
        let [generation, rank] = t3dd_base::pair_of_word(packed);
        self.index(rank).map(|_| NativeSlot {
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
        let [generation, rank] = t3dd_base::pair_of_word(view);
        let Some(target) = self.index(rank) else {
            return ViewWait::Gone;
        };
        let word = self.places[target].state.load(Ordering::SeqCst);
        if generation_of(word) != generation {
            return ViewWait::Gone;
        }
        match Status::of(word) {
            Status::Reserved => ViewWait::NotYet,
            Status::Live => {
                let resource = self.holds[target].load(Ordering::Relaxed);
                let resident = self.index(resource).is_some_and(|named| {
                    self.places[named].state.load(Ordering::SeqCst) & READY_BIT != 0
                });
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
        let word = self.place_of(slot)?.state.load(Ordering::Acquire);
        check_live(word, slot.generation)?;
        Ok(word & READY_BIT != 0)
    }

    /// Reads the object of `slot` for one native call of a batch, in the batch's open guard:
    /// resolved as [`NativeTable::resolve`] does, then read from its place by one `load()` of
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
        match self.index(rank_of(rank)) {
            Some(index) => act(self.places[index].object.load().as_deref()),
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
            let next = self.pending_next[self.at(rank)].load(Ordering::Relaxed);
            act(index_of(rank));
            rank = next;
        }
    }

    /// Says the object of the slot of rank `rank` may be named by a batch: the service point made
    /// it resident and committed the residency set (P180). One `fetch_or` of the bit on the word;
    /// `Release`: pairs with the read of the word. A slot retired keeps the bit until its release
    /// writes its next word (once no view names it), and no batch names a retired slot.
    pub(crate) fn mark_ready(&self, rank: usize) {
        if let Some(index) = self.index(rank_of(rank)) {
            self.places[index]
                .state
                .fetch_or(READY_BIT, Ordering::Release);
        }
    }

    /// Pushes `rank` on the stack of the published slots. `Release`: the link and the object
    /// are seen by the service point that takes the stack.
    fn push_published(&self, rank: u32) {
        let link = &self.pending_next[self.at(rank)];
        let mut top = self.pending.load(Ordering::Relaxed);
        loop {
            link.store(top, Ordering::Relaxed);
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
    /// refused, and nothing is marked; so is an object the boundary alone retires
    /// (`gpu.usage_mismatch`, [`Reservation::publish_owned`]), once its generation is checked.
    pub(crate) fn retire(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        self.retire_as(slot, false)
    }

    /// Retires the object of `slot` as [`Self::retire`] does, an object the boundary alone
    /// retires included: for the boundary itself.
    pub(crate) fn retire_owned(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        self.retire_as(slot, true)
    }

    fn retire_as(&self, slot: NativeSlot, by_owner: bool) -> Result<(), BridgeError> {
        self.retire_mark(slot, by_owner)?;
        self.epochs.count_retirement();
        self.retire_note(slot);
        Ok(())
    }

    /// The first step of a retirement: the mark. An object the boundary alone retires is refused
    /// unless `by_owner`, after the checks of its generation and of its status.
    fn retire_mark(&self, slot: NativeSlot, by_owner: bool) -> Result<(), BridgeError> {
        let state = &self.place_of(slot)?.state;
        let mut live = state.load(Ordering::SeqCst);
        if generation_of(live) != slot.generation {
            return Err(BridgeError::StaleHandle);
        }
        if Status::of(live) != Status::Live {
            return Err(match Status::of(live) {
                Status::Vacant | Status::Reserved | Status::Exhausted => BridgeError::StaleHandle,
                _ => BridgeError::AlreadyRetiring,
            });
        }
        if live & OWNED_BIT != 0 && !by_owner {
            return Err(BridgeError::UsageMismatch);
        }
        loop {
            // The ready bit stays: a view still names the object, and its case waits for it.
            let marked =
                word(slot.generation, Status::Retiring, two_steps(live)) | (live & READY_BIT);
            match state.compare_exchange(live, marked, Ordering::SeqCst, Ordering::SeqCst) {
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
        self.retired_at[self.at(slot.rank)].store(epoch, Ordering::Release);
    }

    /// Tries to give back the object of `slot`, at the service point (P27). Accepted only once
    /// the epoch noted at its retirement is closed and the GPU reached its snapshot (`K ≥ r`),
    /// and once no object names it. Then `give_back` is called with the rank, and gives the
    /// object back from its storage; the slot's generation moves, the object it named is let
    /// go, and the rank goes back to the stock. The object is taken out of its place and given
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
        let state = &self.places[target].state;
        let before = state.load(Ordering::SeqCst);
        if generation_of(before) != slot.generation {
            return Err(ReleaseRefusal::Refused(BridgeError::StaleHandle));
        }
        match Status::of(before) {
            Status::Retiring | Status::FirstStepPending | Status::FirstStepDone => {}
            Status::Releasing => return Err(ReleaseRefusal::NotYet(NotYet::Busy)),
            _ => return Err(ReleaseRefusal::Refused(BridgeError::NotLive)),
        }
        let retired_at = self.retired_at[target].load(Ordering::Acquire);
        if retired_at == NOT_NOTED || self.epochs.reached() < retired_at {
            return Err(ReleaseRefusal::NotYet(NotYet::Epoch));
        }
        let in_two = two_steps(before);
        let releasing = word(slot.generation, Status::Releasing, in_two);
        if state
            .compare_exchange(before, releasing, Ordering::SeqCst, Ordering::Relaxed)
            .is_err()
        {
            return Err(ReleaseRefusal::NotYet(NotYet::Busy));
        }
        if self.dependants[target].load(Ordering::SeqCst) != 0 {
            state.store(before, Ordering::SeqCst);
            return Err(ReleaseRefusal::NotYet(NotYet::Dependants));
        }
        if in_two {
            match Status::of(before) {
                Status::FirstStepDone => {
                    if !point_reached(self.step_points[target].load(Ordering::Acquire)) {
                        state.store(before, Ordering::SeqCst);
                        return Err(ReleaseRefusal::NotYet(NotYet::StepPoint));
                    }
                }
                _ => {
                    state.store(
                        word(slot.generation, Status::FirstStepPending, in_two),
                        Ordering::SeqCst,
                    );
                    return Ok(ReleaseStep::FirstStep);
                }
            }
        }
        give_back(slot.rank(), self.places[target].object.swap(None));
        self.free_slot(slot);
        Ok(ReleaseStep::Freed)
    }

    /// Gives back the slot of an object no batch ever named and nothing names (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1): the anchor of a heap made and never made resident, which never had
    /// its placer. Live, of this device and of its generation, never retired, with no dependant:
    /// its generation moves and it goes back to the stock, as an accepted release does, without
    /// an epoch, since no batch can have named it. A reader that loaded its object before keeps
    /// its own count, and reads a generation moved (`gpu.stale_handle`). Refused, nothing changed:
    /// another device (`gpu.wrong_device`), stale (`gpu.stale_handle`), not live
    /// (`gpu.use_after_destroy`), retiring or being released (`gpu.already_retiring`), named by
    /// another object (`gpu.usage_mismatch`). For [`crate::BridgeDevice::give_back_new_heap`]
    /// alone; off the image.
    pub(crate) fn give_never_named(&self, slot: NativeSlot) -> Result<(), BridgeError> {
        let target = self.slot_of(slot)?;
        let state = &self.places[target].state;
        let live = state.load(Ordering::SeqCst);
        check_live(live, slot.generation)?;
        // The slot held for the release, as `release` holds it: a retirement meanwhile fails its
        // own compare-and-swap.
        let releasing = word(slot.generation, Status::Releasing, two_steps(live));
        if state
            .compare_exchange(live, releasing, Ordering::SeqCst, Ordering::Relaxed)
            .is_err()
        {
            return Err(BridgeError::AlreadyRetiring);
        }
        if self.dependants[target].load(Ordering::SeqCst) != 0 {
            state.store(live, Ordering::SeqCst);
            return Err(BridgeError::UsageMismatch);
        }
        drop(self.places[target].object.swap(None));
        self.free_slot(slot);
        Ok(())
    }

    /// Notes that the first step of the release of `slot` is made, and the point after which its
    /// object may go. Refused unless the slot waits for it.
    pub(crate) fn first_step_done(&self, slot: NativeSlot, point: u64) -> Result<(), BridgeError> {
        let target = self.slot_of(slot)?;
        let pending = word(slot.generation, Status::FirstStepPending, true);
        // `Release` on the point: published before the status that a release reads first.
        self.step_points[target].store(point, Ordering::Release);
        self.places[target]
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
    /// generation, and gives its rank back to the stock, unless its generations are spent: an
    /// exhausted slot is never given back, so that a stale slot never names a next occupant.
    fn free_slot(&self, slot: NativeSlot) {
        let target = self.at(slot.rank);
        // The slot is held by this release: `Relaxed` reads what this table wrote under it.
        let held = self.holds[target].swap(NO_RANK, Ordering::Relaxed);
        if held != NO_RANK {
            self.let_go(held);
        }
        self.retired_at[target].store(NOT_NOTED, Ordering::Relaxed);
        let state = &self.places[target].state;
        match slot.generation.checked_add(1) {
            Some(next) => {
                state.store(word(next, Status::Vacant, false), Ordering::SeqCst);
                // `Release` in the stock: the next taker, `Acquire`, sees the words above.
                self.ranks.give_back(slot.rank);
            }
            None => {
                state.store(
                    word(slot.generation, Status::Exhausted, false),
                    Ordering::SeqCst,
                );
                self.exhausted.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

impl<T> Drop for NativeTable<T> {
    /// Lets go of the objects the table still holds, in the ranks served only: a fresh rank never
    /// taken never held an object, and its place, empty, owns nothing; the array then gives its
    /// memory back without visiting it (`ManuallyDrop` has no destructor to run). A visit of
    /// every place would pay, for each, the readers' check of `arc-swap`, even on an empty one:
    /// the bulk of a closing at the defaults (DEC-288).
    fn drop(&mut self) {
        #[cfg(feature = "table-measure")]
        let began = std::time::Instant::now();
        let served = self.served();
        for place in &self.places[..served] {
            drop(place.object.swap(None));
        }
        // The places freed here, inside the time counted, rather than after this call; the other
        // arrays after it, not counted.
        #[cfg(feature = "table-measure")]
        {
            drop(core::mem::take(&mut self.places));
            count_table_time(began);
        }
    }
}

/// A slot taken for a creation, not yet published. Given back to the stock, with the object it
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
        index_of(self.rank)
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
    pub(crate) fn publish(self, object: Arc<T>, two_steps: bool, resident: bool) -> NativeSlot {
        self.publish_marked(object, two_steps, resident, 0)
    }

    /// Publishes `object` as [`Self::publish`] does, in one step and ready at once, marked as an
    /// object the boundary alone retires ([`NativeTable::retire_owned`]): the caller's
    /// [`NativeTable::retire`] refuses it.
    pub(crate) fn publish_owned(self, object: Arc<T>) -> NativeSlot {
        self.publish_marked(object, false, false, OWNED_BIT)
    }

    fn publish_marked(
        mut self,
        object: Arc<T>,
        two_steps: bool,
        resident: bool,
        mark: u64,
    ) -> NativeSlot {
        let table = self.table;
        let target = table.at(self.rank);
        let place = &table.places[target];
        place.object.store(Some(object));
        table.holds[target].store(self.held.unwrap_or(NO_RANK), Ordering::Relaxed);
        // Ready at once unless it waits for the residency set (P180).
        let ready = if resident { 0 } else { READY_BIT };
        place.state.store(
            word(self.generation, Status::Live, two_steps) | ready | mark,
            Ordering::Release,
        );
        self.published = true;
        if resident {
            table.push_published(self.rank);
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
        let target = self.table.at(self.rank);
        self.table.places[target].state.store(
            word(self.generation, Status::Vacant, false),
            Ordering::Relaxed,
        );
        // `Release` in the stock: the next taker sees the word above.
        self.table.ranks.give_back(self.rank);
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

    fn table(capacity: usize) -> (Arc<Epochs>, TestTable) {
        let epochs = epochs(1, 8);
        let table = NativeTable::new(Arc::clone(&epochs), capacity).must();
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

    /// Plays the next of the three steps of a retirement (mark, count, note) on `slot`.
    fn retire_step(table: &TestTable, epochs: &Epochs, slot: NativeSlot, retirer: &mut usize) {
        match *retirer {
            0 => table.retire_mark(slot, false).must(),
            1 => epochs.count_retirement(),
            _ => table.retire_note(slot),
        }
        *retirer += 1;
    }

    /// A service point, the GPU done with all it was given, then a release try: whether it
    /// freed `slot`.
    fn service_step(
        values: &TestValues<'_>,
        epochs: &Epochs,
        table: &TestTable,
        slot: NativeSlot,
    ) -> bool {
        values.finish_all();
        epochs.service(values).must();
        release(table, slot) == Ok(ReleaseStep::Freed)
    }

    /// An object freed after a batch named it: the batch is closed and the GPU finished it.
    fn assert_freed_after_gpu(
        closed: bool,
        values: &TestValues<'_>,
        submitted_value: Option<u64>,
        schedule: &[usize],
    ) {
        assert!(closed, "{schedule:?}");
        let done = values.completed[0].get();
        assert!(
            submitted_value.is_some_and(|value| done >= value),
            "{schedule:?}"
        );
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
            let object = table.places[slot.rank()].object.load_full().must();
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

    /// `an_owned_object_is_retired_by_its_owner_alone` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
    /// 2): an object published as the boundary's own is refused to the caller's retirement
    /// (`gpu.usage_mismatch`), nothing marked, and retired by its owner; a stale slot whose rank
    /// holds such an object now is refused as stale, its generation read first. Faults seen
    /// failing: the mark read before the generation, the stale slot says `UsageMismatch`; the
    /// mark not read, the caller retires it.
    #[test]
    fn an_owned_object_is_retired_by_its_owner_alone() {
        let (epochs, table) = table(1);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        let plain = create(&table);
        table.retire(plain).must();
        settle(&epochs, &values);
        assert_eq!(release(&table, plain), Ok(ReleaseStep::Freed));
        let owned = table.reserve(None).must().publish_owned(probe(0));
        assert_eq!(owned.rank, plain.rank);
        let retirements = epochs.retirements();
        assert_eq!(table.retire(owned), Err(BridgeError::UsageMismatch));
        assert_eq!(epochs.retirements(), retirements);
        assert_eq!(table.retire(plain), Err(BridgeError::StaleHandle));
        table.retire_owned(owned).must();
        assert_eq!(table.retire_owned(owned), Err(BridgeError::AlreadyRetiring));
    }

    /// The table's part of `wrong_device_is_refused` (the device's test): a slot of one device
    /// is refused by the table of another, and so is a guard of another device.
    #[test]
    fn the_table_refuses_slots_and_guards_of_another_device() {
        let (epochs_a, table_a) = table(1);
        let (epochs_b, table_b) = table(1);
        let slot = create(&table_a);
        let guard_a = epochs_a.open(BatchKind::Image);
        let guard_b = epochs_b.open(BatchKind::Image);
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
        let guard = epochs.open(BatchKind::Image);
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

    std::thread_local! {
        /// The places of slots this thread looked up by their rank (`NativeTable::place`,
        /// `NativeTable::index`).
        static PLACE_LOOKUPS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    }

    /// Counts one look-up of the place of a slot on this thread. Under the debug assertions only:
    /// the measures, run without them, read the table as a game shipped does.
    #[cfg(debug_assertions)]
    pub(super) fn count_place_lookup() {
        PLACE_LOOKUPS.with(|count| count.set(count.get() + 1));
    }

    /// `the_table_reads_a_name_by_one_indexed_read` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4
    /// (e)): the read of a name in the image looks up the place of its slot once, by its rank,
    /// with no directory between: one indexed read into each array, none dependent on another.
    /// The count is made by the look-up itself (`NativeTable::place`, and `NativeTable::index`,
    /// the other way from a rank to its slot), so a read that finds its place twice is seen; a
    /// directory hidden inside the one look-up is not, and is kept out by the layout of the table
    /// (`places`, one flat array). Fault seen failing: the rank checked by `index` before the
    /// place is taken, two look-ups per name.
    #[cfg(debug_assertions)]
    #[test]
    fn the_table_reads_a_name_by_one_indexed_read() {
        /// The names read.
        const NAMES: usize = 64;
        let (epochs, table) = table(NAMES);
        prime_this_thread();
        let names: Vec<NativeSlot> = (0..NAMES).map(|_| create(&table)).collect();
        let guard = epochs.open(BatchKind::Image);
        let before = PLACE_LOOKUPS.with(core::cell::Cell::get);
        for &name in &names {
            assert!(table.read(&guard, name).is_ok());
        }
        let lookups = PLACE_LOOKUPS.with(core::cell::Cell::get) - before;
        assert_eq!(
            lookups, NAMES as u64,
            "one look-up of the place per name read"
        );
    }

    /// `the_table_takes_nothing_at_the_opening` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4 (b) and
    /// (e)): at the opening, no rank is served; after a run of creations, as many; a slot given
    /// back is taken again first, without a fresh rank; four threads that create together take
    /// distinct ranks; a creation past the capacity is refused (`gpu.table_full`). Fault seen
    /// failing: every rank pushed on the stock at the opening (the fresh ranks all served).
    #[test]
    fn the_table_takes_nothing_at_the_opening() {
        /// The capacity of the table.
        const CAPACITY: usize = 1_024;
        /// The creations made one by one.
        const MADE: usize = 257;
        /// The threads that create together, and the creations of each.
        const THREADS: usize = 4;
        const EACH: usize = 64;
        let (epochs, table) = table(CAPACITY);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        assert_eq!(table.served(), 0, "nothing served at the opening");
        let mut slots: Vec<NativeSlot> = (0..MADE).map(|_| create(&table)).collect();
        assert_eq!(table.served(), MADE);
        let given = slots.swap_remove(MADE / 2);
        table.retire(given).must();
        settle(&epochs, &values);
        assert_eq!(release(&table, given), Ok(ReleaseStep::Freed));
        let again = create(&table);
        assert_eq!(again.rank, given.rank, "the rank given back taken first");
        assert_eq!(again.generation, given.generation + 1);
        assert_eq!(table.served(), MADE, "no fresh rank for it");
        slots.push(again);
        let mut ranks: Vec<usize> = slots.iter().map(|slot| slot.rank()).collect();
        let raced: Vec<usize> = std::thread::scope(|scope| {
            let makers: Vec<_> = (0..THREADS)
                .map(|_| {
                    scope.spawn(|| (0..EACH).map(|_| create(&table).rank()).collect::<Vec<_>>())
                })
                .collect();
            makers
                .into_iter()
                .flat_map(|maker| maker.join().must())
                .collect()
        });
        ranks.extend(raced);
        ranks.extend(create_until_full(&table));
        ranks.sort_unstable();
        assert_eq!(ranks, (0..CAPACITY).collect::<Vec<_>>(), "every rank once");
        assert_eq!(table.reserve(None).err(), Some(BridgeError::TableFull));
    }

    /// `a_name_of_an_untaken_rank_is_refused`: a name forged of a rank never taken, whose word is
    /// the zero of its allocation, is refused, of generation 1 (the generation a word at zero
    /// holds: not live) as of generation 2 (stale); nothing is marked.
    #[test]
    fn a_name_of_an_untaken_rank_is_refused() {
        let (epochs, table) = table(4);
        let guard = epochs.open(BatchKind::Image);
        let forged = |generation| NativeSlot {
            rank: 3,
            generation,
            device: table.device().tag(),
        };
        assert_eq!(table.resolve(&guard, forged(1)), Err(BridgeError::NotLive));
        assert_eq!(
            table.resolve(&guard, forged(2)),
            Err(BridgeError::StaleHandle)
        );
        assert_eq!(table.retire(forged(1)), Err(BridgeError::StaleHandle));
        assert_eq!(table.served(), 0);
    }

    /// `a_table_refuses_no_creation_while_a_slot_is_left` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
    /// 5, closed by `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4 (e)): tables filled by eight threads at once, without a
    /// barrier, each giving back the slot it takes once before it keeps the next, two thousand
    /// times. Each refusal is `gpu.table_full`, and is met with no slot free at its instant: the
    /// slots kept, counted by every thread after each taking it keeps, leave at most one slot per
    /// other thread uncounted (the one it takes to give back, or is taking to keep), seven of
    /// eight. At the end, every rank is kept once. Faults seen failing: a refusal while ten slots
    /// are free (slots left at a refusal); a reservation dropped that does not give its rank back.
    /// The bound cannot see a refusal made by mistake while fewer than eight slots are free: that
    /// no rank is refused while one is free is proved by `a_stock_is_proved_under_the_model_checker`
    /// (`crates/t3dd_collections/src/rank_stock.rs`), with the second look of `RankStock::take`.
    #[test]
    fn a_table_refuses_no_creation_while_a_slot_is_left() {
        /// The threads that create together.
        const THREADS: usize = 8;
        /// The creations of each thread, per table.
        const EACH: usize = 8;
        /// The tables filled: enough for the race to be met.
        const ROUNDS: usize = 2_000;
        let capacity = THREADS * EACH;
        let most_left = THREADS - 1;
        for round in 0..ROUNDS {
            let (_epochs, table) = table(capacity);
            let held = core::sync::atomic::AtomicUsize::new(0);
            let mut ranks: Vec<usize> = std::thread::scope(|scope| {
                let makers: Vec<_> = (0..THREADS)
                    .map(|_| {
                        scope.spawn(|| {
                            let refused = |refusal: BridgeError| {
                                let left = capacity - held.load(Ordering::SeqCst);
                                assert_eq!(refusal, BridgeError::TableFull, "round {round}");
                                assert!(
                                    left <= most_left,
                                    "round {round}: {left} slots left at a refusal, past \
                                     {most_left}"
                                );
                            };
                            let mut ranks = Vec::with_capacity(capacity);
                            loop {
                                // A reservation given back once, then kept: a give-back races
                                // the other creations.
                                let first = match table.reserve(None) {
                                    Ok(first) => first,
                                    Err(refusal) => {
                                        refused(refusal);
                                        break;
                                    }
                                };
                                drop(first);
                                match table.reserve(None) {
                                    Ok(reservation) => {
                                        held.fetch_add(1, Ordering::SeqCst);
                                        ranks.push(
                                            reservation.publish(probe(0), false, false).rank(),
                                        );
                                    }
                                    Err(refusal) => {
                                        refused(refusal);
                                        break;
                                    }
                                }
                            }
                            ranks
                        })
                    })
                    .collect();
                makers
                    .into_iter()
                    .flat_map(|maker| maker.join().must())
                    .collect()
            });
            ranks.sort_unstable();
            assert_eq!(
                ranks,
                (0..capacity).collect::<Vec<_>>(),
                "round {round}: every slot kept once"
            );
            assert_eq!(held.into_inner(), capacity);
        }
    }

    /// `places_refused_are_a_memory_missing`: places whose memory cannot be had are refused as
    /// a memory missing (`gpu.processor_memory_refused`, the bytes asked said), never by stopping
    /// the process. A count past what a memory can hold takes the same path as a memory the
    /// system refuses, without asking gigabytes of the machine of the tests: a real refusal of
    /// the system would need a capacity the machine cannot give, which the system grants
    /// lazily, page by page, far past what the test may write. Fault seen failing: the places
    /// built by `collect`, the process stopped.
    #[test]
    fn places_refused_are_a_memory_missing() {
        /// Places past what a memory may hold: their bytes pass `isize::MAX`.
        const PAST_MEMORY: usize = usize::MAX / 8;
        assert_eq!(
            vacant_places::<Probe>(PAST_MEMORY).err(),
            Some(BridgeError::ProcessorMemoryRefused { bytes: u64::MAX })
        );
        assert_eq!(vacant_places::<Probe>(3).map(|places| places.len()), Ok(3));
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

    /// `the_closing_lets_go_of_the_objects_of_the_ranks_served` (DEC-288): a table closed with
    /// objects still held, live, retiring or given back, lets go of each of them once, and of
    /// nothing else; the ranks never served hold nothing to let go. Fault seen failing: the
    /// closing that visits no place (the objects still held kept forever).
    #[test]
    fn the_closing_lets_go_of_the_objects_of_the_ranks_served() {
        let (epochs, table) = table(64);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        let objects: Vec<Arc<Probe>> = (0..8).map(probe).collect();
        let slots: Vec<NativeSlot> = objects
            .iter()
            .map(|object| {
                table
                    .reserve(None)
                    .must()
                    .publish(Arc::clone(object), false, false)
            })
            .collect();
        table.retire(slots[0]).must();
        table.retire(slots[1]).must();
        settle(&epochs, &values);
        assert_eq!(release(&table, slots[1]), Ok(ReleaseStep::Freed));
        assert!(
            objects
                .iter()
                .enumerate()
                .all(|(index, object)| Arc::strong_count(object) == if index == 1 { 1 } else { 2 })
        );
        drop(table);
        assert!(
            objects.iter().all(|object| Arc::strong_count(object) == 1),
            "every object held let go once by the closing"
        );
    }

    #[test]
    fn spent_generations_retire_the_slot_for_good() {
        let (epochs, table) = table(1);
        let timelines = QueueTimelines::new(1, 0);
        let values = TestValues::new(&timelines);
        let mut slot = create(&table);
        // Moves the slot to its last generation.
        table.places[0]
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
                            1 => epochs.open_count(read, BatchKind::Image),
                            2 => {
                                // A failed confirmation takes the count back; the encoding
                                // then names nothing.
                                if epochs.open_confirm(read, BatchKind::Image) {
                                    guard = Some(epochs.guard(read, BatchKind::Image));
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
                    1 => retire_step(&table, &epochs, slot, &mut retirer),
                    _ => freed |= service_step(&values, &epochs, &table, slot),
                }
                if freed && resolved {
                    assert_freed_after_gpu(guard.is_none(), &values, submitted_value, schedule);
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
                            0 => guard = Some(epochs.open(BatchKind::Image)),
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
                    1 => retire_step(&table, &epochs, slot, &mut retirer),
                    _ => freed |= service_step(&values, &epochs, &table, slot),
                }
                if freed && executed {
                    assert_freed_after_gpu(guard.is_none(), &values, submitted_value, schedule);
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
        let guard = epochs.open(BatchKind::Image);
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
                        let guard = epochs.open(BatchKind::Image);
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
                        generation_of(table.places[rank].state.load(Ordering::Relaxed));
                    let packed = t3dd_base::word_of_pair([generation, rank_of(rank)]);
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
        let guard = epochs.open(BatchKind::Image);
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

    /// The measures of this module, each `#[ignore]` and run by hand, by its name: the step
    /// `bridge-alloc` of `tools/check.sh`, which runs the ignored tests of the crate, skips every
    /// test under a module named `by_hand`.
    mod by_hand {
        use std::sync::atomic::AtomicBool;

        use super::*;

        /// Fixed (test): the runs of `the_time_of_reading_a_name` whose median it says.
        const NAME_READ_RUNS: usize = 20;
        /// Fixed (test): the places of the table `the_time_of_reading_a_name` reads, the size of the
        /// table of a device at the defaults of `gpu.objects.*` on the machine of measure (2 130 816
        /// places, `opening_cost_follows_the_objects_made`): their places (34 MB) and their objects
        /// pass the last level of cache of the machine several times over.
        const NAME_READ_PLACES: usize = 2_130_816;
        /// Fixed (test): the places left free to the thread that takes and gives back beside it.
        const NAME_READ_FREE: usize = 1_024;
        /// Fixed (test): the seed of the order of the names read (a xorshift of 64 bits).
        const NAME_READ_SEED: u64 = 0x9e37_79b9_7f4a_7c15;

        /// The time of reading a name in the image (`NativeTable::read`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
        /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4 (e), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 7): a table of the default size, full but a few
        /// places, every name made read once per run in an order without pattern (a permutation of
        /// all of them, shuffled once), so that the reads meet the memory, not the cache; in an open
        /// guard, the median of twenty runs, alone and with a thread that takes and gives back the
        /// places left free. Said on the error output: a guard of the layout of the places (the word
        /// and the object of a slot on one line), whose change shows here. Measured without debug
        /// assertions, on a machine at rest, by hand, by its name:
        /// `cargo test --profile bridge-alloc -p t3dd_metal_bridge --lib -- --ignored by_hand::the_time_of_reading_a_name --nocapture`.
        #[test]
        #[ignore = "a measure, run by hand without debug assertions"]
        fn the_time_of_reading_a_name() {
            use std::time::{Duration, Instant};

            let epochs = epochs(1, 8);
            let table: TestTable = NativeTable::new(Arc::clone(&epochs), NAME_READ_PLACES).must();
            prime_this_thread();
            let mut names: Vec<NativeSlot> = (0..NAME_READ_PLACES - NAME_READ_FREE)
                .map(|_| create(&table))
                .collect();
            // Fisher and Yates, by a xorshift of 64 bits: an order without pattern, the same each run.
            let mut seed = NAME_READ_SEED;
            for last in (1..names.len()).rev() {
                let drawn = t3dd_base::mix::xorshift(&mut seed);
                let other = usize::try_from(drawn % (last as u64 + 1)).must();
                names.swap(last, other);
            }
            let run = || {
                let guard = epochs.open(BatchKind::Image);
                let mut times: Vec<Duration> = (0..NAME_READ_RUNS)
                    .map(|_| {
                        let began = Instant::now();
                        for &name in &names {
                            let read = table.read(&guard, core::hint::black_box(name));
                            core::hint::black_box(read.map(|object| object.packed).ok());
                        }
                        began.elapsed()
                    })
                    .collect();
                times.sort_unstable();
                let quartile = |part: usize| times[(NAME_READ_RUNS - 1) * part / 4];
                (quartile(2), quartile(3).saturating_sub(quartile(1)))
            };
            let (alone, alone_range) = run();
            let stop = AtomicBool::new(false);
            let (churned, churned_range) = std::thread::scope(|scope| {
                scope.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        if let Ok(reservation) = table.reserve(None) {
                            drop(core::hint::black_box(reservation));
                        }
                    }
                });
                // Raised when the runs end, or when one panics: the scope joins the thread either way.
                let _stop = RaiseOnDrop(&stop);
                run()
            });
            eprintln!(
                "{} names read in an order without pattern, over {NAME_READ_PLACES} places: \
                 {alone:?} alone (range {alone_range:?}), {churned:?} beside a thread that takes and \
                 gives back (range {churned_range:?})",
                names.len()
            );
        }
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
                    let guard = epochs.open(BatchKind::Image);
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
