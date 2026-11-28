//! The readback slots and their borrows: the processor reads only bytes the GPU finished writing,
//! and no batch writes a slot while it is read (`docs/design/gpu.md` §3.13; invariant 2 of §10;
//! P33, P34, P35 and P67 of the audit).
//!
//! The slots of a device are in **rings**, each one buffer of its own; a slot is named by its
//! ring and its index ([`ReadSlot`]). Each slot has one state, changed by compare-and-swap on one
//! word: `Free`, `Writing` (a batch encoded writes it), `Written` (that batch is submitted; its
//! queue and value are written before this state, and read after it), `Borrowed` (a borrow reads
//! it), `WritingDropped` and `Dropped` (given up by its requester while a batch still writes it,
//! before or after that batch's submission).
//!
//! 1. Encoding a command that writes the slot asks `Free → Writing`
//!    ([`ReadbackSlots::begin_write`]);
//!    a slot in any other state is refused at the encoding (`gpu.readback_in_use`).
//! 2. Submitting that batch does `Writing → Written`; throwing it away does `Writing → Free`.
//! 3. Borrowing asks `Written → Borrowed`, and only once the queue reached the value noted
//!    ([`ReadbackSlots::try_take`]); the borrow ([`MappedRead`]) does `Borrowed → Free` when it
//!    dies.
//! 4. Giving a slot up does `Writing → WritingDropped` or `Written → Dropped`
//!    ([`ReadbackSlots::abandon`]); a borrowed slot is not given up, the death of its borrow
//!    frees it.
//! 5. A slot given up goes back to `Free` only once **its** queue reached **its** value, whatever
//!    the queue of the next writer ([`ReadbackSlots::reclaim`], and a writer that finds it
//!    `Dropped`).
//!
//! The three transitions go through the same word: a borrow and a writer cannot both succeed.
//!
//! **The slots a batch writes are chained in the slots themselves** (amendment 2, line 16): each
//! slot taken `Writing` holds a link to the next one, its ring and its index, or the end; the
//! batch keeps only the head of the chain ([`ReadChain`]). No list, no capacity, no refusal, no
//! memory per batch. While a slot is `Writing`, it is its writer's alone: writing or reading its
//! link shares nothing. At the submission, and when the batch is thrown away, the link of each
//! slot is read, and put back to the end, **before** its state leaves `Writing`: once it has, the
//! slot may be borrowed, freed and taken again by another batch, which writes its link anew. A
//! slot never written, or free again, holds the end.
//!
//! The bytes of a ring are one buffer of shared memory, cached for the processor, one slot after
//! the other; the GPU writes a slot only by a copy (invariant 2), and the processor reads it only
//! through a borrow.

use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use objc2::runtime::ProtocolObject;
use objc2_metal::MTLBuffer;

use crate::device::DeviceId;
use crate::encode::APPLE_TEXTURE_TO_BUFFER_ALIGNMENT;
use crate::memory::SharedBuffer;
use crate::memory::TextureFormat;
use crate::queue::{NativeQueue, TimelineValues};
use crate::table::{halves_of, two_halves};
use crate::{BridgeError, keep_forever};

/// The memory of the slots of a ring: one buffer, `slot_bytes` bytes per slot, one after the
/// other.
#[derive(Debug)]
pub(crate) struct SlotMemory {
    pub(crate) buffer: SharedBuffer,
    pub(crate) slot_bytes: u64,
}

/// Fixed (standard): the step of the readback slots, computed from the rules of the copies (P53;
/// `docs/design/gpu.md` §3.13, §9): the largest of `APPLE_TEXTURE_TO_BUFFER_ALIGNMENT` and of
/// the largest pixel of the formats admitted, so that any format admitted copies into any slot.
pub(crate) const READBACK_SLOT_ALIGNMENT: u64 = {
    let pixel = TextureFormat::LARGEST_TEXEL;
    if pixel > APPLE_TEXTURE_TO_BUFFER_ALIGNMENT {
        pixel
    } else {
        APPLE_TEXTURE_TO_BUFFER_ALIGNMENT
    }
};

/// Fixed (format): the link that ends a chain of slots: no ring and no slot reach it, their counts
/// staying below `u32::MAX`.
const CHAIN_END: u64 = u64::MAX;

/// The state of a readback slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum ReadState {
    /// No batch writes it, no borrow reads it.
    Free,
    /// A batch being encoded writes it.
    Writing,
    /// The batch that writes it is submitted.
    Written,
    /// A borrow reads it.
    Borrowed,
    /// Given up while its batch is encoded.
    WritingDropped,
    /// Given up once its batch is submitted.
    Dropped,
}

/// One readback slot.
#[derive(Debug)]
struct ReadbackSlot {
    state: AtomicU32,
    /// The queue of the batch that writes it, written before `Written` or `Dropped`.
    queue: AtomicUsize,
    /// The value that batch signals, written before `Written` or `Dropped`.
    value: AtomicU64,
    /// The bytes that batch copies into the slot, written while `Writing`, published by
    /// `Written` or `Dropped`.
    bytes: AtomicU64,
    /// The next slot the same batch writes, or [`CHAIN_END`]: its writer's alone while `Writing`.
    next: AtomicU64,
}

impl ReadbackSlot {
    /// Swaps the state `from` for `to`; `success` is the ordering the transition needs.
    #[inline]
    fn swap(&self, from: ReadState, to: ReadState, success: Ordering) -> Result<(), u32> {
        self.state
            .compare_exchange(from as u32, to as u32, success, Ordering::Relaxed)
            .map(|_| ())
    }

    /// Whether the batch that wrote the slot is done on the GPU. Read after a state read with
    /// `Acquire` that saw `Written` or `Dropped`, which publishes the queue and the value: their
    /// own reads are `Relaxed`.
    #[inline]
    fn writer_done(&self, values: &dyn TimelineValues) -> bool {
        let queue = NativeQueue::from_index(self.queue.load(Ordering::Relaxed));
        values.completed(queue) >= self.value.load(Ordering::Relaxed)
    }

    /// Reads the link of a slot its writer holds, and puts it back to the end, before the state
    /// leaves `Writing`. `Relaxed`: the slot is the writer's alone.
    #[inline]
    fn unlink(&self) -> u64 {
        self.next.swap(CHAIN_END, Ordering::Relaxed)
    }

    /// The batch that writes the slot is submitted on `queue`, and signals `value` once done
    /// (transition 2): `Writing → Written`, or `WritingDropped → Dropped` if the slot was given up
    /// meanwhile. The queue and the value are written first, then the state with `Release`:
    /// whoever reads the state with `Acquire` reads them, and the bytes.
    fn submitted(&self, queue: NativeQueue, value: u64) {
        self.queue.store(queue.index(), Ordering::Relaxed);
        self.value.store(value, Ordering::Relaxed);
        if self
            .swap(ReadState::Writing, ReadState::Written, Ordering::Release)
            .is_err()
        {
            // Only giving up moves a slot being written: it is `WritingDropped`.
            let _given_up = self.swap(
                ReadState::WritingDropped,
                ReadState::Dropped,
                Ordering::Release,
            );
        }
    }

    /// The batch that writes the slot is thrown away, never submitted: the slot is free at once,
    /// given up or not. `Release`: the end of the batch happens before the next writer.
    fn discarded(&self) {
        if self
            .swap(ReadState::Writing, ReadState::Free, Ordering::Release)
            .is_err()
        {
            let _given_up = self.swap(
                ReadState::WritingDropped,
                ReadState::Free,
                Ordering::Release,
            );
        }
    }
}

/// A readback slot named by its requester: its device, its ring and its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadSlot {
    device: DeviceId,
    ring: u32,
    index: u32,
}

impl ReadSlot {
    /// The link that names this slot in a chain: its ring in the high half.
    #[inline]
    fn link(self) -> u64 {
        two_halves(self.ring, self.index)
    }
}

/// One ring of readback slots, reserved at its creation.
#[derive(Debug)]
struct ReadbackRing {
    slots: Box<[ReadbackSlot]>,
    /// The bytes of the slots; none in the tests of the states alone.
    memory: Option<SlotMemory>,
}

/// The readback slots of one device, ring by ring, reserved at their creation.
#[derive(Debug)]
pub(crate) struct ReadbackSlots {
    device: DeviceId,
    rings: Box<[ReadbackRing]>,
}

/// What a try to read a slot gives: never a wait.
#[derive(Debug)]
pub enum ReadOutcome<'r> {
    /// The batch that wrote the slot is done: the borrow reads it.
    Ready(MappedRead<'r>),
    /// The batch is not submitted, or not done on the GPU yet.
    NotYet,
}

impl ReadbackSlots {
    /// Rings of `counts` slots each, of the device `device`, all free, without bytes: the states
    /// alone.
    #[cfg(test)]
    pub(crate) fn new(device: DeviceId, counts: &[usize]) -> Arc<Self> {
        Self::with_rings(device, counts.iter().map(|count| (*count, None)))
    }

    /// The rings of the device `device`: for each, its count of slots and their bytes; all free.
    /// The caller keeps the counts below `u32::MAX`, which a link names. Allocates once, at the
    /// opening.
    pub(crate) fn with_rings(
        device: DeviceId,
        rings: impl Iterator<Item = (usize, Option<SlotMemory>)>,
    ) -> Arc<Self> {
        Arc::new(Self {
            device,
            rings: rings
                .map(|(count, memory)| ReadbackRing {
                    memory,
                    slots: (0..count)
                        .map(|_| ReadbackSlot {
                            state: AtomicU32::new(ReadState::Free as u32),
                            queue: AtomicUsize::new(0),
                            value: AtomicU64::new(0),
                            bytes: AtomicU64::new(0),
                            next: AtomicU64::new(CHAIN_END),
                        })
                        .collect(),
                })
                .collect(),
        })
    }

    /// Keeps the buffers of the rings until the end of the process (P4).
    pub(crate) fn keep_memory(&self) -> usize {
        self.rings
            .iter()
            .filter_map(|ring| ring.memory.as_ref())
            .map(|memory| keep_forever(&memory.buffer.0))
            .count()
    }

    /// The offset of `slot` in the buffer of its ring, and its room in bytes.
    pub(crate) fn range_of(&self, slot: ReadSlot) -> Result<(u64, u64), BridgeError> {
        let (ring, _) = self.slot_of(slot)?;
        let memory = ring
            .memory
            .as_ref()
            .ok_or(BridgeError::ReadbackUnavailable)?;
        let offset = u64::from(slot.index)
            .checked_mul(memory.slot_bytes)
            .ok_or(BridgeError::OutOfBounds)?;
        Ok((offset, memory.slot_bytes))
    }

    /// The buffer of the ring of `slot`, the destination of the copies into it.
    pub(crate) fn buffer(
        &self,
        slot: ReadSlot,
    ) -> Result<&ProtocolObject<dyn MTLBuffer>, BridgeError> {
        let (ring, _) = self.slot_of(slot)?;
        ring.memory
            .as_ref()
            .map(|memory| &*memory.buffer.0)
            .ok_or(BridgeError::ReadbackUnavailable)
    }

    /// The bytes the writer of `slot` copied, for a borrow just granted: read after the `Acquire`
    /// that saw `Written`, which publishes their count.
    fn bytes_of<'r>(ring: &'r ReadbackRing, slot: &ReadbackSlot, index: u32) -> &'r [u8] {
        let Some(memory) = &ring.memory else {
            return &[];
        };
        let copied = slot.bytes.load(Ordering::Relaxed).min(memory.slot_bytes);
        let (Ok(start), Ok(length)) = (
            usize::try_from(memory.slot_bytes).map(|bytes| bytes.saturating_mul(index as usize)),
            usize::try_from(copied),
        ) else {
            return &[];
        };
        if start
            .checked_add(length)
            .is_none_or(|end| end > memory.buffer.0.length())
        {
            return &[];
        }
        let first = memory
            .buffer
            .0
            .contents()
            .cast::<u8>()
            .as_ptr()
            .cast_const()
            .wrapping_add(start);
        // SAFETY: P33, P34 — the range is inside the buffer (compared above), whose contents
        // pointer stays valid while the buffer lives, and the buffer lives as long as these
        // slots, which the borrow borrows; the slot is `Borrowed`: no batch writing it can be
        // encoded while the borrow lives (one state word, transition 1), and its writer is done on
        // the GPU (transition 3), so nothing writes these bytes while the slice lives. That the
        // bytes the GPU wrote are visible to the processor once its value is reached, on shared
        // memory, is not verified (P33, M; `metal-L1`): without it, the slice would hold old
        // bytes, never memory of another object.
        unsafe { core::slice::from_raw_parts(first, length) }
    }

    /// The slot of index `index` of the ring `ring`, refused past the rings or past the ring
    /// (`gpu.out_of_bounds`).
    pub(crate) fn slot(&self, ring: usize, index: usize) -> Result<ReadSlot, BridgeError> {
        let inside = self
            .rings
            .get(ring)
            .is_some_and(|named| index < named.slots.len());
        match (inside, u32::try_from(ring), u32::try_from(index)) {
            (true, Ok(ring), Ok(index)) => Ok(ReadSlot {
                device: self.device,
                ring,
                index,
            }),
            _ => Err(BridgeError::OutOfBounds),
        }
    }

    #[inline]
    fn slot_of(&self, slot: ReadSlot) -> Result<(&ReadbackRing, &ReadbackSlot), BridgeError> {
        if slot.device != self.device {
            return Err(BridgeError::WrongDevice);
        }
        let ring = self
            .rings
            .get(slot.ring as usize)
            .ok_or(BridgeError::OutOfBounds)?;
        let named = ring
            .slots
            .get(slot.index as usize)
            .ok_or(BridgeError::OutOfBounds)?;
        Ok((ring, named))
    }

    /// The slot a link of a chain names, or `None` at its end.
    #[inline]
    fn linked(&self, link: u64) -> Option<&ReadbackSlot> {
        if link == CHAIN_END {
            return None;
        }
        let (ring, index) = halves_of(link);
        self.rings
            .get(ring as usize)
            .and_then(|named| named.slots.get(index as usize))
    }

    /// Marks `slot` as written by a batch being encoded, which copies `bytes` bytes into it
    /// (transition 1, P67): refused while it is borrowed or written by a batch not yet done
    /// (`gpu.readback_in_use`). A slot given up whose writer is done is taken at once.
    ///
    /// `Acquire`: it pairs with the `Release` of the borrow that freed the slot, so that the
    /// reading of the old bytes happens before the encoding of the copy that writes new ones.
    /// One compare-and-swap; one more for a slot given up.
    #[inline]
    pub(crate) fn begin_write(
        &self,
        slot: ReadSlot,
        bytes: u64,
        values: &dyn TimelineValues,
    ) -> Result<WriteMark, BridgeError> {
        let (_, target) = self.slot_of(slot)?;
        let taken = match target.swap(ReadState::Free, ReadState::Writing, Ordering::Acquire) {
            Ok(()) => true,
            Err(state) if state == ReadState::Dropped as u32 => {
                // The failed swap read `Dropped` with `Relaxed`: read it again with `Acquire`
                // before the queue and the value it publishes.
                target.state.load(Ordering::Acquire) == ReadState::Dropped as u32
                    && target.writer_done(values)
                    && target
                        .swap(ReadState::Dropped, ReadState::Writing, Ordering::Acquire)
                        .is_ok()
            }
            Err(_) => false,
        };
        if !taken {
            return Err(BridgeError::ReadbackInUse);
        }
        // The slot is this writer's alone while `Writing`; published by its next state.
        target.bytes.store(bytes, Ordering::Relaxed);
        Ok(WriteMark { slot })
    }

    /// The single slot of `mark`, not linked in a chain, given back: the copy that was to write it
    /// was refused. `Writing → Free`.
    pub(crate) fn discard(&self, mark: WriteMark) {
        if let Ok((_, target)) = self.slot_of(mark.slot) {
            target.discarded();
        }
    }

    /// Links the slot of `mark` in front of the chain whose head is `head`, and gives the new
    /// head. The slot is `Writing`, its writer's alone.
    fn link(&self, mark: WriteMark, head: u64) -> u64 {
        match self.slot_of(mark.slot) {
            Ok((_, target)) => {
                target.next.store(head, Ordering::Relaxed);
                mark.slot.link()
            }
            Err(_) => head,
        }
    }

    /// Follows the chain from `head`, reading each slot's link before its state changes, and
    /// does `act` on each slot.
    fn walk(&self, head: u64, act: impl Fn(&ReadbackSlot)) {
        let mut link = head;
        while let Some(slot) = self.linked(link) {
            link = slot.unlink();
            act(slot);
        }
    }

    /// Tries to read `slot` (transition 3), without ever waiting: [`ReadOutcome::Ready`] once its
    /// batch is submitted and done on the GPU, [`ReadOutcome::NotYet`] before. Refused if the
    /// slot is borrowed already (`gpu.readback_in_use`), free (`gpu.readback_not_requested`) or
    /// given up (`gpu.readback_abandoned`). The loss of the device, which no slot survives, comes
    /// with
    /// its reading (F4, `metal-pont-L2`).
    pub(crate) fn try_take(
        &self,
        slot: ReadSlot,
        values: &dyn TimelineValues,
    ) -> Result<ReadOutcome<'_>, BridgeError> {
        let (ring, target) = self.slot_of(slot)?;
        match target.state.load(Ordering::Acquire) {
            state if state == ReadState::Written as u32 => {
                if !target.writer_done(values) {
                    return Ok(ReadOutcome::NotYet);
                }
                // `Acquire` again on the swap, which is the one that grants the borrow.
                match target.swap(ReadState::Written, ReadState::Borrowed, Ordering::Acquire) {
                    Ok(()) => Ok(ReadOutcome::Ready(MappedRead {
                        device: self.device,
                        slot: target,
                        bytes: Self::bytes_of(ring, target, slot.index),
                    })),
                    // Given up meanwhile.
                    Err(_) => Err(BridgeError::ReadbackAbandoned),
                }
            }
            state if state == ReadState::Writing as u32 => Ok(ReadOutcome::NotYet),
            state if state == ReadState::Borrowed as u32 => Err(BridgeError::ReadbackInUse),
            state if state == ReadState::Free as u32 => Err(BridgeError::ReadbackNotRequested),
            _ => Err(BridgeError::ReadbackAbandoned),
        }
    }

    /// Gives `slot` up without reading it (transition 4): it goes back to `Free` only once its
    /// writer is done. A borrowed slot is not given up (`gpu.readback_in_use`).
    ///
    /// `Relaxed`: giving up publishes nothing; the queue and the value stay published by the
    /// submission, whose release sequence this read-modify-write continues.
    pub(crate) fn abandon(&self, slot: ReadSlot) -> Result<(), BridgeError> {
        let (_, target) = self.slot_of(slot)?;
        loop {
            let state = target.state.load(Ordering::Relaxed);
            let to = if state == ReadState::Writing as u32 {
                ReadState::WritingDropped
            } else if state == ReadState::Written as u32 {
                ReadState::Dropped
            } else if state == ReadState::Borrowed as u32 {
                return Err(BridgeError::ReadbackInUse);
            } else if state == ReadState::Free as u32 {
                return Err(BridgeError::ReadbackNotRequested);
            } else {
                return Err(BridgeError::ReadbackAbandoned);
            };
            if target
                .state
                .compare_exchange(state, to as u32, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                return Ok(());
            }
        }
    }

    /// Frees the slots given up whose writer is done (transition 5), at the service point. One
    /// atomic read per slot, one swap per slot freed.
    pub(crate) fn reclaim(&self, values: &dyn TimelineValues) {
        for target in self.rings.iter().flat_map(|ring| ring.slots.iter()) {
            if target.state.load(Ordering::Acquire) == ReadState::Dropped as u32
                && target.writer_done(values)
            {
                // Nothing of the processor is published by this transition: the GPU is done.
                // A failure means a writer took the slot first, which is as good.
                let _taken_first =
                    target.swap(ReadState::Dropped, ReadState::Free, Ordering::Relaxed);
            }
        }
    }
}

/// The mark of a batch being encoded that writes a readback slot: the slot. Given to the batch's
/// [`ReadChain`] once its copy is encoded, or to [`ReadbackSlots::discard`] if the copy is
/// refused.
#[derive(Debug)]
#[must_use = "a mark is linked in its batch's chain or given back"]
pub(crate) struct WriteMark {
    slot: ReadSlot,
}

/// The readback slots one batch writes: the head of their chain, and the device's slots. The
/// chain is followed by the submission; a batch thrown away frees its slots when its chain dies.
/// The count of the slots moves with the parts of the batch: no count is added or taken per batch.
#[derive(Debug)]
pub(crate) struct ReadChain {
    slots: Arc<ReadbackSlots>,
    head: u64,
}

impl ReadChain {
    /// An empty chain over the device's slots. Once per set of parts of a batch.
    pub(crate) fn new(slots: Arc<ReadbackSlots>) -> Self {
        Self {
            slots,
            head: CHAIN_END,
        }
    }

    /// The slots the chain is of.
    #[inline]
    pub(crate) fn slots(&self) -> &ReadbackSlots {
        &self.slots
    }

    /// Links the slot of `mark`, written by this batch, in front of the chain: one store.
    #[inline]
    pub(crate) fn keep(&mut self, mark: WriteMark) {
        self.head = self.slots.link(mark, self.head);
    }

    /// The batch is submitted on `queue` and signals `value`: every slot of the chain turns
    /// `Written` (or `Dropped`), its link read first. Per slot, one swap of its link, two stores
    /// and one compare-and-swap.
    #[inline]
    pub(crate) fn submitted(&mut self, queue: NativeQueue, value: u64) {
        let head = core::mem::replace(&mut self.head, CHAIN_END);
        self.slots.walk(head, |slot| slot.submitted(queue, value));
    }

    /// The batch is thrown away: every slot of the chain is free again, its link read first.
    pub(crate) fn discard_all(&mut self) {
        let head = core::mem::replace(&mut self.head, CHAIN_END);
        self.slots.walk(head, ReadbackSlot::discarded);
    }
}

impl Drop for ReadChain {
    /// A batch thrown away: its slots are free again.
    fn drop(&mut self) {
        self.discard_all();
    }
}

/// A borrow of a readback slot whose writer is done: while it lives, no batch writing the slot
/// can be encoded. It borrows its device: it cannot outlive it (P5).
#[derive(Debug)]
pub struct MappedRead<'r> {
    device: DeviceId,
    slot: &'r ReadbackSlot,
    bytes: &'r [u8],
}

impl MappedRead<'_> {
    /// The device of the borrow.
    pub fn device(&self) -> DeviceId {
        self.device
    }

    /// The bytes the batch copied into the slot, as the GPU wrote them.
    pub fn bytes(&self) -> &[u8] {
        self.bytes
    }
}

impl Drop for MappedRead<'_> {
    /// `Borrowed → Free`. `Release`: the reading of the bytes happens before the next writer's
    /// encoding, whose swap is `Acquire`.
    fn drop(&mut self) {
        self.slot
            .state
            .store(ReadState::Free as u32, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::epoch::interleavings;
    use crate::queue::QueueTimelines;
    use crate::test_support::Must;
    use crate::test_support::RaiseOnDrop;
    use std::sync::Barrier;
    use std::sync::atomic::AtomicBool;

    /// Values a test sets from any thread.
    struct SharedValues {
        completed: Vec<AtomicU64>,
    }

    impl SharedValues {
        fn new(queues: usize) -> Self {
            Self {
                completed: (0..queues).map(|_| AtomicU64::new(0)).collect(),
            }
        }
        fn complete(&self, queue: usize, value: u64) {
            self.completed[queue].store(value, Ordering::Release);
        }
    }

    impl TimelineValues for SharedValues {
        fn submitted(&self, _queue: NativeQueue) -> u64 {
            0
        }
        fn completed(&self, queue: NativeQueue) -> u64 {
            self.completed[queue.index()].load(Ordering::Acquire)
        }
    }

    /// The bytes a test's writer says it copies.
    const COPIED: u64 = 4;

    fn write(
        slots: &ReadbackSlots,
        slot: ReadSlot,
        values: &SharedValues,
    ) -> Result<WriteMark, BridgeError> {
        slots.begin_write(slot, COPIED, values)
    }

    /// Submits the single slot of `mark`, as a batch whose chain holds it alone.
    fn submit(slots: &Arc<ReadbackSlots>, mark: WriteMark, queue: NativeQueue, value: u64) {
        let mut chain = ReadChain::new(Arc::clone(slots));
        chain.keep(mark);
        chain.submitted(queue, value);
    }

    fn setup(count: usize) -> (Arc<ReadbackSlots>, ReadSlot, SharedValues, QueueTimelines) {
        let slots = ReadbackSlots::new(DeviceId::new().must(), &[count]);
        let slot = slots.slot(0, 0).must();
        (slots, slot, SharedValues::new(2), QueueTimelines::new(2))
    }

    fn is_ready(outcome: &Result<ReadOutcome<'_>, BridgeError>) -> bool {
        matches!(outcome, Ok(ReadOutcome::Ready(_)))
    }

    /// `readback_writer_blocks_borrow`: a slot marked by a batch being encoded, or submitted
    /// and not done, is never borrowed.
    #[test]
    fn readback_writer_blocks_borrow() {
        let (slots, slot, values, timelines) = setup(1);
        let queue = timelines.queue(0).must();
        let mark = write(&slots, slot, &values).must();
        assert!(matches!(
            slots.try_take(slot, &values),
            Ok(ReadOutcome::NotYet)
        ));
        submit(&slots, mark, queue, 3);
        values.complete(0, 2);
        assert!(matches!(
            slots.try_take(slot, &values),
            Ok(ReadOutcome::NotYet)
        ));
        values.complete(0, 3);
        assert!(is_ready(&slots.try_take(slot, &values)));
    }

    /// `readback_borrow_blocks_writer`: while a borrow lives, no batch writing the slot is
    /// encoded, and the slot cannot be given up; its death frees it.
    #[test]
    fn readback_borrow_blocks_writer() {
        let (slots, slot, values, timelines) = setup(1);
        let queue = timelines.queue(0).must();
        submit(&slots, write(&slots, slot, &values).must(), queue, 1);
        values.complete(0, 1);
        let borrow = slots.try_take(slot, &values).must();
        assert!(matches!(borrow, ReadOutcome::Ready(_)));
        assert_eq!(
            write(&slots, slot, &values).map(|_| ()),
            Err(BridgeError::ReadbackInUse)
        );
        assert_eq!(slots.abandon(slot), Err(BridgeError::ReadbackInUse));
        assert_eq!(
            slots.try_take(slot, &values).map(|_| ()),
            Err(BridgeError::ReadbackInUse)
        );
        drop(borrow);
        assert!(write(&slots, slot, &values).is_ok());
    }

    #[test]
    fn a_batch_thrown_away_frees_its_slot() {
        let (slots, slot, values, _timelines) = setup(1);
        slots.discard(write(&slots, slot, &values).must());
        // Given up while its batch is encoded, then thrown away: free at once.
        let mark = write(&slots, slot, &values).must();
        slots.abandon(slot).must();
        slots.discard(mark);
        assert!(write(&slots, slot, &values).is_ok());
    }

    /// `dropped_slot_waits_for_its_writer_on_another_queue`: a slot given up after its batch was
    /// submitted on queue 0 is not written again, nor freed, before queue 0 reached that batch's
    /// value, even once another queue went past it. On real threads: the new writer, on queue 1,
    /// tries until it gets the slot, and when it does, queue 0 has reached the value.
    #[test]
    fn dropped_slot_waits_for_its_writer_on_another_queue() {
        let (slots, slot, values, timelines) = setup(1);
        let first = timelines.queue(0).must();
        submit(&slots, write(&slots, slot, &values).must(), first, 5);
        slots.abandon(slot).must();
        values.complete(1, 100);
        slots.reclaim(&values);
        assert_eq!(
            write(&slots, slot, &values).map(|_| ()),
            Err(BridgeError::ReadbackInUse)
        );
        let start = Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                start.wait();
                let began = std::time::Instant::now();
                loop {
                    if let Ok(mark) = write(&slots, slot, &values) {
                        assert!(values.completed(first) >= 5);
                        slots.discard(mark);
                        return;
                    }
                    assert!(
                        began.elapsed() < crate::common::FAULT_DELAY,
                        "the slot never came free"
                    );
                    std::hint::spin_loop();
                }
            });
            start.wait();
            values.complete(0, 4);
            slots.reclaim(&values);
            values.complete(0, 5);
        });
        // Given up before its submission: the submission makes it `Dropped`, with its value.
        let mark = write(&slots, slot, &values).must();
        slots.abandon(slot).must();
        submit(&slots, mark, first, 9);
        slots.reclaim(&values);
        assert!(write(&slots, slot, &values).is_err());
        values.complete(0, 9);
        slots.reclaim(&values);
        assert!(write(&slots, slot, &values).is_ok());
    }

    #[test]
    fn slots_of_another_device_are_refused() {
        let (slots, _slot, values, _timelines) = setup(1);
        let (other, foreign, _, _) = setup(1);
        assert_eq!(
            write(&slots, foreign, &values).map(|_| ()),
            Err(BridgeError::WrongDevice)
        );
        assert_eq!(slots.abandon(foreign), Err(BridgeError::WrongDevice));
        assert!(matches!(
            slots.try_take(foreign, &values),
            Err(BridgeError::WrongDevice)
        ));
        assert_eq!(other.slot(0, 1), Err(BridgeError::OutOfBounds));
    }

    /// Each refusal of a readback slot has its one code: past the ring, `gpu.out_of_bounds`; no
    /// memory, `gpu.readback_unavailable`; a free slot, `gpu.readback_not_requested`; a slot
    /// given up, `gpu.readback_abandoned`.
    #[test]
    fn readback_refusals_say_what_they_are() {
        let (slots, slot, values, timelines) = setup(1);
        assert_eq!(slots.slot(0, 1), Err(BridgeError::OutOfBounds));
        assert_eq!(slots.range_of(slot), Err(BridgeError::ReadbackUnavailable));
        assert!(matches!(
            slots.try_take(slot, &values),
            Err(BridgeError::ReadbackNotRequested)
        ));
        assert_eq!(slots.abandon(slot), Err(BridgeError::ReadbackNotRequested));
        let queue = timelines.queue(0).must();
        submit(&slots, write(&slots, slot, &values).must(), queue, 1);
        slots.abandon(slot).must();
        assert_eq!(slots.abandon(slot), Err(BridgeError::ReadbackAbandoned));
        assert!(matches!(
            slots.try_take(slot, &values),
            Err(BridgeError::ReadbackAbandoned)
        ));
    }

    /// The state of `slot`, and whether its link is at the end, for the tests.
    fn state_and_end(slots: &ReadbackSlots, slot: ReadSlot) -> (u32, bool) {
        let (_, target) = slots.slot_of(slot).must();
        (
            target.state.load(Ordering::Acquire),
            target.next.load(Ordering::Relaxed) == CHAIN_END,
        )
    }

    /// `readback_chain_across_two_rings_and_a_discarded_batch` (§3.13, amendment 2, line 16): a
    /// batch writes three slots over two rings, one of them given up while it writes, and is
    /// submitted; another writes two more and is thrown away. Each slot ends in the state it
    /// should, none stays `Writing`, every link is back at its end, and the slots written are lent
    /// once their value is reached.
    #[test]
    fn readback_chain_across_two_rings_and_a_discarded_batch() {
        let slots = ReadbackSlots::new(DeviceId::new().must(), &[3, 3]);
        let values = SharedValues::new(2);
        let timelines = QueueTimelines::new(2);
        let queue = timelines.queue(0).must();
        let at = |ring, index| slots.slot(ring, index).must();
        let mut submitted = ReadChain::new(Arc::clone(&slots));
        for slot in [at(0, 0), at(1, 0), at(1, 2)] {
            submitted.keep(write(&slots, slot, &values).must());
        }
        slots.abandon(at(1, 0)).must();
        let mut thrown = ReadChain::new(Arc::clone(&slots));
        for slot in [at(0, 1), at(1, 1)] {
            thrown.keep(write(&slots, slot, &values).must());
        }
        thrown.discard_all();
        submitted.submitted(queue, 7);
        let expected = [
            ((0, 0), ReadState::Written),
            ((0, 1), ReadState::Free),
            ((0, 2), ReadState::Free),
            ((1, 0), ReadState::Dropped),
            ((1, 1), ReadState::Free),
            ((1, 2), ReadState::Written),
        ];
        for ((ring, index), state) in expected {
            assert_eq!(
                state_and_end(&slots, at(ring, index)),
                (state as u32, true),
                "slot {index} of ring {ring}"
            );
        }
        assert!(matches!(
            slots.try_take(at(1, 2), &values),
            Ok(ReadOutcome::NotYet)
        ));
        values.complete(0, 7);
        assert!(is_ready(&slots.try_take(at(0, 0), &values)));
        assert!(is_ready(&slots.try_take(at(1, 2), &values)));
        // A slot of a chain thrown away is written again at once.
        assert!(write(&slots, at(1, 1), &values).is_ok());
    }

    /// Every interleaving of a writer (mark, submit), a reader (two tries, then the death of
    /// its borrow), a requester who gives up, and the GPU: a borrow and a mark never live
    /// together, and a borrow is granted only once its writer is done.
    #[test]
    fn borrows_and_writers_in_every_interleaving() {
        interleavings::each(&[2, 3, 1, 1], &mut |schedule| {
            let (slots, slot, values, timelines) = setup(1);
            let queue = timelines.queue(0).must();
            submit(&slots, write(&slots, slot, &values).must(), queue, 1);
            let mut writer = 0;
            let mut mark = None;
            let mut reader = 0;
            let mut borrow = None;
            for &actor in schedule {
                match actor {
                    0 => {
                        match writer {
                            0 => mark = write(&slots, slot, &values).ok(),
                            _ => {
                                if let Some(mark) = mark.take() {
                                    submit(&slots, mark, queue, 2);
                                }
                            }
                        }
                        writer += 1;
                    }
                    1 => {
                        match reader {
                            2 => borrow = None,
                            _ => {
                                if borrow.is_none()
                                    && let Ok(ReadOutcome::Ready(read)) =
                                        slots.try_take(slot, &values)
                                {
                                    borrow = Some(read);
                                }
                            }
                        }
                        reader += 1;
                    }
                    2 => {
                        let _ = slots.abandon(slot);
                    }
                    _ => {
                        values.complete(0, 2);
                        slots.reclaim(&values);
                    }
                }
                assert!(!(borrow.is_some() && mark.is_some()), "{schedule:?}");
            }
            if let Some(mark) = mark {
                slots.discard(mark);
            }
        });
    }

    /// `readback_writer_blocks_borrow` and `readback_borrow_blocks_writer` on real threads:
    /// a writer and a reader take turns on one slot, many rounds. The bytes of the slot are
    /// played by a word the writer changes only under its mark; a reader reads it twice under
    /// its borrow and never sees it change, nor see bytes the GPU is not done with; a writer
    /// never holds a mark while the reader says it holds a borrow. Each side ends once the other
    /// ended, whatever happened: no test waits for a time.
    #[test]
    fn borrow_and_writer_on_real_threads() {
        const ROUNDS: u64 = 3_000;
        let (slots, slot, values, timelines) = setup(1);
        let queue = timelines.queue(0).must();
        let bytes = AtomicU64::new(0);
        let borrowed = AtomicBool::new(false);
        let writer_done = AtomicBool::new(false);
        let reader_done = AtomicBool::new(false);
        let start = Barrier::new(2);
        let read = std::thread::scope(|scope| {
            scope.spawn(|| {
                let _done = RaiseOnDrop(&writer_done);
                start.wait();
                let mut value = 0;
                while value < ROUNDS && !reader_done.load(Ordering::Acquire) {
                    let Ok(mark) = write(&slots, slot, &values) else {
                        std::hint::spin_loop();
                        continue;
                    };
                    assert!(!borrowed.load(Ordering::SeqCst));
                    value += 1;
                    // The copy writes the slot, then the GPU is done with it.
                    bytes.store(value, Ordering::Release);
                    submit(&slots, mark, queue, value);
                    values.complete(0, value);
                }
            });
            let _done = RaiseOnDrop(&reader_done);
            start.wait();
            let mut read = 0;
            loop {
                let finished = writer_done.load(Ordering::Acquire);
                if let Ok(ReadOutcome::Ready(borrow)) = slots.try_take(slot, &values) {
                    borrowed.store(true, Ordering::SeqCst);
                    let seen = bytes.load(Ordering::Acquire);
                    assert!(values.completed(queue) >= seen);
                    std::hint::spin_loop();
                    assert_eq!(bytes.load(Ordering::Acquire), seen);
                    read = seen;
                    borrowed.store(false, Ordering::SeqCst);
                    drop(borrow);
                }
                if finished {
                    break read;
                }
                std::hint::spin_loop();
            }
        });
        assert_eq!(read, ROUNDS);
    }
}
