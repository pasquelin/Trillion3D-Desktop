//! A buffer of ranges: a durable buffer of `Device` memory cut in ranges by the sub-allocator,
//! written by differences through the upload ring. The owner keeps it (the persistent buffers
//! of skinning and crowds), so nothing in it is shared: no lock. It keeps the bytes last sent,
//! so that a write compares before it marks anything: a range unchanged sends nothing.
//!
//! What a write pays: a comparison of the bytes written with those kept, and their copy where
//! they differ; no allocation (the copy and the spans are reserved at its creation). What it
//! costs to hold: its own size again in processor memory, the copy kept so that the comparison
//! is exact.

use crate::device::GpuDevice;
use crate::memory::kinds::{BufferDesc, BufferUsage, DeviceObject, MemoryKind};
use crate::memory::suballoc::{Range, SubAllocator};
use crate::model::error::GpuError;
use crate::model::handles::BufferId;

/// Fixed (structure): the one block of the sub-allocator of a buffer of ranges.
const ONE_BLOCK: u32 = 0;
/// Fixed (structure): the nodes a buffer of ranges needs per range at most, the range and a
/// free range after it, plus the one of its block.
const NODES_PER_RANGE: u32 = 2;

/// A range of a buffer of ranges.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RangeId {
    range: Range,
    bytes: u64,
}

impl RangeId {
    /// Its offset in the buffer.
    pub fn offset(&self) -> u64 {
        self.range.offset
    }

    /// Its bytes.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

/// A span of bytes changed, to send.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Span {
    start: u64,
    end: u64,
}

/// A buffer of ranges: see the module.
pub struct RangeBuffer {
    buffer: BufferId,
    ranges: SubAllocator,
    /// The bytes last written, the whole buffer.
    kept: Box<[u8]>,
    /// The spans changed since the last send, at most one per range, merged when they touch.
    changed: Vec<Span>,
}

impl GpuDevice {
    /// Makes a buffer of ranges of `desc` (its kind `Device`, its uses those of a copy's
    /// destination), cut in at most `ranges` ranges. Off the frame.
    ///
    /// # Errors
    ///
    /// What `create_buffer` refuses; `gpu.invalid_description` for a buffer that is not of
    /// `Device` memory or that a copy may not write.
    pub fn create_range_buffer(
        &self,
        desc: &BufferDesc,
        ranges: u32,
    ) -> Result<RangeBuffer, GpuError> {
        if ranges == 0 {
            return Err(GpuError::InvalidDescription {
                reason: "a buffer of ranges holds at least one range",
            });
        }
        if desc.kind != MemoryKind::Device || !desc.usage.contains(BufferUsage::COPY_DESTINATION) {
            return Err(GpuError::InvalidDescription {
                reason: "a buffer of ranges is of device memory, written by copies",
            });
        }
        let bytes = usize::try_from(desc.bytes).map_err(|_| GpuError::InvalidDescription {
            reason: "a buffer of ranges is kept on the processor too",
        })?;
        let buffer = self.create_buffer(desc, None)?;
        let mut cut =
            SubAllocator::new(1, ranges.saturating_mul(NODES_PER_RANGE).saturating_add(1));
        cut.open_block(ONE_BLOCK, desc.bytes);
        Ok(RangeBuffer {
            buffer,
            ranges: cut,
            kept: vec![0; bytes].into_boxed_slice(),
            changed: Vec::with_capacity(usize::try_from(ranges).unwrap_or(0)),
        })
    }
}

impl RangeBuffer {
    /// Its buffer, for the copies and the views.
    pub fn buffer(&self) -> BufferId {
        self.buffer
    }

    /// Takes a range of `bytes` aligned on `align`, a power of two: none when the buffer holds
    /// no such free range. Its bytes start at zero, sent whole at the next send.
    pub fn take_range(&mut self, bytes: u64, align: u64) -> Option<RangeId> {
        let range = self.ranges.take(ONE_BLOCK, bytes, align)?;
        let start = usize::try_from(range.offset).ok()?;
        let end = start.checked_add(usize::try_from(bytes).ok()?)?;
        if let Some(kept) = self.kept.get_mut(start..end) {
            kept.fill(0);
        }
        self.mark(Span {
            start: range.offset,
            end: range.offset + bytes,
        });
        Some(RangeId { range, bytes })
    }

    /// Gives `range` back.
    pub fn give_range(&mut self, range: RangeId) {
        self.ranges.give(range.range);
    }

    /// Writes `bytes` at `offset` of `range`: only what differs from what was written before is
    /// marked to send.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for bytes past the range.
    pub fn write(&mut self, range: RangeId, offset: u64, bytes: &[u8]) -> Result<(), GpuError> {
        let out = || GpuError::OutOfBounds {
            what: "a write of a range",
        };
        let length = u64::try_from(bytes.len()).map_err(|_| out())?;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > range.bytes)
        {
            return Err(out());
        }
        let start = range.offset() + offset;
        let at = usize::try_from(start).map_err(|_| out())?;
        let kept = self.kept.get_mut(at..at + bytes.len()).ok_or_else(out)?;
        let first = kept.iter().zip(bytes).position(|(old, new)| old != new);
        let Some(first) = first else {
            return Ok(());
        };
        let last = kept
            .iter()
            .zip(bytes)
            .rposition(|(old, new)| old != new)
            .unwrap_or(first);
        kept[first..=last].copy_from_slice(&bytes[first..=last]);
        let widen = |index: usize| u64::try_from(index).unwrap_or(u64::MAX);
        self.mark(Span {
            start: start + widen(first),
            end: start + widen(last) + 1,
        });
        Ok(())
    }

    /// Marks `span` to send, merged with a span it touches.
    fn mark(&mut self, span: Span) {
        // A span merges with every span it touches, the merged one with every other it then
        // touches, so that no byte is ever sent twice.
        let mut merged = span;
        let mut index = 0;
        while index < self.changed.len() {
            let held = self.changed[index];
            if held.start <= merged.end && merged.start <= held.end {
                merged = Span {
                    start: held.start.min(merged.start),
                    end: held.end.max(merged.end),
                };
                self.changed.swap_remove(index);
                index = 0;
            } else {
                index += 1;
            }
        }
        let span = merged;
        if self.changed.len() == self.changed.capacity() {
            // Every place taken: the spans become one, so that nothing grows.
            let whole = self.changed.iter().fold(span, |whole, held| Span {
                start: whole.start.min(held.start),
                end: whole.end.max(held.end),
            });
            self.changed.clear();
            self.changed.push(whole);
            return;
        }
        self.changed.push(span);
    }

    /// The bytes marked to send.
    pub fn pending_bytes(&self) -> u64 {
        self.changed.iter().map(|span| span.end - span.start).sum()
    }

    /// Hands each span marked to `send`, its offset in the buffer and its bytes, then forgets
    /// them: what goes through the upload ring.
    pub fn send(&mut self, send: &mut dyn FnMut(u64, &[u8])) {
        for span in self.changed.drain(..) {
            let range = usize::try_from(span.start)
                .ok()
                .zip(usize::try_from(span.end).ok());
            if let Some(bytes) = range.and_then(|(start, end)| self.kept.get(start..end)) {
                send(span.start, bytes);
            }
        }
    }

    /// Destroys its buffer on `device`; its ranges go with it.
    ///
    /// # Errors
    ///
    /// What `destroy` refuses.
    pub fn destroy(self, device: &GpuDevice) -> Result<(), GpuError> {
        device.destroy(DeviceObject::Buffer(self.buffer))
    }
}

impl core::fmt::Debug for RangeBuffer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RangeBuffer")
            .field("buffer", &self.buffer)
            .field("bytes", &self.kept.len())
            .field("changed", &self.changed.len())
            .finish_non_exhaustive()
    }
}
