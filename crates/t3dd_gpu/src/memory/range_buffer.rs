//! A buffer of ranges: a durable buffer of `Device` memory cut in ranges by the sub-allocator,
//! written by differences through the upload ring. The owner keeps it (the persistent buffers
//! of skinning and crowds), so nothing in it is shared: no lock. It keeps the bytes last sent,
//! so that a write compares before it marks anything: a range unchanged sends nothing.
//!
//! What a write pays: a comparison of its generation, of the bytes written with those kept,
//! and their copy where they differ; then the mark of its range, in a constant time: one span
//! per range, widened to its writes, kept in the place of the range's node. No allocation (the
//! copy, the spans and the list of the ranges marked are reserved at its creation). What it
//! costs to hold: its own size again in processor memory, the copy kept so that the comparison
//! is exact.

use crate::device::GpuDevice;
use crate::memory::kinds::{BufferDesc, BufferUsage, DeviceObject, MemoryKind};
use crate::memory::suballoc::{Lists, Range, SubAllocator};
use crate::model::error::GpuError;
use crate::model::handles::BufferId;
use crate::retire::widen;

/// Fixed (format): what a range is called in a refusal.
const RANGE: &str = "range";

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

/// What `RangeBuffer::send` hands each span to: its offset in the buffer and its bytes; a
/// refusal (`gpu.upload_full`) stops the send.
pub type SendSpan<'a> = dyn FnMut(u64, &[u8]) -> Result<(), GpuError> + 'a;

/// A span of bytes changed, to send.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Span {
    start: u64,
    end: u64,
}

/// What waits to be sent of the range of one node.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Pending {
    /// The span of the range changed since the last send.
    span: Option<Span>,
    /// Whether the node is in the list of the ranges marked.
    listed: bool,
}

/// A buffer of ranges: see the module.
pub struct RangeBuffer {
    buffer: BufferId,
    ranges: SubAllocator,
    /// The bytes last written, the whole buffer.
    kept: Box<[u8]>,
    /// What waits to be sent, by node of a range: one span per range.
    pending: Box<[Pending]>,
    /// The nodes marked since the last send, each once, in the order they were marked.
    marked: Vec<u32>,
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
        let nodes = ranges.saturating_mul(NODES_PER_RANGE).saturating_add(1);
        let mut cut = SubAllocator::new(1, nodes);
        cut.open_block(ONE_BLOCK, desc.bytes, Some(Lists::new()));
        Ok(RangeBuffer {
            buffer,
            ranges: cut,
            kept: vec![0; bytes].into_boxed_slice(),
            pending: vec![Pending::default(); widen(nodes)].into_boxed_slice(),
            marked: Vec::with_capacity(widen(nodes)),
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
        self.mark(
            range,
            Span {
                start: range.offset,
                end: range.offset + bytes,
            },
        );
        Some(RangeId { range, bytes })
    }

    /// Gives `range` back: what it had still to send is forgotten.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle` for a range given back already, or taken again by another since:
    /// nothing changed.
    pub fn give_range(&mut self, range: RangeId) -> Result<(), GpuError> {
        if !self.ranges.give(range.range) {
            return Err(GpuError::StaleHandle { object: RANGE });
        }
        if let Some(pending) = self.pending.get_mut(widen(range.range.node())) {
            pending.span = None;
        }
        Ok(())
    }

    /// Writes `bytes` at `offset` of `range`: only what differs from what was written before is
    /// marked to send.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle` for a range given back, or taken again by another since;
    /// `gpu.out_of_bounds` for bytes past the range. Nothing written.
    pub fn write(&mut self, range: RangeId, offset: u64, bytes: &[u8]) -> Result<(), GpuError> {
        if !self.ranges.holds(range.range) {
            return Err(GpuError::StaleHandle { object: RANGE });
        }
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
        let wide = |index: usize| u64::try_from(index).unwrap_or(u64::MAX);
        self.mark(
            range.range,
            Span {
                start: start + wide(first),
                end: start + wide(last) + 1,
            },
        );
        Ok(())
    }

    /// Marks `span` of `range` to send: the span of the range widened to it, the range listed
    /// once. A constant time; the spans of two ranges never merge, so that no byte is sent
    /// twice and none that did not change in a range of its own.
    fn mark(&mut self, range: Range, span: Span) {
        let node = range.node();
        let Some(pending) = self.pending.get_mut(widen(node)) else {
            return;
        };
        pending.span = Some(pending.span.map_or(span, |held| Span {
            start: held.start.min(span.start),
            end: held.end.max(span.end),
        }));
        if !pending.listed {
            pending.listed = true;
            // One place per node, reserved at the creation: the push never grows the list.
            self.marked.push(node);
        }
    }

    /// The bytes marked to send.
    pub fn pending_bytes(&self) -> u64 {
        self.marked
            .iter()
            .filter_map(|&node| {
                self.pending
                    .get(widen(node))
                    .and_then(|pending| pending.span)
            })
            .map(|span| span.end - span.start)
            .sum()
    }

    /// Hands each span marked to `send`, its offset in the buffer and its bytes, and forgets
    /// those it took: what goes through the upload ring.
    ///
    /// # Errors
    ///
    /// The first refusal of `send` (`gpu.upload_full` when the region of the image is full),
    /// returned at once: the span refused and those after it stay marked, sent by the next
    /// `send`.
    pub fn send(&mut self, send: &mut SendSpan<'_>) -> Result<(), GpuError> {
        let mut done = 0;
        let mut outcome = Ok(());
        for &node in &self.marked {
            let Some(pending) = self.pending.get_mut(widen(node)) else {
                done += 1;
                continue;
            };
            if let Some(span) = pending.span {
                let range = usize::try_from(span.start)
                    .ok()
                    .zip(usize::try_from(span.end).ok());
                if let Some(bytes) = range.and_then(|(start, end)| self.kept.get(start..end))
                    && let Err(refused) = send(span.start, bytes)
                {
                    outcome = Err(refused);
                    break;
                }
            }
            *pending = Pending::default();
            done += 1;
        }
        self.marked.drain(..done);
        outcome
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
            .field("marked", &self.marked.len())
            .finish_non_exhaustive()
    }
}
