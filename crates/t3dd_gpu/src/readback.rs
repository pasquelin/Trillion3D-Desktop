//! Reading back to the processor (§3.13): a ring of cases the card writes by a copy and the
//! processor reads once the copy is done, without ever waiting.
//!
//! The layer keeps, per ring, the queue of its free cases, reserved at the creation: a
//! `read_back` takes one, a reading or an abandon accepted gives it back, and so does a reading
//! that finds the case never written (its command skipped, or its batch discarded), said once
//! by the realization. The state of each case (free, writing, written, borrowed, abandoned,
//! and the mark of a case never written) is the realization's: it changes it at
//! the encoding, the submission, the discard, the reading and the service point, and the layer
//! never copies it. The bytes of a case are lent to a callback for the time of one call, so
//! that nothing of the realization outlives it: no allocation, no copy, no lock of the layer.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, Ordering, fence};
use std::sync::{Arc, Weak};

use t3dd_collections::BoundedQueue;

use crate::backend::objects::NativeQueue;
use crate::backend::submit::{ReadRingId, SlotRead};
use crate::device::GpuDevice;
use crate::memory::kinds::TextureFormat;
use crate::model::error::GpuError;
use crate::retire::widen;
use crate::tape::chunk_pool::ChunkPool;
use crate::tape::format::{BufferRange, EXTENT_AXES, TextureRegion};

/// What a read back copies into its case.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReadSource {
    /// A range of a buffer, copied whole.
    Buffer(BufferRange),
    /// A place of a texture and the texels it copies, rows of `extent[0]` texels, `extent[1]`
    /// of them.
    Texture {
        /// The texture, its level, its layer and the corner copied.
        from: TextureRegion,
        /// The texels copied, a width and a height.
        extent: [u32; EXTENT_AXES],
        /// The format of the texture, which its caller knows: the bytes of a texel are taken
        /// from it at the recording, without a lock; the encoding compares it with the
        /// texture's and skips a read of another format (`gpu.invalid_description`).
        format: TextureFormat,
    },
}

/// The ticket of a read back: its ring, its case, and the bytes the reader receives. For a
/// texture, a row takes `row_bytes` in the case, its width times the bytes of a texel rounded
/// up to the least common multiple of `GpuLimits::upload_align_bytes` and of
/// `GpuLimits::copy_row_pitch_align_bytes`; for a buffer, `row_bytes` is `bytes`.
///
/// # A ticket is presented once
///
/// `a_read_ticket_is_not_copied`: it is neither `Copy` nor `Clone`, so that a ticket read or
/// abandoned can never be presented again, once its case is another ticket's. This does not
/// compile:
///
/// ```compile_fail,E0277
/// fn copied<T: Clone>() {}
/// copied::<t3dd_gpu::ReadTicket>();
/// ```
///
/// nor this, a ticket presented again after its reading:
///
/// ```compile_fail,E0382
/// fn twice(ring: &t3dd_gpu::ReadbackRing, device: &t3dd_gpu::GpuDevice, ticket: t3dd_gpu::ReadTicket) {
///     let _ = ring.try_take(device, ticket, &mut |_| ());
///     let _ = ring.try_take(device, ticket, &mut |_| ());
/// }
/// ```
#[derive(PartialEq, Eq, Hash, Debug)]
pub struct ReadTicket {
    ring: ReadRingId,
    slot: u32,
    bytes: u64,
    row_bytes: u64,
    /// The first chunk of the tape that reads its case back.
    chunk: u32,
    /// The generation of read back of that chunk when the ticket was given: moved, the tape
    /// ended.
    generation: u32,
}

impl ReadTicket {
    /// The ticket of the case `slot` of `ring`, `bytes` read in rows of `row_bytes`, written by
    /// the tape whose first chunk `chunk` held the generation `generation`.
    pub(crate) const fn new(
        ring: ReadRingId,
        slot: u32,
        (bytes, row_bytes): (u64, u64),
        (chunk, generation): (u32, u32),
    ) -> Self {
        Self {
            ring,
            slot,
            bytes,
            row_bytes,
            chunk,
            generation,
        }
    }

    /// Whether the tape of its case ended without reaching the realization, as `device` reads
    /// the generation of its first chunk; read before the realization is asked.
    fn tape_ended(&self, device: &GpuDevice) -> bool {
        device.tapes.pool.generation(self.chunk) != self.generation
    }

    /// The ring of its case.
    pub const fn ring(&self) -> ReadRingId {
        self.ring
    }

    /// Its case in the ring.
    pub const fn slot(&self) -> u32 {
        self.slot
    }

    /// The bytes the reader receives: the first bytes of the case.
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// The bytes from the start of a row to the start of the next, in the case.
    pub const fn row_bytes(&self) -> u64 {
        self.row_bytes
    }
}

/// What a reading of a ticket gave; the ticket is consumed but by `NotYet`, which gives it
/// back.
#[derive(PartialEq, Eq, Debug)]
pub enum ReadOutcome {
    /// The copy is done: the reader received the bytes of the ticket, once, and the case is
    /// free again.
    Ready,
    /// The copy is not done yet, or the realization does not know of it and its tape still lives:
    /// the reader was not called; the ticket, to present again.
    NotYet(ReadTicket),
    /// The copy will never take place (its command skipped at the encoding, or its batch
    /// discarded): the reader was not called, the case is free again; ask again if needed.
    Unwritten,
    /// The device is lost.
    Lost,
}

/// A ticket refused, the reader not called: the refusal, and the ticket given back.
#[derive(PartialEq, Eq, Debug)]
pub struct ReadRefused {
    /// Why: of another ring or device, of a ring given back, of a case borrowed; for an abandon, of
    /// a case whose tape is not encoded yet.
    pub error: GpuError,
    /// The ticket, given back.
    pub ticket: ReadTicket,
}

/// A ring of cases of memory the card writes and the processor reads, made off the frame by
/// `GpuDevice::create_readback_ring`.
#[derive(Debug)]
pub struct ReadbackRing {
    id: ReadRingId,
    /// The reservoir of the tapes of its device: what tells its device apart, without keeping
    /// the device alive.
    device: Weak<ChunkPool>,
    slots: u32,
    slot_bytes: u64,
    /// Its free cases, `slots` places reserved at the creation.
    free: BoundedQueue<u32>,
    /// Given back by `release_readback_ring`: every call that follows on it is refused.
    released: AtomicBool,
}

/// What a refusal names when it is about a readback ring: the one text, for the ring of the layer,
/// the recorder and the ring of the reference.
pub(crate) const READBACK_RING: &str = "readback ring";

/// The refusal of a call on a ring given back.
const RING_GIVEN_BACK: GpuError = GpuError::StaleHandle {
    object: "a readback ring given back",
};

/// Gives a case back to the free queue of its ring when it is dropped armed: after a reading,
/// even when the reader panics, since the realization frees the case then too.
struct GiveBack<'r> {
    free: &'r BoundedQueue<u32>,
    slot: u32,
    armed: bool,
}

impl Drop for GiveBack<'_> {
    fn drop(&mut self) {
        if self.armed {
            // The queue holds every case of the ring: none is refused.
            let _ = self.free.push(self.slot);
        }
    }
}

impl ReadbackRing {
    /// Its identity in the table of the realization.
    pub const fn id(&self) -> ReadRingId {
        self.id
    }

    /// Whether a tape of `device` may name it now: a realization that makes a ring resident at
    /// the service point after its creation says so only then; the others at once. A pass that
    /// reads into it before is skipped at its encoding. No wait, no allocation.
    pub fn is_ready(&self, device: &GpuDevice) -> bool {
        device.backend_ref().ring_ready(self.id)
    }

    /// Its cases.
    pub const fn slots(&self) -> u32 {
        self.slots
    }

    /// The bytes of one case.
    pub const fn slot_bytes(&self) -> u64 {
        self.slot_bytes
    }

    /// Its cases free now: neither written nor waiting to be read.
    pub fn free_slots(&self) -> usize {
        self.free.len()
    }

    /// Whether it was made by `device`.
    pub fn is_of(&self, device: &GpuDevice) -> bool {
        core::ptr::eq(self.device.as_ptr(), Arc::as_ptr(&device.tapes.pool))
    }

    /// `gpu.wrong_device` when it is not of `device`: the one refusal of a ring of another device.
    pub(crate) fn check_device(&self, device: &GpuDevice) -> Result<(), GpuError> {
        if self.is_of(device) {
            Ok(())
        } else {
            Err(GpuError::WrongDevice {
                object: READBACK_RING,
            })
        }
    }

    /// `gpu.stale_handle` once it was given back, before the realization is asked.
    pub(crate) fn check_live(&self) -> Result<(), GpuError> {
        // Acquire: the giving back stored it with release.
        if self.released.load(Ordering::Acquire) {
            Err(RING_GIVEN_BACK)
        } else {
            Ok(())
        }
    }

    /// A free case, taken; `gpu.readback_full`, counted on `device`, when none is.
    pub(crate) fn take_slot(&self, device: &GpuDevice) -> Result<u32, GpuError> {
        self.free.pop().ok_or_else(|| {
            // Relaxed: a count read by `gpu.memory.status`, never a proof.
            device.readback_full.fetch_add(1, Ordering::Relaxed);
            GpuError::ReadbackFull { slots: self.slots }
        })
    }

    /// Gives back a case taken by `take_slot` whose command was never written.
    pub(crate) fn put_back(&self, slot: u32) {
        // The queue holds every case of the ring: none is refused.
        let _ = self.free.push(slot);
    }

    /// The refusal of `ticket` before any call to the realization: another device, another
    /// ring.
    fn check(&self, device: &GpuDevice, ticket: &ReadTicket) -> Result<(), GpuError> {
        self.check_device(device)?;
        if ticket.ring != self.id {
            return Err(GpuError::UsageMismatch {
                what: "a ticket of another ring",
            });
        }
        self.check_live()
    }

    /// Reads `ticket` without ever waiting: once its copy is done on the card, `read` receives
    /// its bytes, once, for the time of the call, and its case comes back to the free ones,
    /// even when `read` panics. The ticket is consumed but by `ReadOutcome::NotYet`, also given
    /// between the recording of the tape and its encoding.
    ///
    /// # Errors
    ///
    /// The ticket given back, the reader not called: `gpu.wrong_device`, `gpu.usage_mismatch`
    /// for a ticket of another ring; what the realization refused (`gpu.stale_handle`,
    /// `gpu.out_of_bounds`, `gpu.readback_in_use`).
    pub fn try_take(
        &self,
        device: &GpuDevice,
        ticket: ReadTicket,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<ReadOutcome, ReadRefused> {
        if let Err(error) = self.check(device, &ticket) {
            return Err(ReadRefused { error, ticket });
        }
        // Before the realization: a generation moved says every encoding of the tape came
        // before, which the answer read after shows.
        let ended = ticket.tape_ended(device);
        let bytes = usize::try_from(ticket.bytes).unwrap_or(usize::MAX);
        let mut give_back = GiveBack {
            free: &self.free,
            slot: ticket.slot,
            armed: true,
        };
        let outcome = device
            .backend_ref()
            .read_slot(self.id, ticket.slot, &mut |case| {
                read(case.get(..bytes).unwrap_or(case));
            });
        // The ring given back while this reader held its case: the service point that came
        // meanwhile found the case borrowed and armed nothing, so the reader asks the next one.
        // The fence orders the case let go before the look at the flag (see `serve_after_list`).
        fence(Ordering::SeqCst);
        if self.released.load(Ordering::SeqCst) {
            device.arm_or_ask_service();
        }
        // The case comes back to the free ones only on these two answers, each given once.
        give_back.armed = matches!(outcome, Ok(SlotRead::Read | SlotRead::Unwritten));
        match outcome {
            Ok(SlotRead::Read) => Ok(ReadOutcome::Ready),
            Ok(SlotRead::Unwritten) => Ok(ReadOutcome::Unwritten),
            Ok(SlotRead::NotYet) => Ok(ReadOutcome::NotYet(ticket)),
            Ok(SlotRead::Lost) => Ok(ReadOutcome::Lost),
            // Its tape ended without reaching the realization: the case comes back. An abandoned
            // case is so by an earlier ticket, its own being consumed by its abandon.
            Err(GpuError::ReadbackNotRequested | GpuError::ReadbackAbandoned) if ended => {
                self.put_back(ticket.slot);
                Ok(ReadOutcome::Unwritten)
            }
            // Its tape still lives: not encoded yet, or its read skipped without a mark. A refusal
            // would lose the case with a ticket its reader drops.
            Err(GpuError::ReadbackNotRequested | GpuError::ReadbackAbandoned) => {
                Ok(ReadOutcome::NotYet(ticket))
            }
            Err(error) => Err(ReadRefused { error, ticket }),
        }
    }

    /// Abandons `ticket` without reading it: its case comes back to the free ones once the
    /// abandon is accepted, which consumes the ticket. While its copy still runs on the card,
    /// a new writer of the case is refused until the service point that frees it.
    ///
    /// # Errors
    ///
    /// The ticket given back: `gpu.wrong_device`, `gpu.usage_mismatch` for a ticket of another
    /// ring; what the realization refused (`gpu.readback_not_requested`,
    /// `gpu.readback_abandoned` while an earlier ticket's copy runs, `gpu.readback_in_use`).
    pub fn abandon(&self, device: &GpuDevice, ticket: ReadTicket) -> Result<(), ReadRefused> {
        if let Err(error) = self.check(device, &ticket) {
            return Err(ReadRefused { error, ticket });
        }
        // Before the realization, as `try_take` reads it.
        let ended = ticket.tape_ended(device);
        match device.backend_ref().abandon_slot(self.id, ticket.slot) {
            Ok(()) => {}
            // Its tape ended without reaching the realization: the case comes back.
            Err(GpuError::ReadbackNotRequested | GpuError::ReadbackAbandoned) if ended => {}
            Err(error) => return Err(ReadRefused { error, ticket }),
        }
        self.put_back(ticket.slot);
        Ok(())
    }
}

impl GpuDevice {
    /// Makes a ring of reading back of `slots` cases of `slot_bytes` bytes each. Off the
    /// frame.
    ///
    /// # Errors
    ///
    /// What the realization refused: `gpu.table_full` (`gpu.readback.max_rings`),
    /// `gpu.invalid_description` for no case or no byte.
    pub fn create_readback_ring(
        &self,
        slots: u32,
        slot_bytes: u64,
    ) -> Result<ReadbackRing, GpuError> {
        let id = self.backend_ref().create_readback_ring(slots, slot_bytes)?;
        let free = BoundedQueue::new(NonZeroUsize::new(widen(slots)).unwrap_or(NonZeroUsize::MIN));
        for slot in 0..slots {
            // The queue holds `slots` places: none is refused.
            let _ = free.push(slot);
        }
        Ok(ReadbackRing {
            id,
            device: Arc::downgrade(&self.tapes.pool),
            slots,
            slot_bytes,
            free,
            released: AtomicBool::new(false),
        })
    }

    /// Gives `ring` back now, or at a service point once no copy runs into it; every call that
    /// follows on it is refused (`gpu.stale_handle`). Marked given back first, then asked of the
    /// realization; refused while a case is written, waits to be read, is borrowed, or is
    /// abandoned with its copy running, it enters the list of the rings to give back, which the
    /// service point visits: the service is armed on the values in flight, or asked at once
    /// when none is.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device`; `gpu.stale_handle` for a ring given back already; what the
    /// realization refused, but `gpu.readback_in_use`.
    pub fn release_readback_ring(&self, ring: &ReadbackRing) -> Result<(), GpuError> {
        ring.check_device(self)?;
        // SeqCst: a reader that let its case go looks at the flag after a fence (`try_take`).
        if ring
            .released
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(RING_GIVEN_BACK);
        }
        // Raised before the realization reads the cases: a list that ends a case after that
        // reading sees the ring waiting (`serve_after_list`).
        self.rings_waiting.fetch_add(1, Ordering::SeqCst);
        match self.backend_ref().release_readback_ring(ring.id) {
            Err(GpuError::ReadbackInUse) => {
                // One place per ring of the table, and a ring enters once, by its flag: never
                // full.
                let _ = self.releasing.push((ring.id, ring.slots));
                // The service point that gives it back comes once the card moves; with nothing
                // in flight to wait for, at once.
                self.arm_or_ask_service();
                Ok(())
            }
            given => {
                self.rings_waiting.fetch_sub(1, Ordering::SeqCst);
                given
            }
        }
    }

    /// What a list of batches calls once it left the layer, submitted at `sent` on its queue or
    /// thrown away (`None`): a ring given back while one of its cases was written by that list
    /// found nothing in flight to wait for, so the list arms the service on its own value, or
    /// asks it at once when thrown. Nothing while no ring waits: a fence and one atomic load.
    pub(crate) fn serve_after_list(&self, sent: Option<(NativeQueue, u64)>) {
        // The fence orders the cases the realization ended before the look at the count, which
        // `release_readback_ring` raised before the realization read those cases.
        fence(Ordering::SeqCst);
        if self.rings_waiting.load(Ordering::SeqCst) == 0 {
            return;
        }
        match sent {
            Some((queue, value)) => self.arm_service_at(queue, value),
            None => self.arm_or_ask_service(),
        }
    }

    /// The rings given back while a copy ran into them, waiting at a service point.
    pub fn rings_releasing(&self) -> usize {
        self.releasing.len()
    }

    /// The read backs refused since the opening because every case of their ring was taken
    /// (`gpu.readback_full`), every ring together: `readback.refused_full` of
    /// `gpu.memory.status`.
    pub fn readback_refused_full(&self) -> u64 {
        // Relaxed: a count shown, never a proof.
        self.readback_full.load(Ordering::Relaxed)
    }

    /// The service point of the rings given back while a copy ran into them: each case of each
    /// is read once without a reader (a case written and never read, or never to be written,
    /// is freed; one whose copy runs stays), then the ring is asked of the realization again;
    /// refused, it stays, and the service is asked at the next value submitted. Off the frame;
    /// only the methods of reading of the contract.
    pub(crate) fn serve_releasing_rings(&self) {
        let backend = self.backend_ref();
        let mut waits = false;
        for _ in 0..self.releasing.len() {
            let Some((ring, slots)) = self.releasing.pop() else {
                break;
            };
            for slot in 0..slots {
                let _ = backend.read_slot(ring, slot, &mut |_| {});
            }
            if backend.release_readback_ring(ring) == Err(GpuError::ReadbackInUse) {
                // The place it left: never full.
                let _ = self.releasing.push((ring, slots));
                waits = true;
            } else {
                self.rings_waiting.fetch_sub(1, Ordering::SeqCst);
            }
        }
        if waits {
            self.arm_service_on_submitted();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::submit::{BatchKind, BatchList, HeadCuts, NativeBatch};
    use crate::commands::memory::memory_status_of;
    use crate::encode::tests::copy_tape;
    use crate::memory::kinds::BufferUsage;
    use crate::model::handles::BufferId;
    use crate::queue::QueueRole;
    use crate::retire::tests::{buffer_with, device, reference};
    use crate::settings::tape::{CHUNK_BYTES_LOWEST, CHUNKS_LOWEST};
    use crate::settings::watch::WatchOptions;
    use crate::submit::BackgroundSubmit;
    use crate::tape::format::BufferRef;
    use crate::tape::recorder::{PassHeader, PassRecorder, PassRegion};

    /// The header of the passes of these tests.
    const HEADER: PassHeader<'static> = PassHeader::main(1, PassRegion::without());

    /// What these tests read back.
    fn source(from: BufferId) -> ReadSource {
        ReadSource::Buffer(BufferRange {
            buffer: BufferRef::Buffer(from),
            offset: 0,
            bytes: 16,
        })
    }

    /// A pass of copies of `device` that reads `from` back into a case of `ring`, and its ticket.
    fn reading<'d>(
        device: &'d GpuDevice,
        ring: &ReadbackRing,
        from: BufferId,
    ) -> (PassRecorder<'d>, ReadTicket) {
        let mut pass = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let ticket = pass
            .read_back(ring, source(from))
            .unwrap_or_else(|error| panic!("a read back: {error}"));
        (pass, ticket)
    }

    #[test]
    fn a_case_of_a_tape_never_encoded_comes_back() {
        let mut options = DeviceOptions::default();
        options.tapes.tape.chunk_bytes = CHUNK_BYTES_LOWEST;
        options.tapes.tape.chunks = CHUNKS_LOWEST;
        let device = device(&options);
        let ring = device
            .create_readback_ring(1, 64)
            .unwrap_or_else(|error| panic!("a ring of one case: {error}"));
        let from = buffer_with(&device, 64, BufferUsage::COPY_SOURCE);
        let mut called = false;
        // A tape refused at `finish`, the reservoir emptied on its way: read unwritten, the
        // reader never called; the case is taken again, and the next read back finds none.
        let held: Vec<_> = (1..device.tape_chunks().free)
            .map(|_| device.begin_copy(&HEADER))
            .collect();
        let (mut pass, ticket) = reading(&device, &ring, from);
        for value in 0..CHUNK_BYTES_LOWEST {
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(from),
                    offset: 0,
                    bytes: 4,
                },
                value,
            );
        }
        assert!(matches!(pass.finish(), Err(GpuError::TapeFull { .. })));
        drop(held);
        assert_eq!(
            ring.try_take(&device, ticket, &mut |_| called = true),
            Ok(ReadOutcome::Unwritten)
        );
        assert!(!called, "the reader is never called");
        let (pass, ticket) = reading(&device, &ring, from);
        let mut next = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let refused = memory_status_of(&device, None).readback.refused_full;
        assert!(matches!(
            next.read_back(&ring, source(from)),
            Err(GpuError::ReadbackFull { .. })
        ));
        // Counted, and read by `gpu.memory.status`.
        assert_eq!(
            memory_status_of(&device, None).readback.refused_full,
            refused + 1
        );
        drop(next);
        // Its recorder dropped: abandoned, the case back.
        drop(pass);
        assert_eq!(ring.abandon(&device, ticket), Ok(()));
        // The tape dropped before its encoding: read unwritten.
        let (pass, ticket) = reading(&device, &ring, from);
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        drop(tape);
        assert_eq!(
            ring.try_take(&device, ticket, &mut |_| called = true),
            Ok(ReadOutcome::Unwritten)
        );
        // A live tape not encoded yet: its ticket abandoned is refused and given back; the tape
        // encoded and submitted, the ticket reads its bytes.
        let (pass, ticket) = reading(&device, &ring, from);
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        let Err(refused) = ring.abandon(&device, ticket) else {
            panic!("a ticket of a live tape is not abandoned before its encoding");
        };
        assert_eq!(refused.error, GpuError::ReadbackNotRequested);
        assert!(matches!(
            device.submit_background(QueueRole::Main, &[&tape], &[], None),
            Ok(BackgroundSubmit::Submitted(_))
        ));
        assert_eq!(
            ring.try_take(&device, refused.ticket, &mut |_| called = true),
            Ok(ReadOutcome::Ready)
        );
        assert!(called, "the bytes of its own tape");
    }

    /// The images a ring is read during: many times its cases, so that one lost at an image shows.
    const IMAGES_READ: u32 = 64;

    /// A reader that looks between the recording of an image and its encoding, as the service of a
    /// module does on its own thread, reads every image: no case is lost. Fault seen failing: the
    /// ticket refused then, dropped by its reader with its case, and the ring full for good a few
    /// images later.
    #[test]
    fn a_ring_read_before_the_encoding_of_each_image_never_runs_out() {
        let device = device(&DeviceOptions::default());
        let ring = device
            .create_readback_ring(2, 64)
            .unwrap_or_else(|error| panic!("a ring of two cases: {error}"));
        let from = buffer_with(&device, 64, BufferUsage::COPY_SOURCE);
        let mut read = 0;
        for _ in 0..IMAGES_READ {
            let mut asked = None;
            let tape = copy_tape(&device, &HEADER, |pass| {
                // An image whose ring is full is not read, and draws all the same.
                asked = pass.read_back(&ring, source(from)).ok();
            });
            let mut look = |asked: &mut Option<ReadTicket>| {
                let Some(ticket) = asked.take() else { return };
                match ring.try_take(&device, ticket, &mut |_| read += 1) {
                    Ok(ReadOutcome::NotYet(ticket)) => *asked = Some(ticket),
                    Ok(_) => {}
                    Err(refused) => drop(ring.abandon(&device, refused.ticket)),
                }
            };
            look(&mut asked);
            assert!(matches!(
                device.submit_background(QueueRole::Main, &[&tape], &[], None),
                Ok(BackgroundSubmit::Submitted(_))
            ));
            look(&mut asked);
        }
        assert_eq!(read, IMAGES_READ, "every image is read");
        assert_eq!(ring.free_slots(), 2);
    }

    /// The case of a ticket abandoned while its copy runs is taken again at once: the next ticket
    /// waits for its own tape, and never pays for the abandon of the one before. Fault seen
    /// failing: the next ticket refused as abandoned.
    #[test]
    fn a_ticket_never_pays_for_the_abandon_of_the_one_before() {
        let device = device(&DeviceOptions::default());
        let main = device.queues().native(QueueRole::Main);
        let from = buffer_with(&device, 64, BufferUsage::COPY_SOURCE);
        let ring = device
            .create_readback_ring(1, 64)
            .unwrap_or_else(|error| panic!("a ring of one case: {error}"));
        let taped = |pass: PassRecorder<'_>| {
            pass.finish()
                .unwrap_or_else(|error| panic!("a tape: {error}"))
        };
        reference(&device).hold_queue(main, true);
        let (pass, given_up) = reading(&device, &ring, from);
        let first = taped(pass);
        let Ok(BackgroundSubmit::Submitted(point)) =
            device.submit_background(QueueRole::Main, &[&first], &[], None)
        else {
            panic!("the first copy submitted");
        };
        assert_eq!(ring.abandon(&device, given_up), Ok(()));
        // Its copy still runs, the next tape is recorded and not encoded.
        let (pass, ticket) = reading(&device, &ring, from);
        let next = taped(pass);
        let Ok(ReadOutcome::NotYet(ticket)) = ring.try_take(&device, ticket, &mut |_| {}) else {
            panic!("a ticket waits for the encoding of its own tape");
        };
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, point.value);
        assert!(matches!(
            device.submit_background(QueueRole::Main, &[&next], &[], None),
            Ok(BackgroundSubmit::Submitted(_))
        ));
        assert_eq!(
            ring.try_take(&device, ticket, &mut |_| {}),
            Ok(ReadOutcome::Ready)
        );
    }

    /// A ring of one case of `device` whose case a submission copies into, the main queue
    /// held when `held`: the value of the submission.
    fn copied_into(device: &GpuDevice, from: BufferId, held: bool) -> (ReadbackRing, u64) {
        let main = device.queues().native(QueueRole::Main);
        let ring = device
            .create_readback_ring(1, 64)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        reference(device).hold_queue(main, held);
        let tape = copy_tape(device, &HEADER, |pass| {
            let _ticket = pass
                .read_back(&ring, source(from))
                .unwrap_or_else(|error| panic!("a read back: {error}"));
        });
        let Ok(BackgroundSubmit::Submitted(point)) =
            device.submit_background(QueueRole::Main, &[&tape], &[], None)
        else {
            panic!("the copy submitted");
        };
        (ring, point.value)
    }

    /// The rings waiting to be given back, as `gpu.memory.status` says them.
    fn releasing(device: &GpuDevice) -> u32 {
        memory_status_of(device, None).readback.rings_releasing
    }

    #[test]
    fn a_busy_ring_is_given_back_later() {
        let device = device(&DeviceOptions::default());
        let main = device.queues().native(QueueRole::Main);
        let from = buffer_with(&device, 64, BufferUsage::COPY_SOURCE);
        // A copy running into its case: given back, later; refused from now on.
        let (ring, value) = copied_into(&device, from, true);
        assert_eq!(device.service_armed(main), 0);
        assert_eq!(device.release_readback_ring(&ring), Ok(()));
        // The service armed on the value of the copy: the point that gives it back comes.
        assert_eq!(device.service_armed(main), value);
        let mut next = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        assert_eq!(
            next.read_back(&ring, source(from)).err(),
            Some(RING_GIVEN_BACK)
        );
        drop(next);
        assert_eq!(device.release_readback_ring(&ring), Err(RING_GIVEN_BACK));
        assert_eq!(releasing(&device), 1);
        device.serve_releasing_rings();
        assert_eq!(releasing(&device), 1, "its copy still runs");
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, value);
        device.serve_releasing_rings();
        assert_eq!(releasing(&device), 0, "given back once its copy ended");
        // As many rings as the table holds, given back so: a ring is still made after them.
        let most = WatchOptions::default()
            .max_rings()
            .map_or(0, core::num::NonZeroU32::get);
        for _ in 0..most {
            let (ring, value) = copied_into(&device, from, true);
            assert_eq!(device.release_readback_ring(&ring), Ok(()));
            reference(&device).hold_queue(main, false);
            reference(&device).simulate_progress(main, value);
            device.serve_releasing_rings();
        }
        assert_eq!(releasing(&device), 0);
        // A case written and never read: given back at the next service point.
        let (ring, _) = copied_into(&device, from, false);
        assert_eq!(device.release_readback_ring(&ring), Ok(()));
        device.serve_releasing_rings();
        assert_eq!(releasing(&device), 0);
        assert!(device.create_readback_ring(1, 64).is_ok());
    }

    /// A ring given back while its case is written by a list not submitted yet: the service
    /// point finds nothing in flight and arms nothing, so the submission of that list arms the
    /// service on its own value. Fault seen failing: the ring waited for a service point that
    /// came from elsewhere.
    #[test]
    fn a_ring_given_back_before_its_list_is_sent_is_served_once_sent() {
        let device = device(&DeviceOptions::default());
        let main = device.queues().native(QueueRole::Main);
        let from = buffer_with(&device, 64, BufferUsage::COPY_SOURCE);
        let ring = device
            .create_readback_ring(1, 64)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        let tape = copy_tape(&device, &HEADER, |pass| {
            let _ticket = pass
                .read_back(&ring, source(from))
                .unwrap_or_else(|error| panic!("a read back: {error}"));
        });
        // Encoded, not sent: its case is being written.
        let mut batch = NativeBatch::empty(BatchKind::Image, main);
        let report =
            device
                .backend_ref()
                .encode(&[&tape], &device.handles(), 0, HeadCuts::NONE, &mut batch);
        assert!(report.refused.is_none(), "the tape encoded");
        assert_eq!(device.release_readback_ring(&ring), Ok(()));
        device.serve_releasing_rings();
        assert_eq!(releasing(&device), 1, "its case is still written");
        assert_eq!(device.service_armed(main), 0, "nothing in flight to arm");
        // Sent on a queue held: the value it gets is armed for the service.
        reference(&device).hold_queue(main, true);
        let mut list = BatchList::with_capacity(1);
        assert!(list.push(batch).is_ok());
        let value = device
            .submit_list(main, &mut list, &[])
            .unwrap_or_else(|error| panic!("the list sent: {error}"));
        assert_eq!(device.service_armed(main), value);
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, value);
        device.serve_releasing_rings();
        assert_eq!(releasing(&device), 0, "given back once its copy ended");
        // No ring waits any more: a list sent arms nothing for the rings.
        let next = copy_tape(&device, &HEADER, |_| {});
        let mut batch = NativeBatch::empty(BatchKind::Image, main);
        let _ =
            device
                .backend_ref()
                .encode(&[&next], &device.handles(), 0, HeadCuts::NONE, &mut batch);
        reference(&device).hold_queue(main, true);
        assert!(list.push(batch).is_ok());
        let later = device
            .submit_list(main, &mut list, &[])
            .unwrap_or_else(|error| panic!("the list sent: {error}"));
        assert!(later > value);
        assert_ne!(device.service_armed(main), later, "nothing armed for it");
        reference(&device).hold_queue(main, false);
        reference(&device).simulate_progress(main, later);
    }

    mod through_the_module {
        //! The service of the module, asked by a reader that held its case while its ring was
        //! given back.

        use t3dd_module::{ChangeCause, PresentModule, ServiceContext};

        use super::*;
        use crate::backend::{BackendOptions, GpuBackend};
        use crate::model::identity::{AdapterKind, ApiFamily, FloorVerdict};
        use crate::module::GpuModule;
        use crate::module::tests::{
            Start, commands, device_of, host_of, new_world, present, realization, scheduler,
            serve_point,
        };
        use crate::reference::ReferenceBackend;
        use crate::submit::BackgroundSubmit;

        type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

        /// One card of the reference, at the floor.
        fn card(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
            Ok(Box::new(ReferenceBackend::new(vec![
                crate::test_support::adapter(
                    1,
                    AdapterKind::Discrete,
                    FloorVerdict::Meets,
                    ApiFamily::Vulkan,
                ),
            ])))
        }

        static ON_CARD: GpuModule = GpuModule::new(&[realization(card)], None);
        static P_CARD: PresentModule = present(&ON_CARD);

        /// A ring given back while a reader holds its case: the service point that comes then
        /// finds the case borrowed and nothing in flight, and arms nothing; the reader, once it
        /// lets the case go, asks the next one. Fault seen failing: the ring waited for a service
        /// point asked by something else.
        #[test]
        fn a_reader_that_held_its_case_asks_the_service_of_its_ring_given_back() -> Outcome {
            let scheduler = scheduler()?;
            let commands = commands()?;
            let mut host = host_of(&P_CARD, &Start::on(Vec::new()), &scheduler, &commands)?;
            let mut world = new_world(&host)?;
            let mut ctx = ServiceContext::main(&mut world);
            if serve_point(&mut host, &mut ctx).failed > 0 {
                return Err("the installation of the module failed".into());
            }
            let device = device_of(ctx.world)?;
            let from = buffer_with(&device, 64, BufferUsage::COPY_SOURCE);
            let ring = device.create_readback_ring(1, 64)?;
            let (pass, ticket) = reading(&device, &ring, from);
            let tape = pass.finish()?;
            assert!(matches!(
                device.submit_background(QueueRole::Main, &[&tape], &[], None),
                Ok(BackgroundSubmit::Submitted(_))
            ));
            serve_point(&mut host, &mut ctx);
            assert!(!host.board().pending());
            let mut asked_while_held = None;
            let outcome = ring.try_take(&device, ticket, &mut |_| {
                assert_eq!(device.release_readback_ring(&ring), Ok(()));
                // The service point the giving back asked: the case borrowed, it waits.
                serve_point(&mut host, &mut ctx);
                asked_while_held = Some(host.board().pending());
            });
            assert_eq!(outcome, Ok(ReadOutcome::Ready));
            assert_eq!(asked_while_held, Some(false), "nothing armed while held");
            assert_eq!(releasing(&device), 1);
            assert!(host.board().pending(), "the reader asks the service");
            serve_point(&mut host, &mut ctx);
            assert_eq!(
                releasing(&device),
                0,
                "given back at the service point asked"
            );
            drop(device);
            host.stop_all(&mut ctx, ChangeCause::HostStop);
            scheduler.stop();
            Ok(())
        }
    }
}
