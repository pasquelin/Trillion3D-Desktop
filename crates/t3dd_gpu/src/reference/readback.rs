//! The rings of reading back of a device of the reference backend (§3.13), without `unsafe`.
//!
//! **The table.** `gpu.readback.max_rings` places, reserved at the opening; a ring takes a
//! place of its own, its rank, and a rank given back comes again with one generation more. A
//! ring holds its native object, a buffer of kind `Readback` of all its bytes made by the
//! objects of the device and counted as any buffer, and its cases, made at its creation, off
//! the frame.
//!
//! **A case** holds one atomic word of state (free, writing, written, borrowed, abandoned while
//! written or once submitted), the queue and the value of its writer, written before the state
//! passes to written (release) and read after it (acquire), the link to the next case of its
//! batch, and its bytes under a lock that is never disputed: its state already gives one writer
//! or one reader, the lock is there only so that the language proves it. The encoding takes a
//! case from free to writing and puts it at the head of the chain of its batch; the submission
//! and the discard follow the chain, each link read before the state of its case changes.
//! A free case may carry, in its word of state, the mark of a case never written: put when the
//! encoding skips a read back whose case is free (or abandoned by a writer that is done, freed
//! first), when a discard takes a case from writing to free, and when a submission ends a case
//! whose copy its execution skipped (its source released since the encoding); taken off once, by a
//! compare-exchange, by the reading or the abandon that says it, or by a new writer (the filet).
//! A reading borrows a written case once its queue reached its value, lends its bytes, then
//! frees it by a guard that runs even when the reader panics; a callback that submits on the
//! same device never takes the lock of a borrowed case, which no writer can aim at.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::backend::objects::{CreateRequest, NativeQueue, NativeSlot, NotYet};
use crate::backend::submit::{ReadRingId, SlotRead};
use crate::memory::heap::account_and_name;
use crate::memory::kinds::{BufferDesc, BufferUsage, MemoryKind};
use crate::model::error::GpuError;
use crate::reference::retire::ReferenceObjects;
use crate::retire::widen;

/// Fixed (format): the link that ends a chain of cases.
pub(super) const CHAIN_END: u64 = u64::MAX;
/// Fixed (format): the account and the name of the native objects of the rings.
const READBACK_ACCOUNT: &str = "gpu.readback";

/// Fixed (structure): a case nothing is asked of.
const FREE: u32 = 0;
/// Fixed (structure): a case a batch encoded writes.
const WRITING: u32 = 1;
/// Fixed (structure): a case whose batch is submitted.
const WRITTEN: u32 = 2;
/// Fixed (structure): a case a reader holds.
const BORROWED: u32 = 3;
/// Fixed (structure): a case abandoned while its batch is not submitted yet.
const WRITING_DROPPED: u32 = 4;
/// Fixed (structure): a case abandoned once its batch is submitted.
const DROPPED: u32 = 5;
/// Fixed (structure): the bit of the mark of a free case never written, in its word of state,
/// so that the mark is ordered with the state.
const UNWRITTEN: u32 = 1 << 8;
/// Fixed (structure): a free case marked never written.
const FREE_UNWRITTEN: u32 = FREE | UNWRITTEN;

/// The link to the case `slot` of the ring `rank`.
fn link(rank: u32, slot: u32) -> u64 {
    u64::from(rank) << u32::BITS | u64::from(slot)
}

/// The ring and the case a link names.
fn unlink(link: u64) -> (u32, u32) {
    let (high, low) = (link >> u32::BITS, link & u64::from(u32::MAX));
    (
        u32::try_from(high).unwrap_or(u32::MAX),
        u32::try_from(low).unwrap_or(u32::MAX),
    )
}

/// Takes off the mark of `case`, free and never written, by one compare-exchange: whether this
/// call took it, so that a mark is said once.
fn take_mark(case: &Case) -> bool {
    case.state
        .compare_exchange(FREE_UNWRITTEN, FREE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

/// One case of a ring.
#[derive(Debug)]
struct Case {
    state: AtomicU32,
    queue: AtomicU32,
    value: AtomicU64,
    next: AtomicU64,
    /// Whether the execution of its read back copied its source: set by the copy, taken by the
    /// end of its chain, both on the thread of the submission.
    copied: AtomicBool,
    bytes: Mutex<Box<[u8]>>,
}

/// A ring: its native object and its cases.
#[derive(Debug)]
pub(super) struct ReadRing {
    native: NativeSlot,
    slot_bytes: u64,
    /// For the tests: the bytes from the start of a case to the start of the next in its native
    /// object, its bytes rounded up to the step of the offset of a copy from a texture to a
    /// buffer.
    #[cfg(test)]
    slot_step: u64,
    cases: Box<[Case]>,
    /// Its cases abandoned once submitted.
    dropped: AtomicU32,
    /// Taken by its release: an encoding that finds it set gives its case back.
    closing: AtomicBool,
}

impl ReadRing {
    /// The case `slot`, or `gpu.out_of_bounds`.
    fn case(&self, slot: u32) -> Result<&Case, GpuError> {
        self.cases.get(widen(slot)).ok_or(GpuError::OutOfBounds {
            what: "a case of a ring of reading back",
        })
    }

    /// Copies what `write` writes into the bytes of the case `slot`, under its lock: what the
    /// execution of a read back does. A copy done marks the case copied.
    pub(super) fn write(
        &self,
        slot: u32,
        write: impl FnOnce(&mut [u8]) -> Option<()>,
    ) -> Option<()> {
        let case = self.cases.get(widen(slot))?;
        let mut bytes = case.bytes.lock().unwrap_or_else(PoisonError::into_inner);
        write(&mut bytes)?;
        // Relaxed: read by the end of its chain, after, on this thread.
        case.copied.store(true, Ordering::Relaxed);
        Some(())
    }
}

/// A place of the table.
#[derive(Debug, Default)]
struct Place {
    generation: u32,
    ring: Option<Arc<ReadRing>>,
    /// The native object of a ring given back whose release waits for the card: the place is
    /// taken again only once it is released.
    retiring: Option<NativeSlot>,
}

/// Frees a borrowed case when dropped: after its reader, even when the reader panics.
struct FreeOnDrop<'c>(&'c AtomicU32);

impl Drop for FreeOnDrop<'_> {
    fn drop(&mut self) {
        // Release: the reading of the bytes happens before a writer takes the case again
        // (acquire).
        self.0.store(FREE, Ordering::Release);
    }
}

/// The rings of reading back of a device of the reference backend: see the module.
#[derive(Debug)]
pub(super) struct ReferenceReadback {
    places: Box<[Mutex<Place>]>,
    /// What the service point has to do, in one word: the cases of the device abandoned once
    /// submitted, and the places whose native object waits for its release. Nothing is
    /// visited while it is zero.
    pending: AtomicU32,
}

impl ReferenceReadback {
    /// A table of `max_rings` places, reserved now, off the frame.
    pub(super) fn new(max_rings: NonZeroU32) -> Self {
        Self {
            places: (0..max_rings.get())
                .map(|_| Mutex::new(Place::default()))
                .collect(),
            pending: AtomicU32::new(0),
        }
    }

    /// The place `rank`, locked.
    fn place(&self, rank: u32) -> Option<MutexGuard<'_, Place>> {
        Some(
            self.places
                .get(widen(rank))?
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// The live ring of the rank `rank`, whatever its generation: what a chain names, whose
    /// ring cannot be given back while a case of it is writing.
    pub(super) fn ring(&self, rank: u32) -> Option<Arc<ReadRing>> {
        self.place(rank)?.ring.clone()
    }

    /// Whether `id` names a live ring: its place read, the ring not taken.
    pub(super) fn is_live(&self, id: ReadRingId) -> bool {
        self.place(id.rank())
            .is_some_and(|place| place.generation == id.generation() && place.ring.is_some())
    }

    /// The live ring `id`, or `gpu.stale_handle`.
    fn ring_of(&self, id: ReadRingId) -> Result<Arc<ReadRing>, GpuError> {
        let stale = GpuError::StaleHandle {
            object: "readback ring",
        };
        let place = self.place(id.rank()).ok_or(stale)?;
        if place.generation != id.generation() {
            return Err(stale);
        }
        place.ring.clone().ok_or(stale)
    }

    /// Makes a ring of `slots` cases of `slot_bytes` bytes, its native object made by
    /// `objects`: each case starts on a multiple of `step`, the step of the offset of a copy from
    /// a texture to a buffer of the profile (`docs/design/gpu.md` amendment 29 line 2), so that a
    /// reading of a texture into a case has no offset to check.
    pub(super) fn create(
        &self,
        objects: &ReferenceObjects,
        slots: u32,
        slot_bytes: u64,
        step: u64,
    ) -> Result<ReadRingId, GpuError> {
        if slots == 0 || slot_bytes == 0 {
            return Err(GpuError::InvalidDescription {
                reason: "a ring of reading back has cases and bytes",
            });
        }
        let slot_step =
            slot_bytes
                .checked_next_multiple_of(step.max(1))
                .ok_or(GpuError::OutOfBounds {
                    what: "the bytes of a ring of reading back",
                })?;
        let total = u64::from(slots)
            .checked_mul(slot_step)
            .ok_or(GpuError::OutOfBounds {
                what: "the bytes of a ring of reading back",
            })?;
        let case_bytes = usize::try_from(slot_bytes).map_err(|_| GpuError::OutOfBounds {
            what: "the bytes of a case of reading back",
        })?;
        let found = self.places.iter().enumerate().find_map(|(rank, place)| {
            let held = place.lock().unwrap_or_else(PoisonError::into_inner);
            (held.ring.is_none() && held.retiring.is_none()).then_some((rank, held))
        });
        let Some((rank, mut place)) = found else {
            return Err(GpuError::TableFull {
                table: "readback rings",
                capacity: u32::try_from(self.places.len()).unwrap_or(u32::MAX),
                setting: "gpu.readback.max_rings",
            });
        };
        let (account, name) = account_and_name(READBACK_ACCOUNT)?;
        let desc = BufferDesc {
            bytes: total,
            kind: MemoryKind::Readback,
            usage: BufferUsage::COPY_DESTINATION,
            account,
            name,
        };
        let native = objects.create(&CreateRequest::Buffer {
            desc: &desc,
            at: None,
            upload_ring: false,
        })?;
        let cases = (0..slots)
            .map(|_| Case {
                state: AtomicU32::new(FREE),
                queue: AtomicU32::new(0),
                value: AtomicU64::new(0),
                next: AtomicU64::new(CHAIN_END),
                copied: AtomicBool::new(false),
                bytes: Mutex::new(vec![0; case_bytes].into_boxed_slice()),
            })
            .collect();
        place.ring = Some(Arc::new(ReadRing {
            native,
            slot_bytes,
            #[cfg(test)]
            slot_step,
            cases,
            dropped: AtomicU32::new(0),
            closing: AtomicBool::new(false),
        }));
        Ok(ReadRingId::new(
            u32::try_from(rank).unwrap_or(u32::MAX),
            place.generation,
        ))
    }

    /// For the tests: where the case `slot` of the live ring `id` starts in its native object.
    #[cfg(test)]
    pub(super) fn slot_start(&self, id: ReadRingId, slot: u32) -> Option<u64> {
        let ring = self.ring_of(id).ok()?;
        (slot < u32::try_from(ring.cases.len()).ok()?)
            .then(|| ring.slot_step.saturating_mul(u64::from(slot)))
    }

    /// Counts a case of `ring` that passed to abandoned once submitted: on its ring and on what
    /// the service point has to do.
    fn note_dropped(&self, ring: &ReadRing) {
        ring.dropped.fetch_add(1, Ordering::Relaxed);
        self.pending.fetch_add(1, Ordering::Relaxed);
    }

    /// Frees the case `case` of `ring` when it is abandoned and its writer is done: the value
    /// noted read on the counter of its queue, then abandoned to free. Whether it is free.
    fn free_dropped(&self, objects: &ReferenceObjects, ring: &ReadRing, case: &Case) -> bool {
        if case.state.load(Ordering::Acquire) != DROPPED {
            return false;
        }
        // Relaxed: ordered after the acquire load of the state, which their release store
        // published.
        let queue = NativeQueue(case.queue.load(Ordering::Relaxed));
        if objects.completed(queue) < case.value.load(Ordering::Relaxed) {
            return false;
        }
        let freed = case
            .state
            .compare_exchange(DROPPED, FREE, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok();
        if freed {
            ring.dropped.fetch_sub(1, Ordering::Relaxed);
            self.pending.fetch_sub(1, Ordering::Relaxed);
        }
        freed
    }

    /// Gives the ring `id` back, once no case of it is held: its abandoned cases whose writer
    /// is done freed first; its native object retired and released, or released at a later
    /// service point when the card has not reached it yet.
    pub(super) fn release(
        &self,
        objects: &ReferenceObjects,
        id: ReadRingId,
    ) -> Result<(), GpuError> {
        let ring = self.ring_of(id)?;
        // SeqCst with the encoding: either it sees the ring closing, or this sees its case
        // writing.
        if ring
            .closing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(GpuError::StaleHandle {
                object: "readback ring",
            });
        }
        for case in &ring.cases {
            self.free_dropped(objects, &ring, case);
        }
        if ring
            .cases
            .iter()
            .any(|case| case.state.load(Ordering::SeqCst) & !UNWRITTEN != FREE)
        {
            ring.closing.store(false, Ordering::SeqCst);
            return Err(GpuError::ReadbackInUse);
        }
        let mut place = self.place(id.rank()).ok_or(GpuError::StaleHandle {
            object: "readback ring",
        })?;
        place.ring = None;
        place.generation = place.generation.wrapping_add(1);
        objects.retire(ring.native)?;
        if objects.release(ring.native) == Err(NotYet) {
            place.retiring = Some(ring.native);
            self.pending.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Takes the case `slot` of the ring `id` for a writer of `bytes`, free to writing, or
    /// abandoned and done to free then writing: its ring, to chain it.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle` for a ring given back or closing; `gpu.out_of_bounds` for a case
    /// outside the ring or more bytes than it holds; `gpu.readback_in_use` for a case held.
    pub(super) fn begin_write(
        &self,
        objects: &ReferenceObjects,
        id: ReadRingId,
        slot: u32,
        bytes: u64,
    ) -> Result<Arc<ReadRing>, GpuError> {
        let ring = self.ring_of(id)?;
        let case = ring.case(slot)?;
        // The size of the ring, never the lock of the case: a reader may hold it.
        if bytes > ring.slot_bytes {
            return Err(GpuError::OutOfBounds {
                what: "a read back past the bytes of a case",
            });
        }
        self.free_dropped(objects, &ring, case);
        // SeqCst: see `release`. A mark found takes itself off (the filet): the case is not
        // given back to the layer for it.
        let taken = [FREE, FREE_UNWRITTEN].into_iter().find(|free| {
            case.state
                .compare_exchange(*free, WRITING, Ordering::SeqCst, Ordering::Relaxed)
                .is_ok()
        });
        let Some(taken) = taken else {
            return Err(GpuError::ReadbackInUse);
        };
        if ring.closing.load(Ordering::SeqCst) {
            // Back as it was, its mark of a case never written kept for its ticket.
            case.state.store(taken, Ordering::SeqCst);
            return Err(GpuError::StaleHandle {
                object: "readback ring",
            });
        }
        Ok(ring)
    }

    /// Marks the case `slot` of the ring `id` never written, its command skipped at the
    /// encoding: when it is free, or abandoned by a writer that is done, freed first. A case
    /// held otherwise (the filet of a case still at an old writer) is left unmarked.
    pub(super) fn mark_unwritten(&self, objects: &ReferenceObjects, id: ReadRingId, slot: u32) {
        let Ok(ring) = self.ring_of(id) else {
            return;
        };
        let Ok(case) = ring.case(slot) else {
            return;
        };
        self.free_dropped(objects, &ring, case);
        // The case belongs to this ticket: the layer gave it to no other.
        let _ =
            case.state
                .compare_exchange(FREE, FREE_UNWRITTEN, Ordering::AcqRel, Ordering::Relaxed);
    }

    /// Puts the case `slot` of the ring `rank`, writing, at the head of the chain `head`: the
    /// new head.
    pub(super) fn chain(ring: &ReadRing, rank: u32, slot: u32, head: u64) -> u64 {
        if let Some(case) = ring.cases.get(widen(slot)) {
            // Relaxed: the case belongs to this writer alone while it is writing; the release
            // of its state publishes the link.
            case.next.store(head, Ordering::Relaxed);
        }
        link(rank, slot)
    }

    /// Ends the chain that starts at `head`: each case passes to written, or abandoned once
    /// submitted, with `submitted`, the queue and the value of its batch; to free when the
    /// batch ends without a submission (`None`), or when its execution skipped its copy. Each
    /// link is read before its case changes.
    pub(super) fn end_chain(&self, mut head: u64, batch: Option<(NativeQueue, u64)>) {
        while head != CHAIN_END {
            let (rank, slot) = unlink(head);
            let Some(ring) = self.ring(rank) else {
                return;
            };
            let Some(case) = ring.cases.get(widen(slot)) else {
                return;
            };
            // Read before the state changes: once the case leaves writing, another batch may
            // take it and write its link.
            head = case.next.swap(CHAIN_END, Ordering::Relaxed);
            // Relaxed: set by the execution of the submission, before, on this thread. A copy
            // skipped ends the case as a batch never submitted: never written.
            let copied = case.copied.swap(false, Ordering::Relaxed);
            let submitted = batch.filter(|_| copied);
            if let Some((queue, value)) = submitted {
                // Relaxed: published by the release exchange of the state below.
                case.queue.store(queue.0, Ordering::Relaxed);
                case.value.store(value, Ordering::Relaxed);
            }
            let mut state = case.state.load(Ordering::Relaxed);
            loop {
                let after = match (state, submitted) {
                    (WRITING, Some(_)) => WRITTEN,
                    (WRITING_DROPPED, Some(_)) => DROPPED,
                    // Its ticket is told once that it was never written.
                    (WRITING, None) => FREE_UNWRITTEN,
                    // Its requester gave the case back to the layer already.
                    (WRITING_DROPPED, None) => FREE,
                    _ => break,
                };
                // Release: the queue, the value and the bytes the execution copied are seen by
                // whoever reads the new state (acquire).
                match case.state.compare_exchange_weak(
                    state,
                    after,
                    Ordering::Release,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        if after == DROPPED {
                            self.note_dropped(&ring);
                        }
                        break;
                    }
                    Err(now) => state = now,
                }
            }
        }
    }

    /// Reads the case `slot` of the ring `id` without waiting: see the module.
    pub(super) fn read(
        &self,
        objects: &ReferenceObjects,
        id: ReadRingId,
        slot: u32,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<SlotRead, GpuError> {
        let ring = self.ring_of(id)?;
        let case = ring.case(slot)?;
        // Acquire: the queue, the value and the bytes of the writer are seen with its state.
        match case.state.load(Ordering::Acquire) {
            FREE => return Err(GpuError::ReadbackNotRequested),
            FREE_UNWRITTEN if take_mark(case) => return Ok(SlotRead::Unwritten),
            FREE_UNWRITTEN => return Err(GpuError::ReadbackNotRequested),
            WRITING => return Ok(SlotRead::NotYet),
            BORROWED => return Err(GpuError::ReadbackInUse),
            WRITTEN => {}
            _ => return Err(GpuError::ReadbackAbandoned),
        }
        let queue = NativeQueue(case.queue.load(Ordering::Relaxed));
        if objects.completed(queue) < case.value.load(Ordering::Relaxed) {
            return Ok(SlotRead::NotYet);
        }
        if case
            .state
            .compare_exchange(WRITTEN, BORROWED, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            // Abandoned or read meanwhile: as if read after it.
            return match case.state.load(Ordering::Acquire) {
                FREE => Err(GpuError::ReadbackNotRequested),
                BORROWED => Err(GpuError::ReadbackInUse),
                _ => Err(GpuError::ReadbackAbandoned),
            };
        }
        let _freed = FreeOnDrop(&case.state);
        let bytes = case.bytes.lock().unwrap_or_else(PoisonError::into_inner);
        read(&bytes);
        // The lock is given back before the case is free: `_freed` drops after `bytes`.
        drop(bytes);
        Ok(SlotRead::Read)
    }

    /// Abandons the case `slot` of the ring `id`: writing to abandoned while written, written
    /// to abandoned once submitted.
    pub(super) fn abandon(&self, id: ReadRingId, slot: u32) -> Result<(), GpuError> {
        let ring = self.ring_of(id)?;
        let case = ring.case(slot)?;
        let mut state = case.state.load(Ordering::Relaxed);
        loop {
            let after = match state {
                WRITING => WRITING_DROPPED,
                WRITTEN => DROPPED,
                FREE_UNWRITTEN if take_mark(case) => return Ok(()),
                FREE | FREE_UNWRITTEN => return Err(GpuError::ReadbackNotRequested),
                BORROWED => return Err(GpuError::ReadbackInUse),
                _ => return Err(GpuError::ReadbackAbandoned),
            };
            match case.state.compare_exchange_weak(
                state,
                after,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    if after == DROPPED {
                        self.note_dropped(&ring);
                    }
                    return Ok(());
                }
                Err(now) => state = now,
            }
        }
    }

    /// The service point: frees the abandoned cases whose writer is done, and releases the
    /// native objects of the rings given back that the card has reached. Nothing is visited
    /// while nothing is abandoned nor waits for its release: one word read. Otherwise each
    /// place is visited under its lock, never disputed, on the thread of the service point.
    pub(super) fn service(&self, objects: &ReferenceObjects) {
        if self.pending.load(Ordering::Relaxed) == 0 {
            return;
        }
        for place in &self.places {
            let mut held = place.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(native) = held.retiring
                && objects.release(native) != Err(NotYet)
            {
                held.retiring = None;
                self.pending.fetch_sub(1, Ordering::Relaxed);
            }
            let ring = held.ring.clone();
            drop(held);
            let Some(ring) = ring.filter(|ring| ring.dropped.load(Ordering::Relaxed) != 0) else {
                continue;
            };
            for case in &ring.cases {
                self.free_dropped(objects, &ring, case);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::objects::ObjectBackend;
    use crate::backend::submit::{
        BatchKind, BatchList, EncodeReport, NativeBatch, SkipReason, SubmitBackend,
    };
    use crate::device::GpuDevice;
    use crate::memory::kinds::DeviceObject;
    use crate::model::handles::BufferId;
    use crate::queue::QueueRole;
    use crate::readback::{ReadOutcome, ReadRefused, ReadSource, ReadTicket, ReadbackRing};
    use crate::retire::tests::{buffer_desc, device, reference};
    use crate::tape::format::{BufferRange, BufferRef};
    use crate::tape::recorder::{CommandTape, PassHeader, PassRegion};

    /// Fixed (test): the main native queue of the reference.
    const MAIN: NativeQueue = NativeQueue(0);
    /// Fixed (test): the bytes a read back of these tests copies.
    const BYTES: u64 = 64;
    /// Fixed (test): the word the source of these tests repeats.
    const PATTERN: u32 = 0x5A3C_96E1;
    /// The header of a pass of copies of these tests, on the main queue.
    const HEADER: PassHeader<'static> = PassHeader {
        pass: 7,
        queue: QueueRole::Main,
        region: PassRegion::without(),
        accesses: &[],
    };

    /// A buffer of `BYTES` bytes filled with `PATTERN`, the fill executed, a source of copies.
    fn source(device: &GpuDevice) -> BufferId {
        let desc = buffer_desc(BYTES);
        let desc = BufferDesc {
            usage: desc.usage.with(BufferUsage::COPY_SOURCE),
            ..desc
        };
        let buffer = device
            .create_buffer(&desc, None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        let fill = tape(device, |pass| pass.fill_buffer(whole(buffer), PATTERN));
        let (batch, _) = encoded(device, &[&fill]);
        assert!(submitted(device, batch).is_ok());
        buffer
    }

    /// The whole of `buffer`.
    fn whole(buffer: BufferId) -> BufferRange {
        BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset: 0,
            bytes: BYTES,
        }
    }

    /// A tape of a pass of copies on `device`, what `record` writes.
    fn tape(
        device: &GpuDevice,
        record: impl FnOnce(&mut crate::tape::recorder::PassRecorder<'_>),
    ) -> CommandTape {
        tape_on(device, &HEADER, record)
    }

    /// A tape of the pass `header` on `device`, what `record` writes.
    fn tape_on(
        device: &GpuDevice,
        header: &PassHeader,
        record: impl FnOnce(&mut crate::tape::recorder::PassRecorder<'_>),
    ) -> CommandTape {
        let mut recorder = device
            .begin_copy(header)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        record(&mut recorder);
        recorder
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"))
    }

    /// A tape that reads `buffer` back into `ring`, and its ticket.
    fn read_tape(
        device: &GpuDevice,
        ring: &ReadbackRing,
        buffer: BufferId,
    ) -> (CommandTape, ReadTicket) {
        read_tape_on(device, &HEADER, ring, buffer)
    }

    /// A tape of the pass `header` that reads `buffer` back into `ring`, and its ticket.
    fn read_tape_on(
        device: &GpuDevice,
        header: &PassHeader,
        ring: &ReadbackRing,
        buffer: BufferId,
    ) -> (CommandTape, ReadTicket) {
        let mut ticket = None;
        let tape = tape_on(device, header, |pass| {
            ticket = pass
                .read_back(ring, ReadSource::Buffer(whole(buffer)))
                .map_err(|error| panic!("a read back: {error}"))
                .ok();
        });
        (tape, ticket.unwrap_or_else(|| panic!("a ticket")))
    }

    /// Encodes `tapes` into a new batch of the image on the main queue.
    fn encoded(device: &GpuDevice, tapes: &[&CommandTape]) -> (NativeBatch, EncodeReport) {
        encoded_on(device, MAIN, tapes)
    }

    /// Encodes `tapes` into a new batch of the image on the native queue `queue`.
    fn encoded_on(
        device: &GpuDevice,
        queue: NativeQueue,
        tapes: &[&CommandTape],
    ) -> (NativeBatch, EncodeReport) {
        let mut batch = NativeBatch::empty(BatchKind::Image, queue);
        let report = reference(device).encode(
            tapes,
            &device.handles(),
            0,
            crate::HeadCuts::NONE,
            &mut batch,
        );
        (batch, report)
    }

    /// Submits `batch` alone on the main queue: the value it signals.
    fn submitted(device: &GpuDevice, batch: NativeBatch) -> Result<u64, GpuError> {
        submitted_on(device, MAIN, batch)
    }

    /// Submits `batch` alone on the native queue `queue`: the value it signals.
    fn submitted_on(
        device: &GpuDevice,
        queue: NativeQueue,
        batch: NativeBatch,
    ) -> Result<u64, GpuError> {
        let mut list = BatchList::with_capacity(1);
        assert!(list.push(batch).is_ok());
        reference(device).submit(queue, &mut list, &[])
    }

    /// Discards `batch`, never submitted.
    fn discarded(device: &GpuDevice, batch: NativeBatch) {
        let mut list = BatchList::with_capacity(1);
        assert!(list.push(batch).is_ok());
        assert!(reference(device).discard(&mut list).is_ok());
    }

    /// A ring of `slots` cases of `BYTES` bytes on `device`.
    fn ring(device: &GpuDevice, slots: u32) -> ReadbackRing {
        device
            .create_readback_ring(slots, BYTES)
            .unwrap_or_else(|error| panic!("a ring: {error}"))
    }

    /// Whether every word of `bytes` is `PATTERN`.
    fn is_pattern(bytes: &[u8]) -> bool {
        let (words, rest) = bytes.as_chunks::<{ size_of::<u32>() }>();
        bytes.len() == usize::try_from(BYTES).unwrap_or(0)
            && rest.is_empty()
            && words.iter().all(|word| *word == PATTERN.to_le_bytes())
    }

    #[test]
    fn a_writer_turned_back_by_a_closing_ring_keeps_the_mark_of_its_case() {
        let device = device(&DeviceOptions::default());
        let reference = reference(&device);
        let readback = &reference.readback;
        let id = readback
            .create(&reference.objects, 1, BYTES, 1)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        readback.mark_unwritten(&reference.objects, id, 0);
        let ring = readback
            .ring_of(id)
            .unwrap_or_else(|error| panic!("{error}"));
        // A release refused meanwhile: the ring closing while the writer takes its case.
        ring.closing.store(true, Ordering::SeqCst);
        assert!(matches!(
            readback.begin_write(&reference.objects, id, 0, BYTES),
            Err(GpuError::StaleHandle { .. })
        ));
        assert_eq!(
            ring.cases[0].state.load(Ordering::SeqCst),
            FREE_UNWRITTEN,
            "its ticket still told it was never written"
        );
    }

    #[test]
    fn a_slot_is_read_once_its_writer_is_done() {
        let device = device(&DeviceOptions::default());
        let buffer = source(&device);
        let ring = ring(&device, 4);
        reference(&device).hold_queue(MAIN, true);
        let (copy, ticket) = read_tape(&device, &ring, buffer);
        let (batch, report) = encoded(&device, &[&copy]);
        assert_eq!(report.commands, 1);
        let value = submitted(&device, batch).unwrap_or_else(|error| panic!("{error}"));
        let mut calls = 0;
        let mut read = Vec::new();
        let mut reader = |bytes: &[u8]| {
            calls += 1;
            read = bytes.to_vec();
        };
        let Ok(ReadOutcome::NotYet(ticket)) = ring.try_take(&device, ticket, &mut reader) else {
            panic!("not yet, the ticket given back");
        };
        reference(&device).simulate_progress(MAIN, value);
        assert_eq!(
            ring.try_take(&device, ticket, &mut reader),
            Ok(ReadOutcome::Ready)
        );
        assert_eq!(
            calls, 1,
            "the reader is called once, after the writer is done"
        );
        assert!(is_pattern(&read), "the reader receives the copy: {read:?}");
        assert_eq!(ring.free_slots(), 4, "the case is free again");
    }

    #[test]
    fn a_refused_ticket_is_an_error_not_an_outcome() {
        let device = device(&DeviceOptions::default());
        let elsewhere = crate::retire::tests::device(&DeviceOptions::default());
        let buffer = source(&device);
        let (ring, other) = (ring(&device, 2), ring(&device, 2));
        let (copy, ticket) = read_tape(&device, &ring, buffer);
        let (batch, _) = encoded(&device, &[&copy]);
        assert!(submitted(&device, batch).is_ok());
        let calls = core::cell::Cell::new(0);
        let mut reader = |_: &[u8]| calls.set(calls.get() + 1);
        let free = (ring.free_slots(), other.free_slots());
        let ticket = match other.try_take(&device, ticket, &mut reader) {
            Err(ReadRefused {
                error: GpuError::UsageMismatch { .. },
                ticket,
            }) => ticket,
            outcome => panic!("a ticket of another ring is refused: {outcome:?}"),
        };
        let ticket = match ring.try_take(&elsewhere, ticket, &mut reader) {
            Err(ReadRefused {
                error: GpuError::WrongDevice { .. },
                ticket,
            }) => ticket,
            outcome => panic!("a ticket on another device is refused: {outcome:?}"),
        };
        assert_eq!(calls.get(), 0, "the reader is not called");
        assert_eq!((ring.free_slots(), other.free_slots()), free);
        assert_eq!(
            ring.try_take(&device, ticket, &mut reader),
            Ok(ReadOutcome::Ready),
            "the ticket given back is read"
        );
    }

    #[test]
    fn readback_borrow_blocks_writer() {
        let device = device(&DeviceOptions::default());
        let buffer = source(&device);
        let ring = ring(&device, 1);
        let (copy, ticket) = read_tape(&device, &ring, buffer);
        let (batch, _) = encoded(&device, &[&copy]);
        assert!(submitted(&device, batch).is_ok());
        let mut during = None;
        let slot = ticket.slot();
        let outcome = ring.try_take(&device, ticket, &mut |_| {
            // The case borrowed is given to a writer as the filet would: the realization
            // refuses it.
            ring.put_back(slot);
            let (writer, _) = read_tape(&device, &ring, buffer);
            let (batch, report) = encoded(&device, &[&writer]);
            discarded(&device, batch);
            during = Some(report);
        });
        assert_eq!(outcome, Ok(ReadOutcome::Ready));
        let report = during.unwrap_or_else(|| panic!("the reader ran"));
        assert_eq!(report.commands, 0);
        assert_eq!(report.skipped[SkipReason::Faulty as usize], 1);
        assert_eq!(report.first_skip, Some(GpuError::ReadbackInUse));
    }

    #[test]
    fn a_panicking_reader_frees_its_slot() {
        let device = device(&DeviceOptions::default());
        let buffer = source(&device);
        let ring = ring(&device, 1);
        let (copy, ticket) = read_tape(&device, &ring, buffer);
        let (batch, _) = encoded(&device, &[&copy]);
        assert!(submitted(&device, batch).is_ok());
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            ring.try_take(&device, ticket, &mut |_| panic!("a reader at fault"))
        }));
        assert!(panicked.is_err());
        assert_eq!(ring.free_slots(), 1, "the layer has its case back");
        let (writer, _) = read_tape(&device, &ring, buffer);
        let (batch, report) = encoded(&device, &[&writer]);
        assert_eq!(report.commands, 1, "a writer takes the case: {report:?}");
        assert!(submitted(&device, batch).is_ok());
    }

    #[test]
    fn discarded_batch_frees_its_readback_slots() {
        let device = device(&DeviceOptions::default());
        let buffer = source(&device);
        let first = ring(&device, 1);
        let second = ring(&device, 1);
        let (one, one_ticket) = read_tape(&device, &first, buffer);
        let (two, two_ticket) = read_tape(&device, &second, buffer);
        let (batch, report) = encoded(&device, &[&one, &two]);
        assert_eq!(report.commands, 2);
        discarded(&device, batch);
        for (ring, ticket) in [(&first, one_ticket), (&second, two_ticket)] {
            assert_eq!(
                ring.try_take(&device, ticket, &mut |_| ()),
                Ok(ReadOutcome::Unwritten),
                "each case of the chain is free, marked never written"
            );
            assert_eq!(ring.free_slots(), 1, "the layer has its case back");
        }
        let (again, _) = read_tape(&device, &first, buffer);
        let (_, report) = encoded(&device, &[&again]);
        assert_eq!(report.commands, 1, "a writer takes the case again");
    }

    /// A tape that tries to read `buffer` back into `ring`, and what its recording said.
    fn try_read(
        device: &GpuDevice,
        ring: &ReadbackRing,
        buffer: BufferId,
    ) -> (CommandTape, Result<ReadTicket, GpuError>) {
        let mut ticket = Err(GpuError::ReadbackNotRequested);
        let tape = tape(device, |pass| {
            ticket = pass.read_back(ring, ReadSource::Buffer(whole(buffer)));
        });
        (tape, ticket)
    }

    #[test]
    fn a_case_never_written_comes_back_once() {
        let device = device(&DeviceOptions::default());
        let (gone, buffer) = (source(&device), source(&device));
        let ring = ring(&device, 1);
        // A read of a buffer released between its recording and its encoding: skipped.
        let (copy, ticket) = read_tape(&device, &ring, gone);
        assert!(device.destroy(DeviceObject::Buffer(gone)).is_ok());
        device.serve_objects();
        let (batch, report) = encoded(&device, &[&copy]);
        assert_eq!(report.commands, 0, "{report:?}");
        assert!(submitted(&device, batch).is_ok());
        let mut calls = 0;
        assert_eq!(
            ring.try_take(&device, ticket, &mut |_| calls += 1),
            Ok(ReadOutcome::Unwritten)
        );
        assert_eq!(calls, 0, "the reader is not called");
        // A new read takes the case; the next finds none: it is not twice in the queue.
        let (again, taken) = try_read(&device, &ring, buffer);
        assert!(taken.is_ok(), "{taken:?}");
        assert_eq!(
            try_read(&device, &ring, buffer).1,
            Err(GpuError::ReadbackFull { slots: 1 })
        );
        // The case of a batch discarded, given back by its abandon.
        let (batch, report) = encoded(&device, &[&again]);
        assert_eq!(report.commands, 1);
        discarded(&device, batch);
        let taken = taken.unwrap_or_else(|error| panic!("{error}"));
        assert!(ring.abandon(&device, taken).is_ok());
        assert!(try_read(&device, &ring, buffer).1.is_ok());
        assert_eq!(
            try_read(&device, &ring, buffer).1,
            Err(GpuError::ReadbackFull { slots: 1 })
        );
    }

    #[test]
    fn an_abandoned_slot_is_freed_at_the_service_point() {
        let device = device(&DeviceOptions::default());
        let buffer = source(&device);
        let ring = ring(&device, 1);
        reference(&device).hold_queue(MAIN, true);
        let (copy, ticket) = read_tape(&device, &ring, buffer);
        let (batch, _) = encoded(&device, &[&copy]);
        let value = submitted(&device, batch).unwrap_or_else(|error| panic!("{error}"));
        let slot = ticket.slot();
        assert!(ring.abandon(&device, ticket).is_ok());
        let state = || reference(&device).read_slot(ring.id(), slot, &mut |_| ());
        device.serve_objects();
        assert_eq!(
            state(),
            Err(GpuError::ReadbackAbandoned),
            "abandoned while its copy runs"
        );
        reference(&device).simulate_progress(MAIN, value);
        device.serve_objects();
        assert_eq!(
            state(),
            Err(GpuError::ReadbackNotRequested),
            "free once its writer is done"
        );
        assert!(device.release_readback_ring(&ring).is_ok());
    }

    #[test]
    fn a_released_ring_gives_its_object_back_at_the_service_point() {
        let mut options = DeviceOptions::default();
        options.watch.readback.max_rings = 1;
        let device = device(&options);
        let buffer = source(&device);
        let ring = ring(&device, 1);
        let reference = reference(&device);
        let (copy, ticket) = read_tape(&device, &ring, buffer);
        let (batch, _) = encoded(&device, &[&copy]);
        assert!(submitted(&device, batch).is_ok());
        assert_eq!(
            ring.try_take(&device, ticket, &mut |_| ()),
            Ok(ReadOutcome::Ready)
        );
        // A submission of the queue the card has not reached when the ring is given back.
        reference.hold_queue(MAIN, true);
        let later = reference.simulate_submission(MAIN);
        let used = || reference.memory().used_bytes.unwrap_or(0);
        let with_ring = used();
        assert!(device.release_readback_ring(&ring).is_ok());
        assert_eq!(used(), with_ring, "its native object is still held");
        device.serve_objects();
        assert_eq!(used(), with_ring, "held until its queue reaches its value");
        assert!(matches!(
            device.create_readback_ring(1, BYTES),
            Err(GpuError::TableFull { .. })
        ));
        reference.simulate_progress(MAIN, later);
        device.serve_objects();
        assert_eq!(used(), with_ring - BYTES, "its native object released");
        assert!(
            device.create_readback_ring(1, BYTES).is_ok(),
            "a new ring takes its place"
        );
    }

    /// Fixed (test): how long a reading may take before the test says it waited; a reading
    /// that waited for the card would never answer, its queue being held.
    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);

    #[test]
    fn readback_never_waits() {
        let device = device(&DeviceOptions::default());
        let buffer = source(&device);
        let ring = ring(&device, 1);
        let reference = reference(&device);
        reference.hold_queue(MAIN, true);
        let (copy, ticket) = read_tape(&device, &ring, buffer);
        let (batch, _) = encoded(&device, &[&copy]);
        let value = submitted(&device, batch).unwrap_or_else(|error| panic!("{error}"));
        let (answer, answers) = std::sync::mpsc::channel();
        let ticket = std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut calls = 0_u32;
                let outcome = ring.try_take(&device, ticket, &mut |_| calls += 1);
                // The receiver lives until the scope ends: the send cannot fail.
                let _sent = answer.send((outcome, calls));
            });
            match answers.recv_timeout(PATIENCE) {
                Ok((Ok(ReadOutcome::NotYet(ticket)), 0)) => ticket,
                other => {
                    // The queue let go first, so that a reading that waits ends with the scope.
                    reference.simulate_progress(MAIN, value);
                    panic!("not yet, at once, the reader not called: {other:?}");
                }
            }
        });
        reference.simulate_progress(MAIN, value);
        assert_eq!(
            ring.try_take(&device, ticket, &mut |_| ()),
            Ok(ReadOutcome::Ready)
        );
    }

    #[test]
    fn readback_writer_blocks_borrow() {
        let device = device(&DeviceOptions::default());
        let buffer = source(&device);
        let ring = ring(&device, 1);
        reference(&device).hold_queue(MAIN, true);
        let (copy, ticket) = read_tape(&device, &ring, buffer);
        let (batch, report) = encoded(&device, &[&copy]);
        assert_eq!(report.commands, 1);
        let mut calls = 0_u32;
        let Ok(ReadOutcome::NotYet(ticket)) = ring.try_take(&device, ticket, &mut |_| calls += 1)
        else {
            panic!("a case its batch writes, encoded and not submitted, is not borrowed");
        };
        let value = submitted(&device, batch).unwrap_or_else(|error| panic!("{error}"));
        let Ok(ReadOutcome::NotYet(ticket)) = ring.try_take(&device, ticket, &mut |_| calls += 1)
        else {
            panic!("a case its batch writes, submitted and not done, is not borrowed");
        };
        assert_eq!(calls, 0, "the reader is not called while its writer runs");
        reference(&device).simulate_progress(MAIN, value);
        assert_eq!(
            ring.try_take(&device, ticket, &mut |_| calls += 1),
            Ok(ReadOutcome::Ready)
        );
        assert_eq!(calls, 1, "borrowed once its writer is done");
    }

    #[test]
    fn dropped_slot_waits_for_its_writer_on_another_queue() {
        let device = device(&DeviceOptions::default());
        let copy_queue = device.queues().native(QueueRole::Copy);
        assert_ne!(
            copy_queue, MAIN,
            "the copy queue of the reference is its own"
        );
        let buffer = source(&device);
        let ring = ring(&device, 1);
        let reference = reference(&device);
        // The old writer, on the copy queue, which the card has not reached.
        reference.hold_queue(copy_queue, true);
        let on_copy = PassHeader {
            queue: QueueRole::Copy,
            ..HEADER
        };
        let (copy, ticket) = read_tape_on(&device, &on_copy, &ring, buffer);
        let (batch, report) = encoded_on(&device, copy_queue, &[&copy]);
        assert_eq!(report.commands, 1);
        let value =
            submitted_on(&device, copy_queue, batch).unwrap_or_else(|error| panic!("{error}"));
        let slot = ticket.slot();
        assert!(ring.abandon(&device, ticket).is_ok());
        // The next writer, on the main queue, done on the card at once: refused the case, and
        // its counter is past the value the old writer waits for.
        let (next, _) = read_tape(&device, &ring, buffer);
        let (batch, report) = encoded(&device, &[&next]);
        assert_eq!(report.commands, 0, "{report:?}");
        assert_eq!(report.first_skip, Some(GpuError::ReadbackInUse));
        assert!(submitted(&device, batch).is_ok());
        assert!(reference.completed(MAIN) >= value);
        let state = || reference.read_slot(ring.id(), slot, &mut |_| ());
        device.serve_objects();
        assert_eq!(
            state(),
            Err(GpuError::ReadbackAbandoned),
            "abandoned while its old writer runs on the copy queue"
        );
        reference.simulate_progress(copy_queue, value);
        device.serve_objects();
        assert_eq!(
            state(),
            Err(GpuError::ReadbackNotRequested),
            "free once its old writer is done"
        );
    }

    #[test]
    fn readback_chain_across_two_rings_and_a_discarded_batch() {
        let device = device(&DeviceOptions::default());
        let buffer = source(&device);
        let (first, second) = (ring(&device, 2), ring(&device, 2));
        let reference = reference(&device);
        reference.hold_queue(MAIN, true);
        // One batch writes a case of each ring and is submitted; another does the same and is
        // discarded.
        let (one, one_first) = read_tape(&device, &first, buffer);
        let (two, one_second) = read_tape(&device, &second, buffer);
        let (kept, report) = encoded(&device, &[&one, &two]);
        assert_eq!(report.commands, 2);
        let (three, two_first) = read_tape(&device, &first, buffer);
        let (four, two_second) = read_tape(&device, &second, buffer);
        let (dropped, report) = encoded(&device, &[&three, &four]);
        assert_eq!(report.commands, 2);
        discarded(&device, dropped);
        let value = submitted(&device, kept).unwrap_or_else(|error| panic!("{error}"));
        for (ring, ticket) in [(&first, two_first), (&second, two_second)] {
            assert_eq!(
                ring.try_take(&device, ticket, &mut |_| ()),
                Ok(ReadOutcome::Unwritten),
                "each case of the discarded chain is free, never written"
            );
        }
        let mut waiting = Vec::new();
        for (ring, ticket) in [(&first, one_first), (&second, one_second)] {
            match ring.try_take(&device, ticket, &mut |_| ()) {
                Ok(ReadOutcome::NotYet(ticket)) => waiting.push((ring, ticket)),
                outcome => panic!("each case of the submitted chain waits: {outcome:?}"),
            }
        }
        reference.simulate_progress(MAIN, value);
        for (ring, ticket) in waiting {
            let mut read = Vec::new();
            assert_eq!(
                ring.try_take(&device, ticket, &mut |bytes| read = bytes.to_vec()),
                Ok(ReadOutcome::Ready)
            );
            assert!(is_pattern(&read), "each case holds its copy: {read:?}");
            assert_eq!(ring.free_slots(), 2, "the layer has both cases back");
        }
    }
}
