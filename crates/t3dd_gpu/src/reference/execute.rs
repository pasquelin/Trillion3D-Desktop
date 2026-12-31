//! The part of the contract of a device of the reference backend that encodes, submits, waits
//! and reads back.
//!
//! **The shapes.** One entry per rank of native object, reserved at the opening: the
//! generation, the sort, the bytes and, for a texture, its extent, levels, layers, samples,
//! format and usage, in atomic words, written by the creation before the layer publishes the
//! handle, and its generation cleared when the object is released. The creation clears the
//! generation first, writes the words, then publishes the new generation; a reading takes the
//! generation, the words, a fence and the generation again, and serves only when both give the
//! generation of the command. The execution reads the shape of an object whose content it
//! touches under the lock of that content, never before. The content of a buffer or
//! a texture is born, at zero, at the first command executed that touches it, in the place of
//! its rank, and set back to zero at the first command of a new generation: neither the
//! creation nor the release of an object allocates.
//!
//! **The batches.** Per native queue, `gpu.pools.max_per_queue` cases for the background
//! batches and, for the batches of the images, `gpu.images_in_flight_capacity` × the bound of
//! the cases of image (`DeviceOptions::image_case_bound`), `gpu.images_in_flight_capacity` per
//! part, each a buffer of words that keeps its capacity from one use to the next. The cases
//! of the images are bound to the rank of their block in the image (the part): each part has
//! `gpu.images_in_flight_capacity` cases of its own, so that a case only ever holds the block of
//! its part, whose size the image after repeats; within a part, as among the background cases,
//! the case given back last is taken first, so that an image takes the cases the images before
//! it warmed. Once warm, the words of a case never grow again.
//! `encode` copies the commands of its block there, each handle resolved to the rank and the
//! generation of its native object, and skips what it cannot execute; `submit` executes them
//! in order, reads the generation of each object again, and skips and counts a command whose
//! object was released since its encoding, never an execution on an object released; the
//! queue reaches the value at the end of `submit`, unless a test holds it.
//!
//! **The kept forms.** `gpu.kept.max_tapes` cases of words, reserved at the opening, named by
//! native slots whose ranks follow those of the objects: `encode_kept` encodes a tape there as
//! `encode` does, and notes every object it names; `verify_kept`, at the plan, reads the
//! generation and the mark of retirement of each again, and refuses the form (`Stale`) when one
//! is released or retiring. `submit` runs a kept entry among its batches, at its place, without
//! checking it again, and notes the value on its case: a command whose object was released
//! since is skipped and counted, as in a batch. `retire` and `release` of the device lead a
//! slot of a kept form here: retired, it is given back once its queue reached the value of its
//! last resubmission. The mark of retirement of an object is noted here when the device
//! retires it.
//!
//! **The wait** of the watcher thread sleeps until a value it armed is reached or its
//! deadline passed: the thread that waits is kept in a box of one place, and a value reached
//! wakes it.

use core::num::{NonZeroU32, NonZeroUsize};
use core::ops::Range;
#[cfg(test)]
use core::sync::atomic::AtomicU8;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use t3dd_base::NanoDuration;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_collections::{BoundedQueue, RankStock};
use t3dd_math::half::to_half;

use crate::UploadBytes;
use crate::backend::objects::{
    CreateRequest, NativeQueue, NativeSlot, NativeWait, NotYet, Released,
};
use crate::backend::submit::{
    ARGUMENTS_OFF_THEIR_WORD, ARGUMENTS_WITHOUT_INDIRECT, ATTACHMENT_WITHOUT_TARGET_USE, BatchKind,
    BatchList, COMPUTE_PIPELINE_OUTSIDE_ITS_PASS, COPY_ACROSS_FORMATS, COPY_INSIDE_RENDER_PASS,
    DECLARED_ACCESSES_TABLE, DRAW_WITHOUT_PIPELINE, EncodeReport, HeadCuts, INDIRECT_ALIGN,
    KeptBatch, KeptStale, NativeBatch, PASS_COMMAND_REFUSED, PIPELINE_ON_ANOTHER_OBJECT,
    READ_OF_ANOTHER_FORMAT, RENDER_PIPELINE_OUTSIDE_ITS_PASS, ReadRingId,
    SKIPPED_CUT_BEFORE_NEXT_TAPE, SKIPPED_OUTSIDE_ITS_RESOURCE, SkipReason, SkippedCommand,
    SlotRead, SubmitBackend, WaitOutcome, check_apart, check_clear, check_copy_destination,
    check_copy_source, check_fill, check_inside, check_rows_hold, check_rows_steps, faulty_command,
    misused_command,
};
use crate::handle_table::{HandleTable, PushedHome, Resolved};
use crate::memory::kinds::{BufferUsage, TextureFormat, TextureUsage};
use crate::model::capability::widen_limit;
use crate::model::error::GpuError;
use crate::queue::QueueRole;
use crate::reference::open::ReferenceDevice;
use crate::reference::readback::{CHAIN_END, ReadRing, ReferenceReadback};
use crate::reference::retire::ReferenceObjects;
use crate::reference::surface::CasePresent;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use crate::reference::surface::{COPY_STEPS, CopyStep};
use crate::retire::widen;
use crate::settings::validate::GpuValidateSettings;
#[cfg(test)]
use crate::tape::cut::PassKinds;
use crate::tape::format::{
    CHANNELS, CommandWords, CopyKind, DRAW_ARGS_BYTES, DrawArgs, EXTENT_AXES, HandleKind,
    HandleWord, LoadAction, Opcode, PLACE_FIELDS, ReadKind, RenderCounts, TimingLabel, WordSink,
    header, places_overlap, ranges_overlap, read_header,
};
use crate::tape::recorder::{CommandTape, PassKind, PassRegion};
use crate::timing::TimestampMark;
use crate::verify::state::{PassDeclaration, Wanted};
use crate::watch::ReserveCount;

/// Fixed (format): why the reference skips a command it does not execute.
const NOT_TRACED: &str = "the reference traces nothing: it executes copies, fills and clears";
/// Fixed (format): why the reference skips a render pass on a target of several samples.
const SINGLE_SAMPLE: &str = "the reference executes single-sample targets";
/// Fixed (format): the most a channel of eight bits holds.
const UNORM8_MAX: f32 = 255.0;
/// Fixed (format): the bytes of the widest texel, four channels of 32 bits.
const MAX_TEXEL_BYTES: usize = CHANNELS * size_of::<f32>();

/// Where the encoding of a tape stands, for its next command.
#[derive(Clone, Copy, Debug)]
struct InTape {
    /// The sort of its pass, as its recorder wrote it.
    kind: PassKind,
    /// The region of the upload ring its pushed data is taken from, as its header names it.
    region: PassRegion,
    /// Whether a draw may be encoded: a render pipeline posed in its render pass.
    drawable: bool,
}

/// The sort of a native object, as its shape says it, by its rank.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sort {
    /// Nothing noted: not a buffer, a texture nor a pipeline, or released.
    None,
    Buffer,
    Texture,
    /// A pipeline of drawing: posed in a render pass alone.
    DrawPipeline,
    /// A pipeline of compute: posed in a pass of compute alone.
    ComputePipeline,
}

t3dd_base::define_choice_table!(pub(crate) Sort { None, Buffer, Texture, DrawPipeline, ComputePipeline } read word);

/// The shape of the native object of one rank, in atomic words.
#[derive(Debug, Default)]
struct ShapeCell {
    /// Its generation; 0 for none.
    generation: AtomicU32,
    /// The generation of the occupant retired, its mark of retirement; 0 for none.
    retiring: AtomicU32,
    sort: AtomicU32,
    bytes: AtomicU64,
    usage: AtomicU32,
    width: AtomicU32,
    height: AtomicU32,
    mips: AtomicU32,
    layers: AtomicU32,
    samples: AtomicU32,
    format: AtomicU32,
}

/// The shape of a native object, read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Shape {
    sort: Sort,
    bytes: u64,
    usage: u32,
    width: u32,
    height: u32,
    mips: u32,
    layers: u32,
    samples: u32,
    format: TextureFormat,
}

impl Shape {
    /// The bytes of a texel.
    fn texel(&self) -> u64 {
        self.format.texel_bytes()
    }

    /// The width and the height of the level `mip`.
    fn level(&self, mip: u32) -> (u32, u32) {
        let side = |extent: u32| extent.checked_shr(mip).unwrap_or(0).max(1);
        (side(self.width), side(self.height))
    }

    /// The offset of the texel `(x, y)` of the level `mip` of the layer `layer`: layer by
    /// layer, each its levels in order, each its rows.
    fn texel_at(&self, mip: u32, layer: u32, x: u32, y: u32) -> u64 {
        let per_level = |level: u32| {
            let (width, height) = self.level(level);
            u64::from(width) * u64::from(height) * self.texel()
        };
        let layer_bytes: u64 = (0..self.mips.min(u32::BITS)).map(per_level).sum();
        let before: u64 = (0..mip).map(per_level).sum();
        let (width, _) = self.level(mip);
        u64::from(layer) * layer_bytes
            + before
            + (u64::from(y) * u64::from(width) + u64::from(x)) * self.texel()
    }

    /// The offsets of `rows` rows from the texel `[mip, layer, x, y]`, one after the other:
    /// the first offset computed once, each next one a row of its level further.
    fn rows_from(self, place: [u32; PLACE_FIELDS], rows: u32) -> impl Iterator<Item = u64> + Clone {
        let [mip, layer, x, y] = place;
        let first = self.texel_at(mip, layer, x, y);
        let pitch = u64::from(self.level(mip).0) * self.texel();
        (0..u64::from(rows)).map(move |row| first + row * pitch)
    }

    /// Whether a copy may read it: `COPY_SOURCE` in the usage of its sort.
    fn copies_from(&self) -> bool {
        match self.sort {
            Sort::Buffer => self.usage & BufferUsage::COPY_SOURCE.bits() != 0,
            Sort::Texture => self.usage & TextureUsage::COPY_SOURCE.bits() != 0,
            Sort::None | Sort::DrawPipeline | Sort::ComputePipeline => false,
        }
    }

    /// Whether a copy may write it: `COPY_DESTINATION` in the usage of its sort.
    fn copies_into(&self) -> bool {
        match self.sort {
            Sort::Buffer => self.usage & BufferUsage::COPY_DESTINATION.bits() != 0,
            Sort::Texture => self.usage & TextureUsage::COPY_DESTINATION.bits() != 0,
            Sort::None | Sort::DrawPipeline | Sort::ComputePipeline => false,
        }
    }

    /// Whether an indirect batch may read its arguments or its count in it: a buffer with
    /// `INDIRECT`.
    fn read_indirect(&self) -> bool {
        self.sort == Sort::Buffer && self.usage & BufferUsage::INDIRECT.bits() != 0
    }

    /// Whether `extent` texels from `place` lie in the texture, one sample each.
    fn holds(&self, place: [u32; PLACE_FIELDS], extent: [u32; EXTENT_AXES]) -> bool {
        let [mip, layer, x, y] = place;
        let (width, height) = self.level(mip);
        self.sort == Sort::Texture
            && self.samples == 1
            && mip < self.mips
            && layer < self.layers
            && u64::from(x) + u64::from(extent[0]) <= u64::from(width)
            && u64::from(y) + u64::from(extent[1]) <= u64::from(height)
    }
}

/// The content of one rank, under its lock, and whether that lock was taken since the bytes of
/// the rank were last given back.
#[derive(Debug, Default)]
struct ContentCell {
    used: AtomicBool,
    content: Mutex<Content>,
}

/// The content of one rank: born at zero at the first command that touches it.
#[derive(Debug, Default)]
struct Content {
    generation: u32,
    bytes: Vec<u8>,
}

impl Content {
    /// Its bytes for the occupant of `generation` of `bytes` bytes, set to zero when the
    /// occupant changed.
    fn of(&mut self, generation: u32, bytes: u64) -> &mut [u8] {
        let len = usize::try_from(bytes).unwrap_or(usize::MAX);
        if self.generation != generation || self.bytes.len() != len {
            self.bytes.clear();
            self.bytes.resize(len, 0);
            self.generation = generation;
        }
        &mut self.bytes
    }
}

/// A case of a batch: its generation, whether a batch holds it, its words, and the head of the
/// chain of the cases of reading back it writes (§3.13).
#[derive(Debug)]
struct BatchCase {
    generation: NonZeroU32,
    filled: bool,
    words: CaseWords,
    readback: u64,
    /// The present of a surface the batch carries: run at its submission, its image held when
    /// it is thrown away.
    present: Option<CasePresent>,
    /// Its stack of free cases, as an index in the stacks of the device (`CaseLayout::stack`):
    /// fixed at the opening, read under its lock with no arithmetic.
    stack: usize,
    /// The declaration of the pass it encodes.
    declared: PassDeclaration,
}

/// The free cases of one stack of a native queue, `first..first + count`: its background cases,
/// or the cases of one part of its images. The case given back last is taken first, so that the
/// cases an image takes are those the images before it warmed (their lock made, their words at
/// their capacity), never the next of a round of every case. Neither a take nor a give back
/// allocates.
#[derive(Debug)]
struct FreeCases {
    /// The first case of the stack.
    first: u32,
    /// Its cases.
    count: u32,
    /// The ranks of its cases, from `first`.
    ranks: RankStock,
}

impl FreeCases {
    /// The cases `first..first + count`, all free.
    fn new(first: u32, count: u32) -> Result<Self, GpuError> {
        let ranks = RankStock::new(count).map_err(|refused| GpuError::ProcessorMemoryRefused {
            what: "the free batch cases of the reference backend",
            bytes: refused.bytes,
        })?;
        Ok(Self {
            first,
            count,
            ranks,
        })
    }

    /// A free case: the one given back last, else one never taken; `None` when all are held.
    fn take(&self) -> Option<u32> {
        self.ranks.take().map(|rank| self.first + rank)
    }

    /// The rank of `case` among these cases, `None` when it is not one of them.
    fn rank_of(&self, case: u32) -> Option<u32> {
        case.checked_sub(self.first)
            .filter(|rank| *rank < self.count)
    }

    /// Gives `case`, one of these cases that was held, back.
    fn give_back(&self, case: u32) {
        if let Some(rank) = self.rank_of(case) {
            self.ranks.give_back(rank);
        }
    }
}

/// How the batch cases of each native queue are laid out: its background cases, then, part after
/// part, the cases of the images, `per_part` for each of `parts` parts.
#[derive(Clone, Copy, Debug)]
struct CaseLayout {
    /// The background cases of a queue, `gpu.pools.max_per_queue`.
    background: u32,
    /// The parts of an image that have cases: the bound of the cases of image
    /// (`DeviceOptions::image_case_bound`), past which no plan cuts an image.
    parts: u32,
    /// The cases of a part, `gpu.images_in_flight_capacity`: one per image in flight.
    per_part: u32,
}

impl CaseLayout {
    /// The cases of a queue.
    fn per_queue(self) -> u32 {
        self.background
            .saturating_add(self.parts.saturating_mul(self.per_part))
    }

    /// The stacks of free cases of a queue: its background one, then one per part.
    fn stacks_per_queue(self) -> usize {
        widen(self.parts).saturating_add(1)
    }

    /// The stack of free cases of `kind` and `part` on `queue`, as an index in the stacks of the
    /// device; `None` for a part past those that have cases.
    fn stack(self, queue: NativeQueue, kind: BatchKind, part: u32) -> Option<usize> {
        let within = match kind {
            BatchKind::Background => 0,
            BatchKind::Image if part < self.parts => widen(part).saturating_add(1),
            BatchKind::Image => return None,
        };
        Some(
            widen(queue.0)
                .saturating_mul(self.stacks_per_queue())
                .saturating_add(within),
        )
    }

    /// Whether the stack `stack` holds cases of `kind` on `queue`: a comparison, no division.
    fn holds(self, stack: usize, queue: NativeQueue, kind: BatchKind) -> bool {
        let per_queue = self.stacks_per_queue();
        let background = widen(queue.0).saturating_mul(per_queue);
        match kind {
            BatchKind::Background => stack == background,
            BatchKind::Image => stack > background && stack - background < per_queue,
        }
    }

    /// The first case and the count of each stack of `queues` queues, in the order of the stacks
    /// and of the cases.
    fn stacks(self, queues: u32) -> impl Iterator<Item = (u32, u32)> {
        let per_queue = self.per_queue();
        (0..queues).flat_map(move |queue| {
            let base = queue * per_queue;
            let images = base + self.background;
            core::iter::once((base, self.background)).chain(
                (0..self.parts).map(move |part| (images + part * self.per_part, self.per_part)),
            )
        })
    }
}

/// Fixed (structure): the main queue of the reference, the first native queue it opens.
const REFERENCE_MAIN: NativeQueue = NativeQueue(0);

/// Whether `batch` holds a reserve of the background reservoir of the main queue.
fn takes_reserve(batch: &NativeBatch) -> bool {
    batch.kind() == BatchKind::Background && batch.queue() == REFERENCE_MAIN
}

/// The background reservoir of the main queue of the reference: a reserve is taken by a
/// background batch opened, and given back when its batch is thrown away or once the value of
/// its submission is reached. Its places, `gpu.pools.background` × `gpu.pools.max_growth_factor`,
/// and the reserves each surface brings while it lives.
#[derive(Debug)]
struct ReserveBook {
    capacity: u32,
    opened: u32,
    /// The values of the submissions whose reserves wait for them, in their order.
    in_flight: VecDeque<u64>,
    /// The reserves of the surfaces ended that still hold a place: each taken out of the
    /// places once free, its value reached.
    owed: u32,
}

impl ReserveBook {
    /// The places held: by a batch opened, or by a submission whose value is not known reached.
    fn held(&self) -> u64 {
        u64::from(self.opened) + u64::try_from(self.in_flight.len()).unwrap_or(u64::MAX)
    }

    /// Gives back the reserves whose values are reached, the main queue at `completed`, then
    /// takes out of the places the reserves owed that are free.
    fn settle(&mut self, completed: u64) {
        while self
            .in_flight
            .front()
            .is_some_and(|value| *value <= completed)
        {
            self.in_flight.pop_front();
        }
        let out = self.owed.min(self.free());
        self.capacity -= out;
        self.owed -= out;
    }

    /// The reserves free now: the places less those held.
    fn free(&self) -> u32 {
        t3dd_base::saturated_u32_of(u64::from(self.capacity).saturating_sub(self.held()))
    }

    /// Takes a reserve, the book settled first, the main queue at `completed`.
    fn take(&mut self, completed: u64) -> Result<(), GpuError> {
        self.settle(completed);
        if self.held() >= u64::from(self.capacity) {
            return Err(GpuError::PoolExhausted {
                reservoir: "background",
                size: self.capacity,
            });
        }
        self.opened += 1;
        Ok(())
    }

    /// The reserve of a batch submitted at `value`: it waits for it.
    fn submitted(&mut self, value: u64) {
        self.opened = self.opened.saturating_sub(1);
        if self.in_flight.len() < self.in_flight.capacity() {
            self.in_flight.push_back(value);
        }
    }

    /// The reserve of a batch thrown away, given back.
    fn thrown_away(&mut self) {
        self.opened = self.opened.saturating_sub(1);
    }
}

/// What a surface of the reference reaches of the execution of its device: the shapes, to check
/// its output; the cases of the batches, to put its present there; the background reservoir of
/// the main queue, to bring its reserves.
#[derive(Debug)]
pub(super) struct PresentReach {
    device: u32,
    shapes: Arc<[ShapeCell]>,
    cases: Arc<[Mutex<BatchCase>]>,
    book: Arc<Mutex<ReserveBook>>,
}

impl PresentReach {
    /// The background reservoir, locked.
    fn book(&self) -> MutexGuard<'_, ReserveBook> {
        self.book.locked()
    }

    /// Adds `reserves` to the background reservoir of the main queue: off the image, its queue
    /// of values reserved for them.
    pub(super) fn add_reserves(&self, reserves: u32) {
        let mut book = self.book();
        book.capacity = book.capacity.saturating_add(reserves);
        let wanted = widen(book.capacity);
        let len = book.in_flight.len();
        book.in_flight.reserve(wanted.saturating_sub(len));
    }

    /// Takes `reserves` out of the background reservoir of the main queue, at the end of their
    /// surface: those free now, the others each at the service point where its value is
    /// reached.
    pub(super) fn take_reserves(&self, reserves: u32) {
        let mut book = self.book();
        book.owed = book.owed.saturating_add(reserves);
        // No value known reached: only the places free now.
        book.settle(0);
    }

    /// Checks `output` for a copy into an image of `format` and `extent`: a texture of this
    /// device, with the use of a source of copies, of that format, of one sample, of that size.
    pub(super) fn check_output(
        &self,
        output: NativeSlot,
        format: TextureFormat,
        extent: [u32; EXTENT_AXES],
    ) -> Result<(), GpuError> {
        let shape = read_shape(&self.shapes, output.rank(), output.generation())
            .filter(|shape| shape.sort == Sort::Texture)
            .ok_or(GpuError::StaleHandle {
                object: "output texture",
            })?;
        if !shape.copies_from() || shape.format != format || shape.samples != 1 {
            return Err(GpuError::UsageMismatch {
                what: "an output without copy_source, of another format or another count of samples",
            });
        }
        if [shape.width, shape.height] != extent {
            return Err(GpuError::OutOfBounds {
                what: "an output of another size than the image",
            });
        }
        Ok(())
    }

    /// Puts `present` into the case `batch` names, a background batch of the main queue opened
    /// by this device.
    pub(super) fn put_present(
        &self,
        batch: &NativeBatch,
        present: CasePresent,
    ) -> Result<(), GpuError> {
        let (case, generation, device) = batch
            .named()
            .ok_or(GpuError::StaleHandle { object: "batch" })?;
        if device != self.device {
            return Err(GpuError::WrongDevice { object: "batch" });
        }
        if batch.kind() != BatchKind::Background || batch.queue() != REFERENCE_MAIN {
            return Err(GpuError::UsageMismatch {
                what: "a present in a batch other than a background one of the main queue",
            });
        }
        let mut held = self
            .cases
            .get(widen(case))
            .ok_or(GpuError::OutOfBounds {
                what: "a batch case",
            })?
            .locked();
        if !held.filled || held.generation != generation {
            return Err(GpuError::StaleHandle { object: "batch" });
        }
        held.present = Some(present);
        Ok(())
    }
}

/// The words a case records, each keeping its capacity from one use to the next; for a kept
/// form, the native objects they name too.
#[derive(Debug, Default)]
struct CaseWords {
    words: Vec<AtomicU32>,
    /// The objects named, noted for a kept form only: what its resubmission reads again.
    named: Option<Vec<HandleWord>>,
    /// The data the tape pushed, one block after the other, held for a kept form only: written once at
    /// its making, given back with its case.
    pushed: Option<Vec<u8>>,
}

impl CaseWords {
    /// Empties it, its capacity kept.
    fn clear(&mut self) {
        self.words.clear();
        if let Some(named) = &mut self.named {
            named.clear();
        }
        if let Some(pushed) = &mut self.pushed {
            pushed.clear();
        }
    }

    /// Its words and its objects named, each cut back to `at`.
    fn truncate(&mut self, at: (usize, usize)) {
        self.words.truncate(at.0);
        if let Some(named) = &mut self.named {
            named.truncate(at.1);
        }
    }

    /// Its words and its objects named, counted: where a pass refused is cut back to.
    fn len(&self) -> (usize, usize) {
        (self.words.len(), self.named.as_ref().map_or(0, Vec::len))
    }
}

/// The words an encoding records into its case.
struct Recorded<'w>(&'w mut CaseWords);

impl WordSink for Recorded<'_> {
    fn word(&mut self, word: u32) {
        self.0.words.push(AtomicU32::new(word));
    }

    fn handle(&mut self, handle: HandleWord) {
        if handle.kind != HandleKind::Upload
            && let Some(named) = &mut self.0.named
        {
            named.push(handle);
        }
        for word in handle.words() {
            self.word(word);
        }
    }
}

/// The state of a case of a kept form.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum KeptState {
    /// No form holds it.
    Free,
    /// A form holds it, resubmitted image after image.
    Live,
    /// Its form is retired: given back once its queue reached its last value.
    Retiring,
}

/// A case of a kept form: its generation, its state, its queue, its words and the objects they
/// name, and the value of its last resubmission (0 for none).
#[derive(Debug)]
struct KeptCase {
    generation: u32,
    state: KeptState,
    queue: NativeQueue,
    words: CaseWords,
    last: u64,
    /// The declaration of the pass it encodes.
    declared: PassDeclaration,
}

/// The rows of a buffer a copy of texels reads or writes.
#[derive(Clone, Copy, Debug)]
struct Rows {
    buffer: HandleWord,
    offset: u64,
    bytes: u64,
    row_bytes: u32,
}

/// A place in a texture.
#[derive(Clone, Copy, Debug)]
struct Place {
    texture: HandleWord,
    place: [u32; PLACE_FIELDS],
}

/// A copy of texels as its words say it.
#[derive(Clone, Copy, Debug)]
enum TexelCopy {
    BufferToTexture(Rows, Place),
    TextureToBuffer(Place, Rows),
    TextureToTexture(Place, Place),
}

/// The span `offset..offset + bytes` as indices; `None` past what an index holds.
fn byte_span(offset: u64, bytes: u64) -> Option<Range<usize>> {
    Some(usize::try_from(offset).ok()?..usize::try_from(offset.checked_add(bytes)?).ok()?)
}

/// The first and the end of the source bytes of `rows`, each (source offset, target offset,
/// bytes), in one pass: the part of the upload ring a copy reads. `None` for no row, or an end
/// past the integers.
fn source_bounds(rows: impl Iterator<Item = (u64, u64, u64)>) -> Option<(u64, u64)> {
    let mut bounds: Option<(u64, u64)> = None;
    for (source, _, bytes) in rows {
        let end = source.checked_add(bytes)?;
        bounds = Some(bounds.map_or((source, end), |(first, last)| {
            (first.min(source), last.max(end))
        }));
    }
    bounds
}

/// Reads a place in a texture.
fn read_place(words: &mut CommandWords<'_>) -> Option<Place> {
    let (texture, place) = words.region()?;
    Some(Place { texture, place })
}

/// Reads the rows of a buffer.
fn read_rows(words: &mut CommandWords<'_>) -> Option<Rows> {
    let ((buffer, offset, bytes), row_bytes) = words.texels()?;
    Some(Rows {
        buffer,
        offset,
        bytes,
        row_bytes,
    })
}

/// Reads a copy of texels and its extent.
fn read_texel_copy(words: &mut CommandWords<'_>) -> Option<(TexelCopy, [u32; EXTENT_AXES])> {
    let copy = match CopyKind::from_word(words.word())? {
        CopyKind::BufferToTexture => {
            let rows = read_rows(words);
            TexelCopy::BufferToTexture(rows?, read_place(words)?)
        }
        CopyKind::TextureToBuffer => {
            let place = read_place(words);
            TexelCopy::TextureToBuffer(place?, read_rows(words)?)
        }
        CopyKind::TextureToTexture => {
            let from = read_place(words);
            TexelCopy::TextureToTexture(from?, read_place(words)?)
        }
    };
    Some((copy, core::array::from_fn(|_| words.word())))
}

/// The bytes of one texel of `format` cleared to `colour`, and how many are written.
fn clear_texel(format: TextureFormat, colour: [f32; CHANNELS]) -> ([u8; MAX_TEXEL_BYTES], usize) {
    let mut texel = [0_u8; MAX_TEXEL_BYTES];
    let mut at = 0;
    let mut put = |bytes: &[u8]| {
        if let Some(place) = texel.get_mut(at..at + bytes.len()) {
            place.copy_from_slice(bytes);
        }
        at += bytes.len();
    };
    let unorm = |channel: f32| (channel.clamp(0.0, 1.0) * UNORM8_MAX).round() as u8;
    let [r, g, b, a] = colour;
    match format {
        TextureFormat::Rgba8Unorm => put(&[r, g, b, a].map(unorm)),
        TextureFormat::Bgra8Unorm => put(&[b, g, r, a].map(unorm)),
        TextureFormat::Rgba16Float => {
            for channel in colour {
                put(&to_half(channel).to_le_bytes());
            }
        }
        TextureFormat::Rgba32Float => {
            for channel in colour {
                put(&channel.to_le_bytes());
            }
        }
        TextureFormat::R32Float | TextureFormat::Depth32Float => put(&r.to_le_bytes()),
        // Cleared to zero alone (`check_clear`, at the encoding).
        TextureFormat::R32Uint => put(&0_u32.to_le_bytes()),
    }
    (texel, at)
}

/// The part of a device of the reference backend that executes: its shapes, the contents of
/// its objects, the cases of its batches, its held queues and tokens, and the thread that
/// waits for a value.
#[derive(Debug)]
pub(super) struct ReferenceExecution {
    /// The thread asleep in `wait_any`, if one is: a box of one place, the watcher thread
    /// being the only one that waits.
    waiter: BoundedQueue<Thread>,
    /// The wait was cut (`cut_wait`): every wait returns at once, for good.
    cut: AtomicBool,
    /// A wake posed (`wake_wait`), not taken yet: the wait in progress, or the next, returns
    /// `Woken` once and takes it.
    woken: AtomicBool,
    /// What tells the batches of two devices apart.
    device: u32,
    /// The device every native object of these shapes carries, noted at each creation (0
    /// before the first, a value no device takes): a slot of another device never touches
    /// a shape.
    objects_device: AtomicU32,
    /// Shared with the surfaces of the device, which check their outputs there.
    shapes: Arc<[ShapeCell]>,
    contents: Box<[ContentCell]>,
    /// Shared with the surfaces of the device, which put their presents there.
    cases: Arc<[Mutex<BatchCase>]>,
    /// The background reservoir of the main queue, shared with the surfaces that bring their
    /// reserves.
    book: Arc<Mutex<ReserveBook>>,
    /// Per native queue, its free background cases, then the free cases of each part of its
    /// images.
    free: Box<[FreeCases]>,
    /// How the cases of each queue are laid out.
    layout: CaseLayout,
    held_queues: Box<[AtomicBool]>,
    held_tokens: Box<[AtomicBool]>,
    /// For the tests: per native queue, whether `submit` refuses its next submission.
    #[cfg(test)]
    refused_next: Box<[AtomicBool]>,
    /// For the tests: what `reserve_image_pools` gives, `RESERVE_ALL` (what it is asked),
    /// `RESERVE_REFUSED` (`gpu.pool_exhausted`), or the most parts it takes.
    #[cfg(test)]
    reserved_at_most: AtomicU32,
    /// For the tests: the parts the last `reserve_image_pools` was asked.
    #[cfg(test)]
    parts_asked: AtomicU32,
    /// For the tests: whether a fill of a word whose four bytes differ is skipped by its path,
    /// as a realization that fills by bytes does until the kernel that writes it.
    #[cfg(test)]
    fills_by_bytes: AtomicBool,
    /// For the tests: the steps the last present submitted noted in the case of its batch.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    last_copy: Mutex<Option<[CopyStep; COPY_STEPS]>>,
    /// For the tests: the marks of a head cut `encode` received; running in order, the
    /// reference writes nothing for them.
    #[cfg(test)]
    head_cuts: AtomicU64,
    /// For the tests: per native queue, the marks of a head cut `encode` received, and the sorts
    /// they held back since the last taking.
    #[cfg(test)]
    head_cuts_by_queue: [AtomicU64; QueueRole::COUNT],
    #[cfg(test)]
    head_cut_afters: [AtomicU8; QueueRole::COUNT],
    /// The cases of the kept forms, `gpu.kept.max_tapes`.
    kept: Box<[Mutex<KeptCase>]>,
    /// The free cases of the kept forms.
    kept_free: BoundedQueue<u32>,
    /// The rank of the slot of the first kept form: the ranks of the objects come before.
    kept_base: u32,
    /// The commands `submit` skipped because an object they name was released since their
    /// encoding.
    skipped_at_submit: AtomicU64,
    /// The draws the indirect batches executed, each batch its count read in its buffer at
    /// the execution, never past its most.
    indirect_draws: AtomicU64,
    /// Per native queue, the waits of its last submission: a reading for the tests.
    last_waits: Box<[LastWaits]>,
    /// While the encoding tests the resources a command names against the declaration of its
    /// pass (`gpu.validate.declared_accesses`), the most live buffers and textures a pass may
    /// declare: the accesses of the declared entry of a list, the place its passes share
    /// (`gpu.tape.tapes_per_image` times `gpu.validate.declared_per_pass`); `None` when it tests
    /// nothing.
    declared_room: Option<u32>,
}

/// The waits of the last submission of a native queue, in a fixed place reserved at the
/// opening: one per queue role at most, as the layer gives them.
#[derive(Debug, Default)]
struct LastWaits {
    count: AtomicU32,
    queues: [AtomicU32; QueueRole::COUNT],
    values: [AtomicU64; QueueRole::COUNT],
}

impl LastWaits {
    /// Notes `waits`, the first `QueueRole::COUNT` of them: a few writes, no allocation.
    fn note(&self, waits: &[NativeWait]) {
        let mut count = 0_u32;
        for ((queue, value), wait) in self.queues.iter().zip(&self.values).zip(waits) {
            queue.store(wait.queue.0, Ordering::Relaxed);
            value.store(wait.value, Ordering::Relaxed);
            count += 1;
        }
        self.count.store(count, Ordering::Release);
    }

    /// Writes them into `out`, in their order: their count.
    fn read(&self, out: &mut [NativeWait]) -> usize {
        let count = widen(self.count.load(Ordering::Acquire));
        let mut written = 0;
        for ((queue, value), out) in self
            .queues
            .iter()
            .zip(&self.values)
            .take(count)
            .zip(out.iter_mut())
        {
            *out = NativeWait {
                queue: NativeQueue(queue.load(Ordering::Relaxed)),
                value: value.load(Ordering::Relaxed),
            };
            written += 1;
        }
        written
    }
}

/// The number of the next execution of a device of the reference backend, in the process.
static NEXT_EXECUTION: AtomicU32 = AtomicU32::new(1);

impl ReferenceExecution {
    /// The execution of a device of `queues` native queues, of `ranks` native objects (the
    /// capacity of its table of native objects, rank for rank), of `max_per_queue` background
    /// cases per queue and, per queue, of `images_in_flight` cases for each of the
    /// `image_parts` parts of an image (the bound of the cases of image), of a background
    /// reservoir of `background_reserves` on its main queue, and of `kept_tapes` cases of kept
    /// forms, its encoding testing the declarations of the passes (`Self::checking_declared`):
    /// every shape, content and case reserved now, off the frame, no content allocated.
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses the ranks of the free cases.
    pub(super) fn new(
        queues: u32,
        ranks: u32,
        images_in_flight: u32,
        max_per_queue: NonZeroU32,
        image_parts: NonZeroU32,
        background_reserves: NonZeroU32,
        kept_tapes: u32,
    ) -> Result<Self, GpuError> {
        let queues = queues.max(1);
        let layout = CaseLayout {
            background: max_per_queue.get(),
            parts: image_parts.get(),
            per_part: images_in_flight.max(1),
        };
        let free = layout
            .stacks(queues)
            .map(|(first, count)| FreeCases::new(first, count))
            .collect::<Result<_, _>>()?;
        let kept_free =
            BoundedQueue::new(NonZeroUsize::new(widen(kept_tapes)).unwrap_or(NonZeroUsize::MIN));
        for case in 0..kept_tapes {
            // The queue holds `kept_tapes` cases: none is refused.
            let _ = kept_free.push(case);
        }
        Ok(Self {
            waiter: BoundedQueue::new(NonZeroUsize::MIN),
            cut: AtomicBool::new(false),
            woken: AtomicBool::new(false),
            device: NEXT_EXECUTION.fetch_add(1, Ordering::Relaxed),
            objects_device: AtomicU32::new(0),
            shapes: (0..ranks).map(|_| ShapeCell::default()).collect(),
            contents: (0..ranks).map(|_| ContentCell::default()).collect(),
            cases: layout
                .stacks(queues)
                .enumerate()
                .flat_map(|(stack, (_, count))| {
                    (0..count).map(move |_| {
                        Mutex::new(BatchCase {
                            generation: NonZeroU32::MIN,
                            filled: false,
                            words: CaseWords::default(),
                            readback: CHAIN_END,
                            present: None,
                            stack,
                            declared: PassDeclaration::default(),
                        })
                    })
                })
                .collect(),
            book: Arc::new(Mutex::new(ReserveBook {
                capacity: background_reserves.get(),
                opened: 0,
                in_flight: VecDeque::with_capacity(widen(background_reserves.get())),
                owed: 0,
            })),
            free,
            layout,
            held_queues: (0..queues).map(|_| AtomicBool::new(false)).collect(),
            held_tokens: (0..queues).map(|_| AtomicBool::new(false)).collect(),
            #[cfg(test)]
            refused_next: (0..queues).map(|_| AtomicBool::new(false)).collect(),
            #[cfg(test)]
            reserved_at_most: AtomicU32::new(ReferenceDevice::RESERVE_ALL),
            #[cfg(test)]
            parts_asked: AtomicU32::new(0),
            #[cfg(test)]
            fills_by_bytes: AtomicBool::new(false),
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            last_copy: Mutex::new(None),
            #[cfg(test)]
            head_cuts: AtomicU64::new(0),
            #[cfg(test)]
            head_cuts_by_queue: core::array::from_fn(|_| AtomicU64::new(0)),
            #[cfg(test)]
            head_cut_afters: core::array::from_fn(|_| AtomicU8::new(0)),
            kept: (0..kept_tapes)
                .map(|_| {
                    Mutex::new(KeptCase {
                        generation: 1,
                        state: KeptState::Free,
                        queue: NativeQueue(0),
                        words: CaseWords {
                            words: Vec::new(),
                            named: Some(Vec::new()),
                            pushed: Some(Vec::new()),
                        },
                        last: 0,
                        declared: PassDeclaration::default(),
                    })
                })
                .collect(),
            kept_free,
            kept_base: ranks,
            skipped_at_submit: AtomicU64::new(0),
            indirect_draws: AtomicU64::new(0),
            last_waits: (0..queues).map(|_| LastWaits::default()).collect(),
            declared_room: None,
        })
    }

    /// The execution, its encoding testing the declaration of each pass against `room` live
    /// buffers and textures, the accesses of the declared entry of a list, which its passes share
    /// (`docs/specs/P3-rendu-3d-editeur-et-personnages/331-carte-graphique-metal-dessin-et-calcul/001-carte-graphique-metal-dessin-et-calcul.md`),
    /// or testing nothing for `None` (`gpu.validate.declared_accesses` off). The list of the
    /// declaration of each case is reserved now to `room` entries, off the image: one pass may take
    /// the whole place.
    pub(super) fn checking_declared(mut self, room: Option<u32>) -> Self {
        self.declared_room = room;
        let places = room.map_or(0, widen);
        // Every lock is new here, never poisoned.
        for mut case in self.cases.iter().filter_map(|case| case.lock().ok()) {
            case.declared.reserve(places);
        }
        for case in self.kept.iter_mut().filter_map(|case| case.get_mut().ok()) {
            case.declared.reserve(places);
        }
        self
    }

    /// Notes the shape of `slot`, which `request` made: a buffer or a texture.
    pub(super) fn note_shape(&self, slot: NativeSlot, request: &CreateRequest<'_>) {
        let Some(cell) = self.claim(slot) else {
            return;
        };
        let (sort, bytes, usage) = match *request {
            CreateRequest::Buffer { desc, .. } => (Sort::Buffer, desc.bytes, desc.usage.bits()),
            CreateRequest::Texture { desc, .. } => {
                for (word, value) in [
                    (&cell.width, desc.width),
                    (&cell.height, desc.height),
                    (&cell.mips, desc.mips),
                    (&cell.layers, desc.layers),
                    (&cell.samples, desc.samples),
                ] {
                    word.store(value, Ordering::Relaxed);
                }
                cell.format.store(desc.format.word(), Ordering::Relaxed);
                (Sort::Texture, desc.packed_bytes(), desc.usage.bits())
            }
            CreateRequest::Heap(_)
            | CreateRequest::View { .. }
            | CreateRequest::UploadView { .. }
            | CreateRequest::Sampler { .. } => (Sort::None, 0, 0),
        };
        publish(cell, slot, (sort, bytes, usage));
    }

    /// Notes the sort of the pipeline `slot`: of drawing, or of compute when `compute`; what the
    /// encoding reads to pose it only in a pass of its sort, as a realization does.
    pub(super) fn note_pipeline(&self, slot: NativeSlot, compute: bool) {
        let Some(cell) = self.claim(slot) else {
            return;
        };
        let sort = if compute {
            Sort::ComputePipeline
        } else {
            Sort::DrawPipeline
        };
        publish(cell, slot, (sort, 0, 0));
    }

    /// The cell of the rank of `slot`, its generation cleared before its words are written again
    /// (then `publish`); `None` past the table.
    fn claim(&self, slot: NativeSlot) -> Option<&ShapeCell> {
        self.objects_device.store(slot.device(), Ordering::Relaxed);
        let cell = self.shapes.get(widen(slot.rank()))?;
        // The rank is given back before its release clears the generation of its occupant: the
        // generation cleared first, so that a reading of the words rewritten after never serves
        // the occupant released (see `shape`).
        cell.generation.store(0, Ordering::Relaxed);
        // Release: the clearing above is seen before any word written after.
        fence(Ordering::Release);
        Some(cell)
    }

    /// Forgets the shape of `slot` once released, and gives its bytes back: a command that
    /// names it is skipped, and its rank holds nothing until a later occupant writes.
    fn note_released(&self, slot: NativeSlot, released: Released) {
        // A slot of another device is never touched here: its rank names an object of this
        // one, whose shape stays.
        if released != Released::Gone
            || slot.device() != self.objects_device.load(Ordering::Relaxed)
        {
            return;
        }
        let Some(cell) = self.shapes.get(widen(slot.rank())) else {
            return;
        };
        // Only the occupant released: a later one keeps its shape and its bytes.
        let forgotten = cell
            .generation
            .compare_exchange(slot.generation(), 0, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok();
        if forgotten {
            self.forget_content(slot);
        }
    }

    /// Gives back the bytes the occupant `slot`, released, wrote into its rank. The rank is free
    /// already: a later occupant may have written there meanwhile, its bytes kept.
    fn forget_content(&self, slot: NativeSlot) {
        // A content never used since its last release holds nothing: no lock taken.
        let Some(cell) = self.contents.get(widen(slot.rank())) else {
            return;
        };
        if !cell.used.swap(false, Ordering::Relaxed) {
            return;
        }
        // Off the image: a release passes through the service point, and freeing is no
        // allocation.
        let mut content = cell.content.locked();
        if content.generation == slot.generation() {
            content.bytes = Vec::new();
        } else {
            // Relaxed: see `content`; written by a later occupant, given back at its release.
            cell.used.store(true, Ordering::Relaxed);
        }
    }

    /// Retires `slot`: a kept form here, any other object by `objects`, its mark of retirement
    /// noted once `objects` marked it. What `ObjectBackend::retire` of the device does.
    pub(super) fn retire(
        &self,
        slot: NativeSlot,
        objects: &ReferenceObjects,
    ) -> Result<(), GpuError> {
        if let Some(case) = self.kept_index(slot) {
            return self.retire_kept(slot, case);
        }
        objects.retire(slot)?;
        if let Some(cell) = self.shapes.get(widen(slot.rank()))
            && cell.generation.load(Ordering::Acquire) == slot.generation()
        {
            // Release: a resubmission that reads the mark (acquire) sees the object retiring.
            cell.retiring.store(slot.generation(), Ordering::Release);
        }
        Ok(())
    }

    /// Releases `slot`: a kept form here, any other object by `objects`, its shape forgotten
    /// once it is gone. What `ObjectBackend::release` of the device does.
    pub(super) fn release(
        &self,
        slot: NativeSlot,
        objects: &ReferenceObjects,
    ) -> Result<Released, NotYet> {
        if let Some(case) = self.kept_index(slot) {
            return self.release_kept(slot, case, objects);
        }
        objects
            .release(slot)
            .inspect(|released| self.note_released(slot, *released))
    }

    /// The case of the kept form `slot` names, when its rank is one of a kept form.
    fn kept_index(&self, slot: NativeSlot) -> Option<u32> {
        slot.rank()
            .checked_sub(self.kept_base)
            .filter(|case| widen(*case) < self.kept.len())
    }

    /// The case `case` of a kept form, locked.
    fn kept_case(&self, case: u32) -> Option<MutexGuard<'_, KeptCase>> {
        Some(self.kept.get(widen(case))?.locked())
    }

    /// The case of the kept form `slot`, locked, when its rank is one of a kept form.
    fn kept_form(&self, slot: NativeSlot) -> Option<MutexGuard<'_, KeptCase>> {
        self.kept_case(self.kept_index(slot)?)
    }

    /// Marks the kept form `slot`, of the case `case`, retiring.
    fn retire_kept(&self, slot: NativeSlot, case: u32) -> Result<(), GpuError> {
        let stale = GpuError::StaleHandle {
            object: "kept form",
        };
        if slot.device() != self.device {
            return Err(GpuError::WrongDevice {
                object: "kept form",
            });
        }
        let mut held = self.kept_case(case).ok_or(stale)?;
        if held.generation != slot.generation() {
            return Err(stale);
        }
        match held.state {
            KeptState::Live => {
                held.state = KeptState::Retiring;
                Ok(())
            }
            KeptState::Retiring => Err(GpuError::AlreadyRetiring),
            KeptState::Free => Err(stale),
        }
    }

    /// Gives back the kept form `slot`, of the case `case`, retired, once its queue reached the
    /// value of its last resubmission: its words kept reserved, its generation moved on.
    fn release_kept(
        &self,
        slot: NativeSlot,
        case: u32,
        objects: &ReferenceObjects,
    ) -> Result<Released, NotYet> {
        let Some(mut held) = self.kept_case(case) else {
            return Ok(Released::Gone);
        };
        if slot.device() != self.device || held.generation != slot.generation() {
            // Of another generation: given back already.
            return Ok(Released::Gone);
        }
        match held.state {
            KeptState::Free => Ok(Released::Gone),
            KeptState::Live => Err(NotYet),
            KeptState::Retiring if objects.completed(held.queue) < held.last => Err(NotYet),
            KeptState::Retiring => {
                held.words.clear();
                held.state = KeptState::Free;
                held.last = 0;
                held.generation = held.generation.wrapping_add(1).max(1);
                drop(held);
                // The queue holds every case of a kept form: none is refused.
                let _ = self.kept_free.push(case);
                Ok(Released::Gone)
            }
        }
    }

    /// Whether the object `word` names is live and not retiring: what a resubmission of a kept
    /// form reads again of each object it names.
    fn live_and_unmarked(&self, word: HandleWord) -> bool {
        let Some(cell) = self.shapes.get(widen(word.index)) else {
            return false;
        };
        // Acquire: see `retire` and `note_shape`.
        word.generation != 0
            && cell.generation.load(Ordering::Acquire) == word.generation
            && cell.retiring.load(Ordering::Acquire) != word.generation
    }

    /// The shape of the rank `rank` while its occupant is of `generation`, read in four steps:
    /// the generation, the words, a fence, the generation again; it serves only when both
    /// readings give `generation`. The execution reads it under the lock of the content of the
    /// rank, so that a command whose object was released, and perhaps taken again by a new
    /// occupant, before it took that lock is skipped, never written into the new content.
    fn shape(&self, rank: u32, generation: u32) -> Option<Shape> {
        read_shape(&self.shapes, rank, generation)
    }

    /// What a surface of this device reaches of its execution.
    pub(super) fn present_reach(&self) -> PresentReach {
        PresentReach {
            device: self.device,
            shapes: Arc::clone(&self.shapes),
            cases: Arc::clone(&self.cases),
            book: Arc::clone(&self.book),
        }
    }

    /// The background reservoir of the main queue, locked.
    fn book(&self) -> MutexGuard<'_, ReserveBook> {
        self.book.locked()
    }

    /// Takes out the present the batch case `case` carries.
    fn present_of(&self, case: u32) -> Option<CasePresent> {
        self.case(case).and_then(|mut held| held.present.take())
    }

    /// The content of the rank `rank`, locked, and noted used.
    fn content(&self, rank: u32) -> Option<MutexGuard<'_, Content>> {
        let cell = self.contents.get(widen(rank))?;
        // Relaxed: read by the release of its occupant, which the card passed.
        cell.used.store(true, Ordering::Relaxed);
        Some(cell.content.locked())
    }

    /// The case `case`, locked.
    fn case(&self, case: u32) -> Option<MutexGuard<'_, BatchCase>> {
        Some(self.cases.get(widen(case))?.locked())
    }

    /// The free cases of `kind` on `queue`, for the part `part` of an image.
    fn free_of(&self, queue: NativeQueue, kind: BatchKind, part: u32) -> Option<&FreeCases> {
        self.free.get(self.layout.stack(queue, kind, part)?)
    }

    /// The case `out` names, taken for it when it is empty, from the cases of the part `part`
    /// for a batch of an image; checked when it is filled.
    fn open_case(&self, out: &mut NativeBatch, part: u32) -> Result<u32, GpuError> {
        let (queue, kind) = (out.queue(), out.kind());
        let Some((case, generation, device)) = out.take() else {
            let free = self
                .free_of(queue, kind, part)
                .ok_or(GpuError::OutOfBounds {
                    what: "a native queue, or a part of an image",
                })?;
            // The cases of its own kind: those of a part of the images count every image in
            // flight.
            let case = free.take().ok_or(GpuError::TableFull {
                table: "batch cases of a native queue",
                capacity: free.count,
                setting: match kind {
                    BatchKind::Background => crate::GpuPoolSettings::MAX_PER_QUEUE_NAME,
                    BatchKind::Image => crate::GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME,
                },
            })?;
            let mut held = self.case(case).ok_or(GpuError::OutOfBounds {
                what: "a batch case",
            })?;
            held.filled = true;
            held.words.clear();
            held.readback = CHAIN_END;
            out.fill(case, held.generation, self.device)?;
            return Ok(case);
        };
        // Put back at once: a batch is never lost by a refusal.
        out.fill(case, generation, device)?;
        self.check(case, generation, device, queue, kind)?;
        Ok(case)
    }

    /// Checks a batch of `case`, `generation` and `device`, of `kind` on `queue`.
    fn check(
        &self,
        case: u32,
        generation: NonZeroU32,
        device: u32,
        queue: NativeQueue,
        kind: BatchKind,
    ) -> Result<(), GpuError> {
        if device != self.device {
            return Err(GpuError::WrongDevice { object: "batch" });
        }
        // A case past the last is of no queue.
        let held = self
            .case(case)
            .filter(|held| self.layout.holds(held.stack, queue, kind))
            .ok_or(GpuError::UsageMismatch {
                what: "a batch of another queue or kind",
            })?;
        if !held.filled || held.generation != generation {
            return Err(GpuError::StaleHandle { object: "batch" });
        }
        Ok(())
    }

    /// Gives the case `case` back, as the batch of `generation` held it: emptied, its words kept
    /// reserved, its generation moved on, and put back on its stack, only when a batch of that
    /// generation holds it still. A case given back twice is never twice on its stack, and a
    /// batch of a generation past, given back after the case was taken again, leaves it to its
    /// new holder.
    fn give_back(&self, case: u32, generation: NonZeroU32) {
        let Some(mut held) = self.case(case) else {
            return;
        };
        if !held.filled || held.generation != generation {
            return;
        }
        held.words.clear();
        held.readback = CHAIN_END;
        held.filled = false;
        held.generation = held.generation.checked_add(1).unwrap_or(NonZeroU32::MIN);
        let stack = held.stack;
        drop(held);
        if let Some(free) = self.free.get(stack) {
            free.give_back(case);
        }
    }

    /// Ends `batch`, checked, its case given back: what `discard` does to one batch. The head
    /// of the chain of its cases of reading back, taken out before.
    fn end(&self, batch: &mut NativeBatch) -> Result<u64, GpuError> {
        let (queue, kind) = (batch.queue(), batch.kind());
        let Some((case, generation, device)) = batch.take() else {
            return Ok(CHAIN_END);
        };
        self.check(case, generation, device, queue, kind)?;
        if let Some(present) = self.present_of(case) {
            present.hold();
        }
        let head = self.chain_of(case);
        self.give_back(case, generation);
        Ok(head)
    }

    /// Takes out the head of the chain of the cases of reading back of the batch case `case`.
    fn chain_of(&self, case: u32) -> u64 {
        self.case(case).map_or(CHAIN_END, |mut held| {
            core::mem::replace(&mut held.readback, CHAIN_END)
        })
    }

    /// Wakes the thread asleep in `wait_any`, if one is: a value was reached.
    pub(super) fn wake(&self) {
        // SeqCst: the value reached, written before, and the thread put in the box by the
        // waiter, which reads the values after its own fence: one of the two sees the other.
        fence(Ordering::SeqCst);
        if let Some(waiter) = self.waiter.pop() {
            waiter.unpark();
        }
    }

    /// Puts the calling thread in the box, then sleeps at most `left` (forever for `None`)
    /// unless `reached` already says yes; the thread is out of the box when this returns.
    fn sleep(&self, left: Option<Duration>, reached: impl Fn() -> bool) {
        let mut current = thread::current();
        while let Err(back) = self.waiter.push(current) {
            // A thread of a wait before still in the box: woken, it puts itself back.
            if let Some(other) = self.waiter.pop() {
                other.unpark();
            }
            current = back;
        }
        // SeqCst: see `wake`.
        fence(Ordering::SeqCst);
        if !reached() {
            match left {
                Some(left) => thread::park_timeout(left),
                None => thread::park(),
            }
        }
        // Out of the box, whatever woke it; a wake given meanwhile is a wake without cause of
        // a later sleep, which every wait admits.
        drop(self.waiter.pop());
    }
}

/// Writes the sort, the bytes and the usage of the occupant `slot` into `cell`, its generation
/// cleared before, then publishes its generation.
fn publish(cell: &ShapeCell, slot: NativeSlot, (sort, bytes, usage): (Sort, u64, u32)) {
    cell.sort.store(sort.word(), Ordering::Relaxed);
    cell.bytes.store(bytes, Ordering::Relaxed);
    cell.usage.store(usage, Ordering::Relaxed);
    cell.retiring.store(0, Ordering::Relaxed);
    // Release: the words above are seen by whoever reads this generation (acquire).
    cell.generation.store(slot.generation(), Ordering::Release);
}

/// The shape of the rank `rank` of `shapes` while its occupant is of `generation` (see
/// `ReferenceExecution::shape`).
fn read_shape(shapes: &[ShapeCell], rank: u32, generation: u32) -> Option<Shape> {
    let cell = shapes.get(widen(rank))?;
    // Acquire: the words `note_shape` wrote before it published this generation.
    if generation == 0 || cell.generation.load(Ordering::Acquire) != generation {
        return None;
    }
    let sort = Sort::from_word(cell.sort.load(Ordering::Relaxed)).unwrap_or(Sort::None);
    let format = cell.format.load(Ordering::Relaxed);
    let shape = Shape {
        sort,
        bytes: cell.bytes.load(Ordering::Relaxed),
        usage: cell.usage.load(Ordering::Relaxed),
        width: cell.width.load(Ordering::Relaxed),
        height: cell.height.load(Ordering::Relaxed),
        mips: cell.mips.load(Ordering::Relaxed),
        layers: cell.layers.load(Ordering::Relaxed),
        samples: cell.samples.load(Ordering::Relaxed),
        format: TextureFormat::from_word(format)?,
    };
    // Acquire: a creation that cleared the generation before rewriting these words is seen
    // by the reading below.
    fence(Ordering::Acquire);
    (cell.generation.load(Ordering::Relaxed) == generation).then_some(shape)
}

/// The way of a copy between the rows of a buffer and a texture, whose offset step it names.
#[derive(Clone, Copy, Debug)]
enum TexelWay {
    /// From the rows of a buffer into a texture.
    ToTexture,
    /// From a texture into the rows of a buffer.
    FromTexture,
}

/// A copy whose source, when it names one, has not `COPY_SOURCE`, or whose target, when it
/// names one, has not `COPY_DESTINATION`: skipped, at fault.
fn copy_usages(source: Option<&Shape>, target: Option<&Shape>) -> Result<(), SkippedCommand> {
    if let Some(shape) = source {
        check_copy_source(shape.copies_from())?;
    }
    if let Some(shape) = target {
        check_copy_destination(shape.copies_into())?;
    }
    Ok(())
}

impl ReferenceDevice {
    /// Whether a value of `armed` is reached on its queue.
    fn any_reached(&self, armed: &[NativeWait]) -> bool {
        armed
            .iter()
            .any(|wait| self.objects.completed(wait.queue) >= wait.value)
    }

    /// At the service point: gives back the background reserves whose values are reached, and
    /// takes out of the places the reserves of the surfaces ended that are free.
    pub(super) fn settle_reserves(&self) {
        let completed = self.objects.completed(REFERENCE_MAIN);
        self.execution.book().settle(completed);
    }

    /// Holds `queue` (`held`) or lets it go: held, a submission executes but its queue reaches
    /// its value only by `simulate_progress`.
    pub fn hold_queue(&self, queue: NativeQueue, held: bool) {
        if let Some(flag) = self.execution.held_queues.get(widen(queue.0)) {
            flag.store(held, Ordering::SeqCst);
        }
    }

    /// Holds the submission token of `queue` (`held`) or gives it back: held, `submit` refuses
    /// by `gpu.queue_busy` before anything, its list intact.
    pub fn hold_token(&self, queue: NativeQueue, held: bool) {
        if let Some(flag) = self.execution.held_tokens.get(widen(queue.0)) {
            flag.store(held, Ordering::SeqCst);
        }
    }

    /// For the tests: `reserve_image_pools` takes the parts it is asked.
    #[cfg(test)]
    pub(crate) const RESERVE_ALL: u32 = u32::MAX;
    /// For the tests: `reserve_image_pools` refuses, `gpu.pool_exhausted`. Not a count a test
    /// gives otherwise, so that 0 stays one: a realization that takes no part.
    #[cfg(test)]
    pub(crate) const RESERVE_REFUSED: u32 = u32::MAX - 1;

    /// For the tests: what `reserve_image_pools` gives from now on: `RESERVE_ALL`, the parts it
    /// is asked; `RESERVE_REFUSED`, `gpu.pool_exhausted`; any other count, at most that many
    /// parts, as a realization whose cases are not all made yet.
    #[cfg(test)]
    pub(crate) fn reserve_at_most(&self, parts: u32) {
        self.execution
            .reserved_at_most
            .store(parts, Ordering::SeqCst);
    }

    /// For the tests: from now on, a fill of a word whose four bytes differ is skipped by its
    /// path (`gpu.path_blocked`) when `by_bytes` says so, as a realization that fills by bytes
    /// does; executed otherwise.
    #[cfg(test)]
    pub(crate) fn fill_by_bytes(&self, by_bytes: bool) {
        self.execution
            .fills_by_bytes
            .store(by_bytes, Ordering::SeqCst);
    }

    /// For the tests: the parts the last `reserve_image_pools` was asked; 0 before any.
    #[cfg(test)]
    pub(crate) fn parts_asked(&self) -> u32 {
        self.execution.parts_asked.load(Ordering::SeqCst)
    }

    /// For the tests: the places of the background reservoir of the main queue, the reserves
    /// of its surfaces included.
    #[cfg(test)]
    pub(crate) fn background_reserves(&self) -> u32 {
        self.execution.book().capacity
    }

    /// For the tests: the reserves of the background reservoir of the main queue held now, by a
    /// batch opened or by a submission whose value is not known reached at the last settling.
    #[cfg(test)]
    pub(crate) fn background_reserves_held(&self) -> u64 {
        self.execution.book().held()
    }

    /// For the tests: the next submission on `queue` whose token is free is refused by
    /// `gpu.native_refused`, its batches discarded, as a realization refuses a submission.
    #[cfg(test)]
    pub(crate) fn refuse_next_submission(&self, queue: NativeQueue) {
        if let Some(flag) = self.execution.refused_next.get(widen(queue.0)) {
            flag.store(true, Ordering::SeqCst);
        }
    }

    /// For the tests: the steps the last present submitted noted in the case of its batch, in
    /// their order; `None` before any.
    #[cfg(test)]
    pub(crate) fn last_copy_steps(&self) -> Option<[CopyStep; COPY_STEPS]> {
        *self.execution.last_copy.locked()
    }

    /// For the tests: the state the last present submitted took its output from, and the layout it
    /// gave it back in; `None` before any.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn last_present_state(&self) -> Option<(crate::OutputLastWrite, crate::Layout)> {
        let steps = (*self.execution.last_copy.locked())?;
        let (stages, accesses) = steps.iter().find_map(|step| match step {
            CopyStep::Stages {
                before,
                before_access,
                ..
            } => Some((*before, *before_access)),
            CopyStep::Layout { .. } | CopyStep::Copy => None,
        })?;
        let mut layouts = steps.iter().filter_map(|step| match step {
            CopyStep::Layout { from, to, .. } => Some((*from, *to)),
            CopyStep::Stages { .. } | CopyStep::Copy => None,
        });
        let taken = crate::OutputLastWrite {
            layout: layouts.next()?.0,
            stages,
            accesses,
        };
        Some((taken, layouts.next()?.1))
    }

    /// For the tests: where the case `slot` of the ring `ring` starts in its native object.
    #[cfg(test)]
    pub(crate) fn readback_slot_start(&self, ring: ReadRingId, slot: u32) -> Option<u64> {
        self.readback.slot_start(ring, slot)
    }

    /// For the tests: the marks of a head cut `encode` received since the opening.
    #[cfg(test)]
    pub(crate) fn head_cuts_received(&self) -> u64 {
        self.execution.head_cuts.load(Ordering::Relaxed)
    }

    /// For the tests: notes the marks `cuts` received on `queue`, and their sorts.
    #[cfg(test)]
    fn note_head_cuts(&self, queue: NativeQueue, cuts: HeadCuts) {
        if cuts.is_empty() {
            return;
        }
        let place = widen(queue.0);
        let execution = &self.execution;
        execution.head_cuts.fetch_add(
            u64::try_from(cuts.ranks().len()).unwrap_or(u64::MAX),
            Ordering::Relaxed,
        );
        if let (Some(count), Some(afters)) = (
            execution.head_cuts_by_queue.get(place),
            execution.head_cut_afters.get(place),
        ) {
            count.fetch_add(
                u64::try_from(cuts.ranks().len()).unwrap_or(u64::MAX),
                Ordering::Relaxed,
            );
            for rank in cuts.ranks() {
                let after = cuts.after_of(*rank).unwrap_or(PassKinds::NONE);
                afters.fetch_or(after.bits(), Ordering::Relaxed);
            }
        }
    }

    /// Outside the tests, the marks of a head cut are not counted: nothing is done.
    #[cfg(not(test))]
    #[inline]
    const fn note_head_cuts(&self, _queue: NativeQueue, _cuts: HeadCuts) {}

    /// For the tests: the marks of a head cut `encode` received on `queue` since the opening.
    #[cfg(test)]
    pub(crate) fn head_cuts_on(&self, queue: NativeQueue) -> u64 {
        self.execution
            .head_cuts_by_queue
            .get(widen(queue.0))
            .map_or(0, |count| count.load(Ordering::Relaxed))
    }

    /// For the tests: the sorts the marks received on `queue` held back since the last taking,
    /// taken.
    #[cfg(test)]
    pub(crate) fn take_head_cut_afters(&self, queue: NativeQueue) -> PassKinds {
        self.execution
            .head_cut_afters
            .get(widen(queue.0))
            .map_or(PassKinds::NONE, |afters| {
                PassKinds::of_bits(afters.swap(0, Ordering::Relaxed))
            })
    }

    /// For the tests: whether a thread sleeps in `wait_any` now.
    #[cfg(test)]
    pub(crate) fn is_waiting(&self) -> bool {
        !self.execution.waiter.is_empty()
    }

    /// The waits of the last submission on `queue`, written into `out` in their order: their
    /// count, 0 before any submission. A reading for the tests.
    pub fn last_waits(&self, queue: NativeQueue, out: &mut [NativeWait]) -> usize {
        self.execution
            .last_waits
            .get(widen(queue.0))
            .map_or(0, |last| last.read(out))
    }

    /// The commands `submit` skipped since the opening because an object they name was
    /// released after their encoding: a reading for the tests.
    pub fn skipped_at_submit(&self) -> u64 {
        self.execution.skipped_at_submit.load(Ordering::Relaxed)
    }

    /// The cases of the batches of images of `queue` taken now, by a batch neither submitted
    /// nor discarded: a reading for the tests.
    pub fn image_cases_taken(&self, queue: NativeQueue) -> usize {
        let execution = &self.execution;
        let parts = widen(execution.layout.parts);
        execution
            .layout
            .stack(queue, BatchKind::Image, 0)
            .and_then(|first| execution.free.get(first..first.saturating_add(parts)))
            .map_or(0, |stacks| {
                stacks.iter().map(|free| widen(free.ranks.held())).sum()
            })
    }

    /// The draws the indirect batches executed since the opening, each batch its count read in
    /// its buffer at the execution, never past its most: a reading for the tests.
    pub fn indirect_draws(&self) -> u64 {
        self.execution.indirect_draws.load(Ordering::Relaxed)
    }

    /// Lends the bytes `offset..offset + bytes` of the upload ring to `read`, as the execution
    /// reads them: a reading for the tests.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for a range outside the ring; `read` is not called.
    pub fn read_upload_ring(
        &self,
        offset: u64,
        bytes: u64,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<(), GpuError> {
        self.ring.read(offset, bytes, read)
    }

    /// Lends the content of the buffer or the texture `slot` to `read`; `false`, `read` not
    /// called, for an object without a shape. A reading for the tests.
    pub fn read_content(&self, slot: NativeSlot, read: &mut dyn FnMut(&[u8])) -> bool {
        let execution = &self.execution;
        let Some(mut content) = execution.content(slot.rank()) else {
            return false;
        };
        let Some(shape) = execution.shape(slot.rank(), slot.generation()) else {
            return false;
        };
        read(content.of(slot.generation(), shape.bytes));
        true
    }

    /// The native handle of `word` and its shape, at the encoding.
    fn native(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
    ) -> Result<(HandleWord, Shape), SkippedCommand> {
        let slot = match handles.resolve(word) {
            Resolved::Live(slot) => slot,
            Resolved::Stale => {
                return Err((
                    SkipReason::StaleHandle,
                    GpuError::StaleHandle { object: "resource" },
                ));
            }
            Resolved::Retiring => {
                return Err((
                    SkipReason::UseAfterDestroy,
                    GpuError::UseAfterDestroy { object: "resource" },
                ));
            }
        };
        let shape = self
            .execution
            .shape(slot.rank(), slot.generation())
            .ok_or(faulty_command(GpuError::InvalidDescription {
                reason: "a resource whose shape its creation did not give",
            }))?;
        let native = HandleWord {
            kind: word.kind,
            index: slot.rank(),
            generation: slot.generation(),
        };
        Ok((native, shape))
    }

    /// The native range of a buffer and its shape, checked inside it.
    fn native_range(
        &self,
        handles: &HandleTable<'_>,
        (word, offset, bytes): (HandleWord, u64, u64),
    ) -> Result<(HandleWord, Shape), SkippedCommand> {
        let (native, shape) = self.native(handles, word)?;
        if shape.sort != Sort::Buffer {
            return Err(SKIPPED_OUTSIDE_ITS_RESOURCE);
        }
        check_inside(offset, bytes, shape.bytes)?;
        Ok((native, shape))
    }

    /// The rows `rows` of a buffer checked to hold `extent` texels of `texel` bytes, and the
    /// shape of the buffer: the range inside the buffer, each row as long as a row of the region,
    /// the rows inside the range, their start and their step on a texel; then the steps of the
    /// limits of its profile
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md`
    /// §4), as a realization checks them, at the same rank: the offset on the step of the copy
    /// `way`, the rows on the step of the rows.
    fn native_rows(
        &self,
        handles: &HandleTable<'_>,
        rows: Rows,
        extent: [u32; EXTENT_AXES],
        texel: u64,
        way: TexelWay,
    ) -> Result<(HandleWord, Shape), SkippedCommand> {
        let (native, shape) = self.native_range(handles, (rows.buffer, rows.offset, rows.bytes))?;
        check_rows_hold(
            (rows.offset, rows.bytes, u64::from(rows.row_bytes)),
            (extent, texel),
        )?;
        let limits = self.capabilities().profile().limits;
        let offset_step = match way {
            TexelWay::ToTexture => limits.buffer_to_texture_align_bytes,
            TexelWay::FromTexture => limits.texture_to_buffer_align_bytes,
        };
        check_rows_steps(
            (rows.offset, u64::from(rows.row_bytes)),
            (
                widen_limit(offset_step),
                widen_limit(limits.copy_row_pitch_align_bytes),
            ),
            matches!(way, TexelWay::ToTexture),
        )?;
        Ok((native, shape))
    }

    /// The native place `place` checked to hold `extent` texels.
    fn native_place(
        &self,
        handles: &HandleTable<'_>,
        place: Place,
        extent: [u32; EXTENT_AXES],
    ) -> Result<(HandleWord, Shape), SkippedCommand> {
        let (native, shape) = self.native(handles, place.texture)?;
        if !shape.holds(place.place, extent) {
            return Err(SKIPPED_OUTSIDE_ITS_RESOURCE);
        }
        Ok((native, shape))
    }

    /// Encodes one command into `out`, each handle resolved: what it recorded, or why it is
    /// skipped. A render pass refused skips the rest of its tape. A read back takes its case
    /// and puts it at the head of the chain `head` of the batch. A draw is skipped unless
    /// `at.drawable`, a render pipeline posed in its render pass, checked where a realization
    /// checks it: for the one draw whose arguments the card reads, after its arguments, before its
    /// declaration; for the draws no realization encodes yet, first.
    fn encode_command(
        &self,
        handles: &HandleTable<'_>,
        opcode: Opcode,
        mut words: CommandWords<'_>,
        (out, declared): (&mut CaseWords, &PassDeclaration),
        (head, at): (&mut u64, InTape),
    ) -> Result<(), SkippedCommand> {
        let posed = || {
            if at.drawable {
                Ok(())
            } else {
                Err(faulty_command(DRAW_WITHOUT_PIPELINE))
            }
        };
        let length = t3dd_base::saturated_u32(words.len());
        // A render pass holds draws alone, on every realization.
        if at.kind == PassKind::Render && opcode.copies() {
            return Err(misused_command(COPY_INSIDE_RENDER_PASS));
        }
        match opcode {
            Opcode::PushData => self.push_data(handles, words, at.region, out),
            // The reference executes in order, alone: a cut and a phase change order nothing, inside
            // a render pass as outside it.
            Opcode::Cuts | Opcode::NextPhase => Ok(()),
            Opcode::CopyBuffer => {
                let from = words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let to = words.handle().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let to_offset = words.wide();
                let (source, from_shape) = self.native_range(handles, from)?;
                let (target, to_shape) = self.native_range(handles, (to, to_offset, from.2))?;
                copy_usages(Some(&from_shape), Some(&to_shape))?;
                // Both ranges are inside the buffer: their ends do not overflow.
                check_apart(source == target && ranges_overlap(from.1, to_offset, from.2))?;
                declared.check(from.0, source.index, Wanted::Read)?;
                declared.check(to, target.index, Wanted::Write)?;
                let mut sink = Recorded(out);
                sink.word(header(opcode, length));
                sink.handle(source);
                sink.wide(from.1);
                sink.wide(from.2);
                sink.handle(target);
                sink.wide(to_offset);
                Ok(())
            }
            Opcode::FillBuffer => {
                let range = words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let value = words.word();
                let (target, shape) = self.native_range(handles, range)?;
                check_fill(range.1, range.2, shape.copies_into())?;
                declared.check(range.0, target.index, Wanted::Write)?;
                #[cfg(test)]
                if self.execution.fills_by_bytes.load(Ordering::SeqCst)
                    && value.rotate_left(u8::BITS) != value
                {
                    return Err((
                        SkipReason::PathBlocked,
                        GpuError::PathBlocked {
                            capability: opcode.as_str(),
                            reason: "a fill of a word whose bytes differ, under a test that fills by bytes",
                        },
                    ));
                }
                let mut sink = Recorded(out);
                sink.word(header(opcode, length));
                sink.handle(target);
                sink.wide(range.1);
                sink.wide(range.2);
                sink.word(value);
                Ok(())
            }
            Opcode::CopyTexture => {
                let (copy, extent) =
                    read_texel_copy(&mut words).ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                // Every handle resolved and checked before a word is written.
                let rows = |sink: &mut Recorded<'_>, native: HandleWord, rows: Rows| {
                    sink.span(native, rows.offset, rows.bytes);
                    sink.word(rows.row_bytes);
                };
                let mut sink = Recorded(out);
                match copy {
                    TexelCopy::BufferToTexture(from, to) => {
                        let (target, shape) = self.native_place(handles, to, extent)?;
                        let (source, rows_shape) = self.native_rows(
                            handles,
                            from,
                            extent,
                            shape.texel(),
                            TexelWay::ToTexture,
                        )?;
                        copy_usages(Some(&rows_shape), Some(&shape))?;
                        declared.check(from.buffer, source.index, Wanted::Read)?;
                        declared.check(to.texture, target.index, Wanted::Write)?;
                        sink.word(header(opcode, length));
                        sink.word(CopyKind::BufferToTexture.word());
                        rows(&mut sink, source, from);
                        sink.place(target, to.place);
                    }
                    TexelCopy::TextureToBuffer(from, to) => {
                        let (source, shape) = self.native_place(handles, from, extent)?;
                        let (target, rows_shape) = self.native_rows(
                            handles,
                            to,
                            extent,
                            shape.texel(),
                            TexelWay::FromTexture,
                        )?;
                        copy_usages(Some(&shape), Some(&rows_shape))?;
                        declared.check(from.texture, source.index, Wanted::Read)?;
                        declared.check(to.buffer, target.index, Wanted::Write)?;
                        sink.word(header(opcode, length));
                        sink.word(CopyKind::TextureToBuffer.word());
                        sink.place(source, from.place);
                        rows(&mut sink, target, to);
                    }
                    TexelCopy::TextureToTexture(from, to) => {
                        let (source, from_shape) = self.native_place(handles, from, extent)?;
                        let (target, to_shape) = self.native_place(handles, to, extent)?;
                        if from_shape.format != to_shape.format {
                            return Err(faulty_command(COPY_ACROSS_FORMATS));
                        }
                        copy_usages(Some(&from_shape), Some(&to_shape))?;
                        check_apart(
                            source == target && places_overlap(from.place, to.place, extent),
                        )?;
                        declared.check(from.texture, source.index, Wanted::Read)?;
                        declared.check(to.texture, target.index, Wanted::Write)?;
                        sink.word(header(opcode, length));
                        sink.word(CopyKind::TextureToTexture.word());
                        sink.place(source, from.place);
                        sink.place(target, to.place);
                    }
                }
                for axis in extent {
                    sink.word(axis);
                }
                Ok(())
            }
            Opcode::BeginRender => self.encode_pass(handles, words, length, (out, declared)),
            // A batch of draws: its pipeline first, as a realization that does not encode it yet
            // checks it (spec `331-carte-graphique-metal-dessin-et-calcul` point 12).
            Opcode::DrawIndirect | Opcode::DrawMeshIndirect => {
                posed()?;
                let args = words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let count = words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let max_count = words.word();
                let stride = words.word();
                let (args_native, args_shape) = self.native_range(handles, args)?;
                let (count_native, count_shape) = self.native_range(handles, count)?;
                if !args_shape.read_indirect() {
                    return Err(misused_command(ARGUMENTS_WITHOUT_INDIRECT));
                }
                if !count_shape.read_indirect() {
                    return Err(misused_command(
                        "an indirect count in a buffer without indirect",
                    ));
                }
                let needed = u64::from(max_count) * u64::from(stride);
                let aligned = stride != 0
                    && u64::from(stride).is_multiple_of(INDIRECT_ALIGN)
                    && args.1.is_multiple_of(INDIRECT_ALIGN)
                    && count.1.is_multiple_of(INDIRECT_ALIGN);
                if !aligned {
                    return Err(faulty_command(GpuError::OutOfBounds {
                        what: "an indirect batch not aligned on its word",
                    }));
                }
                if args.2 < needed || count.2 < INDIRECT_ALIGN {
                    return Err(SKIPPED_OUTSIDE_ITS_RESOURCE);
                }
                declared.check(args.0, args_native.index, Wanted::Read)?;
                declared.check(count.0, count_native.index, Wanted::Read)?;
                let mut sink = Recorded(out);
                sink.word(header(opcode, length));
                sink.span(args_native, args.1, args.2);
                sink.span(count_native, count.1, count.2);
                sink.word(max_count);
                sink.word(stride);
                Ok(())
            }
            // One draw whose arguments the card reads
            // (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
            // §14, lot `metal-dessin`; spec `331-carte-graphique-metal-dessin-et-calcul` point 12):
            // its range inside its buffer, the use `INDIRECT`, its offset on a word, its four words
            // inside the range; then its buffer declared read by the pass.
            Opcode::DrawOneIndirect => {
                let args = words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let (native, shape) = self.native_range(handles, args)?;
                if !shape.read_indirect() {
                    return Err(misused_command(ARGUMENTS_WITHOUT_INDIRECT));
                }
                if !args.1.is_multiple_of(INDIRECT_ALIGN) {
                    return Err(faulty_command(ARGUMENTS_OFF_THEIR_WORD));
                }
                if args.2 < DRAW_ARGS_BYTES {
                    return Err(SKIPPED_OUTSIDE_ITS_RESOURCE);
                }
                posed()?;
                declared.check(args.0, native.index, Wanted::Read)?;
                let mut sink = Recorded(out);
                sink.word(header(opcode, length));
                sink.span(native, args.1, args.2);
                Ok(())
            }
            Opcode::ReadBack => {
                self.encode_read_back(handles, words, length, (out, declared), head)
            }
            // A range of timing: its label copied, the clock read at its execution.
            Opcode::BeginTiming | Opcode::EndTiming => {
                let mut sink = Recorded(out);
                sink.word(header(opcode, length));
                for _ in 0..length {
                    sink.word(words.word());
                }
                Ok(())
            }
            // The reader yields neither the end of a chunk nor the head of declared accesses.
            // A pipeline posed, live once ready: the reference runs no shader, it records
            // nothing; a pipeline let go since the recording is skipped, as a resource is.
            Opcode::SetPipeline => {
                let word = words.handle().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                match handles.resolve(word) {
                    Resolved::Live(slot) => self.pipeline_in_its_pass(slot, at.kind),
                    Resolved::Stale => Err((
                        SkipReason::StaleHandle,
                        GpuError::StaleHandle { object: "pipeline" },
                    )),
                    Resolved::Retiring => Err((
                        SkipReason::UseAfterDestroy,
                        GpuError::UseAfterDestroy { object: "pipeline" },
                    )),
                }
            }
            // A direct draw: its pipeline first, as a realization checks it; then not traced.
            Opcode::Draw | Opcode::DrawMesh => {
                posed()?;
                Err((
                    SkipReason::PathBlocked,
                    GpuError::PathBlocked {
                        capability: opcode.as_str(),
                        reason: NOT_TRACED,
                    },
                ))
            }
            Opcode::ChunkEnd
            | Opcode::Accesses
            | Opcode::Dispatch
            | Opcode::DispatchIndirect
            | Opcode::BuildAccel => Err((
                SkipReason::PathBlocked,
                GpuError::PathBlocked {
                    capability: opcode.as_str(),
                    reason: NOT_TRACED,
                },
            )),
        }
    }

    /// Encodes the commands of `tape` into `out`, each counted in `report`: a command that
    /// cannot be encoded is skipped by its reason, and a render pass refused skips the rest of
    /// its tape. Each resource a command names directly is tested against the declaration of
    /// the pass, `declared`, made first from the head of the tape; a declaration past the place of
    /// a list skips every command of the tape by its refusal.
    fn encode_tape(
        &self,
        tape: &CommandTape,
        handles: &HandleTable<'_>,
        (out, declared): (&mut CaseWords, &mut PassDeclaration),
        head: &mut u64,
        report: &mut EncodeReport,
    ) {
        let refused = self.declare_pass(tape, handles, declared);
        let mut skipping = false;
        let render = tape.kind() == PassKind::Render;
        let mut at = InTape {
            kind: tape.kind(),
            region: tape.header().region,
            drawable: false,
        };
        for (opcode, words) in tape.read() {
            let encoded = if let Some(refused) = refused {
                Err(refused)
            } else if skipping {
                Err(faulty_command(PASS_COMMAND_REFUSED))
            } else {
                self.encode_command(handles, opcode, words, (out, declared), (&mut *head, at))
            };
            match encoded {
                Ok(()) => {
                    // A pipeline let go since the recording leaves the one posed before.
                    at.drawable |= render && opcode == Opcode::SetPipeline;
                    report.commands += 1;
                }
                Err((reason, error)) => {
                    // A read back skipped: its case marked never written, but for the filet
                    // of a case still at an old writer.
                    if opcode == Opcode::ReadBack && error != GpuError::ReadbackInUse {
                        let mut named = words;
                        let ring = ReadRingId::new(named.word(), named.word());
                        self.readback
                            .mark_unwritten(&self.objects, ring, named.word());
                    }
                    skipping |= opcode == Opcode::BeginRender;
                    report.count_skip((reason, error));
                }
            }
        }
        if refused.is_none() && !skipping && tape.cuts_inside().left_to_next_tape() {
            report.count_skip(SKIPPED_CUT_BEFORE_NEXT_TAPE);
        }
    }

    /// Takes the slice of the pushed data of a `PushData` from the region of the upload ring
    /// `region` names, its words written into it, as a realization takes it (spec
    /// `331-carte-graphique-metal-dessin-et-calcul` point 9): the path of the layer, which refuses
    /// a pass without a region, a region not open and a lease spent (`gpu.usage_mismatch`), and
    /// counts a slice refused for want of room. For a kept form, into the room of `out`, the ring never
    /// touched. The reference runs no shader that reads them.
    fn push_data(
        &self,
        handles: &HandleTable<'_>,
        mut words: CommandWords<'_>,
        region: PassRegion,
        out: &mut CaseWords,
    ) -> Result<(), SkippedCommand> {
        let length = words.word();
        if handles.pushed_home(region).map_err(faulty_command)? == PushedHome::NativeForm {
            let kept = out
                .pushed
                .as_mut()
                .ok_or(misused_command("pushed data kept by a batch of an image"))?;
            let first = kept.len();
            kept.resize(first + widen(length), 0);
            if let Some(room) = kept.get_mut(first..) {
                words.write_pushed(length, &mut UploadBytes::held(room));
            }
            return Ok(());
        }
        let mut write = |slice: &mut UploadBytes<'_>| words.write_pushed(length, slice);
        handles
            .take_pushed_slice(region, u64::from(length), &mut |region, bytes| {
                self.ring.write(region, bytes, &mut write)
            })
            .map(|_| ())
            .map_err(faulty_command)
    }

    /// `Ok` when the pipeline `slot` may be posed in a pass of `kind`: a pipeline of drawing in a
    /// render pass, a pipeline of compute in a pass of compute, as a realization poses it; any
    /// other skipped and counted `Faulty` (`gpu.usage_mismatch`).
    fn pipeline_in_its_pass(&self, slot: NativeSlot, kind: PassKind) -> Result<(), SkippedCommand> {
        let sort = self
            .execution
            .shape(slot.rank(), slot.generation())
            .map(|shape| shape.sort);
        match (sort, kind) {
            (Some(Sort::DrawPipeline), PassKind::Render)
            | (Some(Sort::ComputePipeline), PassKind::Compute) => Ok(()),
            (Some(Sort::DrawPipeline), _) => Err(misused_command(RENDER_PIPELINE_OUTSIDE_ITS_PASS)),
            (Some(Sort::ComputePipeline), _) => {
                Err(misused_command(COMPUTE_PIPELINE_OUTSIDE_ITS_PASS))
            }
            _ => Err(misused_command(PIPELINE_ON_ANOTHER_OBJECT)),
        }
    }

    /// Makes `declared` the declaration of the pass of `tape`, from the head of its tape: each
    /// buffer or texture it declares, by its native rank, when it is live; a pass that declares
    /// nothing, or every pass while `gpu.validate.declared_accesses` is off, is not tested.
    /// A pass that declares more live buffers and textures than the place of the accesses of a list
    /// (`gpu.tape.tapes_per_image` times `gpu.validate.declared_per_pass`) is refused whole, as on
    /// every realization: its refusal (`gpu.table_full`, naming `gpu.validate.declared_per_pass`),
    /// which skips each of its commands (spec `331-carte-graphique-metal-dessin-et-calcul` point 10).
    fn declare_pass(
        &self,
        tape: &CommandTape,
        handles: &HandleTable<'_>,
        declared: &mut PassDeclaration,
    ) -> Option<SkippedCommand> {
        declared.clear();
        let bound = self.execution.declared_room?;
        let mut any = false;
        for access in tape.accesses() {
            any = true;
            // Neither a buffer nor a texture: no command names it directly.
            let Some(word) = crate::verify::entry::handle_word_of(access.resource) else {
                continue;
            };
            // A resource gone: a command that names it is skipped by its handle first.
            if let Resolved::Live(slot) = handles.resolve(word) {
                if declared.count() == widen(bound) {
                    return Some(faulty_command(GpuError::TableFull {
                        table: DECLARED_ACCESSES_TABLE,
                        capacity: bound,
                        setting: GpuValidateSettings::DECLARED_PER_PASS_NAME,
                    }));
                }
                declared.declare(slot.rank(), &access);
            }
        }
        if any {
            declared.declared();
        }
        None
    }

    /// Encodes the start of a render pass: its attachments resolved, a transient one never
    /// loaded nor stored.
    fn encode_pass(
        &self,
        handles: &HandleTable<'_>,
        mut words: CommandWords<'_>,
        length: u32,
        (out, declared): (&mut CaseWords, &PassDeclaration),
    ) -> Result<(), SkippedCommand> {
        let counts = words.word();
        let flags = words.word();
        let attachments = RenderCounts::from_word(counts).attachments();
        let start = out.len();
        let mut sink = Recorded(out);
        sink.word(header(Opcode::BeginRender, length));
        sink.word(counts);
        sink.word(flags);
        for _ in 0..attachments {
            let attachment = words.attachment();
            let resolved =
                attachment
                    .ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)
                    .and_then(|(place, load, stored)| {
                        let (native, shape) = self.native(handles, place.0)?;
                        if shape.sort == Sort::Texture
                            && shape.usage & TextureUsage::RENDER_TARGET.bits() == 0
                        {
                            return Err(faulty_command(ATTACHMENT_WITHOUT_TARGET_USE));
                        }
                        check_clear(shape.format, load)?;
                        let transient = shape.usage & TextureUsage::TRANSIENT.bits() != 0;
                        if transient && (load == LoadAction::Load || stored) {
                            return Err(misused_command("a transient attachment loaded or stored"));
                        }
                        if shape.sort == Sort::Texture && shape.samples > 1 {
                            return Err((
                                SkipReason::PathBlocked,
                                GpuError::PathBlocked {
                                    capability: Opcode::BeginRender.as_str(),
                                    reason: SINGLE_SAMPLE,
                                },
                            ));
                        }
                        if !shape.holds(place.1, [1, 1]) {
                            return Err(SKIPPED_OUTSIDE_ITS_RESOURCE);
                        }
                        // A target is written, but a depth loaded and stored may be declared
                        // read alone (§3.9, "accès compatible").
                        let kept_depth =
                            shape.format.is_depth() && load == LoadAction::Load && stored;
                        if !(kept_depth && declared.reads_alone(native.index)) {
                            declared.check(place.0, native.index, Wanted::Write)?;
                        }
                        Ok((native, place.1, load, stored))
                    });
            let (native, place, load, stored) = match resolved {
                Ok(resolved) => resolved,
                Err(skip) => {
                    // Nothing of the pass is kept.
                    sink.0.truncate(start);
                    return Err(skip);
                }
            };
            sink.attachment_at(native, place, load, stored);
        }
        Ok(())
    }

    /// Encodes a read back: its source resolved and checked, then its case taken, free to
    /// writing, and put at the head of the chain `head`.
    fn encode_read_back(
        &self,
        handles: &HandleTable<'_>,
        mut words: CommandWords<'_>,
        length: u32,
        (out, declared): (&mut CaseWords, &PassDeclaration),
        head: &mut u64,
    ) -> Result<(), SkippedCommand> {
        let ring = ReadRingId::new(words.word(), words.word());
        let slot = words.word();
        let kind = ReadKind::from_word(words.word()).ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let (source, bytes) = match kind {
            ReadKind::Buffer => {
                let range = words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let (native, shape) = self.native_range(handles, range)?;
                // Its target, a case made for this use alone, is not checked.
                copy_usages(Some(&shape), None)?;
                declared.check(range.0, native.index, Wanted::Read)?;
                (
                    (native, [0; PLACE_FIELDS], range.1, [0; EXTENT_AXES], 0, 0),
                    range.2,
                )
            }
            ReadKind::Texture => {
                let place = read_place(&mut words).ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let extent = [words.word(), words.word()];
                let format = TextureFormat::from_word(words.word());
                let row_bytes = words.wide();
                let (native, shape) = self.native_place(handles, place, extent)?;
                copy_usages(Some(&shape), None)?;
                if format != Some(shape.format) {
                    return Err(faulty_command(READ_OF_ANOTHER_FORMAT));
                }
                let row = u64::from(extent[0]) * shape.texel();
                // The step a multiple of the texel and of the step of the rows of its profile,
                // with the rows and before the case, as for the copies of rows: a defense the
                // recording, which computes it, makes unreachable.
                let pitch = widen_limit(
                    self.capabilities()
                        .profile()
                        .limits
                        .copy_row_pitch_align_bytes,
                );
                if row_bytes < row
                    || !row_bytes.is_multiple_of(shape.texel().max(1))
                    || !row_bytes.is_multiple_of(pitch)
                {
                    return Err(SKIPPED_OUTSIDE_ITS_RESOURCE);
                }
                // The declaration last, after the checks of the command.
                declared.check(place.texture, native.index, Wanted::Read)?;
                let bytes = u64::from(extent[1]).saturating_mul(row_bytes);
                let format = shape.format.word();
                ((native, place.place, 0, extent, format, row_bytes), bytes)
            }
        };
        let target = self
            .readback
            .begin_write(&self.objects, ring, slot, bytes)
            .map_err(|error| match error {
                GpuError::StaleHandle { .. } => (SkipReason::StaleHandle, error),
                _ => faulty_command(error),
            })?;
        *head = ReferenceReadback::chain(&target, ring.rank(), slot, *head);
        let (native, place, offset, extent, format, row_bytes) = source;
        let mut sink = Recorded(out);
        sink.word(header(Opcode::ReadBack, length));
        sink.word(ring.rank());
        sink.word(ring.generation());
        sink.word(slot);
        sink.word(kind.word());
        match kind {
            ReadKind::Buffer => sink.span(native, offset, bytes),
            ReadKind::Texture => {
                sink.place(native, place);
                for axis in extent {
                    sink.word(axis);
                }
                // The words of the tape, the format included: the execution steps by them.
                sink.word(format);
                sink.wide(row_bytes);
            }
        }
        Ok(())
    }

    /// Executes a read back: its source copied into its case, under the lock of the case,
    /// taken after the one of the source.
    fn execute_read_back(&self, mut words: CommandWords<'_>) -> Option<()> {
        let rank = words.word();
        let _generation = words.word();
        let slot = words.word();
        let ring = self.readback.ring(rank)?;
        match ReadKind::from_word(words.word())? {
            ReadKind::Buffer => {
                let (from, offset, bytes) = words.range()?;
                self.copy_out(from, &ring, slot, |_| core::iter::once((offset, 0, bytes)))
            }
            ReadKind::Texture => {
                let place = read_place(&mut words)?;
                let [width, height] = [words.word(), words.word()];
                // The format, compared at the encoding: the texel follows the shape.
                let _format = words.word();
                let row_bytes = words.wide();
                self.copy_out(place.texture, &ring, slot, |shape| {
                    let row = u64::from(width) * shape.texel();
                    let cases = (0..).map(move |at: u64| at * row_bytes);
                    shape
                        .rows_from(place.place, height)
                        .zip(cases)
                        .map(move |(source, at)| (source, at, row))
                })
            }
        }
    }

    /// Copies the rows `rows` gives from the shape of `from`, each (source offset, case
    /// offset, bytes), into the case `slot` of `ring`; the shape is read under the lock of the
    /// content of `from`, and the upload ring is named again under the lock of its bytes.
    fn copy_out<I>(
        &self,
        from: HandleWord,
        ring: &ReadRing,
        slot: u32,
        rows: impl Fn(&Shape) -> I,
    ) -> Option<()>
    where
        I: Iterator<Item = (u64, u64, u64)> + Clone,
    {
        let copy = |rows: I, source: &[u8], case: &mut [u8], base: u64| {
            for (at_source, at, bytes) in rows {
                let source = source.get(byte_span(at_source.checked_sub(base)?, bytes)?)?;
                case.get_mut(byte_span(at, bytes)?)?.copy_from_slice(source);
            }
            Some(())
        };
        if from.kind == HandleKind::Upload {
            let rows = rows(&self.live(from)?);
            let (first, end) = source_bounds(rows.clone())?;
            let mut done = None;
            let read = self.ring.read(first, end - first, &mut |source| {
                // The ring named again under the lock of its bytes.
                if self.live(from).is_some() {
                    done = ring.write(slot, |case| copy(rows.clone(), source, case, first));
                }
            });
            return read.ok().and(done);
        }
        let (mut content, shape) = self.locked(from)?;
        let source = content.of(from.generation, shape.bytes);
        ring.write(slot, |case| copy(rows(&shape), source, case, 0))
    }

    /// The content of the object `word` names, locked, and its shape read under that lock.
    fn locked(&self, word: HandleWord) -> Option<(MutexGuard<'_, Content>, Shape)> {
        let content = self.execution.content(word.index)?;
        Some((content, self.live(word)?))
    }

    /// Checks the kept entry `slot` of a submission on `queue` before anything executes: a
    /// live form of this device, for this queue.
    fn check_kept_entry(&self, queue: NativeQueue, slot: NativeSlot) -> Result<(), GpuError> {
        let execution = &self.execution;
        if slot.device() != execution.device {
            return Err(GpuError::WrongDevice {
                object: "kept form",
            });
        }
        let stale = GpuError::StaleHandle {
            object: "kept form",
        };
        let form = execution.kept_form(slot).ok_or(stale)?;
        if form.generation != slot.generation() || form.state != KeptState::Live {
            return Err(stale);
        }
        if form.queue != queue {
            return Err(GpuError::UsageMismatch {
                what: "a kept form of another queue",
            });
        }
        Ok(())
    }

    /// Executes the words of the kept form `slot` and notes `value` on its case, the value of
    /// its last resubmission.
    fn run_kept(&self, slot: NativeSlot, queue: NativeQueue, value: u64) {
        let Some(mut form) = self.execution.kept_form(slot) else {
            return;
        };
        if form.generation != slot.generation() {
            return;
        }
        self.execute(&form.words.words, (queue, value));
        form.last = value;
    }

    /// Runs `present` at its submission: the bytes of its output, under the lock of their
    /// content, copied into its image; an output released since leaves the image as it was.
    fn run_present(&self, present: &CasePresent) {
        let output = present.output();
        let Some(mut content) = self.execution.content(output.rank()) else {
            present.run(&[]);
            return;
        };
        match self.execution.shape(output.rank(), output.generation()) {
            Some(shape) => present.run(content.of(output.generation(), shape.bytes)),
            None => present.run(&[]),
        }
    }

    /// Executes the words of one batch, in order, in `submission`: its native queue and the value
    /// it signals.
    fn execute(&self, words: &[AtomicU32], submission: (NativeQueue, u64)) {
        let mut at = 0;
        while let Some(head) = words.get(at) {
            // Relaxed: the words were written under the lock of their case, held here.
            let Some((opcode, length)) = read_header(head.load(Ordering::Relaxed)) else {
                return;
            };
            let start = at + 1;
            at = start + widen(length);
            let command = CommandWords::new(words.get(start..at).unwrap_or(&[]));
            if self.execute_command(opcode, command, submission).is_none() {
                self.execution
                    .skipped_at_submit
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// The shape of a native handle still live, at the execution.
    fn live(&self, word: HandleWord) -> Option<Shape> {
        self.execution.shape(word.index, word.generation)
    }

    /// Executes one command of a submission: its native queue and the value it signals;
    /// `None` when an object it names was released since its encoding.
    fn execute_command(
        &self,
        opcode: Opcode,
        mut words: CommandWords<'_>,
        (queue, value): (NativeQueue, u64),
    ) -> Option<()> {
        match opcode {
            Opcode::CopyBuffer => {
                let (from, offset, bytes) = words.range()?;
                let to = words.handle()?;
                let to_offset = words.wide();
                self.copy_rows(from, to, |_, _| {
                    core::iter::once((offset, to_offset, bytes))
                })
            }
            Opcode::FillBuffer => {
                let (to, offset, bytes) = words.range()?;
                let value = words.word().to_le_bytes();
                let (mut content, shape) = self.locked(to)?;
                let target = content.of(to.generation, shape.bytes);
                for word in target
                    .get_mut(byte_span(offset, bytes)?)?
                    .chunks_exact_mut(value.len())
                {
                    word.copy_from_slice(&value);
                }
                Some(())
            }
            Opcode::CopyTexture => {
                let (copy, [width, height]) = read_texel_copy(&mut words)?;
                let texel_rows =
                    move |shape: &Shape, place: Place| shape.rows_from(place.place, height);
                let buffer_rows = move |rows: Rows| {
                    (0..u64::from(height))
                        .map(move |row| rows.offset + row * u64::from(rows.row_bytes))
                };
                // The rows of texels follow the shapes read under the locks of the contents.
                match copy {
                    TexelCopy::BufferToTexture(from, to) => {
                        self.copy_rows(from.buffer, to.texture, |_, shape| {
                            let row = u64::from(width) * shape.texel();
                            let rows = buffer_rows(from).zip(texel_rows(shape, to));
                            rows.map(move |(s, d)| (s, d, row))
                        })
                    }
                    TexelCopy::TextureToBuffer(from, to) => {
                        self.copy_rows(from.texture, to.buffer, |shape, _| {
                            let row = u64::from(width) * shape.texel();
                            let rows = texel_rows(shape, from).zip(buffer_rows(to));
                            rows.map(move |(s, d)| (s, d, row))
                        })
                    }
                    TexelCopy::TextureToTexture(from, to) => {
                        self.copy_rows(from.texture, to.texture, |shape, target| {
                            let row = u64::from(width) * shape.texel();
                            let rows = texel_rows(shape, from).zip(texel_rows(target, to));
                            rows.map(move |(s, d)| (s, d, row))
                        })
                    }
                }
            }
            Opcode::BeginRender => {
                let counts = words.word();
                let _flags = words.word();
                // Every attachment still live before any is cleared: a pass skipped whole,
                // never half cleared.
                let attachments = RenderCounts::from_word(counts).attachments();
                let mut checked = words;
                for _ in 0..attachments {
                    let ((target, _), ..) = checked.attachment()?;
                    self.live(target)?;
                }
                for _ in 0..attachments {
                    let ((target, [mip, layer, _, _]), load, _) = words.attachment()?;
                    if let LoadAction::Clear(colour) = load {
                        self.clear(target, mip, layer, colour)?;
                    }
                }
                Some(())
            }
            Opcode::DrawIndirect | Opcode::DrawMeshIndirect => {
                let (args, ..) = words.range()?;
                let (count, offset, _) = words.range()?;
                let max_count = words.word();
                self.live(args)?;
                let (mut content, shape) = self.locked(count)?;
                let start = usize::try_from(offset).ok()?;
                let mut written = [0_u8; size_of::<u32>()];
                let end = start + written.len();
                written.copy_from_slice(content.of(count.generation, shape.bytes).get(start..end)?);
                // The count the card wrote, never past the most the batch reads.
                let draws = u32::from_le_bytes(written).min(max_count);
                self.execution
                    .indirect_draws
                    .fetch_add(u64::from(draws), Ordering::Relaxed);
                Some(())
            }
            Opcode::DrawOneIndirect => {
                let (args, offset, _) = words.range()?;
                let (mut content, shape) = self.locked(args)?;
                let start = usize::try_from(offset).ok()?;
                let end = start.checked_add(size_of::<DrawArgs>())?;
                let written = content.of(args.generation, shape.bytes).get(start..end)?;
                let (read, _) = written.as_chunks::<{ size_of::<u32>() }>();
                // The vertices and the instances the card wrote: a draw of none draws nothing.
                let [vertices, instances, ..] = read else {
                    return None;
                };
                let (vertices, instances) = (
                    u32::from_le_bytes(*vertices),
                    u32::from_le_bytes(*instances),
                );
                if vertices != 0 && instances != 0 {
                    self.execution
                        .indirect_draws
                        .fetch_add(1, Ordering::Relaxed);
                }
                Some(())
            }
            Opcode::ReadBack => self.execute_read_back(words),
            Opcode::BeginTiming => {
                let label = TimingLabel::from_word(words.word())?;
                self.timing.write(queue, value, TimestampMark::Begin(label));
                Some(())
            }
            Opcode::EndTiming => {
                self.timing.write(queue, value, TimestampMark::End);
                Some(())
            }
            _ => Some(()),
        }
    }

    /// Clears the level `mip` of the layer `layer` of `target` to `colour`.
    fn clear(
        &self,
        target: HandleWord,
        mip: u32,
        layer: u32,
        colour: [f32; CHANNELS],
    ) -> Option<()> {
        let (mut content, shape) = self.locked(target)?;
        let (width, height) = shape.level(mip);
        let (texel, used) = clear_texel(shape.format, colour);
        let start = usize::try_from(shape.texel_at(mip, layer, 0, 0)).ok()?;
        let bytes = usize::try_from(u64::from(width) * u64::from(height) * shape.texel()).ok()?;
        let level = content
            .of(target.generation, shape.bytes)
            .get_mut(start..start + bytes)?;
        for cell in level.chunks_exact_mut(used) {
            cell.copy_from_slice(texel.get(..used)?);
        }
        Some(())
    }

    /// Copies the rows `rows` gives from the shapes of `from` and `to`, each (source offset,
    /// target offset, bytes), from `from` into `to`. The shapes are read under the locks of the
    /// contents, two contents locked by their rank, the lower first; the upload ring is read
    /// under its own lock and named again there.
    fn copy_rows<I>(
        &self,
        from: HandleWord,
        to: HandleWord,
        rows: impl Fn(&Shape, &Shape) -> I,
    ) -> Option<()>
    where
        I: Iterator<Item = (u64, u64, u64)> + Clone,
    {
        let execution = &self.execution;
        if from.kind == HandleKind::Upload {
            let (mut content, to_shape) = self.locked(to)?;
            let rows = rows(&self.live(from)?, &to_shape);
            let (first, end) = source_bounds(rows.clone())?;
            let target = content.of(to.generation, to_shape.bytes);
            let mut done = Some(());
            let read = self.ring.read(first, end - first, &mut |ring| {
                // The ring named again under the lock of its bytes.
                if self.live(from).is_none() {
                    done = None;
                    return;
                }
                for (source, at, bytes) in rows.clone() {
                    let copied = byte_span(source - first, bytes)
                        .and_then(|source| ring.get(source))
                        .zip(byte_span(at, bytes).and_then(|at| target.get_mut(at)))
                        .map(|(source, target)| target.copy_from_slice(source));
                    done = done.and(copied);
                }
            });
            return read.ok().and(done);
        }
        if from.index == to.index {
            let (mut content, to_shape) = self.locked(to)?;
            let rows = rows(&self.live(from)?, &to_shape);
            let bytes = content.of(to.generation, to_shape.bytes);
            for (source, at, len) in rows {
                // Both ends inside the content: a copy past it is skipped, never a panic.
                let source = byte_span(source, len).filter(|from| from.end <= bytes.len())?;
                byte_span(at, len).filter(|at| at.end <= bytes.len())?;
                bytes.copy_within(source, usize::try_from(at).ok()?);
            }
            return Some(());
        }
        let (mut source_content, mut target_content) = if from.index < to.index {
            let source = execution.content(from.index)?;
            (source, execution.content(to.index)?)
        } else {
            let target = execution.content(to.index)?;
            (execution.content(from.index)?, target)
        };
        let (from_shape, to_shape) = (self.live(from)?, self.live(to)?);
        let source = source_content.of(from.generation, from_shape.bytes);
        let target = target_content.of(to.generation, to_shape.bytes);
        for (at_source, at, len) in rows(&from_shape, &to_shape) {
            target
                .get_mut(byte_span(at, len)?)?
                .copy_from_slice(source.get(byte_span(at_source, len)?)?);
        }
        Some(())
    }
}

#[cfg(test)]
impl ReferenceDevice {
    /// The pushed data the case of the kept form `slot` holds now.
    pub(crate) fn kept_pushed(&self, slot: NativeSlot) -> Vec<u8> {
        slot.rank()
            .checked_sub(self.execution.kept_base)
            .and_then(|case| self.execution.kept_case(case))
            .and_then(|held| held.words.pushed.clone())
            .unwrap_or_default()
    }
}

impl SubmitBackend for ReferenceDevice {
    fn encode(
        &self,
        block: &[&CommandTape],
        handles: &HandleTable<'_>,
        part: u32,
        cuts: HeadCuts,
        out: &mut NativeBatch,
    ) -> EncodeReport {
        // Running in order, it has no cut to write: the tests count the marks.
        self.note_head_cuts(out.queue(), cuts);
        let mut report = EncodeReport::default();
        // A background batch opened on the main queue takes a reserve of its reservoir.
        let reserve = out.is_empty() && takes_reserve(out);
        let case = match self.execution.open_case(out, part) {
            Ok(case) => case,
            Err(error) => {
                report.refused = Some(error);
                return report;
            }
        };
        if reserve
            && let Err(error) = self
                .execution
                .book()
                .take(self.objects.completed(REFERENCE_MAIN))
        {
            // Its case given back: nothing opened.
            let _ = self.execution.end(out);
            report.refused = Some(error);
            return report;
        }
        let Some(mut held) = self.execution.case(case) else {
            return report;
        };
        let BatchCase {
            words: out,
            readback,
            declared,
            ..
        } = &mut *held;
        for tape in block {
            self.encode_tape(tape, handles, (out, declared), readback, &mut report);
        }
        report
    }

    fn encode_kept(
        &self,
        tape: &CommandTape,
        handles: &HandleTable<'_>,
        queue: NativeQueue,
    ) -> Result<KeptBatch, GpuError> {
        let execution = &self.execution;
        // A kept form writes no case of reading back: each resubmission would write it again.
        if tape.writes_readback() {
            return Err(GpuError::KeptTapeWritesReadback);
        }
        if widen(queue.0) >= execution.held_tokens.len() {
            return Err(GpuError::OutOfBounds {
                what: "a native queue",
            });
        }
        let case = execution.kept_free.pop().ok_or(GpuError::TableFull {
            table: "kept forms",
            capacity: t3dd_base::saturated_u32(execution.kept.len()),
            setting: crate::GpuKeptSettings::MAX_TAPES_NAME,
        })?;
        let Some(mut held) = execution.kept_case(case) else {
            return Err(GpuError::OutOfBounds {
                what: "a case of a kept form",
            });
        };
        held.words.clear();
        let mut head = CHAIN_END;
        let mut report = EncodeReport::default();
        let KeptCase {
            words, declared, ..
        } = &mut *held;
        self.encode_tape(tape, handles, (words, declared), &mut head, &mut report);
        // A form is faithful to its tape or does not exist: a command skipped refuses it, by
        // the refusal of the first, its case given back.
        if report.skipped.iter().any(|count| *count > 0) {
            held.words.clear();
            drop(held);
            // The queue holds every case of a kept form: none is refused.
            let _ = execution.kept_free.push(case);
            return Err(report.first_skip.unwrap_or(GpuError::UsageMismatch {
                what: "a kept form with a command skipped",
            }));
        }
        held.state = KeptState::Live;
        held.queue = queue;
        held.last = 0;
        let slot = NativeSlot::new(
            execution.kept_base.saturating_add(case),
            held.generation,
            execution.device,
        );
        Ok(KeptBatch::new(slot, queue))
    }

    fn submit(
        &self,
        queue: NativeQueue,
        batches: &mut BatchList,
        waits: &[NativeWait],
    ) -> Result<u64, GpuError> {
        let execution = &self.execution;
        let held = execution
            .held_tokens
            .get(widen(queue.0))
            .ok_or(GpuError::OutOfBounds {
                what: "a native queue",
            })?;
        if held.load(Ordering::SeqCst) {
            return Err(GpuError::QueueBusy);
        }
        #[cfg(test)]
        if execution
            .refused_next
            .get(widen(queue.0))
            .is_some_and(|refused| refused.swap(false, Ordering::SeqCst))
        {
            let _ = self.discard(batches);
            return Err(GpuError::NativeRefused {
                object: "a submission",
            });
        }
        // Every batch and every wait checked before anything executes: a submission is never
        // executed by halves.
        let checked = batches
            .as_slice()
            .iter()
            .try_for_each(|batch| {
                if batch.queue() != queue {
                    return Err(GpuError::UsageMismatch {
                        what: "a batch of another queue",
                    });
                }
                batch.named().map_or(Ok(()), |(case, generation, device)| {
                    execution.check(case, generation, device, queue, batch.kind())
                })
            })
            .and_then(|()| {
                batches
                    .kept()
                    .iter()
                    .try_for_each(|entry| self.check_kept_entry(queue, entry.slot))
            })
            .and_then(|()| {
                waits
                    .iter()
                    .try_for_each(|wait| self.objects.reached(*wait).map(drop))
            });
        if let Err(error) = checked {
            // A batch refused keeps the case it names: another batch may hold it.
            let _ = self.discard(batches);
            return Err(error);
        }
        if let Some(last) = execution.last_waits.get(widen(queue.0)) {
            last.note(waits);
        }
        // The value is noted on the cases of reading back before they pass to written.
        let value = self.simulate_submission(queue);
        // The batches and the kept forms in their order, each form not checked again: a
        // command whose object was released since is skipped and counted, as in a batch.
        let mut entries = batches.kept().iter().peekable();
        for (rank, batch) in batches.as_slice().iter().enumerate() {
            while let Some(entry) = entries.next_if(|entry| widen(entry.before) <= rank) {
                self.run_kept(entry.slot, queue, value);
            }
            if let Some(mut held) = batch.named().and_then(|(case, ..)| execution.case(case)) {
                self.execute(&held.words.words, (queue, value));
                let present = held.present.take();
                drop(held);
                if let Some(present) = present {
                    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
                    {
                        *execution.last_copy.locked() = Some(present.steps());
                    }
                    self.run_present(&present);
                }
            }
        }
        for entry in entries {
            self.run_kept(entry.slot, queue, value);
        }
        for mut batch in batches.drain() {
            if !batch.is_empty() && takes_reserve(&batch) {
                execution.book().submitted(value);
            }
            let Some((case, generation, _)) = batch.take() else {
                continue;
            };
            let head = execution.chain_of(case);
            self.readback.end_chain(head, Some((queue, value)));
            execution.give_back(case, generation);
        }
        let holding = execution
            .held_queues
            .get(widen(queue.0))
            .is_some_and(|held| held.load(Ordering::SeqCst));
        if !holding {
            self.simulate_progress(queue, value);
        }
        Ok(value)
    }

    fn discard(&self, batches: &mut BatchList) -> Result<(), GpuError> {
        let mut refused = None;
        for mut batch in batches.drain() {
            if !batch.is_empty() && takes_reserve(&batch) {
                self.execution.book().thrown_away();
            }
            match self.execution.end(&mut batch) {
                Ok(head) => self.readback.end_chain(head, None),
                Err(error) => {
                    refused.get_or_insert(error);
                }
            }
        }
        refused.map_or(Ok(()), Err)
    }

    fn verify_kept(&self, queue: NativeQueue, kept: &KeptBatch) -> Result<(), KeptStale> {
        let execution = &self.execution;
        let slot = kept.slot();
        if slot.device() != execution.device {
            return Err(KeptStale::WrongDevice);
        }
        // Never pending: the reference makes a form whole in `encode_kept`.
        if widen(queue.0) >= execution.held_tokens.len() {
            return Err(KeptStale::Refused(GpuError::OutOfBounds {
                what: "a native queue",
            }));
        }
        if kept.queue() != queue {
            return Err(KeptStale::Refused(GpuError::UsageMismatch {
                what: "a kept form of another queue",
            }));
        }
        let stale = KeptStale::Refused(GpuError::StaleHandle {
            object: "kept form",
        });
        let form = execution.kept_form(slot).ok_or(stale)?;
        if form.generation != slot.generation() || form.state != KeptState::Live {
            return Err(stale);
        }
        // Each object it names read again: one released or retiring, and it is refused. The
        // reference holds no epoch per batch: the token it opens is nothing.
        let named = form.words.named.as_deref().unwrap_or(&[]);
        if named.iter().all(|word| execution.live_and_unmarked(*word)) {
            Ok(())
        } else {
            Err(KeptStale::Stale)
        }
    }

    fn wait_any(&self, armed: &[NativeWait], timeout: NanoDuration) -> WaitOutcome {
        // Computed once, on the monotonic clock; past what the clock holds, no deadline.
        let deadline = Instant::now().checked_add(Duration::from_nanos(timeout.0));
        let cut = || self.execution.cut.load(Ordering::SeqCst);
        let woken = || self.execution.woken.load(Ordering::SeqCst);
        loop {
            if cut() {
                return WaitOutcome::Cut;
            }
            if self.any_reached(armed) {
                // A wake posed meanwhile is taken with it: what it was for was pushed before
                // it, and the watcher reads it at its next turn.
                self.execution.woken.store(false, Ordering::SeqCst);
                return WaitOutcome::Reached;
            }
            // Taken once: a wake posed before the wait, or during it.
            if self.execution.woken.swap(false, Ordering::SeqCst) {
                return WaitOutcome::Woken;
            }
            let left = match deadline {
                Some(deadline) => match deadline.checked_duration_since(Instant::now()) {
                    Some(left) if !left.is_zero() => Some(left),
                    _ => return WaitOutcome::TimedOut,
                },
                None => None,
            };
            self.execution
                .sleep(left, || cut() || woken() || self.any_reached(armed));
        }
    }

    fn reserve_image_pools(&self, _region: u32, parts: u32) -> Result<u32, GpuError> {
        // The reference has no reserve of its own: it takes what it is asked, and keeps
        // nothing; a test may make it take fewer, or refuse, as a realization does.
        #[cfg(test)]
        self.execution.parts_asked.store(parts, Ordering::SeqCst);
        #[cfg(test)]
        match self.execution.reserved_at_most.load(Ordering::SeqCst) {
            Self::RESERVE_ALL => {}
            Self::RESERVE_REFUSED => {
                return Err(GpuError::PoolExhausted {
                    reservoir: "spare",
                    size: 0,
                });
            }
            most => return Ok(parts.min(most)),
        }
        Ok(parts)
    }

    fn cut_wait(&self) {
        // SeqCst, then the wake and its fence: a wait that put its thread in the box before
        // reads the cut after its own fence, so one of the two sees the other.
        self.execution.cut.store(true, Ordering::SeqCst);
        self.execution.wake();
    }

    fn wake_wait(&self) {
        // The same order as the cut: the flag, then the wake and its fence.
        self.execution.woken.store(true, Ordering::SeqCst);
        self.execution.wake();
    }

    fn create_readback_ring(&self, slots: u32, slot_bytes: u64) -> Result<ReadRingId, GpuError> {
        let step = self
            .capabilities()
            .profile()
            .limits
            .texture_to_buffer_align_bytes;
        self.readback
            .create(&self.objects, slots, slot_bytes, u64::from(step))
    }

    fn release_readback_ring(&self, ring: ReadRingId) -> Result<(), GpuError> {
        self.readback.release(&self.objects, ring)
    }

    fn read_slot(
        &self,
        ring: ReadRingId,
        slot: u32,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<SlotRead, GpuError> {
        self.readback.read(&self.objects, ring, slot, read)
    }

    fn abandon_slot(&self, ring: ReadRingId, slot: u32) -> Result<(), GpuError> {
        self.readback.abandon(ring, slot)
    }

    fn ring_ready(&self, ring: ReadRingId) -> bool {
        // Its objects are ready at their creation: a live ring is.
        self.readback.is_live(ring)
    }

    fn count_background_reserves(&self, queue: NativeQueue) -> ReserveCount {
        // Only its main queue has a background reservoir: its places less the reserves held.
        // Its places are its whole capacity from the start (`gpu.pools.background` ×
        // `gpu.pools.max_growth_factor`, and the reserves of the surfaces), where Metal counts
        // its starting size and the growths made; either way, `free == places` says every
        // reserve came back.
        if queue != REFERENCE_MAIN {
            return ReserveCount { free: 0, places: 0 };
        }
        let book = self.execution.book();
        ReserveCount {
            free: book.free(),
            places: book.capacity,
        }
    }
}

#[cfg(test)]
mod tests;
