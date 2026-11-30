//! A buffer of ranges: a durable buffer of `Device` memory cut in ranges by the sub-allocator,
//! written by differences through the upload ring. The owner keeps it (the persistent buffers
//! of skinning and crowds), so nothing in it is shared: no lock. It keeps the bytes last sent,
//! so that a write compares before it marks anything: a range unchanged sends nothing.
//!
//! What a write pays: a comparison of its generation, of the bytes written with those kept,
//! and their copy where they differ; then the mark of its range, in a constant time: one span
//! per range, widened to its writes, kept in the place of the range's node. No allocation (the
//! copy, the spans and the list of the ranges marked are reserved at its creation).
//!
//! What a send pays: per span handed, one indirect call and two comparisons (the bytes taken
//! against the span); a span the image does not hold whole leaves in pieces, its start moved
//! on and its place put last in the list, so that it never holds back the spans after it.
//!
//! What it costs to hold, in processor memory: its own size again, the copy kept so that the
//! comparison is exact; and 40 bytes per range for its send, its two nodes each holding a span
//! of 16 bytes and a place of 4 in the list of the ranges marked; plus the nodes of the
//! sub-allocator. All of it reserved and written at its creation, off the frame.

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

/// What `RangeBuffer::send` hands each span to: its offset in the buffer and its bytes. It
/// gives back the bytes it took from the start of the span, from none to all of them (more
/// count as all): fewer, and the rest waits for a later send. A refusal stops the send.
pub type SendSpan<'a> = dyn FnMut(u64, &[u8]) -> Result<u64, GpuError> + 'a;

/// What waits to be sent of the range of one node, read in its two bounds: `start > end`, the
/// node is not in the list of the ranges marked; `start == end`, it is listed with nothing to
/// send (its range given back after its mark); `start < end`, these bytes wait. No default: a
/// state of zeros would read as listed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Pending {
    start: u64,
    end: u64,
}

/// Fixed (format): the state of a node never marked, or sent.
const NOT_LISTED: Pending = Pending { start: 1, end: 0 };

impl Pending {
    /// Whether the node is in the list of the ranges marked.
    fn listed(self) -> bool {
        self.start <= self.end
    }

    /// The bytes that wait.
    fn bytes(self) -> u64 {
        self.end.saturating_sub(self.start)
    }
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
            pending: vec![NOT_LISTED; widen(nodes)].into_boxed_slice(),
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
            Pending {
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
        if let Some(pending) = self.pending.get_mut(widen(range.range.node()))
            && pending.listed()
        {
            // Listed still, with nothing to send: the node keeps its one place in the list.
            pending.end = pending.start;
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
            Pending {
                start: start + wide(first),
                end: start + wide(last) + 1,
            },
        );
        Ok(())
    }

    /// Marks `span` of `range` to send: the span of the range widened to it, or put in the
    /// place of a state with nothing to send, the range listed once. A constant time; the
    /// spans of two ranges never merge, so that no byte is sent twice and none that did not
    /// change in a range of its own.
    fn mark(&mut self, range: Range, span: Pending) {
        let node = range.node();
        let Some(pending) = self.pending.get_mut(widen(node)) else {
            return;
        };
        if !pending.listed() {
            // One place per node, reserved at the creation: the push never grows the list.
            self.marked.push(node);
            *pending = span;
        } else if pending.start == pending.end {
            *pending = span;
        } else {
            pending.start = pending.start.min(span.start);
            pending.end = pending.end.max(span.end);
        }
    }

    /// The bytes marked to send.
    pub fn pending_bytes(&self) -> u64 {
        self.marked
            .iter()
            .filter_map(|&node| self.pending.get(widen(node)))
            .map(|pending| pending.bytes())
            .sum()
    }

    /// Hands each span marked to `send`, in the order of the list, its offset in the buffer and
    /// its bytes, and forgets what it took: what goes through the upload ring. A span taken in
    /// part (the region of the image full) keeps its rest, its place is put last in the list,
    /// and the send stops: the next one starts with the spans after it, so that none waits
    /// behind a span the image does not hold. A `gpu.upload_full` from `send` counts as no byte
    /// taken: a lack of room is never a refusal.
    ///
    /// # Errors
    ///
    /// Any other refusal of `send`, returned at once: the span refused stays whole in its
    /// place, and those after it stay marked, for the next `send`.
    pub fn send(&mut self, send: &mut SendSpan<'_>) -> Result<(), GpuError> {
        let mut done = 0;
        let mut outcome = Ok(());
        let mut in_part = false;
        for &node in &self.marked {
            let Some(pending) = self.pending.get_mut(widen(node)) else {
                done += 1;
                continue;
            };
            let range = usize::try_from(pending.start)
                .ok()
                .zip(usize::try_from(pending.end).ok());
            if pending.start < pending.end
                && let Some(bytes) = range.and_then(|(start, end)| self.kept.get(start..end))
            {
                let taken = match send(pending.start, bytes) {
                    Ok(taken) => taken,
                    Err(GpuError::UploadFull { .. }) => 0,
                    Err(refused) => {
                        outcome = Err(refused);
                        break;
                    }
                };
                if taken < pending.end - pending.start {
                    pending.start += taken;
                    in_part = true;
                    break;
                }
            }
            *pending = NOT_LISTED;
            done += 1;
        }
        if in_part && let Some(rest) = self.marked.get_mut(done..) {
            // Its place put last, those after it one ahead: within the list, nothing allocated.
            rest.rotate_left(1);
        }
        self.marked.drain(..done);
        outcome
    }

    /// The bytes it reserved for its send, in processor memory: its states and its list.
    #[cfg(test)]
    pub(crate) fn send_reserve_bytes(&self) -> usize {
        core::mem::size_of_val(&*self.pending) + self.marked.capacity() * size_of::<u32>()
    }

    /// Destroys its buffer on `device`. Done, it is emptied at once, without allocating: its
    /// copy, its spans and its list given back to the processor, every range of before refused
    /// by `gpu.stale_handle`, nothing left to send.
    ///
    /// # Errors
    ///
    /// What `destroy` refuses (`gpu.retire_full`: destroy again after the next service point):
    /// the buffer stays whole, written and sent as before.
    pub fn destroy(&mut self, device: &GpuDevice) -> Result<(), GpuError> {
        device.destroy(DeviceObject::Buffer(self.buffer))?;
        self.ranges = SubAllocator::new(0, 0);
        self.kept = Box::default();
        self.pending = Box::default();
        self.marked = Vec::new();
        Ok(())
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
