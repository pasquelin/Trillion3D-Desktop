//! The upload ring of a device: one buffer the processor writes, marked so that the GPU never
//! writes it, cut in one region per image in flight (`gpu.upload.bytes_per_image`). A recorder
//! takes chunks of `gpu.upload.chunk_bytes` from the region of its image by one
//! compare-exchange, without a lock, then writes in its chunk without sharing anything. A
//! region is sealed with the value its image was submitted at, and opens again only once the
//! GPU reached it; a full region refuses (`gpu.upload_full`) and never grows during an image.
//!
//! What a chunk pays: one atomic load, one compare-exchange (more only under contention), one
//! comparison; no message, no copy, no allocation.

use core::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use crate::backend::DeviceBackend;
use crate::backend::objects::{CreateRequest, NativeSlot};
use crate::memory::kinds::{BufferDesc, BufferUsage, MemoryKind};
use crate::model::error::GpuError;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::settings::memory::ObjectSizes;

/// Fixed (structure): a region not open yet.
const IDLE: u8 = 0;
/// Fixed (structure): a region open to the recorders of its image.
const OPEN: u8 = 1;
/// Fixed (structure): a region whose image was submitted.
const SEALED: u8 = 2;

/// What opening a region gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RegionOutcome {
    /// Open: its chunks may be taken.
    Opened,
    /// The GPU has not reached the value its last image was submitted at: nothing changed,
    /// nothing waited.
    NotYet,
}

/// A chunk of a region: where it lies in the ring's buffer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct UploadChunk {
    /// Its offset in the buffer of the ring.
    pub offset: u64,
    /// Its bytes.
    pub bytes: u64,
}

/// One region of the ring.
struct Region {
    position: AtomicU64,
    state: AtomicU8,
    /// The value of the main queue its last image was submitted at.
    after: AtomicU64,
}

/// The upload ring of a device.
pub struct UploadRing {
    native: NativeSlot,
    region_bytes: u64,
    chunk_bytes: u64,
    regions: Box<[Region]>,
    /// The chunks refused for want of room.
    refused: AtomicU64,
}

impl UploadRing {
    /// The ring of a device sized by `sizes`, its buffer made on `backend` with the mark of
    /// the upload ring. At the opening.
    pub(crate) fn new(
        backend: &dyn DeviceBackend,
        sizes: &ObjectSizes,
        desc: BufferDesc,
    ) -> Result<Self, GpuError> {
        let images = sizes.images_in_flight;
        let bytes = sizes
            .upload_bytes_per_image
            .saturating_mul(u64::from(images));
        let desc = BufferDesc {
            bytes,
            kind: MemoryKind::Upload,
            usage: BufferUsage::COPY_SOURCE.with(BufferUsage::SHADER_READ),
            ..desc
        };
        let native = backend.create(&CreateRequest::Buffer {
            desc: &desc,
            at: None,
            upload_ring: true,
        })?;
        Ok(Self {
            native,
            region_bytes: sizes.upload_bytes_per_image,
            chunk_bytes: sizes.upload_chunk_bytes,
            regions: (0..images)
                .map(|_| Region {
                    position: AtomicU64::new(0),
                    state: AtomicU8::new(IDLE),
                    after: AtomicU64::new(0),
                })
                .collect(),
            refused: AtomicU64::new(0),
        })
    }

    /// The buffer of the ring, for the realization that writes its chunks and copies from them.
    pub fn native(&self) -> NativeSlot {
        self.native
    }

    /// Its regions, one per image in flight.
    pub fn regions(&self) -> u32 {
        u32::try_from(self.regions.len()).unwrap_or(u32::MAX)
    }

    /// The bytes of a region.
    pub fn region_bytes(&self) -> u64 {
        self.region_bytes
    }

    /// The bytes of the whole ring, every region.
    pub(crate) fn bytes(&self) -> u64 {
        self.region_bytes.saturating_mul(u64::from(self.regions()))
    }

    /// The chunks refused for want of room since the opening.
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    fn region(&self, region: u32) -> Result<&Region, GpuError> {
        self.regions
            .get(usize::try_from(region).unwrap_or(usize::MAX))
            .ok_or(GpuError::OutOfBounds {
                what: "a region of the upload ring",
            })
    }

    /// Opens `region` for an image once the GPU reached, on the main queue, `completed` at
    /// least the value its last image was submitted at; otherwise changes nothing.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for a region the ring has not.
    pub fn begin_region(&self, region: u32, completed: u64) -> Result<RegionOutcome, GpuError> {
        let held = self.region(region)?;
        if held.state.load(Ordering::Acquire) == SEALED
            && completed < held.after.load(Ordering::Acquire)
        {
            return Ok(RegionOutcome::NotYet);
        }
        held.position.store(0, Ordering::Relaxed);
        held.state.store(OPEN, Ordering::Release);
        Ok(RegionOutcome::Opened)
    }

    /// Takes a chunk of at least `bytes` (one chunk of `gpu.upload.chunk_bytes`, or more for a
    /// larger write) from the open region `region`: one compare-exchange, which moves the
    /// position only when the chunk holds.
    ///
    /// # Errors
    ///
    /// `gpu.upload_full` with the bytes asked and those left, the position unchanged;
    /// `gpu.usage_mismatch` for a region not open; `gpu.out_of_bounds`.
    pub fn take_chunk(&self, region: u32, bytes: u64) -> Result<UploadChunk, GpuError> {
        let held = self.region(region)?;
        if held.state.load(Ordering::Acquire) != OPEN {
            return Err(GpuError::UsageMismatch {
                what: "a chunk of a region not open",
            });
        }
        let wanted = bytes.max(self.chunk_bytes);
        let mut position = held.position.load(Ordering::Relaxed);
        loop {
            let end = position
                .checked_add(wanted)
                .filter(|&end| end <= self.region_bytes);
            let Some(end) = end else {
                self.refused.fetch_add(1, Ordering::Relaxed);
                return Err(GpuError::UploadFull {
                    asked: bytes,
                    left: self.region_bytes.saturating_sub(position),
                });
            };
            match held.position.compare_exchange_weak(
                position,
                end,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    let base = u64::from(region) * self.region_bytes;
                    return Ok(UploadChunk {
                        offset: base + position,
                        bytes: wanted,
                    });
                }
                Err(now) => position = now,
            }
        }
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
        held.after.store(point.value, Ordering::Release);
        held.state.store(SEALED, Ordering::Release);
        Ok(())
    }

    /// Whether `bytes` at `offset` of the ring's buffer may be written again before the
    /// submission: they lie in what the open region `region` gave.
    ///
    /// # Errors
    ///
    /// `gpu.region_submitted` once the region is sealed; `gpu.out_of_bounds` for bytes outside
    /// what the region gave.
    pub fn check_rewrite(&self, region: u32, offset: u64, bytes: u64) -> Result<(), GpuError> {
        let held = self.region(region)?;
        if held.state.load(Ordering::Acquire) != OPEN {
            return Err(GpuError::RegionSubmitted);
        }
        let base = u64::from(region) * self.region_bytes;
        let given = base + held.position.load(Ordering::Acquire);
        let inside = offset >= base && offset.checked_add(bytes).is_some_and(|end| end <= given);
        if inside {
            Ok(())
        } else {
            Err(GpuError::OutOfBounds {
                what: "a rewrite of the upload ring",
            })
        }
    }
}

impl core::fmt::Debug for UploadRing {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("UploadRing")
            .field("region_bytes", &self.region_bytes)
            .field("chunk_bytes", &self.chunk_bytes)
            .field("regions", &self.regions.len())
            .finish_non_exhaustive()
    }
}
