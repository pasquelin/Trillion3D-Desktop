//! The readback slots and their borrows: the processor reads only bytes the GPU finished writing,
//! and no batch writes a slot while it is read (`docs/design/gpu.md` §3.13; invariant 2 of §10;
//! P33, P34, P35 and P67 of the audit).
//!
//! Each slot has one state, changed by compare-and-swap on one word: `Free`, `Writing` (a batch
//! encoded writes it), `Written` (that batch is submitted; its queue and value are written before
//! this state, and read after it), `Borrowed` (a borrow reads it), `WritingDropped` and
//! `Dropped` (given up by its requester while a batch still writes it, before or after that
//! batch's submission).
//!
//! 1. Encoding a command that writes the slot asks `Free → Writing` ([`ReadbackSlots::begin_write`]);
//!    a slot in any other state is refused at the encoding (`gpu.readback_in_use`).
//! 2. Submitting that batch does `Writing → Written` ([`ReadbackSlots::submitted`]); throwing
//!    it away does `Writing → Free` ([`ReadbackSlots::discard`], by its [`Marks`] when it dies).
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
//! The bytes of the slots are one buffer of shared memory, cached for the processor, one slot
//! after the other; the GPU writes a slot only by a copy (invariant 2), and the processor reads it
//! only through a borrow.

use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use objc2::runtime::ProtocolObject;
use objc2_metal::MTLBuffer;

use crate::device::DeviceId;
use crate::encode::APPLE_TEXTURE_TO_BUFFER_ALIGNMENT;
use crate::memory::SharedBuffer;
use crate::memory::TextureFormat;
use crate::queue::{NativeQueue, TimelineValues};
use crate::{BridgeError, keep_forever};

/// The memory of the slots: one buffer, `slot_bytes` bytes per slot, one after the other.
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
    /// The bytes that batch copies into the slot, written before `Written` or `Dropped`.
    bytes: AtomicU64,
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
}

/// A readback slot named by its requester: its index and its device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadSlot {
    device: DeviceId,
    index: usize,
}

/// The readback slots of one device, reserved at their creation.
#[derive(Debug)]
pub(crate) struct ReadbackSlots {
    device: DeviceId,
    slots: Box<[ReadbackSlot]>,
    /// The bytes of the slots; none in the tests of the states alone.
    memory: Option<SlotMemory>,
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
    /// `count` slots of the device `device`, all free, without bytes: the states alone.
    #[cfg(test)]
    pub(crate) fn new(device: DeviceId, count: usize) -> Arc<Self> {
        Self::with_memory(device, count, None)
    }

    /// `count` slots of the device `device`, all free, their bytes in `memory`. Allocates once,
    /// at the opening.
    pub(crate) fn with_memory(
        device: DeviceId,
        count: usize,
        memory: Option<SlotMemory>,
    ) -> Arc<Self> {
        Arc::new(Self {
            device,
            memory,
            slots: (0..count)
                .map(|_| ReadbackSlot {
                    state: AtomicU32::new(ReadState::Free as u32),
                    queue: AtomicUsize::new(0),
                    value: AtomicU64::new(0),
                    bytes: AtomicU64::new(0),
                })
                .collect(),
        })
    }

    /// Keeps the buffer of the slots until the end of the process (P4).
    pub(crate) fn keep_memory(&self) -> usize {
        self.memory.as_ref().map_or(0, |memory| {
            keep_forever(&memory.buffer.0);
            1
        })
    }

    /// The offset of `slot` in the buffer of the slots, and its room in bytes.
    pub(crate) fn range_of(&self, slot: ReadSlot) -> Result<(u64, u64), BridgeError> {
        self.slot_of(slot)?;
        let memory = self
            .memory
            .as_ref()
            .ok_or(BridgeError::ReadbackUnavailable)?;
        let index = u64::try_from(slot.index).map_err(|_| BridgeError::OutOfBounds)?;
        let offset = index
            .checked_mul(memory.slot_bytes)
            .ok_or(BridgeError::OutOfBounds)?;
        Ok((offset, memory.slot_bytes))
    }

    /// The buffer of the slots, the destination of the copies into them.
    pub(crate) fn buffer(&self) -> Result<&ProtocolObject<dyn MTLBuffer>, BridgeError> {
        self.memory
            .as_ref()
            .map(|memory| &*memory.buffer.0)
            .ok_or(BridgeError::ReadbackUnavailable)
    }

    /// The bytes the writer of the slot of index `index` copied, for a borrow just granted: read
    /// after the `Acquire` that saw `Written`, which publishes their count.
    fn bytes_of(&self, index: usize) -> &[u8] {
        let Some(memory) = &self.memory else {
            return &[];
        };
        let copied = self.slots[index]
            .bytes
            .load(Ordering::Relaxed)
            .min(memory.slot_bytes);
        let (Ok(start), Ok(length)) = (
            usize::try_from(memory.slot_bytes).map(|bytes| bytes.saturating_mul(index)),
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

    /// The slot of index `index`, refused past the slots (`gpu.out_of_bounds`).
    pub(crate) fn slot(&self, index: usize) -> Result<ReadSlot, BridgeError> {
        if index < self.slots.len() {
            Ok(ReadSlot {
                device: self.device,
                index,
            })
        } else {
            Err(BridgeError::OutOfBounds)
        }
    }

    #[inline]
    fn slot_of(&self, slot: ReadSlot) -> Result<&ReadbackSlot, BridgeError> {
        if slot.device != self.device {
            return Err(BridgeError::WrongDevice);
        }
        self.slots.get(slot.index).ok_or(BridgeError::OutOfBounds)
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
        let target = self.slot_of(slot)?;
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
        Ok(WriteMark {
            index: slot.index,
            bytes,
        })
    }

    /// The batch that writes the slot of `mark` is submitted on `queue`, and signals `value` once
    /// done (transition 2): `Writing → Written`, or `WritingDropped → Dropped` if the slot was
    /// given up meanwhile.
    ///
    /// The queue, the value and the bytes copied are written first, then the state with
    /// `Release`: whoever reads the state with `Acquire` reads them.
    pub(crate) fn submitted(&self, mark: WriteMark, queue: NativeQueue, value: u64) {
        let Some(target) = self.slots.get(mark.index) else {
            return;
        };
        target.queue.store(queue.index(), Ordering::Relaxed);
        target.value.store(value, Ordering::Relaxed);
        target.bytes.store(mark.bytes, Ordering::Relaxed);
        if target
            .swap(ReadState::Writing, ReadState::Written, Ordering::Release)
            .is_err()
        {
            // Only giving up moves a slot being written: it is `WritingDropped`.
            let _given_up = target.swap(
                ReadState::WritingDropped,
                ReadState::Dropped,
                Ordering::Release,
            );
        }
    }

    /// The batch that writes the slot of `mark` is thrown away, never submitted: the slot is free
    /// at once, given up or not. `Release`: the end of the batch happens before the next writer.
    pub(crate) fn discard(&self, mark: WriteMark) {
        let Some(target) = self.slots.get(mark.index) else {
            return;
        };
        if target
            .swap(ReadState::Writing, ReadState::Free, Ordering::Release)
            .is_err()
        {
            let _given_up = target.swap(
                ReadState::WritingDropped,
                ReadState::Free,
                Ordering::Release,
            );
        }
    }

    /// Tries to read `slot` (transition 3), without ever waiting: [`ReadOutcome::Ready`] once its
    /// batch is submitted and done on the GPU, [`ReadOutcome::NotYet`] before. Refused if the
    /// slot is borrowed already (`gpu.readback_in_use`), free (`gpu.readback_not_requested`) or
    /// given up (`gpu.readback_abandoned`). The loss of the device, which no slot survives, comes with
    /// its reading (F4, `metal-pont-L2`).
    pub(crate) fn try_take(
        &self,
        slot: ReadSlot,
        values: &dyn TimelineValues,
    ) -> Result<ReadOutcome<'_>, BridgeError> {
        let target = self.slot_of(slot)?;
        match target.state.load(Ordering::Acquire) {
            state if state == ReadState::Written as u32 => {
                if !target.writer_done(values) {
                    return Ok(ReadOutcome::NotYet);
                }
                // `Acquire` again on the swap, which is the one that grants the borrow.
                match target.swap(ReadState::Written, ReadState::Borrowed, Ordering::Acquire) {
                    Ok(()) => Ok(ReadOutcome::Ready(MappedRead {
                        slots: self,
                        index: slot.index,
                        bytes: self.bytes_of(slot.index),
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
        let target = self.slot_of(slot)?;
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
        for target in self.slots.iter() {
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

/// The mark of a batch being encoded that writes a readback slot: its index and the bytes the
/// batch copies. Given to [`ReadbackSlots::submitted`] or [`ReadbackSlots::discard`] once; the
/// [`Marks`] of a batch does it.
#[derive(Debug)]
#[must_use = "a mark is given back by its batch's submission or discard"]
pub(crate) struct WriteMark {
    index: usize,
    bytes: u64,
}

/// The marks of one batch, and the slots they mark. The marks are given back by the submission;
/// a batch thrown away frees its slots when its marks die. The list is reserved by the batch's
/// pool, and its count of the slots moves with it: no count is added or taken per batch.
#[derive(Debug)]
pub(crate) struct Marks {
    slots: Arc<ReadbackSlots>,
    list: Vec<WriteMark>,
}

impl Marks {
    /// The marks of the batches of a pool, `capacity` per batch. Allocates once, at the pool's
    /// creation.
    pub(crate) fn new(slots: Arc<ReadbackSlots>, capacity: usize) -> Self {
        Self {
            slots,
            list: Vec::with_capacity(capacity),
        }
    }

    /// The slots the marks are of.
    #[inline]
    pub(crate) fn slots(&self) -> &ReadbackSlots {
        &self.slots
    }

    /// The batch is thrown away: every mark frees its slot.
    pub(crate) fn discard_all(&mut self) {
        for mark in self.list.drain(..) {
            self.slots.discard(mark);
        }
    }

    /// Whether the reserve of marks is full: one more readback in the batch is refused.
    #[inline]
    pub(crate) fn is_full(&self) -> bool {
        self.list.len() == self.list.capacity()
    }

    /// Keeps a mark: never past the reserve (the caller checked it), so never an allocation.
    #[inline]
    pub(crate) fn keep(&mut self, mark: WriteMark) {
        self.list.push(mark);
    }

    /// The batch is submitted on `queue` and signals `value`: every mark turns `Written`. One
    /// compare-and-swap per mark.
    #[inline]
    pub(crate) fn submitted(&mut self, queue: NativeQueue, value: u64) {
        for mark in self.list.drain(..) {
            self.slots.submitted(mark, queue, value);
        }
    }
}

impl Drop for Marks {
    /// A batch thrown away: its slots are free again.
    fn drop(&mut self) {
        self.discard_all();
    }
}

/// A borrow of a readback slot whose writer is done: while it lives, no batch writing the slot
/// can be encoded. It borrows its device: it cannot outlive it (P5).
#[derive(Debug)]
pub struct MappedRead<'r> {
    slots: &'r ReadbackSlots,
    index: usize,
    bytes: &'r [u8],
}

impl MappedRead<'_> {
    /// The device of the borrow.
    pub fn device(&self) -> DeviceId {
        self.slots.device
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
        self.slots.slots[self.index]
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

    fn setup(count: usize) -> (Arc<ReadbackSlots>, ReadSlot, SharedValues, QueueTimelines) {
        let slots = ReadbackSlots::new(DeviceId::new().must(), count);
        let slot = slots.slot(0).must();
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
        slots.submitted(mark, queue, 3);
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
        slots.submitted(write(&slots, slot, &values).must(), queue, 1);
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
        slots.submitted(write(&slots, slot, &values).must(), first, 5);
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
                loop {
                    if let Ok(mark) = write(&slots, slot, &values) {
                        assert!(values.completed(first) >= 5);
                        slots.discard(mark);
                        return;
                    }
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
        slots.submitted(mark, first, 9);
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
        assert_eq!(other.slot(1), Err(BridgeError::OutOfBounds));
    }

    /// Each refusal of a readback slot has its one code: past the ring, `gpu.out_of_bounds`; no
    /// memory, `gpu.readback_unavailable`; a free slot, `gpu.readback_not_requested`; a slot
    /// given up, `gpu.readback_abandoned`.
    #[test]
    fn readback_refusals_say_what_they_are() {
        let (slots, slot, values, timelines) = setup(1);
        assert_eq!(slots.slot(1), Err(BridgeError::OutOfBounds));
        assert_eq!(slots.range_of(slot), Err(BridgeError::ReadbackUnavailable));
        assert!(matches!(
            slots.try_take(slot, &values),
            Err(BridgeError::ReadbackNotRequested)
        ));
        assert_eq!(slots.abandon(slot), Err(BridgeError::ReadbackNotRequested));
        let queue = timelines.queue(0).must();
        slots.submitted(write(&slots, slot, &values).must(), queue, 1);
        slots.abandon(slot).must();
        assert_eq!(slots.abandon(slot), Err(BridgeError::ReadbackAbandoned));
        assert!(matches!(
            slots.try_take(slot, &values),
            Err(BridgeError::ReadbackAbandoned)
        ));
    }

    /// Every interleaving of a writer (mark, submit), a reader (two tries, then the death of
    /// its borrow), a requester who gives up, and the GPU: a borrow and a mark never live
    /// together, and a borrow is granted only once its writer is done.
    #[test]
    fn borrows_and_writers_in_every_interleaving() {
        interleavings::each(&[2, 3, 1, 1], &mut |schedule| {
            let (slots, slot, values, timelines) = setup(1);
            let queue = timelines.queue(0).must();
            slots.submitted(write(&slots, slot, &values).must(), queue, 1);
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
                                    slots.submitted(mark, queue, 2);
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
                    slots.submitted(mark, queue, value);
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
