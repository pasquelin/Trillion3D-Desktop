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
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use t3dd_collections::BoundedQueue;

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
/// up to `GpuLimits::upload_align_bytes`; for a buffer, `row_bytes` is `bytes`.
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
}

impl ReadTicket {
    /// The ticket of the case `slot` of `ring`, `bytes` read, rows of `row_bytes`.
    pub(crate) const fn new(ring: ReadRingId, slot: u32, bytes: u64, row_bytes: u64) -> Self {
        Self {
            ring,
            slot,
            bytes,
            row_bytes,
        }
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
    /// The copy is not done yet: the reader was not called; the ticket, to present again.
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
    /// Why: of another ring or device, of a ring given back, of a case nothing was asked of
    /// yet, borrowed or abandoned.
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
    /// The read backs refused because every case was taken (`gpu.readback_full`).
    full: AtomicU64,
}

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

    /// The read backs refused since its creation because every case was taken.
    pub fn refused_full(&self) -> u64 {
        self.full.load(Ordering::Relaxed)
    }

    /// Whether it was made by `device`.
    pub fn is_of(&self, device: &GpuDevice) -> bool {
        core::ptr::eq(self.device.as_ptr(), Arc::as_ptr(&device.tapes.pool))
    }

    /// A free case, taken; `gpu.readback_full`, counted, when none is.
    pub(crate) fn take_slot(&self) -> Result<u32, GpuError> {
        self.free.pop().ok_or_else(|| {
            self.full.fetch_add(1, Ordering::Relaxed);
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
        if !self.is_of(device) {
            return Err(GpuError::WrongDevice {
                object: "readback ring",
            });
        }
        if ticket.ring != self.id {
            return Err(GpuError::UsageMismatch {
                what: "a ticket of another ring",
            });
        }
        Ok(())
    }

    /// Reads `ticket` without ever waiting: once its copy is done on the card, `read` receives
    /// its bytes, once, for the time of the call, and its case comes back to the free ones,
    /// even when `read` panics. The ticket is consumed but by `ReadOutcome::NotYet`.
    ///
    /// # Errors
    ///
    /// The ticket given back, the reader not called: `gpu.wrong_device`, `gpu.usage_mismatch`
    /// for a ticket of another ring; what the realization refused (`gpu.stale_handle`,
    /// `gpu.out_of_bounds`, `gpu.readback_not_requested`, `gpu.readback_in_use`,
    /// `gpu.readback_abandoned`).
    pub fn try_take(
        &self,
        device: &GpuDevice,
        ticket: ReadTicket,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<ReadOutcome, ReadRefused> {
        if let Err(error) = self.check(device, &ticket) {
            return Err(ReadRefused { error, ticket });
        }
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
        // The case comes back to the free ones only on these two answers, each given once.
        give_back.armed = matches!(outcome, Ok(SlotRead::Read | SlotRead::Unwritten));
        match outcome {
            Ok(SlotRead::Read) => Ok(ReadOutcome::Ready),
            Ok(SlotRead::Unwritten) => Ok(ReadOutcome::Unwritten),
            Ok(SlotRead::NotYet) => Ok(ReadOutcome::NotYet(ticket)),
            Ok(SlotRead::Lost) => Ok(ReadOutcome::Lost),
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
    /// `gpu.readback_in_use`).
    pub fn abandon(&self, device: &GpuDevice, ticket: ReadTicket) -> Result<(), ReadRefused> {
        let refused = self
            .check(device, &ticket)
            .and_then(|()| device.backend_ref().abandon_slot(self.id, ticket.slot));
        if let Err(error) = refused {
            return Err(ReadRefused { error, ticket });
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
            full: AtomicU64::new(0),
        })
    }

    /// Gives `ring` back: every call that follows on it is refused.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device`; what the realization refused: `gpu.readback_in_use` while a case is
    /// written, waits to be read, is borrowed, or is abandoned with its copy running;
    /// `gpu.stale_handle` for a ring given back already.
    pub fn release_readback_ring(&self, ring: &ReadbackRing) -> Result<(), GpuError> {
        if !ring.is_of(self) {
            return Err(GpuError::WrongDevice {
                object: "readback ring",
            });
        }
        self.backend_ref().release_readback_ring(ring.id)
    }
}
