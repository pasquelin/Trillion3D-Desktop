//! A buffer of ranges: a durable buffer of `Device` memory cut in ranges by the sub-allocator,
//! written by differences through the upload ring. The owner keeps it (the persistent buffers
//! of skinning and crowds), so nothing in it is shared: no lock. It keeps the bytes last sent,
//! so that a write compares before it marks anything: a range unchanged sends nothing.
//!
//! What a write pays: a comparison of its generation, of the bytes written with those kept,
//! and their copy where they differ; then the mark of its range, in a constant time: a test of
//! its state, then a `min` and a `max` without a branch, which widen the fresh span of the
//! range, kept in the place of the range's node. No allocation (the copy, the spans and the
//! list of the ranges marked are reserved at its creation).
//!
//! What a send pays: per node listed, at most three spans handed, the one leaving and then the
//! fresh one, cut in two around what the one leaving just sent; per span, one indirect call
//! and one comparison (the bytes taken against the span); and, when the span leaving left
//! whole, a `min`, a `max` and three tests of a piece for no byte (one per piece for its empty
//! state, one more before the piece after leaves), for that cut, so that no byte leaves twice
//! in one send. A span the image does not hold whole leaves in pieces: its
//! start only moves on, no mark widens it (marks go to the fresh span), and, at the head of a
//! send and once it took a byte, its place is put last in the list, so that it never holds
//! back the spans after it; a head that took nothing keeps its place, and that send sends no
//! byte and moves no place. The span leaving goes on to the end of the range before it starts
//! again from its start: from its mark, a byte waits for at most L − 1 bytes of its range,
//! and at most (k + 1) × ⌈L ÷ R⌉ useful sends, those where something leaves and that no
//! refusal other than the room stops; L the length of its range, R the fewest bytes a useful
//! send takes of it when it is at the head, k the most other ranges listed meanwhile; a range
//! alone, ⌈L ÷ R⌉. So the end of a range rewritten at every image leaves too, and no byte
//! leaves twice, unless marked again or in the step of a bound of a range.
//!
//! The step of the copies between buffers: every range starts on a multiple of the copy step of
//! the realization (`GpuLimits::upload_align_bytes`, read at the creation) and its length is
//! rounded up to it, the bytes added its own, never written by another; a mark is widened to
//! that step at its two ends, within its range, so that each span starts and ends on the step a
//! copy between buffers asks. The bytes added on either side are those of the copy kept, the
//! values the card has or will receive: nothing false is sent, a few bytes of a range leave
//! twice; two ranges never overlap. What it costs: a rounding of each end per mark, nothing per
//! send.
//!
//! What it costs to hold, in processor memory: its own size again, the copy kept so that the
//! comparison is exact, a direct buffer of the base counted under the account of its
//! description and given back at its destruction; and 72 bytes per range for its send, its
//! two nodes each holding two spans of 16 bytes (the one leaving and the fresh one) and a
//! place of 4 in the list of the ranges marked; plus the nodes of the sub-allocator. All of it
//! reserved and written at its creation, off the frame.

use t3dd_alloc::DirectBuffer;
use t3dd_alloc::codes::DIRECT_BUFFER_FAILED;
use t3dd_journal::journal;

use crate::device::GpuDevice;
use crate::memory::kinds::{BufferDesc, BufferUsage, DeviceObject, MemoryKind};
use crate::memory::suballoc::{Lists, Range, SubAllocator};
use crate::model::error::GpuError;
use crate::model::handles::BufferId;
use crate::module::GPU_CHANNEL;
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
///
/// What it holds to: it takes of the span what the room of the region holds, its offset
/// aligned, rounded down to the copy step of the realization, read from
/// `GpuLimits::upload_align_bytes`: the whole span when it fits; otherwise at least one step
/// when one step is left. It never refuses a span for being larger than the room: a lack of
/// room says `Ok(0)`, never a refusal. What it gives back is a multiple of the copy step: every
/// span starts and ends on it, the end of its range rounded up to it. A head of a send that
/// takes nothing keeps its place, so a callback that took all or nothing would starve it and
/// every range behind it.
pub type SendSpan<'a> = dyn FnMut(u64, &[u8]) -> Result<u64, GpuError> + 'a;

/// A span of bytes of the buffer, its two bounds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Span {
    start: u64,
    end: u64,
}

impl Span {
    /// Its bytes: none when its start is not before its end.
    fn bytes(self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    /// Whether it holds bytes.
    fn waits(self) -> bool {
        self.start < self.end
    }

    /// The pieces of this fresh span around `gone`, which just left whole: the one after it,
    /// as the span leaving, and the one before it, as the fresh span. A `min`, a `max` and a
    /// test of each piece: a piece with no byte takes the empty state of its new role, never
    /// left reversed (a reversed span leaving would read as not listed).
    ///
    /// Nothing is lost: a byte of this span outside `gone` lies before it, in the piece
    /// before, or after it, in the piece after; those of `gone` just left with the copy kept,
    /// which no mark changes during a send. Nothing leaves twice in one send: the piece before
    /// ends at or before the start of `gone`, and the piece after starts at or after its end.
    /// The start of the span leaving only moves on: from the end of `gone` to the start of the
    /// piece after, over bytes outside this span, so never over a byte marked that waits; with
    /// no piece after, it goes round to the start of the piece before, which then holds every
    /// byte marked that waits.
    fn around(self, gone: Span) -> (Span, Span) {
        let before = Span {
            start: self.start,
            end: self.end.min(gone.start),
        };
        let after = Span {
            start: self.start.max(gone.end),
            end: self.end,
        };
        (
            if after.waits() {
                after
            } else {
                NOTHING_LEAVING
            },
            if before.waits() { before } else { FRESH_EMPTY },
        )
    }
}

/// What waits to be sent of the range of one node, in two spans. `sending`, the span leaving:
/// its start only moves on, nothing widens it, and once it left whole the piece of the fresh
/// span after it takes its place; it is also the state of the node, `start > end` not in the
/// list of the ranges marked, `start == end` listed with nothing leaving. `fresh`, the span of
/// the marks since it left: empty, it is `FRESH_EMPTY`, so that a mark widens it without a
/// branch. No default: a state of zeros would read as listed. Aligned on `PENDING_ALIGN_BYTES`,
/// its size, so that a mark touches one line of cache, never two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(align(32))]
struct Pending {
    sending: Span,
    fresh: Span,
}

/// Fixed (structure): the alignment of `Pending`, in bytes: its size, its two spans of 16
/// bytes. A block of a power of two of bytes, aligned on its size, lies within one line of
/// cache of any size from it up; every line of cache known is at least this long.
const PENDING_ALIGN_BYTES: usize = 32;

// The attribute above cannot name the constant: the size must be the one it names, which
// keeps 72 bytes per range; that the alignment agrees is a test.
const _: () = assert!(
    size_of::<Pending>() == PENDING_ALIGN_BYTES,
    "what waits of a node takes PENDING_ALIGN_BYTES"
);

/// The bytes of a span, as the doc of the module counts them.
#[cfg(test)]
pub(crate) const SPAN_BYTES: usize = size_of::<Span>();
/// The bytes of what waits of one node, its two spans, as the doc of the module counts them.
#[cfg(test)]
pub(crate) const PENDING_BYTES: usize = size_of::<Pending>();
/// The alignment of what waits of one node.
#[cfg(test)]
pub(crate) const PENDING_ALIGN: usize = align_of::<Pending>();

/// Fixed (format): the fresh span with no byte, whose bounds a `min` and a `max` replace at
/// the first mark.
const FRESH_EMPTY: Span = Span {
    start: u64::MAX,
    end: 0,
};

/// Fixed (format): the span leaving of a node listed with nothing leaving.
const NOTHING_LEAVING: Span = Span { start: 0, end: 0 };

/// Fixed (format): the state of a node never marked, or sent.
const NOT_LISTED: Pending = Pending {
    sending: Span { start: 1, end: 0 },
    fresh: FRESH_EMPTY,
};

impl Pending {
    /// Whether the node is in the list of the ranges marked.
    fn listed(self) -> bool {
        self.sending.start <= self.sending.end
    }

    /// The bytes that wait, in its two spans.
    fn bytes(self) -> u64 {
        self.sending.bytes() + self.fresh.bytes()
    }

    /// Hands its spans to `send`: the one leaving; once it left whole, the fresh one is cut
    /// around what it sent (the copy kept is the same, so those bytes would leave twice for
    /// nothing), its piece after as the span leaving and its piece before as the fresh one;
    /// then the span leaving, then the fresh one in its place. Three calls at most: no mark
    /// falls during a send, which holds the buffer alone. Whether nothing waits any more; a
    /// span taken in part keeps its rest, its start moved on.
    ///
    /// Read the start of the span leaving as a cursor on the ring of the positions of the
    /// range (the start of the fresh span while nothing leaves). It moves on by what is taken,
    /// jumps forward at a cut over bytes not marked only, and comes back to the start of the
    /// range only when nothing marked lies after it. So from the mark of a byte, it goes round
    /// at most once: at most L − 1 bytes of the range leave before that byte, L the length of
    /// the range. A lack of room at any of the three calls keeps a rest, and nothing is lost.
    fn hand_to(&mut self, kept: &[u8], send: &mut SendSpan<'_>) -> Result<Handed, GpuError> {
        let gone = self.sending;
        if gone.waits() {
            if !leave(&mut self.sending, kept, send)? {
                return Ok(Handed::InPart {
                    took: self.sending.start != gone.start,
                });
            }
            (self.sending, self.fresh) = self.fresh.around(gone);
            if self.sending.waits() && !leave(&mut self.sending, kept, send)? {
                return Ok(Handed::InPart { took: true });
            }
        }
        if self.fresh.waits() {
            self.sending = core::mem::replace(&mut self.fresh, FRESH_EMPTY);
            let first = self.sending.start;
            if !leave(&mut self.sending, kept, send)? {
                return Ok(Handed::InPart {
                    took: gone.waits() || self.sending.start != first,
                });
            }
        }
        Ok(Handed::Whole)
    }
}

/// What `Pending::hand_to` gives back.
enum Handed {
    /// Nothing waits any more.
    Whole,
    /// A span taken in part keeps its rest; `took`, whether its first call took a byte.
    InPart { took: bool },
}

/// Hands `span` of `kept` to `send`: whether it left whole. Taken in part, its start moves on
/// by the bytes taken; a `gpu.upload_full` counts as no byte taken. Any other refusal leaves
/// it whole.
fn leave(span: &mut Span, kept: &[u8], send: &mut SendSpan<'_>) -> Result<bool, GpuError> {
    let bytes = usize::try_from(span.start)
        .ok()
        .zip(usize::try_from(span.end).ok())
        .and_then(|(start, end)| kept.get(start..end));
    let Some(bytes) = bytes else {
        return Ok(true);
    };
    let taken = match send(span.start, bytes) {
        Ok(taken) => taken,
        Err(GpuError::UploadFull { .. }) => 0,
        Err(refused) => return Err(refused),
    };
    if taken < span.bytes() {
        span.start += taken;
        return Ok(false);
    }
    Ok(true)
}

/// Fixed (structure): the bytes a write compares at once when it looks for the bounds of a
/// change, those of one word of 64 bits, the width `block_change` reads.
const COMPARE_BLOCK: usize = size_of::<u64>();

/// The bits of a block of `COMPARE_BLOCK` bytes that differ between `old` and `new`, its first
/// byte the lowest.
fn block_change(old: &[u8; COMPARE_BLOCK], new: &[u8; COMPARE_BLOCK]) -> u64 {
    u64::from_le_bytes(*old) ^ u64::from_le_bytes(*new)
}

/// The index of the first and of the last byte that differ between `old` and `new`, of the same
/// length; none when they are equal. The two slices are compared whole first, the common case
/// of a write that changes nothing; then the bounds are looked for by blocks of
/// `COMPARE_BLOCK` bytes, from each end, and found in the block or the rest that holds them.
fn changed_bounds(old: &[u8], new: &[u8]) -> Option<(usize, usize)> {
    if old == new {
        return None;
    }
    let (old_blocks, old_rest) = old.as_chunks::<COMPARE_BLOCK>();
    let (new_blocks, new_rest) = new.as_chunks::<COMPARE_BLOCK>();
    let rest_at = old_blocks.len() * COMPARE_BLOCK;
    let blocks = || old_blocks.iter().zip(new_blocks).enumerate();
    let rest = || old_rest.iter().zip(new_rest);
    let first = blocks()
        .find_map(|(block, (old, new))| {
            let change = block_change(old, new);
            (change != 0).then(|| block * COMPARE_BLOCK + widen(change.trailing_zeros() / u8::BITS))
        })
        .or_else(|| {
            rest()
                .position(|(old, new)| old != new)
                .map(|at| rest_at + at)
        })?;
    let last = rest()
        .rposition(|(old, new)| old != new)
        .map(|at| rest_at + at)
        .or_else(|| {
            blocks().rev().find_map(|(block, (old, new))| {
                let change = block_change(old, new);
                (change != 0).then(|| {
                    block * COMPARE_BLOCK
                        + widen((u64::BITS - 1 - change.leading_zeros()) / u8::BITS)
                })
            })
        })
        .unwrap_or(first);
    Some((first, last))
}

/// A buffer of ranges: see the module.
pub struct RangeBuffer {
    buffer: BufferId,
    ranges: SubAllocator,
    /// The bytes last written, the whole buffer: a buffer of the base counted under the
    /// account of its description.
    kept: DirectBuffer<u8>,
    /// What waits to be sent, by node of a range: two spans per node, the one leaving and the
    /// fresh one.
    pending: Box<[Pending]>,
    /// The nodes marked since the last send, each once, in the order they were marked.
    marked: Vec<u32>,
    /// The copy step of the realization, `GpuLimits::upload_align_bytes`, a power of two (a
    /// buffer of ranges is refused otherwise): the bounds of every range and of every span
    /// marked lie on it.
    step: u64,
}

impl GpuDevice {
    /// Makes a buffer of ranges of `desc` (its kind `Device`, its uses those of a copy's
    /// destination), cut in at most `ranges` ranges. Off the frame.
    ///
    /// # Errors
    ///
    /// What `create_buffer` refuses; `gpu.invalid_description` for a buffer that is not of
    /// `Device` memory or that a copy may not write, or on a realization whose copy step
    /// (`GpuLimits::upload_align_bytes`) is not a power of two, which no range could start on;
    /// `gpu.processor_memory_refused` when the system refuses the memory of its copy kept on the
    /// processor, before anything is made on the card, the error of the system said in the
    /// journal, channel `gpu`.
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
        // The copy step itself, a power of two, so that a mark rounds by a mask and a range taken
        // aligned on it starts on it (the sub-allocator aligns on powers of two only): a step
        // that is not one could not be kept by any range, and is refused before anything is made.
        let step = self.upload_align();
        if !step.is_power_of_two() {
            return Err(GpuError::InvalidDescription {
                reason: "a buffer of ranges asks a copy step that is a power of two",
            });
        }
        let rounded =
            desc.bytes
                .checked_next_multiple_of(step)
                .ok_or(GpuError::InvalidDescription {
                    reason: "a buffer of ranges rounded up to the copy step",
                })?;
        let desc = &BufferDesc {
            bytes: rounded,
            ..*desc
        };
        let bytes = usize::try_from(desc.bytes).map_err(|_| GpuError::InvalidDescription {
            reason: "a buffer of ranges is kept on the processor too",
        })?;
        // Made before the buffer: refused, nothing is left on the card. The error of the system
        // cannot travel in a refusal of the layer: the journal says it.
        let kept = DirectBuffer::new(desc.account, bytes).map_err(|error| {
            // The text of the error is written only when the channel keeps the line: the
            // journal reads its values behind its gate.
            journal!(
                warn,
                GPU_CHANNEL,
                "the copy of a buffer of ranges kept on the processor, {} bytes, was refused by the system ({}): {}",
                desc.bytes,
                DIRECT_BUFFER_FAILED,
                error.to_string().as_str()
            );
            GpuError::ProcessorMemoryRefused {
                what: "the copy of a buffer of ranges kept on the processor",
                bytes: desc.bytes,
            }
        })?;
        let buffer = self.create_buffer(desc, None)?;
        let nodes = ranges.saturating_mul(NODES_PER_RANGE).saturating_add(1);
        let mut cut = SubAllocator::new(1, nodes);
        cut.open_block(ONE_BLOCK, desc.bytes, Some(Lists::new()));
        Ok(RangeBuffer {
            buffer,
            ranges: cut,
            kept,
            pending: vec![NOT_LISTED; widen(nodes)].into_boxed_slice(),
            marked: Vec::with_capacity(widen(nodes)),
            step,
        })
    }
}

impl RangeBuffer {
    /// Its buffer, for the copies and the views.
    pub fn buffer(&self) -> BufferId {
        self.buffer
    }

    /// Takes a range of `bytes` aligned on `align`, a power of two, and on the copy step: none
    /// when the buffer holds no such free range. Its length is rounded up to the copy step, the
    /// bytes added its own. Its bytes start at zero, sent whole at the next send.
    pub fn take_range(&mut self, bytes: u64, align: u64) -> Option<RangeId> {
        let align = align.max(self.step);
        let length = bytes.checked_next_multiple_of(self.step)?;
        let range = self.ranges.take(ONE_BLOCK, length, align)?;
        let start = usize::try_from(range.offset).ok()?;
        let end = start.checked_add(usize::try_from(length).ok()?)?;
        if let Some(kept) = self.kept.as_mut_slice().get_mut(start..end) {
            kept.fill(0);
        }
        let taken = RangeId { range, bytes };
        self.mark(
            taken,
            Span {
                start: range.offset,
                end: range.offset + length,
            },
        );
        Some(taken)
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
            pending.sending = NOTHING_LEAVING;
            pending.fresh = FRESH_EMPTY;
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
        let kept = self
            .kept
            .as_mut_slice()
            .get_mut(at..at + bytes.len())
            .ok_or_else(out)?;
        let Some((first, last)) = changed_bounds(kept, bytes) else {
            return Ok(());
        };
        kept[first..=last].copy_from_slice(&bytes[first..=last]);
        let wide = |index: usize| u64::try_from(index).unwrap_or(u64::MAX);
        self.mark(
            range,
            Span {
                start: start + wide(first),
                end: start + wide(last) + 1,
            },
        );
        Ok(())
    }

    /// Marks `span` of `range` to send: the span widened to the copy step at its two ends,
    /// within the range, then the fresh span of the range widened to it, the range listed
    /// once. A constant time, a test of the state and then no branch; the spans of two ranges
    /// never merge, so that no byte is sent twice but in the step of a bound of a range, and
    /// none that did not change in a range of its own.
    fn mark(&mut self, range: RangeId, span: Span) {
        // The range starts on the step and its length is rounded up to it: the span widened
        // stays within it. A mask and an addition per end.
        let mask = !(self.step - 1);
        let end = (range.offset() + range.bytes + self.step - 1) & mask;
        let span = Span {
            start: span.start & mask,
            end: ((span.end + self.step - 1) & mask).min(end),
        };
        let node = range.range.node();
        let Some(pending) = self.pending.get_mut(widen(node)) else {
            return;
        };
        if !pending.listed() {
            // One place per node, reserved at the creation: the push never grows the list.
            self.marked.push(node);
            pending.sending = NOTHING_LEAVING;
        }
        // The span leaving is left as it is: its start never moves back, so that its end
        // leaves however often the range is written.
        pending.fresh.start = pending.fresh.start.min(span.start);
        pending.fresh.end = pending.fresh.end.max(span.end);
    }

    /// The bytes marked to send: those of the two spans of every range listed, the one leaving
    /// and the fresh one, which may overlap (a part written again while it leaves counts
    /// twice, at most twice the bytes of its range).
    pub fn pending_bytes(&self) -> u64 {
        self.marked
            .iter()
            .filter_map(|&node| self.pending.get(widen(node)))
            .map(|pending| pending.bytes())
            .sum()
    }

    /// Hands each span marked to `send`, in the order of the list, its offset in the buffer and
    /// its bytes, and forgets what it took: what goes through the upload ring. Per range, the
    /// span leaving first, then the span of the marks since, in the same send. A span taken in
    /// part (the region of the image full) keeps its rest, and the send stops; at the head of
    /// the send and once it took a byte, its place is put last in the list, so that none waits
    /// behind a span the image does not hold; reached further on, or at the head with nothing
    /// taken, it keeps its place, the head of the next send. A `gpu.upload_full` from `send`
    /// counts as no byte taken: a lack of room is never a refusal.
    ///
    /// # Errors
    ///
    /// Any other refusal of `send`, returned at once: the span refused stays whole in its
    /// place, and those after it stay marked, for the next `send`.
    pub fn send(&mut self, send: &mut SendSpan<'_>) -> Result<(), GpuError> {
        let mut done = 0;
        let mut outcome = Ok(());
        let mut in_part_took = false;
        let kept = self.kept.as_slice();
        for &node in &self.marked {
            let Some(pending) = self.pending.get_mut(widen(node)) else {
                done += 1;
                continue;
            };
            match pending.hand_to(kept, send) {
                Ok(Handed::Whole) => {
                    *pending = NOT_LISTED;
                    done += 1;
                }
                Ok(Handed::InPart { took }) => {
                    in_part_took = took;
                    break;
                }
                Err(refused) => {
                    outcome = Err(refused);
                    break;
                }
            }
        }
        // Only the head of the send goes last when taken in part, and only once it took a
        // byte: a head that took nothing keeps its place and the send sends no byte; a range
        // reached further on, the room of the image spent before it, keeps its place, which is
        // then the head. So every useful send that does not serve a range moves one node at
        // least from before it.
        if in_part_took && done == 0 {
            // The head put last, those after it one ahead: within the list, nothing allocated;
            // the list holds the head, so it is not empty.
            self.marked.rotate_left(1);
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
        self.kept.release();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A span from `start` to `end`.
    const fn span(start: u64, end: u64) -> Span {
        Span { start, end }
    }

    /// The bounds of a change found byte by byte, from each end: the reference the search by
    /// blocks must match.
    fn changed_bounds_by_byte(old: &[u8], new: &[u8]) -> Option<(usize, usize)> {
        let first = old.iter().zip(new).position(|(old, new)| old != new)?;
        let last = old
            .iter()
            .zip(new)
            .rposition(|(old, new)| old != new)
            .unwrap_or(first);
        Some((first, last))
    }

    #[test]
    fn the_bounds_of_a_change_are_those_found_byte_by_byte() {
        // One buffer, its bytes varied, cut from its start at every length: the blocks are cut
        // from the start of the slice, so what is found depends only on the length and on the
        // places that change. Each change flips bits, so a changed byte never keeps its value.
        const LONGEST: usize = 40;
        let old: Vec<u8> = (0..LONGEST)
            .map(|at| u8::try_from(at).unwrap_or(0).wrapping_mul(7))
            .collect();
        let mut tried = 0_usize;
        for length in 0..=LONGEST {
            let old = &old[..length];
            let mut new = old.to_vec();
            let mut check = |new: &[u8]| {
                assert_eq!(
                    changed_bounds(old, new),
                    changed_bounds_by_byte(old, new),
                    "length {length}, {old:?} against {new:?}"
                );
                tried += 1;
            };
            // Nothing changed.
            check(&new);
            // One byte changed, then two: every place, at the start, in the middle, at the end,
            // in the rest short of a block, and every pair, near and far apart.
            for one in 0..length {
                new[one] ^= 0x80;
                check(&new);
                for two in one + 1..length {
                    new[two] ^= 0x01;
                    check(&new);
                    new[two] ^= 0x01;
                }
                new[one] ^= 0x80;
            }
            // Every byte changed.
            for byte in &mut new {
                *byte = !*byte;
            }
            check(&new);
        }
        // Per length n: nothing changed, all changed, n single bytes and n × (n − 1) ÷ 2 pairs,
        // so 2 + n × (n + 1) ÷ 2 cases; summed over n from 0 to LONGEST.
        assert_eq!(
            tried,
            2 * (LONGEST + 1) + LONGEST * (LONGEST + 1) * (LONGEST + 2) / 6
        );
    }

    #[test]
    fn the_fresh_span_is_cut_around_what_just_left() {
        let fresh = span(10, 20);
        // What left, then the piece after it, as the span leaving, and the piece before it, as
        // the fresh span: each byte of the fresh span in one piece unless it left, none outside
        // it, an empty piece in the empty state of its role.
        let table = [
            // Before the fresh span, apart and touching it.
            (fresh, span(0, 5), fresh, FRESH_EMPTY),
            (fresh, span(5, 10), fresh, FRESH_EMPTY),
            // After it, apart and touching it.
            (fresh, span(25, 30), NOTHING_LEAVING, fresh),
            (fresh, span(20, 25), NOTHING_LEAVING, fresh),
            // At its start, at its end, across each of its bounds.
            (fresh, span(10, 15), span(15, 20), FRESH_EMPTY),
            (fresh, span(15, 20), NOTHING_LEAVING, span(10, 15)),
            (fresh, span(5, 15), span(15, 20), FRESH_EMPTY),
            (fresh, span(15, 25), NOTHING_LEAVING, span(10, 15)),
            // In its middle, one byte in its middle, the whole of it, all around it.
            (fresh, span(12, 15), span(15, 20), span(10, 12)),
            (fresh, span(14, 15), span(15, 20), span(10, 14)),
            (fresh, fresh, NOTHING_LEAVING, FRESH_EMPTY),
            (fresh, span(5, 25), NOTHING_LEAVING, FRESH_EMPTY),
            // A fresh span of one byte: that byte, or a byte beside it.
            (span(10, 11), span(10, 11), NOTHING_LEAVING, FRESH_EMPTY),
            (span(10, 11), span(9, 10), span(10, 11), FRESH_EMPTY),
            (span(10, 11), span(11, 12), NOTHING_LEAVING, span(10, 11)),
            // The fresh span empty: nothing either side.
            (FRESH_EMPTY, span(0, 5), NOTHING_LEAVING, FRESH_EMPTY),
        ];
        for (fresh, gone, leaving, kept_fresh) in table {
            assert_eq!(
                fresh.around(gone),
                (leaving, kept_fresh),
                "{fresh:?} around {gone:?}"
            );
        }
    }

    /// Sends every span of `ranges` whole: their offsets and bytes, in the order handed.
    fn sent_spans(ranges: &mut RangeBuffer) -> Vec<(u64, u64)> {
        let mut sent = Vec::new();
        let outcome = ranges.send(&mut |offset, bytes| {
            let bytes = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            sent.push((offset, bytes));
            Ok(bytes)
        });
        assert_eq!(outcome, Ok(()));
        sent
    }

    #[test]
    fn a_range_off_the_step_leaves_widened_to_it() {
        use crate::backend::DeviceOptions;
        use crate::retire::tests::{buffer_desc, device_at_step};

        // A realization whose copies between buffers step by 4 bytes.
        let device = device_at_step(4, &DeviceOptions::default());
        let mut ranges = device
            .create_range_buffer(&buffer_desc(64), 4)
            .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
        let range = ranges
            .take_range(16, 1)
            .unwrap_or_else(|| panic!("a range"));
        assert_eq!(sent_spans(&mut ranges), [(range.offset(), 16)]);
        // A mark on [3, 6) of the range leaves as [0, 8).
        assert_eq!(ranges.write(range, 3, &[1, 2, 3]), Ok(()));
        assert_eq!(sent_spans(&mut ranges), [(range.offset(), 8)]);
        // Two ranges taken one after the other, aligned on one byte, of 3 and 5 bytes: the
        // second starts on the step after the first.
        let mut ranges = device
            .create_range_buffer(&buffer_desc(64), 4)
            .unwrap_or_else(|error| panic!("a buffer of ranges: {error}"));
        let first = ranges.take_range(3, 1).unwrap_or_else(|| panic!("a range"));
        let second = ranges.take_range(5, 1).unwrap_or_else(|| panic!("a range"));
        assert_eq!(second.offset(), first.offset() + 4);
        // Both marked, then sent: no byte copied twice.
        let mut spans = sent_spans(&mut ranges);
        assert_eq!(ranges.write(first, 0, &[7; 3]), Ok(()));
        assert_eq!(ranges.write(second, 0, &[9; 5]), Ok(()));
        spans.extend(sent_spans(&mut ranges));
        let (taken, again) = spans.split_at(2);
        for spans in [taken, again] {
            let [(a, a_bytes), (b, _)] = spans else {
                panic!("one span per range: {spans:?}");
            };
            assert!(a + a_bytes <= *b, "no byte copied twice: {spans:?}");
            assert!(
                spans
                    .iter()
                    .all(|(at, bytes)| at % 4 == 0 && bytes % 4 == 0)
            );
        }
    }

    #[test]
    fn a_copy_step_off_a_power_of_two_refuses_a_buffer_of_ranges() {
        use crate::backend::DeviceOptions;
        use crate::retire::tests::{buffer_desc, device_at_step};

        // A realization whose copies between buffers step by 12 bytes: no range of a buffer of
        // ranges could start on its step; refused, never made on another step.
        let device = device_at_step(12, &DeviceOptions::default());
        assert!(matches!(
            device.create_range_buffer(&buffer_desc(64), 4),
            Err(GpuError::InvalidDescription { .. })
        ));
    }
}
