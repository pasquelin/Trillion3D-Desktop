//! The upload ring of a device: one buffer the processor writes, marked so that the GPU never
//! writes it, cut in one region per image in flight (`gpu.upload.bytes_per_image`), then
//! `gpu.upload.background_regions` background regions of the same size, which this layer alone
//! opens, for the work outside an image. The
//! realization alone makes its memory writable, so it alone takes the slices and proves that
//! two of them never overlap, and that a region never opens again under a live slice. This
//! layer keeps what is common: the state of each region for its image, its seal (the value its
//! image was submitted at), the refusal of a rewrite after the submission
//! (`gpu.region_submitted`) and the count of the refusals. A region opens again only once the
//! GPU reached its seal; a full region refuses (`gpu.upload_full`) and never grows while the
//! device runs.
//!
//! The caller never holds a slice: it gives the function that writes it, and the realization
//! lends the slice to that function for the time of the call. An upload takes its exact bytes,
//! at an offset the realization aligns on `GpuLimits::upload_align_bytes`; nothing is kept from
//! one upload to the next. What a slice pays here: one atomic load, one indirect call to the
//! realization, which calls the function once (a second indirect call); in the realization,
//! one compare-exchange for the count of the live slices, one for the position, one
//! subtraction at the end; never anything per byte, no message, no copy, no allocation, no
//! lock on the path of an image.

use core::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use crate::backend::DeviceBackend;
use crate::backend::objects::{CreateRequest, NativeSlot, NativeWait, RegionOutcome, ResourceDesc};
use crate::device::GpuDevice;
use crate::memory::kinds::{BufferDesc, BufferUsage, MemoryKind};
use crate::memory::upload_bytes::UploadBytes;
use crate::model::error::GpuError;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::retire::widen;
use crate::settings::memory::ObjectSizes;

/// Fixed (structure): a region not open yet.
const IDLE: u8 = 0;
/// Fixed (structure): a region open to the recorders of its image.
pub(crate) const OPEN: u8 = 1;
/// Fixed (structure): a region whose image was submitted.
const SEALED: u8 = 2;
/// Fixed (structure): the state a pass without a region expects; no region is ever in it.
pub(crate) const NO_REGION: u8 = u8::MAX;

/// A slice taken from a region: where it lies in the ring's buffer, and exactly the bytes
/// asked.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct UploadChunk {
    /// Its offset in the buffer of the ring.
    pub offset: u64,
    /// Its bytes: exactly those asked.
    pub bytes: u64,
}

/// One region of the ring.
struct Region {
    state: AtomicU8,
    /// The value of the main queue its last image was submitted at.
    after: AtomicU64,
}

/// The upload ring of a device.
pub struct UploadRing {
    native: NativeSlot,
    region_bytes: u64,
    /// What the engine took for it: the footprint the API gives for its buffer.
    taken: u64,
    /// The regions of the images, the first of `regions`; the background regions follow.
    images: u32,
    regions: Box<[Region]>,
    /// The slices refused for want of room.
    refused: AtomicU64,
    /// The most bytes a region took in one turn since the opening, read before it reopens.
    high: AtomicU64,
}

impl UploadRing {
    /// The ring of a device sized by `sizes`, its buffer made on `backend` with the mark of
    /// the upload ring. At the opening.
    pub(crate) fn new(
        backend: &dyn DeviceBackend,
        sizes: &ObjectSizes,
        desc: BufferDesc,
    ) -> Result<Self, GpuError> {
        // The regions of the images, then the background regions, all of one size.
        let regions = sizes
            .images_in_flight
            .saturating_add(sizes.upload_background_regions);
        let bytes = sizes
            .upload_bytes_per_image
            .saturating_mul(u64::from(regions));
        let desc = BufferDesc {
            bytes,
            kind: MemoryKind::Upload,
            usage: BufferUsage::COPY_SOURCE.with(BufferUsage::SHADER_READ),
            ..desc
        };
        let taken = backend.footprint(ResourceDesc::Buffer(&desc))?.bytes;
        let native = backend.create(&CreateRequest::Buffer {
            desc: &desc,
            at: None,
            upload_ring: true,
        })?;
        Ok(Self {
            native,
            region_bytes: sizes.upload_bytes_per_image,
            taken,
            images: sizes.images_in_flight,
            regions: (0..regions)
                .map(|_| Region {
                    state: AtomicU8::new(IDLE),
                    after: AtomicU64::new(0),
                })
                .collect(),
            refused: AtomicU64::new(0),
            high: AtomicU64::new(0),
        })
    }

    /// The buffer of the ring, for the realization that copies from it.
    pub fn native(&self) -> NativeSlot {
        self.native
    }

    /// Its regions, one per image in flight.
    pub fn regions(&self) -> u32 {
        self.images
    }

    /// Its background regions, after those of the images (`gpu.upload.background_regions`).
    pub fn background_regions(&self) -> u32 {
        u32::try_from(self.regions.len())
            .unwrap_or(u32::MAX)
            .saturating_sub(self.images)
    }

    /// The bytes of a region.
    pub fn region_bytes(&self) -> u64 {
        self.region_bytes
    }

    /// What the engine took for the ring: the footprint of its buffer.
    pub(crate) fn taken(&self) -> u64 {
        self.taken
    }

    /// The slices refused for want of room since the opening.
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    /// The most bytes a region took in one turn since the opening, padding included: read at
    /// the service point, before a sealed region opens again.
    pub fn high_bytes(&self) -> u64 {
        self.high.load(Ordering::Relaxed)
    }

    fn region(&self, region: u32) -> Result<&Region, GpuError> {
        self.regions
            .get(widen(region))
            .ok_or(GpuError::OutOfBounds {
                what: "a region of the upload ring",
            })
    }

    /// Seals `region`: its image was submitted at `point` of the main queue; it opens again
    /// once the GPU reached it.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` for a point of another queue; `gpu.out_of_bounds`.
    pub fn seal(&self, region: u32, point: TimelinePoint) -> Result<(), GpuError> {
        if point.role != QueueRole::Main {
            return Err(GpuError::UsageMismatch {
                what: "a region sealed on a queue other than the main one",
            });
        }
        let held = self.region(region)?;
        // Relaxed: published by the release store of the state below.
        held.after.store(point.value, Ordering::Relaxed);
        // Release: an opening that reads the seal (acquire) reads the value written above.
        held.state.store(SEALED, Ordering::Release);
        Ok(())
    }

    /// Whether `bytes` at `offset` of the ring's buffer may be written again before the
    /// submission: they lie in the open region `region`. The realization keeps the position
    /// of its slices, so this layer checks the region, never what it gave.
    ///
    /// # Errors
    ///
    /// `gpu.region_submitted` once the region is sealed; `gpu.out_of_bounds` for bytes outside
    /// the region.
    pub fn check_rewrite(&self, region: u32, offset: u64, bytes: u64) -> Result<(), GpuError> {
        let held = self.region(region)?;
        // Acquire: a seal read shows everything done before it (release).
        if held.state.load(Ordering::Acquire) != OPEN {
            return Err(GpuError::RegionSubmitted);
        }
        let base = u64::from(region) * self.region_bytes;
        let end = base + self.region_bytes;
        let inside = offset >= base && offset.checked_add(bytes).is_some_and(|last| last <= end);
        if inside {
            Ok(())
        } else {
            Err(GpuError::OutOfBounds {
                what: "a rewrite of the upload ring",
            })
        }
    }
}

impl GpuDevice {
    /// Opens `region` of the upload ring for an image, once the GPU reached, on the main
    /// queue, the value its last image was submitted at, and once no slice of its turn before
    /// is alive (the realization's proof); otherwise changes nothing and waits for nothing. A
    /// region open for its image already is left as it is, its position and its slices kept,
    /// without calling the realization. At the service point only, by one thread: one atomic
    /// load; for a region never submitted or sealed, one indirect call (and, sealed, one load
    /// of its seal and one indirect call that reads what its turn took, for
    /// [`UploadRing::high_bytes`]), and one store once it opened.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for a region the ring has not; `gpu.usage_mismatch` for a
    /// background region, which this layer alone opens, at the service point; what the
    /// realization refused.
    pub fn begin_upload_region(&self, region: u32) -> Result<RegionOutcome, GpuError> {
        let objects = &self.objects;
        let held = objects.upload.region(region)?;
        if region >= objects.upload.images {
            return Err(GpuError::UsageMismatch {
                what: "the opening of a background region by an image",
            });
        }
        // Acquire: a seal read shows the value written before it (release).
        let backend = self.backend_ref();
        let after = match held.state.load(Ordering::Acquire) {
            // Open for this image already: its position and its slices stay.
            OPEN => return Ok(RegionOutcome::Opened),
            SEALED => {
                // What the image of its turn took, before the opening sets it back to zero.
                let taken = backend.upload_taken(region)?;
                objects.upload.high.fetch_max(taken, Ordering::Relaxed);
                Some(NativeWait {
                    queue: objects.queues.native(QueueRole::Main),
                    // Relaxed: read after the acquire load of the seal, written after it.
                    value: held.after.load(Ordering::Relaxed),
                })
            }
            _ => None,
        };
        let outcome = backend.open_upload_region(region, after)?;
        if outcome == RegionOutcome::Opened {
            // Release: a slice that reads the region open (acquire) finds it open in the
            // realization too.
            held.state.store(OPEN, Ordering::Release);
        }
        Ok(outcome)
    }

    /// Takes exactly `bytes` from the open region `region`, at an offset the realization aligns
    /// on `GpuLimits::upload_align_bytes`, and lends them to `write` for the time of the call,
    /// as an `UploadBytes`: `write` writes the bytes it sends, never reads them. No chunk is
    /// kept from one upload to the next. From any thread, without a lock; what it pays is in
    /// the documentation of the module.
    ///
    /// # Errors
    ///
    /// `gpu.upload_full` with the bytes asked and those left, nothing taken and `write` not
    /// called; `gpu.usage_mismatch` for a region not open; `gpu.out_of_bounds`.
    pub fn take_upload_chunk(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<UploadChunk, GpuError> {
        self.take_upload_slice(region, OPEN, bytes, write)
    }

    /// The taking common to every pass: exactly `bytes` from `region`, once its state is
    /// `expected`, the state the header of the pass says (an image region open, a background
    /// region leased); the same load and the same comparison for every kind of region. A pass
    /// without a region names an index outside the ring: the bounds check refuses it, and the
    /// refusal says so, on the path of the refusal only.
    ///
    /// # Errors
    ///
    /// Those of [`GpuDevice::take_upload_chunk`]; `gpu.usage_mismatch` for a pass without a
    /// region.
    pub(crate) fn take_upload_slice(
        &self,
        region: u32,
        expected: u8,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<UploadChunk, GpuError> {
        let ring = &self.objects.upload;
        let held = ring.region(region).map_err(|error| {
            if expected == NO_REGION {
                GpuError::UsageMismatch {
                    what: "an upload in a pass without a region",
                }
            } else {
                error
            }
        })?;
        // Acquire: a region read open here is open in the realization too (its opening was
        // stored with release after the realization opened it).
        if held.state.load(Ordering::Acquire) != expected {
            return Err(GpuError::UsageMismatch {
                what: "a chunk of a region not open",
            });
        }
        match self.backend_ref().upload_write(region, bytes, write) {
            Ok(offset) => Ok(UploadChunk { offset, bytes }),
            Err(GpuError::UploadFull { left, .. }) => {
                ring.refused.fetch_add(1, Ordering::Relaxed);
                Err(GpuError::UploadFull { asked: bytes, left })
            }
            Err(error) => Err(error),
        }
    }
}

impl core::fmt::Debug for UploadRing {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("UploadRing")
            .field("region_bytes", &self.region_bytes)
            .field("regions", &self.regions.len())
            .finish_non_exhaustive()
    }
}
