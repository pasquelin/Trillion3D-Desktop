//! One array of the scene on the card: its buffer, its view, the version the graph reads, and the
//! copy the processor keeps of what it writes there
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.5).
//!
//! What an image sends may be lost with it, and the copy kept compares before it marks: the same
//! bytes written again would send nothing. The array therefore knows which ranges it wrote since
//! the card last had everything, and writes those again after a loss, marked whatever they hold.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;

use t3dd_alloc::MemoryAccount;
use t3dd_collections::NameId;
use t3dd_gpu::{
    BindIndex, BufferDesc, BufferId, BufferUsage, DeviceObject, GpuDevice, GpuError, MemoryKind,
    PassRecorder, RangeBuffer, RangeId, ViewDesc, ViewId, ViewResource,
};
use t3dd_render_graph::VersionCell;

use crate::scene::at;
use crate::scene::lent::Lent;

/// Fixed (structure): the bytes of a range of an array: what may leave between two far records
/// changed together, against a state of 72 bytes held per range.
const RANGE_BYTES: u64 = 2_048;
/// Fixed (format): the step of the ranges, a word of a shader.
const WORD_ALIGN: u64 = 4;
/// Fixed (structure): the bytes written at once by a rewriting.
const PIECE_BYTES: usize = 64;

/// What names and accounts an array.
#[derive(Clone, Copy, Debug)]
pub struct ArrayTag {
    /// The memory account.
    pub account: MemoryAccount,
    /// The name the tools of the card show.
    pub name: NameId,
}

/// One range, taken.
#[derive(Clone, Copy, Debug)]
struct HeldRange {
    id: RangeId,
    /// Written since the card last had everything.
    dirty: bool,
}

/// The copy the processor keeps, and what of it is under way.
#[derive(Debug)]
struct ArrayCopy {
    ranges: RangeBuffer,
    held: Vec<Option<HeldRange>>,
    /// Whether the image under way sent some of it.
    flying: bool,
    /// Whether a range is dirty.
    touched: bool,
    written: u64,
}

impl ArrayCopy {
    /// Counts one more writing, and says it to the graph by `version`.
    fn note_written(&mut self, version: &VersionCell) {
        self.written = self.written.wrapping_add(1);
        version.publish(self.written);
    }

    /// Writes `bytes` at `offset` of the range `rank`. `again` marks them whatever the copy holds.
    fn put_in(&mut self, rank: usize, offset: u64, bytes: &[u8], again: bool) {
        let Some(Some(held)) = self.held.get_mut(rank) else {
            return;
        };
        if again {
            // What differs from the copy is marked: the contrary of the bytes, then the bytes.
            let mut start = offset;
            for piece in bytes.chunks(PIECE_BYTES) {
                let mut contrary = [0; PIECE_BYTES];
                for (to, from) in contrary.iter_mut().zip(piece) {
                    *to = !*from;
                }
                let piece_bytes = contrary.get(..piece.len()).unwrap_or(&[]);
                let _ = self.ranges.write(held.id, start, piece_bytes);
                start += t3dd_base::saturated_u64(piece.len());
            }
        }
        // A range held is live, and its caller writes inside it.
        let _ = self.ranges.write(held.id, offset, bytes);
        held.dirty = true;
        self.touched = true;
    }

    /// Writes `bytes` at `offset` of an array cut in even ranges.
    fn put(&mut self, offset: u64, bytes: &[u8], again: bool) {
        let mut offset = offset;
        let mut rest = bytes;
        while !rest.is_empty() {
            let inside = offset % RANGE_BYTES;
            let room = t3dd_base::saturated_u32_of(RANGE_BYTES - inside);
            let (now, later) = rest.split_at(rest.len().min(at(room)));
            let rank = t3dd_base::saturated_u32_of(offset / RANGE_BYTES);
            self.put_in(at(rank), inside, now, again);
            offset += t3dd_base::saturated_u64(now.len());
            rest = later;
        }
    }
}

/// Writes in an array, lent for the time of a call.
#[derive(Debug)]
pub struct ArrayWriter<'a> {
    copy: &'a mut ArrayCopy,
    again: bool,
}

impl ArrayWriter<'_> {
    /// Writes `bytes` at `offset` of an array cut in even ranges; what passes its end is left out.
    pub fn write(&mut self, offset: u64, bytes: &[u8]) {
        self.copy.put(offset, bytes, self.again);
    }

    /// Writes `bytes` at `offset` of the range `rank`, taken by [`CardArray::take`].
    pub fn write_in(&mut self, rank: usize, offset: u64, bytes: &[u8]) {
        self.copy.put_in(rank, offset, bytes, self.again);
    }
}

/// The bytes the passes of an image may still send, shared by the workers that record them.
#[derive(Debug, Default)]
pub struct Allowance(AtomicU64);

impl Allowance {
    /// No bound but the room of the image.
    pub fn whole() -> Self {
        Self(AtomicU64::new(u64::MAX))
    }

    /// Grants `bytes` to the image under way. By its head.
    pub fn grant(&self, bytes: u64) {
        // Relaxed, as every word here: the nodes of the image order the head and the passes.
        self.0.store(bytes, Ordering::Relaxed);
    }

    /// Takes `most` bytes, or what is left.
    fn take(&self, most: u64) -> u64 {
        let less = |left: u64| Some(left.saturating_sub(most));
        let before = self
            .0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, less);
        before.unwrap_or_default().min(most)
    }

    /// Gives back what was taken and not sent.
    fn give_back(&self, bytes: u64) {
        self.0.fetch_add(bytes, Ordering::Relaxed);
    }
}

/// How the ranges of an array are cut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cut {
    /// The processor writes its first `bytes` bytes, in even ranges.
    Even {
        /// Those bytes.
        bytes: u64,
    },
    /// The processor takes ranges of any size, `most` at once.
    Free {
        /// The most ranges.
        most: u32,
    },
    /// The card alone writes it.
    Card,
}

/// What the taking of a range gave.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    /// The range, written.
    Range {
        /// Its rank.
        rank: usize,
        /// Its first byte.
        first: u64,
    },
    /// The array has no room for it.
    Full,
    /// The array is lent at this instant.
    Busy,
}

/// An array of the scene on the card.
#[derive(Debug)]
pub struct CardArray {
    buffer: BufferId,
    bytes: u64,
    view: OnceLock<ViewId>,
    version: VersionCell,
    copy: Option<Lent<ArrayCopy>>,
    /// Whether the card had everything once: its first content is there. Beside the copy: a pass
    /// reads it while another holds the copy.
    landed: AtomicBool,
}

impl CardArray {
    /// Makes an array of `bytes` bytes. Off the image.
    ///
    /// # Errors
    ///
    /// What the card refuses of the buffer.
    pub fn new(device: &GpuDevice, tag: &ArrayTag, bytes: u64, cut: Cut) -> Result<Self, GpuError> {
        let bytes = bytes.next_multiple_of(WORD_ALIGN).max(WORD_ALIGN);
        let desc = BufferDesc {
            bytes,
            kind: MemoryKind::Device,
            usage: BufferUsage::COPY_DESTINATION
                .with(BufferUsage::SHADER_READ)
                .with(BufferUsage::SHADER_WRITE),
            account: tag.account,
            name: tag.name,
        };
        let (buffer, copy) = match cut {
            Cut::Card => (device.create_buffer(&desc, None)?, None),
            Cut::Even { bytes: written } => {
                let written = written.min(bytes);
                let count = t3dd_base::saturated_u32_of(written.div_ceil(RANGE_BYTES));
                let mut ranges = device.create_range_buffer(&desc, count.max(1))?;
                let mut held = Vec::with_capacity(at(count));
                let mut left = written;
                while left > 0 {
                    let id = ranges.take_range(left.min(RANGE_BYTES), WORD_ALIGN).ok_or(
                        GpuError::InvalidDescription {
                            reason: "an array of the scene that does not hold all its ranges",
                        },
                    )?;
                    held.push(Some(HeldRange { id, dirty: true }));
                    left = left.saturating_sub(RANGE_BYTES);
                }
                (ranges.buffer(), Some((ranges, held)))
            }
            Cut::Free { most } => {
                let ranges = device.create_range_buffer(&desc, most.max(1))?;
                (ranges.buffer(), Some((ranges, Vec::new())))
            }
        };
        // Free ranges have no first content: each says itself whether it is there.
        let landed = copy.as_ref().is_none_or(|(_, held)| held.is_empty());
        Ok(Self {
            buffer,
            landed: AtomicBool::new(landed),
            bytes,
            view: OnceLock::new(),
            version: VersionCell::new(),
            copy: copy.map(|(ranges, held)| {
                Lent::new(ArrayCopy {
                    ranges,
                    touched: !held.is_empty(),
                    held,
                    flying: false,
                    written: 0,
                })
            }),
        })
    }

    /// Its buffer.
    pub fn buffer(&self) -> BufferId {
        self.buffer
    }

    /// Its bytes on the card.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// The version of its content, for the graph.
    pub fn version(&self) -> VersionCell {
        self.version.clone()
    }

    /// Makes its view once its memory is resident. Whether it has one. Off the image.
    ///
    /// # Errors
    ///
    /// What the card refuses, besides a memory that is not resident yet.
    pub fn reside(&self, device: &GpuDevice) -> Result<bool, GpuError> {
        if self.view.get().is_some() {
            return Ok(true);
        }
        let desc = ViewDesc {
            resource: ViewResource::Buffer(self.buffer),
            writable: true,
        };
        match device.create_view(&desc) {
            Ok(view) => {
                // Made by the point of service alone: the place is free.
                let _ = self.view.set(view);
                Ok(true)
            }
            Err(GpuError::NotResidentYet) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Where a shader reads it; the first place before it has a view, which no pass reads.
    pub fn bind(&self) -> BindIndex {
        self.view.get().map_or(BindIndex(0), |view| view.index())
    }

    /// Lends it to `work`, which writes it. Nothing for an array the card alone writes.
    pub fn write<R>(&self, work: impl FnOnce(&mut ArrayWriter<'_>) -> R) -> Option<R> {
        self.copy.as_ref()?.with(|copy| {
            copy.note_written(&self.version);
            work(&mut ArrayWriter { copy, again: false })
        })
    }

    /// Takes a range of `bytes` bytes of an array of free ranges, which `work` writes: it is told
    /// its rank.
    pub fn take(&self, bytes: u64, work: impl FnOnce(&mut ArrayWriter<'_>, usize)) -> Taken {
        let Some(copy) = &self.copy else {
            return Taken::Full;
        };
        let taken = copy.with(|copy| {
            let Some(id) = copy.ranges.take_range(bytes, WORD_ALIGN) else {
                return Taken::Full;
            };
            let held = Some(HeldRange { id, dirty: true });
            copy.touched = true;
            let free = copy.held.iter().position(Option::is_none);
            let rank = free.unwrap_or(copy.held.len());
            match copy.held.get_mut(rank) {
                Some(place) => *place = held,
                None => copy.held.push(held),
            }
            copy.note_written(&self.version);
            work(&mut ArrayWriter { copy, again: false }, rank);
            Taken::Range {
                rank,
                first: id.offset(),
            }
        });
        taken.unwrap_or(Taken::Busy)
    }

    /// Gives the range `rank` back. Whether it is done: not while the array is lent.
    pub fn give(&self, rank: usize) -> bool {
        let Some(copy) = &self.copy else {
            return true;
        };
        copy.with(|copy| {
            if let Some(held) = copy.held.get_mut(rank).and_then(Option::take) {
                let _ = copy.ranges.give_range(held.id);
            }
        })
        .is_some()
    }

    /// Whether the card has the range `rank` as it was last written.
    pub fn has(&self, rank: usize) -> bool {
        let read = self.copy.as_ref().and_then(|copy| {
            copy.with(|copy| matches!(copy.held.get(rank), Some(Some(held)) if !held.dirty))
        });
        read.unwrap_or(false)
    }

    /// Whether the card had the whole of it once.
    pub fn landed(&self) -> bool {
        self.landed.load(Ordering::Acquire)
    }

    /// The bytes that wait to be sent; none for an array lent at this instant.
    pub fn waiting_bytes(&self) -> u64 {
        let waiting = self.copy.as_ref().map(|copy| {
            copy.with(|copy| copy.ranges.pending_bytes())
                .unwrap_or_default()
        });
        waiting.unwrap_or_default()
    }

    /// Whether bytes wait to be sent; one lent at this instant is taken for one that waits.
    pub fn waits(&self) -> bool {
        self.copy.as_ref().is_some_and(|copy| {
            copy.with(|copy| copy.ranges.pending_bytes() > 0)
                .unwrap_or(true)
        })
    }

    /// Sends what waits, as much as `allowance` still grants and as the image holds: the rest leaves
    /// with the next one, and all of it when the point of service holds the array at this instant.
    /// The bytes sent.
    ///
    /// # Errors
    ///
    /// What the tape refuses.
    pub fn send(
        &self,
        recorder: &mut PassRecorder<'_>,
        allowance: &Allowance,
    ) -> Result<u64, GpuError> {
        let Some(copy) = &self.copy else {
            return Ok(0);
        };
        let sent = copy.with(|copy| {
            let waiting = copy.ranges.pending_bytes();
            if waiting == 0 {
                return Ok(0);
            }
            copy.flying = true;
            let granted = allowance.take(waiting);
            let outcome = recorder.send_ranges_within(&mut copy.ranges, granted);
            let sent = waiting.saturating_sub(copy.ranges.pending_bytes());
            allowance.give_back(granted.saturating_sub(sent));
            outcome.map(|()| sent)
        });
        sent.unwrap_or(Ok(0))
    }

    /// The image that last sent it ended, `arrived` or lost. Lost, `content` writes again each
    /// range the card may not have: it is told the first byte and the bytes of the range, its rank
    /// for an array of free ranges.
    pub fn settle(&self, arrived: bool, content: &mut dyn FnMut(Lost, &mut ArrayWriter<'_>)) {
        let Some(copy) = &self.copy else { return };
        copy.with(|copy| {
            let flew = core::mem::take(&mut copy.flying);
            if !copy.touched {
                return;
            }
            if flew && !arrived {
                for rank in 0..copy.held.len() {
                    if let Some(Some(held)) = copy.held.get(rank)
                        && held.dirty
                    {
                        let lost = Lost {
                            rank,
                            first: held.id.offset(),
                            bytes: held.id.bytes(),
                        };
                        let mut writer = ArrayWriter {
                            copy: &mut *copy,
                            again: true,
                        };
                        content(lost, &mut writer);
                    }
                }
            } else if copy.ranges.pending_bytes() == 0 {
                for held in copy.held.iter_mut().flatten() {
                    held.dirty = false;
                }
                copy.touched = false;
                self.landed.store(true, Ordering::Release);
            }
        });
    }

    /// Gives its buffer and its view back to the device. Whether it is done; otherwise asked again
    /// at the next point of service.
    pub fn destroy(&self, device: &GpuDevice) -> bool {
        let buffer = match &self.copy {
            None => Some(device.destroy(DeviceObject::Buffer(self.buffer))),
            Some(copy) => copy.with(|copy| copy.ranges.destroy(device)),
        };
        // `None`: lent to a pass at this instant.
        if matches!(buffer, None | Some(Err(GpuError::RetireFull { .. }))) {
            return false;
        }
        if let Some(view) = self.view.get() {
            // Refused for want of room only: the view is asked again with the buffer, which is
            // then said gone.
            return !matches!(
                device.destroy(DeviceObject::View(*view)),
                Err(GpuError::RetireFull { .. })
            );
        }
        true
    }
}

/// A range the card may not have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lost {
    /// Its rank.
    pub rank: usize,
    /// Its first byte in the array.
    pub first: u64,
    /// Its bytes.
    pub bytes: u64,
}

#[cfg(test)]
mod tests {
    use t3dd_gpu::DeviceOptions;
    use t3dd_gpu::conformance::open_reference_with;

    use super::*;

    fn tag() -> ArrayTag {
        ArrayTag {
            account: t3dd_alloc::declare_account("render.tests.array")
                .unwrap_or_else(|error| panic!("an account: {error:?}")),
            name: t3dd_collections::intern("render.tests.array")
                .unwrap_or_else(|error| panic!("a name: {error:?}")),
        }
    }

    /// An array the card has says so while another holds it. Fault to see failing: one lent taken
    /// for one that never arrived, and the image that reads it lost.
    #[test]
    fn an_array_lent_is_still_there() {
        let device = open_reference_with(&DeviceOptions::default())
            .unwrap_or_else(|error| panic!("the reference: {error}"));
        let array = CardArray::new(&device, &tag(), RANGE_BYTES, Cut::Free { most: 1 })
            .unwrap_or_else(|error| panic!("an array: {error}"));
        assert!(array.landed());
        assert_eq!(array.write(|_| array.landed()), Some(true));
    }

    /// An array holds every range the processor writes, its last one too, whatever its bytes. Fault
    /// seen failing: the table of the scene, one short range, never sent, and nothing drawn.
    #[test]
    fn an_array_holds_all_its_ranges() {
        let device = open_reference_with(&DeviceOptions::default())
            .unwrap_or_else(|error| panic!("the reference: {error}"));
        let tag = tag();
        for bytes in [36, 256, RANGE_BYTES, 2 * RANGE_BYTES, 3 * RANGE_BYTES + 100] {
            let array = CardArray::new(&device, &tag, bytes, Cut::Even { bytes })
                .unwrap_or_else(|error| panic!("{bytes} bytes: {error}"));
            assert!(array.waits(), "{bytes} bytes wait to be sent");
        }
    }
}
