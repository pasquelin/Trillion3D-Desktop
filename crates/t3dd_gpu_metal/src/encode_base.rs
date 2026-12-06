//! The encoding of the first set of commands, the submission and the rings of reading back
//! (`docs/design/gpu.md` §3.9, §3.10, §3.11, §3.13; F13, F15, F16, F18): copies, clears and cuts
//! into a native batch opened in a pool of the boundary, then submitted on its queue.
//!
//! A batch open lives in a case of its own, a queue of one place taken and given back by
//! possession (the batch of the boundary is not `Sync`): the encoding of a block takes it, writes
//! into it and puts it back; the submission takes it out for good. Nothing here waits, locks or
//! allocates once the device is open.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use crossbeam_queue::ArrayQueue;
use t3dd_gpu::{
    BatchKind, BatchList, BufferUsage, CHANNELS, CommandTape, CopyKind, EXTENT_AXES, EncodeReport,
    GpuError, HandleTable, HandleWord, HeadCuts, KeptBatch, KeptStale, LoadAction, MemoryKind,
    NativeBatch, NativeQueue, NativeWait, Opcode, PLACE_FIELDS, PassKinds, ReadKind, ReadRingId,
    ReserveCount, Resolved, SkipReason, SlotRead, StageMask, SubmitBackend, SyncCut, Technique,
    TextureFormat, TextureUsage, WaitOutcome, read_cuts,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, blocked, refusal};
use crate::table::{BufferShape, Found, Native, widen};

/// Where the parts of a batch come from, and go back to once it is spent.
#[derive(Debug)]
enum BatchPool {
    /// A pool of the background reservoir, held by the batch until it is spent.
    Background(bridge::BackgroundPool),
    /// The reserve of a case of image, at `(queue, region, part)`, which stays in its case: taken
    /// out by its guard for the opening, the end and the giving back of the batch.
    Image {
        queue: usize,
        region: usize,
        part: usize,
    },
}

/// A batch open, in its case.
#[derive(Debug)]
struct OpenBatch {
    /// The pool its parts come from.
    pool: BatchPool,
    /// The batch of the boundary.
    batch: bridge::NativeBatch,
    /// The queue of the layer it is for.
    queue: NativeQueue,
}

/// A texture a handle names, as the table holds it.
#[derive(Debug, Clone, Copy)]
struct NamedTexture {
    slot: bridge::NativeSlot,
    extent: [u32; EXTENT_AXES],
    format: TextureFormat,
    usage: TextureUsage,
    kind: MemoryKind,
}

/// A case of a batch open.
#[derive(Debug)]
struct BatchCase {
    /// The generation the layer's batch names; it moves on when the batch ends.
    generation: AtomicU32,
    /// The batch, absent while an encoding or the submission holds it.
    open: ArrayQueue<OpenBatch>,
}

/// What a submission on one queue reuses, reserved at the opening.
#[derive(Debug)]
struct Scratch {
    batches: Vec<bridge::NativeBatch>,
    pools: Vec<BatchPool>,
    spent: Vec<bridge::SpentBatch>,
    waits: Vec<bridge::NativeWait>,
    cases: Vec<u32>,
}

/// The cases of the batches of a device and the scratch of the submission of each queue.
#[derive(Debug)]
pub(crate) struct Batches {
    device: u32,
    cases: Box<[BatchCase]>,
    free: ArrayQueue<u32>,
    scratch: Box<[ArrayQueue<Scratch>]>,
    /// The cuts a tape begins with the realization wrote, for the tests.
    #[cfg(test)]
    pub(crate) head_cuts: core::sync::atomic::AtomicU64,
}

impl Batches {
    /// The cases of a device tagged `device` with `queues` native queues, each with at most
    /// `per_queue` pools alive (`gpu.pools.max_per_queue`): as many batches open. Off the image.
    pub(crate) fn new(device: u32, queues: u32, per_queue: NonZeroU32) -> Self {
        let count = queues.saturating_mul(per_queue.get()).max(1);
        let per_queue = widen(per_queue.get());
        let free = ArrayQueue::new(widen(count));
        for case in 0..count {
            // The queue holds every case: none is refused.
            let _ = free.push(case);
        }
        let waits = widen(queues);
        Self {
            device,
            cases: (0..count)
                .map(|_| BatchCase {
                    generation: AtomicU32::new(1),
                    open: ArrayQueue::new(1),
                })
                .collect(),
            free,
            scratch: (0..queues)
                .map(|_| {
                    let cell = ArrayQueue::new(1);
                    let _ = cell.push(Scratch {
                        batches: Vec::with_capacity(per_queue),
                        pools: Vec::with_capacity(per_queue),
                        spent: Vec::with_capacity(per_queue),
                        waits: Vec::with_capacity(waits),
                        cases: Vec::with_capacity(per_queue),
                    });
                    cell
                })
                .collect(),
            #[cfg(test)]
            head_cuts: core::sync::atomic::AtomicU64::new(0),
        }
    }

    /// The case `case` of generation `generation`, of this device.
    fn case(&self, case: u32, generation: NonZeroU32, device: u32) -> Result<&BatchCase, GpuError> {
        if device != self.device {
            return Err(GpuError::WrongDevice { object: "a batch" });
        }
        let held = self
            .cases
            .get(widen(case))
            .ok_or(GpuError::StaleHandle { object: "a batch" })?;
        if held.generation.load(Ordering::Acquire) != generation.get() {
            return Err(GpuError::StaleHandle { object: "a batch" });
        }
        Ok(held)
    }

    /// A free case, taken; every case taken is a refusal of a full table.
    fn take_free(&self) -> Result<u32, GpuError> {
        self.free.pop().ok_or(GpuError::TableFull {
            table: "batches open",
            capacity: u32::try_from(self.cases.len()).unwrap_or(u32::MAX),
            setting: "gpu.pools.max_per_queue",
        })
    }

    /// Ends the case `case`: its generation moves on and it is free again.
    fn end(&self, case: u32) {
        if let Some(held) = self.cases.get(widen(case)) {
            held.generation.fetch_add(1, Ordering::Release);
            // The queue holds every case: none is refused.
            let _ = self.free.push(case);
        }
    }

    /// Runs `act` on the batch of the boundary `out` names, taken out of its case for the call
    /// and put back after: what a presentation writes into the batch of its submission (§3.20).
    /// One check of the case and a pop and a push of a queue of one place; no allocation.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` for an empty batch, or one an encoding holds; the refusals of
    /// [`Batches::case`].
    pub(crate) fn with_open<R>(
        &self,
        out: &NativeBatch,
        act: impl FnOnce(&mut bridge::NativeBatch) -> R,
    ) -> Result<R, GpuError> {
        let (case, generation, device) = out.named().ok_or(GpuError::UsageMismatch {
            what: "a presentation into an empty batch",
        })?;
        let held = self.case(case, generation, device)?;
        let mut open = held.open.pop().ok_or(GpuError::UsageMismatch {
            what: "a batch encoded by two threads at once",
        })?;
        let acted = act(&mut open.batch);
        // Its case is empty: the push never fails.
        let _ = held.open.push(open);
        Ok(acted)
    }

    /// The generation of the case `case`, never zero.
    fn generation(&self, case: u32) -> NonZeroU32 {
        self.cases
            .get(widen(case))
            .and_then(|held| NonZeroU32::new(held.generation.load(Ordering::Acquire)))
            .unwrap_or(NonZeroU32::MIN)
    }
}

/// A ring of readback slots made for the layer: the ring of the boundary, and one mark per slot.
#[derive(Debug)]
struct HeldRing {
    /// The ring of the boundary.
    native: bridge::ReadRingId,
    /// The bytes of each slot, as the layer asked them.
    slot_bytes: u64,
    /// For each slot, set when this realization took the command that writes it, encoded or
    /// skipped, and taken off when the slot is read, given up, or said never written: a slot
    /// the boundary holds free while its mark is set was never written, its command skipped at
    /// the encoding or its batch thrown away. The boundary does not know either (`docs/design/
    /// gpu.md` amendment 20 line 15 (a)).
    asked: Box<[AtomicBool]>,
}

impl HeldRing {
    /// Sets the mark of `slot`. `Release`: a reader that takes it sees the slot asked.
    fn ask(&self, slot: u32) {
        if let Some(mark) = self.asked.get(widen(slot)) {
            mark.store(true, Ordering::Release);
        }
    }

    /// Takes the mark of `slot` off: whether it was set, so given once.
    fn take_mark(&self, slot: u32) -> bool {
        self.asked
            .get(widen(slot))
            .is_some_and(|mark| mark.swap(false, Ordering::AcqRel))
    }
}

/// A ring of readback slots, as the layer names it.
#[derive(Debug)]
struct RingCell {
    generation: AtomicU32,
    ring: ArcSwapOption<HeldRing>,
}

/// A ring read for one call.
type RingRead = arc_swap::Guard<Option<Arc<HeldRing>>>;

/// The refusal of a ring let go, or never made.
const STALE_RING: GpuError = GpuError::StaleHandle { object: "a ring" };

/// The ring a read holds.
fn held(read: &RingRead) -> Result<&HeldRing, GpuError> {
    read.as_deref().ok_or(STALE_RING)
}

/// The rings of readback slots the layer made, and the buffers of those it let go, which the
/// service point gives back once their epoch is reached: the rank of such a ring is free again
/// only then, so that its places hold every ring let go and not given back yet.
#[derive(Debug)]
pub(crate) struct ReadRings {
    cells: Box<[RingCell]>,
    free: ArrayQueue<u32>,
    /// The rank and the buffer of each ring let go whose buffer is not given back yet.
    pending: ArrayQueue<(u32, bridge::NativeSlot)>,
}

impl ReadRings {
    /// `max` rings at most (`gpu.readback.max_rings`). Off the image.
    pub(crate) fn new(max: NonZeroU32) -> Self {
        let count = widen(max.get());
        let free = ArrayQueue::new(count);
        for rank in 0..max.get() {
            let _ = free.push(rank);
        }
        Self {
            cells: (0..count)
                .map(|_| RingCell {
                    generation: AtomicU32::new(1),
                    ring: ArcSwapOption::empty(),
                })
                .collect(),
            free,
            pending: ArrayQueue::new(count),
        }
    }

    /// The ring the layer names `ring`, read between two comparisons of the generation of its
    /// rank: a rank let go and taken again meanwhile is never read as `ring`.
    fn find(&self, ring: ReadRingId) -> Result<RingRead, GpuError> {
        let cell = self.cells.get(widen(ring.rank())).ok_or(STALE_RING)?;
        if cell.generation.load(Ordering::Acquire) != ring.generation() {
            return Err(STALE_RING);
        }
        // A rank let go holds `None`, which `held` refuses.
        let read = cell.ring.load();
        if cell.generation.load(Ordering::Acquire) != ring.generation() {
            return Err(STALE_RING);
        }
        Ok(read)
    }

    /// The rings let go whose buffer is not given back yet.
    #[cfg(test)]
    pub(crate) fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Holds `buffer` back as the one of a ring let go, on a rank taken from the free ones:
    /// whether a rank was free.
    #[cfg(test)]
    pub(crate) fn hold_back(&self, buffer: bridge::NativeSlot) -> bool {
        self.free
            .pop()
            .is_some_and(|rank| self.pending.push((rank, buffer)).is_ok())
    }

    /// Gives back the buffers of the rings let go whose epoch is reached, and their ranks, at the
    /// service point.
    pub(crate) fn release_pending(
        &self,
        device: &bridge::BridgeDevice,
        service: &mut bridge::ServicePoint,
    ) {
        for _ in 0..self.pending.len() {
            let Some((rank, slot)) = self.pending.pop() else {
                return;
            };
            match service.release(device, slot) {
                // Given back now, or already (stale): the rank is free again. The free ranks and
                // the pending ones are never more than the places.
                Ok(()) | Err(bridge::ReleaseRefusal::Refused(bridge::BridgeError::StaleHandle)) => {
                    let _ = self.free.push(rank);
                }
                // Any other refusal leaves the buffer to the boundary, and its rank taken until
                // the boundary gives it back. Taken from this queue just now: its place is free.
                Err(bridge::ReleaseRefusal::NotYet(_) | bridge::ReleaseRefusal::Refused(_)) => {
                    let _ = self.pending.push((rank, slot));
                }
            }
        }
    }
}

/// The skip of a command for a refusal of the boundary.
fn skip(error: bridge::BridgeError) -> (SkipReason, GpuError) {
    let reason = match error {
        bridge::BridgeError::StaleHandle => SkipReason::StaleHandle,
        bridge::BridgeError::NotLive => SkipReason::UseAfterDestroy,
        bridge::BridgeError::NotResidentYet => SkipReason::NotResidentYet,
        bridge::BridgeError::PathBlocked => SkipReason::PathBlocked,
        _ => SkipReason::Faulty,
    };
    (reason, refusal(error))
}

/// A copy of rows of a buffer of `source` uses into `target`, refused unless the buffer may be
/// read by a copy and the texture written by one, and the texture is outside the memory of
/// uploads, which the boundary does not copy rows into. A texture of depth passes: its copy is a
/// path blocked, said once every fault is checked (`docs/design/gpu.md` amendment 21 line 6).
fn copy_uses(source: BufferUsage, target: NamedTexture) -> Result<(), Skip> {
    if !source.contains(BufferUsage::COPY_SOURCE) {
        return Err(misuse(NO_COPY_SOURCE));
    }
    copy_into(target)
}

/// A copy into `target`, refused unless a copy may write it and it is outside the memory of
/// uploads, which the boundary does not copy into.
fn copy_into(target: NamedTexture) -> Result<(), Skip> {
    if !target.usage.contains(TextureUsage::COPY_DESTINATION) {
        return Err(misuse(NO_COPY_DESTINATION));
    }
    if target.kind == MemoryKind::Upload {
        return Err(misuse("a copy into a texture in upload memory"));
    }
    Ok(())
}

/// The fault of a command whose resource lacks a use, or a memory, it needs.
const fn misuse(what: &'static str) -> Skip {
    (SkipReason::Faulty, GpuError::UsageMismatch { what })
}

/// What a copy from a resource without the use of a copy source is refused for.
const NO_COPY_SOURCE: &str = "a copy from a resource without copy_source";

/// What a copy into a resource without the use of a copy destination is refused for.
const NO_COPY_DESTINATION: &str = "a copy into a resource without copy_destination";

/// Whether a region at `place`, of `extent`, lies inside a texture of `whole`, on its one level
/// and its one layer.
fn region_inside(
    place: [u32; PLACE_FIELDS],
    extent: [u32; EXTENT_AXES],
    whole: [u32; EXTENT_AXES],
) -> bool {
    let [level, layer, x, y] = place;
    let fits = |start: u32, axis: usize| {
        u64::from(start) + u64::from(extent[axis]) <= u64::from(whole[axis])
    };
    level == 0 && layer == 0 && fits(x, 0) && fits(y, 1)
}

/// The bytes `rows` rows `row_bytes` apart take, the last one `row` long and tight; past the
/// widest number, the widest number, which no range holds.
fn rows_span(rows: u32, row_bytes: u64, row: u64) -> u64 {
    u64::from(rows.saturating_sub(1))
        .saturating_mul(row_bytes)
        .saturating_add(row)
}

/// The skip of a command the boundary does not encode yet.
const fn later(capability: &'static str) -> (SkipReason, GpuError) {
    (SkipReason::PathBlocked, blocked(capability))
}

/// The skip of a copy of rows into a texture of depth, which the boundary does not carry before
/// its states of depth (`docs/design/gpu.md` amendment 22 line 6).
fn depth_copy_blocked() -> Skip {
    later(Technique::DepthTextureCopy.name())
}

/// The skip of a copy out of a texture of depth, into a buffer, a slot or another texture: the
/// same wait for the states of depth of the boundary.
fn depth_read_blocked() -> Skip {
    later(Technique::DepthTextureRead.name())
}

/// The fault of an offset of rows off the step of a copy from a texture to a buffer.
const OFF_THE_STEP_FROM_TEXTURE: Skip = (
    SkipReason::Faulty,
    GpuError::OutOfBounds {
        what: "an offset of rows off the step of a copy from a texture",
    },
);

/// The fault of an offset of rows off the step of a copy from a buffer to a texture.
const OFF_THE_STEP_TO_TEXTURE: Skip = (
    SkipReason::Faulty,
    GpuError::OutOfBounds {
        what: "an offset of rows off the step of a copy to a texture",
    },
);

/// The fault of a step of rows off the step of the rows of a copy between a buffer and a texture.
const OFF_THE_PITCH: Skip = (
    SkipReason::Faulty,
    GpuError::OutOfBounds {
        what: "a step of rows off the pitch of a copy",
    },
);

/// The fault of a copy whose source and destination share a texel of one texture.
const OVERLAPPING: Skip = (
    SkipReason::Faulty,
    GpuError::OutOfBounds {
        what: "a copy within one resource whose source and destination overlap",
    },
);

/// Whether a region of `extent` holds no texel: a copy of it passes its checks and writes
/// nothing, as an empty fill does, never handed to the boundary, which refuses an empty region.
fn holds_no_texel(extent: [u32; EXTENT_AXES]) -> bool {
    extent.contains(&0)
}

/// Whether `extent` texels from `from` and from `to`, two places of one texture, share a texel.
fn overlap(from: [u32; PLACE_FIELDS], to: [u32; PLACE_FIELDS], extent: [u32; EXTENT_AXES]) -> bool {
    let [from_level, from_layer, from_x, from_y] = from.map(u64::from);
    let [to_level, to_layer, to_x, to_y] = to.map(u64::from);
    let [width, height] = extent.map(u64::from);
    from_level == to_level
        && from_layer == to_layer
        && from_x < to_x + width
        && to_x < from_x + width
        && from_y < to_y + height
        && to_y < from_y + height
}

/// The origin of a place on its one level and its one layer.
const fn origin(place: [u32; PLACE_FIELDS]) -> [u32; EXTENT_AXES] {
    [place[2], place[3]]
}

/// Why a command is skipped.
type Skip = (SkipReason, GpuError);

/// Counts a command skipped in `report`, by its reason; the first fault is kept.
fn count_skip(report: &mut EncodeReport, (reason, error): Skip) {
    if let Some(count) = report.skipped.get_mut(reason as usize) {
        *count += 1;
    }
    report.first_skip.get_or_insert(error);
}

/// Fixed (standard): a fill of Metal starts and ends on a word of four bytes (macOS; `docs/
/// design/gpu.md` amendment 10 line 206), as the reference asks of every fill.
const FILL_ALIGN: u64 = 4;

/// The skip of a command whose words do not hold its format.
const OUTSIDE: Skip = (
    SkipReason::Faulty,
    GpuError::OutOfBounds {
        what: "a command outside its format",
    },
);

/// The stages of the layer a render pass of the boundary covers.
const RENDER_STAGES: u32 = StageMask::INDIRECT.0
    | StageMask::VERTEX.0
    | StageMask::FRAGMENT.0
    | StageMask::COLOR_OUTPUT.0
    | StageMask::DEPTH.0;

/// Fixed (structure): every stage of the passes the boundary encodes, both sides of a head cut.
const EVERY_STAGE: bridge::PassStages = bridge::PassStages::COPY.with(bridge::PassStages::RENDER);

/// The stages of the boundary the passes of the sorts `kinds` of the layer run; compute and
/// builds are of a later lot.
fn kinds_stages(kinds: PassKinds) -> bridge::PassStages {
    let mut stages = bridge::PassStages::default();
    if kinds.contains(PassKinds::COPY) {
        stages = stages.with(bridge::PassStages::COPY);
    }
    if kinds.contains(PassKinds::RENDER) {
        stages = stages.with(bridge::PassStages::RENDER);
    }
    stages
}

/// The stages of the boundary a mask of the layer names; compute and builds are of a later lot.
pub(crate) fn pass_stages(mask: StageMask) -> bridge::PassStages {
    let mut stages = bridge::PassStages::default();
    if mask.0 & StageMask::COPY.0 != 0 {
        stages = stages.with(bridge::PassStages::COPY);
    }
    if mask.0 & RENDER_STAGES != 0 {
        stages = stages.with(bridge::PassStages::RENDER);
    }
    stages
}

impl MetalDevice {
    /// The object a handle word names, live.
    fn named(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
    ) -> Result<arc_swap::Guard<Option<Arc<Native>>>, Skip> {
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
        match self.objects().find(slot) {
            Found::Live(held) => Ok(held),
            Found::OtherDevice => Err((
                SkipReason::Faulty,
                GpuError::WrongDevice { object: "resource" },
            )),
            Found::Stale => Err((
                SkipReason::StaleHandle,
                GpuError::StaleHandle { object: "resource" },
            )),
        }
    }

    /// The buffer a handle word names: its slot, its bytes and its uses.
    fn buffer(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
    ) -> Result<(bridge::NativeSlot, BufferShape), Skip> {
        match self.named(handles, word)?.as_deref() {
            Some(Native::Buffer { slot, shape }) => Ok((*slot, *shape)),
            Some(Native::Ring { ring, shape }) => Ok((ring.ring.slot(), *shape)),
            _ => Err(misuse("a buffer named by a handle of another sort")),
        }
    }

    /// The texture a handle word names: its slot, its extent, its format and its uses.
    fn texture(&self, handles: &HandleTable<'_>, word: HandleWord) -> Result<NamedTexture, Skip> {
        match self.named(handles, word)?.as_deref() {
            Some(Native::Texture {
                slot,
                extent,
                format,
                usage,
                kind,
            }) => Ok(NamedTexture {
                slot: *slot,
                extent: *extent,
                format: *format,
                usage: *usage,
                kind: *kind,
            }),
            _ => Err(misuse("a texture named by a handle of another sort")),
        }
    }

    /// The colour attachments of a render pass, `colours` of them in `words`, each resolved
    /// and checked, by everything a clear of the boundary refuses, before any is cleared, its
    /// residency included: a pass refused leaves nothing in the batch. A pass past the colour
    /// targets of Metal is a fault before any clear (P40; `docs/design/gpu.md` amendment 21 line
    /// 4). The clears resolved, each slot and its colour, are kept in `clears`, on the stack: the
    /// clears read it, never the table again.
    fn attachments(
        &self,
        handles: &HandleTable<'_>,
        mut words: t3dd_gpu::CommandWords<'_>,
        colours: u32,
        clears: &mut [Option<(bridge::NativeSlot, [f32; CHANNELS])>;
                 bridge::APPLE_COLOR_TARGETS_PER_PASS],
    ) -> Result<(), Skip> {
        let count = widen(colours);
        if count > bridge::APPLE_COLOR_TARGETS_PER_PASS {
            return Err((
                SkipReason::Faulty,
                GpuError::OutOfBounds {
                    what: "colour attachments past the targets of a pass",
                },
            ));
        }
        for kept in clears.iter_mut().take(count) {
            let ((target, place), load, _) = words.attachment().ok_or(OUTSIDE)?;
            let texture = self.texture(handles, target)?;
            if !texture.usage.contains(TextureUsage::RENDER_TARGET) {
                return Err(misuse("an attachment without render_target"));
            }
            if texture.format == TextureFormat::Depth32Float {
                return Err(misuse("a colour attachment of a depth format"));
            }
            if place != [0; PLACE_FIELDS] {
                return Err(later("attachment_place"));
            }
            // The one refusal of a clear the checks above leave: an allocation of its own named
            // before the service point that makes it resident.
            if !self.bridge().is_ready(texture.slot).map_err(skip)? {
                return Err((SkipReason::NotResidentYet, GpuError::NotResidentYet));
            }
            if let LoadAction::Clear(colour) = load {
                *kept = Some((texture.slot, colour));
            }
        }
        Ok(())
    }

    /// The step of rows of a copy between a buffer and a texture of `texel` bytes, at most a row
    /// of the largest side of a texture of the adapter (P53; `docs/design/gpu.md` amendment 21
    /// line 5): a fault before any path blocked, and before the boundary.
    fn row_step_within_side(&self, row_bytes: u64, texel: u64) -> Result<(), Skip> {
        if row_bytes > texel.saturating_mul(u64::from(self.max_texture_side)) {
            return Err((
                SkipReason::Faulty,
                GpuError::OutOfBounds {
                    what: "a step of rows past a row of the largest side of a texture",
                },
            ));
        }
        Ok(())
    }

    /// Encodes a read back into `batch`: its ring and its slot found, its source checked; the
    /// slot marked asked, encoded or skipped, but for a slot a writer before still holds.
    fn read_back(
        &self,
        handles: &HandleTable<'_>,
        mut words: t3dd_gpu::CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
    ) -> Result<(), Skip> {
        let ring = ReadRingId::new(words.word(), words.word());
        let index = words.word();
        let stale = |error| (SkipReason::StaleHandle, error);
        let read = self.rings.find(ring).map_err(stale)?;
        let ring = held(&read).map_err(stale)?;
        let encoded = self.read_back_into(handles, ring, index, words, batch);
        if !matches!(encoded, Err((_, GpuError::ReadbackInUse))) {
            ring.ask(index);
        }
        encoded
    }

    /// The body of `read_back`, its ring found.
    fn read_back_into(
        &self,
        handles: &HandleTable<'_>,
        ring: &HeldRing,
        index: u32,
        mut words: t3dd_gpu::CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
    ) -> Result<(), Skip> {
        let from = match ReadKind::of(words.word()).ok_or(OUTSIDE)? {
            ReadKind::Buffer => {
                let (buffer, offset, bytes) = words.range().ok_or(OUTSIDE)?;
                bridge::ReadSource::Buffer {
                    buffer: self.buffer(handles, buffer)?.0,
                    offset,
                    bytes,
                }
            }
            ReadKind::Texture => {
                let (texture, place) = words.region().ok_or(OUTSIDE)?;
                let extent = [words.word(), words.word()];
                let declared = TextureFormat::ALL.get(widen(words.word())).copied();
                let row_bytes = words.wide();
                let named = self.texture(handles, texture)?;
                // Every fault before a path blocked, in the order of the reference: the region
                // inside the texture, of its one level and its one layer; the use; the format;
                // the rows on a texel, each as long as a row of the region; the last one whole,
                // inside the slot.
                if !region_inside(place, extent, named.extent) {
                    return Err(OUTSIDE);
                }
                if !named.usage.contains(TextureUsage::COPY_SOURCE) {
                    return Err(misuse("a read from a resource without copy_source"));
                }
                if declared != Some(named.format) {
                    return Err((
                        SkipReason::Faulty,
                        GpuError::InvalidDescription {
                            reason: "a read of another format than its texture's",
                        },
                    ));
                }
                let texel = named.format.texel_bytes();
                let row = u64::from(extent[0]) * texel;
                // The slot holds what the reader receives, a row per step, the last one whole
                // (`docs/design/gpu.md` amendment 22 line 4): a defense, which the recording,
                // refusing first, makes unreachable by a tape recorded.
                let slot_holds = u64::from(extent[1])
                    .checked_mul(row_bytes)
                    .is_some_and(|bytes| bytes <= ring.slot_bytes);
                if row_bytes < row || !row_bytes.is_multiple_of(texel) || !slot_holds {
                    return Err(OUTSIDE);
                }
                self.row_step_within_side(row_bytes, texel)?;
                if named.format == TextureFormat::Depth32Float {
                    return Err(depth_read_blocked());
                }
                bridge::ReadSource::Texture {
                    texture: named.slot,
                    origin: origin(place),
                    extent,
                    bytes_per_row: row_bytes,
                }
            }
        };
        // The case last, as the reference takes it.
        let slot = self
            .bridge()
            .readback_slot_in(ring.native, widen(index))
            .map_err(skip)?;
        batch.read_back(self.bridge(), from, slot).map_err(skip)
    }

    /// The rows of a buffer a copy names, `rows` from `offset` for `bytes`, read `row_bytes`
    /// apart for `extent` texels of `texel` bytes, checked in the order of the reference: the
    /// buffer found and the range the tape declares inside it, the rows read inside that range,
    /// each as long as a row of the region, the last one whole, their start and their step on a
    /// texel; then the steps of the limits of the profile (`docs/design/gpu.md` amendment 29
    /// line 2), the offset on the step of the copy `to_texture` names and the rows on the step of
    /// the rows, faults before any path blocked; then the step within the largest side (P53).
    fn rows_of(
        &self,
        handles: &HandleTable<'_>,
        (rows, offset, bytes): (HandleWord, u64, u64),
        row_bytes: u64,
        (extent, texel): ([u32; EXTENT_AXES], u64),
        to_texture: bool,
    ) -> Result<(bridge::NativeSlot, BufferShape), Skip> {
        let (buffer, shape) = self.buffer(handles, rows)?;
        let row = u64::from(extent[0]) * texel;
        let in_buffer = offset
            .checked_add(bytes)
            .is_some_and(|end| end <= shape.bytes);
        let on_texel = offset.is_multiple_of(texel) && row_bytes.is_multiple_of(texel);
        if !in_buffer
            || row_bytes < row
            || bytes < rows_span(extent[1], row_bytes, row)
            || !on_texel
        {
            return Err(OUTSIDE);
        }
        let steps = self.texel_copy_steps;
        let (step, off_the_step) = if to_texture {
            (steps.to_texture, OFF_THE_STEP_TO_TEXTURE)
        } else {
            (steps.from_texture, OFF_THE_STEP_FROM_TEXTURE)
        };
        if !offset.is_multiple_of(step) {
            return Err(off_the_step);
        }
        if !row_bytes.is_multiple_of(steps.rows) {
            return Err(OFF_THE_PITCH);
        }
        self.row_step_within_side(row_bytes, texel)?;
        Ok((buffer, shape))
    }

    /// Encodes a copy of rows of a buffer into a region of a texture. Every fault before the
    /// path blocked of a texture of depth: the region inside the texture, of its one level and its
    /// one layer; the rows (`rows_of`); the uses of the buffer and of the texture, and its memory.
    fn copy_rows_in(
        &self,
        handles: &HandleTable<'_>,
        mut words: t3dd_gpu::CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
    ) -> Result<(), Skip> {
        let (rows, row_bytes) = words.texels().ok_or(OUTSIDE)?;
        let (texture, place) = words.region().ok_or(OUTSIDE)?;
        let extent = [words.word(), words.word()];
        let destination = self.texture(handles, texture)?;
        if !region_inside(place, extent, destination.extent) {
            return Err(OUTSIDE);
        }
        let row_bytes = u64::from(row_bytes);
        let texel = destination.format.texel_bytes();
        let (source, shape) = self.rows_of(handles, rows, row_bytes, (extent, texel), true)?;
        copy_uses(shape.usage, destination)?;
        if destination.format == TextureFormat::Depth32Float {
            return Err(depth_copy_blocked());
        }
        if holds_no_texel(extent) {
            return Ok(());
        }
        let copy = bridge::BufferToTexture {
            source,
            source_offset: rows.1,
            bytes_per_row: row_bytes,
            destination: destination.slot,
            origin: origin(place),
            extent,
        };
        batch
            .copy_buffer_to_texture(self.bridge(), &copy)
            .map_err(skip)
    }

    /// Encodes a copy of a region of a texture into the rows of a buffer: the region, the rows,
    /// the uses, then the path blocked of a texture of depth.
    fn copy_rows_out(
        &self,
        handles: &HandleTable<'_>,
        mut words: t3dd_gpu::CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
    ) -> Result<(), Skip> {
        let (texture, place) = words.region().ok_or(OUTSIDE)?;
        let (rows, row_bytes) = words.texels().ok_or(OUTSIDE)?;
        let extent = [words.word(), words.word()];
        let source = self.texture(handles, texture)?;
        if !region_inside(place, extent, source.extent) {
            return Err(OUTSIDE);
        }
        let row_bytes = u64::from(row_bytes);
        let texel = source.format.texel_bytes();
        let (destination, shape) =
            self.rows_of(handles, rows, row_bytes, (extent, texel), false)?;
        if !source.usage.contains(TextureUsage::COPY_SOURCE) {
            return Err(misuse(NO_COPY_SOURCE));
        }
        if !shape.usage.contains(BufferUsage::COPY_DESTINATION) {
            return Err(misuse(NO_COPY_DESTINATION));
        }
        if source.format == TextureFormat::Depth32Float {
            return Err(depth_read_blocked());
        }
        if holds_no_texel(extent) {
            return Ok(());
        }
        let copy = bridge::TextureToBuffer {
            source: source.slot,
            origin: origin(place),
            extent,
            destination,
            destination_offset: rows.1,
            bytes_per_row: row_bytes,
        };
        batch
            .copy_texture_to_buffer(self.bridge(), &copy)
            .map_err(skip)
    }

    /// Encodes a copy between two regions of textures: each region inside its texture, one
    /// format, the uses and the memory of the destination, two regions of one texture apart;
    /// then the path blocked of a texture of depth.
    fn copy_between_textures(
        &self,
        handles: &HandleTable<'_>,
        mut words: t3dd_gpu::CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
    ) -> Result<(), Skip> {
        let (from, from_place) = words.region().ok_or(OUTSIDE)?;
        let (to, to_place) = words.region().ok_or(OUTSIDE)?;
        let extent = [words.word(), words.word()];
        let source = self.texture(handles, from)?;
        if !region_inside(from_place, extent, source.extent) {
            return Err(OUTSIDE);
        }
        let destination = self.texture(handles, to)?;
        if !region_inside(to_place, extent, destination.extent) {
            return Err(OUTSIDE);
        }
        if source.format != destination.format {
            return Err((
                SkipReason::Faulty,
                GpuError::InvalidDescription {
                    reason: "a copy between textures of one format",
                },
            ));
        }
        if !source.usage.contains(TextureUsage::COPY_SOURCE) {
            return Err(misuse(NO_COPY_SOURCE));
        }
        copy_into(destination)?;
        if source.slot == destination.slot && overlap(from_place, to_place, extent) {
            return Err(OVERLAPPING);
        }
        if source.format == TextureFormat::Depth32Float {
            return Err(depth_read_blocked());
        }
        if holds_no_texel(extent) {
            return Ok(());
        }
        let copy = bridge::TextureCopy {
            source: source.slot,
            source_origin: origin(from_place),
            destination: destination.slot,
            destination_origin: origin(to_place),
            extent,
        };
        batch.copy_texture(self.bridge(), &copy).map_err(skip)
    }

    /// Encodes a fill of a range of a buffer by a word: the range inside the buffer, on a word,
    /// into a buffer a copy writes. Metal fills by a byte: a word whose four bytes differ is a
    /// path blocked until the kernel of fills (`docs/design/gpu.md` amendment 20 line 5 (a)); an
    /// empty range fills nothing.
    fn fill(
        &self,
        handles: &HandleTable<'_>,
        mut words: t3dd_gpu::CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
    ) -> Result<(), Skip> {
        let (target, offset, bytes) = words.range().ok_or(OUTSIDE)?;
        let value = words.word();
        let (buffer, shape) = self.buffer(handles, target)?;
        if !offset
            .checked_add(bytes)
            .is_some_and(|end| end <= shape.bytes)
        {
            return Err(OUTSIDE);
        }
        if !offset.is_multiple_of(FILL_ALIGN) || !bytes.is_multiple_of(FILL_ALIGN) {
            return Err((
                SkipReason::Faulty,
                GpuError::OutOfBounds {
                    what: "a fill not aligned on its word",
                },
            ));
        }
        if !shape.usage.contains(BufferUsage::COPY_DESTINATION) {
            return Err(misuse("a fill into a buffer without copy_destination"));
        }
        let [byte, rest @ ..] = value.to_le_bytes();
        if rest.iter().any(|other| *other != byte) {
            return Err(later(Opcode::FillBuffer.as_str()));
        }
        if bytes == 0 {
            return Ok(());
        }
        let fill = bridge::BufferFill {
            buffer,
            offset,
            bytes,
            byte,
        };
        batch.fill_buffer(self.bridge(), &fill).map_err(skip)
    }

    /// Encodes one command into `open`.
    fn encode_command(
        &self,
        handles: &HandleTable<'_>,
        opcode: Opcode,
        mut words: t3dd_gpu::CommandWords<'_>,
        open: &mut OpenBatch,
    ) -> Result<(), Skip> {
        let batch = &mut open.batch;
        match opcode {
            Opcode::ChunkEnd | Opcode::Accesses | Opcode::PushData | Opcode::NextPhase => Ok(()),
            Opcode::Cuts => {
                for cut in read_cuts(words) {
                    if let SyncCut::Stages { before, after, .. } = cut {
                        let cut = bridge::Cut {
                            before: pass_stages(before),
                            after: pass_stages(after),
                        };
                        // A side of compute or of builds alone orders nothing this lot encodes.
                        if cut.before == bridge::PassStages::default()
                            || cut.after == bridge::PassStages::default()
                        {
                            continue;
                        }
                        batch.cut(self.bridge(), &cut).map_err(skip)?;
                    }
                }
                Ok(())
            }
            Opcode::CopyBuffer => {
                let (from, offset, bytes) = words.range().ok_or(OUTSIDE)?;
                let to = words.handle().ok_or(OUTSIDE)?;
                let to_offset = words.wide();
                let copy = bridge::BufferCopy {
                    source: self.buffer(handles, from)?.0,
                    source_offset: offset,
                    destination: self.buffer(handles, to)?.0,
                    destination_offset: to_offset,
                    bytes,
                };
                batch.copy_buffer(self.bridge(), &copy).map_err(skip)
            }
            Opcode::CopyTexture => match CopyKind::of(words.word()).ok_or(OUTSIDE)? {
                CopyKind::BufferToTexture => self.copy_rows_in(handles, words, batch),
                CopyKind::TextureToBuffer => self.copy_rows_out(handles, words, batch),
                CopyKind::TextureToTexture => self.copy_between_textures(handles, words, batch),
            },
            Opcode::FillBuffer => self.fill(handles, words, batch),
            Opcode::BeginRender => {
                let counts = words.word();
                let _flags = words.word();
                let colours = counts & u32::from(u16::MAX);
                if counts >> u16::BITS != 0 {
                    return Err(later("depth_attachment"));
                }
                // Every attachment checked and resolved first: nothing is cleared for a pass
                // refused.
                let mut clears = [None; bridge::APPLE_COLOR_TARGETS_PER_PASS];
                self.attachments(handles, words, colours, &mut clears)?;
                for (slot, colour) in clears.iter().flatten() {
                    batch
                        .clear(self.bridge(), *slot, colour.map(f64::from))
                        .map_err(skip)?;
                }
                Ok(())
            }
            Opcode::ReadBack => self.read_back(handles, words, batch),
            Opcode::SetPipeline
            | Opcode::Draw
            | Opcode::DrawIndirect
            | Opcode::DrawMesh
            | Opcode::DrawMeshIndirect
            | Opcode::Dispatch
            | Opcode::DispatchIndirect
            | Opcode::BuildAccel
            | Opcode::BeginTiming
            | Opcode::EndTiming => Err(later(opcode.as_str())),
        }
    }

    /// Encodes `tape` into `open`, each command skipped counted by its reason; the commands of a
    /// render pass whose opening was skipped are skipped with it.
    fn encode_tape(
        &self,
        tape: &CommandTape,
        handles: &HandleTable<'_>,
        open: &mut OpenBatch,
        report: &mut EncodeReport,
    ) {
        let mut skipping = false;
        for (opcode, words) in tape.read() {
            let encoded = if skipping {
                Err(misuse("a command of a render pass refused"))
            } else {
                self.encode_command(handles, opcode, words, open)
            };
            match encoded {
                Ok(()) => report.commands += 1,
                Err(skipped) => {
                    skipping |= opcode == Opcode::BeginRender;
                    count_skip(report, skipped);
                }
            }
        }
    }

    /// Writes the cut a tape begins with (`HeadCuts`, `docs/design/gpu.md` amendment 27 line 1,
    /// amendment 29 line 1): from every stage to the stages of the sorts `after`, whatever its
    /// first command; the boundary writes it by the first command of a sort it holds back, a
    /// command of another sort passing before it. A mark whose sorts have no stage this
    /// realization encodes (compute, before the lot that opens it) is not written, and is no skip.
    /// A cut the boundary refuses is counted as a command skipped.
    fn head_cut(&self, open: &mut OpenBatch, report: &mut EncodeReport, after: PassKinds) {
        let after = kinds_stages(after);
        if after == bridge::PassStages::default() {
            return;
        }
        let cut = bridge::Cut {
            before: EVERY_STAGE,
            after,
        };
        match open.batch.cut(self.bridge(), &cut) {
            Ok(()) => {
                #[cfg(test)]
                self.batches()
                    .head_cuts
                    .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            Err(error) => count_skip(report, skip(error)),
        }
    }

    /// The refusal of the layer for a refusal of the boundary on a pool of `queue`, or on a batch
    /// opened in one: under Metal 4, a pool past the places of its queue, and the queue itself,
    /// said by what this call knows.
    pub(crate) fn pool_refusal(&self, queue: NativeQueue, error: bridge::BridgeError) -> GpuError {
        match error {
            bridge::BridgeError::TableFull => GpuError::TableFull {
                table: "command pools of a native queue",
                capacity: self.pools_per_queue.get(),
                setting: "gpu.pools.max_per_queue",
            },
            bridge::BridgeError::UnknownQueue => GpuError::UnknownQueue { queue: queue.0 },
            other => refusal(other),
        }
    }

    /// Opens a background batch for `queue` in a case: the case and the batch.
    fn open_background(&self, queue: NativeQueue) -> Result<(u32, OpenBatch), GpuError> {
        let native = self.native_queue(queue)?;
        let case = self.batches().take_free()?;
        let opened = self
            .bridge()
            .take_background_pool(native)
            .map_err(|refused| match refused {
                bridge::BackgroundRefusal::Exhausted(exhausted) => GpuError::PoolExhausted {
                    reservoir: "background",
                    size: u32::try_from(exhausted.size).unwrap_or(u32::MAX),
                },
                bridge::BackgroundRefusal::Refused(error) => self.pool_refusal(queue, error),
            })
            .and_then(|mut pool| {
                self.bridge()
                    .open_batch(&mut pool, bridge::BatchKind::Background)
                    .map(|batch| OpenBatch {
                        pool: BatchPool::Background(pool),
                        batch,
                        queue,
                    })
                    .map_err(|error| self.pool_refusal(queue, error))
            });
        match opened {
            Ok(open) => Ok((case, open)),
            Err(error) => {
                // The case was free: it goes back as it was.
                let _ = self.batches().free.push(case);
                Err(error)
            }
        }
    }

    /// The batch `out` names, taken out of its case for an encoding, or opened in a new case and
    /// named in `out` when `out` is empty.
    fn take_open(&self, out: &mut NativeBatch, part: u32) -> Result<(u32, OpenBatch), GpuError> {
        let Some((case, generation, device)) = out.named() else {
            let (case, open) = match out.kind() {
                BatchKind::Image => self.open_image(out.queue(), part)?,
                BatchKind::Background => self.open_background(out.queue())?,
            };
            out.fill(case, self.batches().generation(case), self.batches().device)?;
            return Ok((case, open));
        };
        let held = self.batches().case(case, generation, device)?;
        match held.open.pop() {
            Some(open) if open.queue == out.queue() => Ok((case, open)),
            Some(open) => {
                let _ = held.open.push(open);
                Err(GpuError::UsageMismatch {
                    what: "a batch continued on another queue",
                })
            }
            None => Err(GpuError::UsageMismatch {
                what: "a batch encoded by two threads at once",
            }),
        }
    }

    /// Opens a batch of image for `queue` and the part `part` of the image, in a case: the
    /// reserve of the case of image `(queue, region, part)` taken out by its guard for the
    /// opening, then put back (`docs/design/gpu.md` amendment 20 line 2).
    fn open_image(&self, queue: NativeQueue, part: u32) -> Result<(u32, OpenBatch), GpuError> {
        // A queue the device has not, named as `open_background` names it.
        self.native_queue(queue)?;
        let (region, taken) = self.image_cases.held();
        // A part past those `reserve_image_pools` took: an encoding without the claim of its
        // cases, a fault of construction; before any native call.
        if part >= taken {
            return Err(GpuError::UsageMismatch {
                what: "a part of an image past the cases its claim took",
            });
        }
        let rank = widen(queue.0);
        let part = widen(part);
        let mut reserve = self.image_cases.take(rank, region, part)?;
        let case = self.batches().take_free()?;
        match self
            .bridge()
            .open_batch(&mut reserve, bridge::BatchKind::Frame)
        {
            Ok(batch) => Ok((
                case,
                OpenBatch {
                    pool: BatchPool::Image {
                        queue: rank,
                        region,
                        part,
                    },
                    batch,
                    queue,
                },
            )),
            Err(error) => {
                // The case was free: it goes back as it was.
                let _ = self.batches().free.push(case);
                Err(self.pool_refusal(queue, error))
            }
        }
    }

    /// Throws `batch` away in `pool`, its own: the parts go back to the pool.
    fn discard_in(&self, pool: &mut BatchPool, batch: bridge::NativeBatch) {
        match pool {
            // Its own pool: never refused.
            BatchPool::Background(pool) => {
                let _ = pool.discard(batch);
            }
            BatchPool::Image {
                queue,
                region,
                part,
            } => {
                // Out of its case while a part of a later image holds it: the batch goes by its
                // own end, which gives its parts to the guard of the boundary, never lost.
                if let Ok(mut reserve) = self.image_cases.take(*queue, *region, *part) {
                    let _ = reserve.discard(batch);
                }
            }
        }
    }

    /// Gives `spent` back to `pool`, its own, once submitted: the pool goes back to its
    /// reservoir, or the reserve stays in its case.
    fn recycle_in(&self, pool: &mut BatchPool, spent: bridge::SpentBatch) {
        match pool {
            // Its own pool: never refused.
            BatchPool::Background(pool) => {
                let _ = pool.recycle(spent);
            }
            BatchPool::Image {
                queue,
                region,
                part,
            } => {
                // Exchanged since its opening, the reserve refuses the parts of another: they go
                // by their own end, to the guard of the boundary, never lost.
                if let Ok(mut reserve) = self.image_cases.take(*queue, *region, *part) {
                    let _ = reserve.recycle(spent);
                }
            }
        }
    }

    /// Ends the batches taken out of their cases for a submission refused: each thrown away in
    /// its pool, its case free again.
    fn throw_away(&self, scratch: &mut Scratch) {
        for (batch, mut pool) in scratch.batches.drain(..).zip(scratch.pools.drain(..)) {
            self.discard_in(&mut pool, batch);
        }
        for case in scratch.cases.drain(..) {
            self.batches().end(case);
        }
    }
}

#[cfg(test)]
impl MetalDevice {
    /// The refusal of a batch of image opened for `queue` and the part `part`, or `None`, the
    /// batch opened then thrown away.
    pub(crate) fn image_open_refusal(&self, queue: NativeQueue, part: u32) -> Option<GpuError> {
        match self.open_image(queue, part) {
            Ok((case, mut open)) => {
                self.discard_in(&mut open.pool, open.batch);
                self.batches().end(case);
                None
            }
            Err(error) => Some(error),
        }
    }

    /// The report of `tapes` encoded into a background batch of `queue`, thrown away after.
    pub(crate) fn encode_report(
        &self,
        tapes: &[&CommandTape],
        handles: &HandleTable<'_>,
        queue: NativeQueue,
    ) -> EncodeReport {
        let (case, mut open) = self
            .open_background(queue)
            .unwrap_or_else(|error| panic!("a batch opens: {error:?}"));
        let mut report = EncodeReport::default();
        for tape in tapes {
            self.encode_tape(tape, handles, &mut open, &mut report);
        }
        self.discard_in(&mut open.pool, open.batch);
        self.batches().end(case);
        report
    }
}

impl SubmitBackend for MetalDevice {
    fn encode(
        &self,
        block: &[&CommandTape],
        handles: &HandleTable<'_>,
        part: u32,
        cuts: HeadCuts,
        out: &mut NativeBatch,
    ) -> EncodeReport {
        let mut report = EncodeReport::default();
        let (case, mut open) = match self.take_open(out, part) {
            Ok(taken) => taken,
            Err(error) => {
                report.refused = Some(error);
                return report;
            }
        };
        for (rank, tape) in (0_u32..).zip(block) {
            if let Some(after) = cuts.after_of(rank) {
                self.head_cut(&mut open, &mut report, after);
            }
            self.encode_tape(tape, handles, &mut open, &mut report);
        }
        if let Some(held) = self.batches().cases.get(widen(case)) {
            // Its case is empty: the push never fails.
            let _ = held.open.push(open);
        }
        report
    }

    fn reserve_image_pools(&self, region: u32, parts: u32) -> Result<u32, GpuError> {
        self.image_cases
            .reserve(self.bridge(), self.queues.len(), region, parts)
    }

    fn encode_kept(
        &self,
        _tape: &CommandTape,
        _handles: &HandleTable<'_>,
        _queue: NativeQueue,
    ) -> Result<KeptBatch, GpuError> {
        Err(blocked("kept_tape"))
    }

    fn submit(
        &self,
        queue: NativeQueue,
        batches: &mut BatchList,
        waits: &[NativeWait],
    ) -> Result<u64, GpuError> {
        let cell = self
            .batches()
            .scratch
            .get(widen(queue.0))
            .ok_or(GpuError::UnknownQueue { queue: queue.0 })?;
        let mut scratch = cell.pop().ok_or(GpuError::QueueBusy)?;
        let submitted = self.submit_with(queue, batches, waits, &mut scratch);
        // Taken from this queue of one place: it goes back.
        let _ = cell.push(scratch);
        submitted
    }

    fn discard(&self, batches: &mut BatchList) -> Result<(), GpuError> {
        let mut first = None;
        for mut batch in batches.drain() {
            let Some((case, generation, device)) = batch.take() else {
                continue;
            };
            match self.batches().case(case, generation, device) {
                Ok(held) => {
                    if let Some(mut open) = held.open.pop() {
                        self.discard_in(&mut open.pool, open.batch);
                    }
                    self.batches().end(case);
                }
                Err(error) => {
                    first.get_or_insert(error);
                }
            }
        }
        first.map_or(Ok(()), Err)
    }

    fn verify_kept(&self, _queue: NativeQueue, _kept: &KeptBatch) -> Result<(), KeptStale> {
        Err(KeptStale::Refused(blocked("kept_tape")))
    }

    fn wait_any(&self, armed: &[NativeWait], timeout: t3dd_base::NanoDuration) -> WaitOutcome {
        self.watch.wait_any(self, armed, timeout)
    }

    fn cut_wait(&self) {
        // The instant of the stop first, before the flag and the bell: the destruction of the
        // boundary counts `gpu.device.close_wait_ms` from it (`docs/design/gpu.md` amendment 26
        // line 1).
        self.bridge().note_stop();
        self.watch.cut();
    }

    fn wake_wait(&self) {
        self.watch.wake();
    }

    fn create_readback_ring(&self, slots: u32, slot_bytes: u64) -> Result<ReadRingId, GpuError> {
        let rank = self.rings.free.pop().ok_or(GpuError::TableFull {
            table: "rings of reading back",
            capacity: u32::try_from(self.rings.cells.len()).unwrap_or(u32::MAX),
            setting: "gpu.readback.max_rings",
        })?;
        // Its rank taken, the ring of the boundary is never refused for its own: a refusal of a
        // full table is the one of its buffer.
        let made = self
            .bridge()
            .create_readback_ring(widen(slots), slot_bytes)
            .map_err(|error| match error {
                bridge::BridgeError::TableFull => self.buffers_full(),
                other => refusal(other),
            });
        let (Ok(native), Some(cell)) = (made, self.rings.cells.get(widen(rank))) else {
            let _ = self.rings.free.push(rank);
            return Err(made.err().unwrap_or(STALE_RING));
        };
        cell.ring.store(Some(Arc::new(HeldRing {
            native,
            slot_bytes,
            asked: (0..slots).map(|_| AtomicBool::new(false)).collect(),
        })));
        Ok(ReadRingId::new(
            rank,
            cell.generation.load(Ordering::Acquire),
        ))
    }

    fn release_readback_ring(&self, ring: ReadRingId) -> Result<(), GpuError> {
        let native = held(&self.rings.find(ring)?)?.native;
        // Of two releases of one ring, the boundary takes one.
        self.bridge()
            .release_readback_ring(native)
            .map_err(refusal)?;
        if let Some(cell) = self.rings.cells.get(widen(ring.rank())) {
            cell.ring.store(None);
            cell.generation.fetch_add(1, Ordering::Release);
        }
        // Its rank stays taken until its buffer is given back: the places of the queue hold
        // every rank, so the push never fails.
        let _ = self.rings.pending.push((ring.rank(), native.buffer_slot()));
        Ok(())
    }

    fn read_slot(
        &self,
        ring: ReadRingId,
        slot: u32,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<SlotRead, GpuError> {
        let found = self.rings.find(ring)?;
        let held = held(&found)?;
        let native = self
            .bridge()
            .readback_slot_in(held.native, widen(slot))
            .map_err(refusal)?;
        match self.bridge().try_take(native) {
            Ok(bridge::ReadOutcome::Ready(mapped)) => {
                // Taken off while the slot is borrowed: no writer asks it again before the
                // borrow ends.
                held.take_mark(slot);
                read(mapped.bytes());
                Ok(SlotRead::Read)
            }
            Ok(bridge::ReadOutcome::NotYet) => Ok(SlotRead::NotYet),
            Err(bridge::BridgeError::ReadbackNotRequested) if held.take_mark(slot) => {
                Ok(SlotRead::Unwritten)
            }
            Err(error) => Err(refusal(error)),
        }
    }

    fn abandon_slot(&self, ring: ReadRingId, slot: u32) -> Result<(), GpuError> {
        let found = self.rings.find(ring)?;
        let held = held(&found)?;
        let native = self
            .bridge()
            .readback_slot_in(held.native, widen(slot))
            .map_err(refusal)?;
        match self.bridge().abandon(native) {
            Ok(()) => {
                held.take_mark(slot);
                Ok(())
            }
            // A slot free whose mark is set was never written: given up, once.
            Err(bridge::BridgeError::ReadbackNotRequested) if held.take_mark(slot) => Ok(()),
            Err(error) => Err(refusal(error)),
        }
    }

    fn ring_ready(&self, ring: ReadRingId) -> bool {
        // A ring made after the opening is named by a batch once its buffer is resident, from
        // the service point after its creation (P180): what the boundary reads at `read_back`.
        let Ok(found) = self.rings.find(ring) else {
            return false;
        };
        held(&found).is_ok_and(|held| {
            self.bridge()
                .is_ready(held.native.buffer_slot())
                .unwrap_or(false)
        })
    }

    fn count_background_reserves(&self, queue: NativeQueue) -> ReserveCount {
        // A queue the device has not has no reservoir: none, as the boundary says of a queue
        // outside its families.
        let Ok(native) = self.native_queue(queue) else {
            return ReserveCount { free: 0, places: 0 };
        };
        let pools = self.bridge().count_background_pools(native);
        ReserveCount {
            free: pools.free,
            places: pools.places,
        }
    }
}

impl MetalDevice {
    /// The body of `submit`, with the scratch of its queue held.
    fn submit_with(
        &self,
        queue: NativeQueue,
        batches: &mut BatchList,
        waits: &[NativeWait],
        scratch: &mut Scratch,
    ) -> Result<u64, GpuError> {
        if !batches.kept().is_empty() {
            let _ = self.discard(batches);
            return Err(blocked("kept_tape"));
        }
        if waits.len() > scratch.waits.capacity() {
            let _ = self.discard(batches);
            return Err(GpuError::InvalidDescription {
                reason: "more waits than native queues",
            });
        }
        // Every batch checked before any is taken out of its case.
        for batch in batches.as_slice() {
            let checked = batch
                .named()
                .ok_or(GpuError::UsageMismatch {
                    what: "an empty batch in a list",
                })
                .and_then(|(case, generation, device)| {
                    self.batches().case(case, generation, device)
                });
            if let Err(error) = checked {
                let _ = self.discard(batches);
                return Err(error);
            }
        }
        for batch in batches.as_slice() {
            let Some((case, ..)) = batch.named() else {
                continue;
            };
            let open = self
                .batches()
                .cases
                .get(widen(case))
                .and_then(|held| held.open.pop());
            if let Some(open) = open {
                scratch.batches.push(open.batch);
                scratch.pools.push(open.pool);
                scratch.cases.push(case);
            }
        }
        // A list without a batch signals its value after its waits: an empty batch carries it.
        let carrier = scratch.batches.is_empty();
        if carrier {
            let (case, open) = self.open_background(queue)?;
            scratch.batches.push(open.batch);
            scratch.pools.push(open.pool);
            scratch.cases.push(case);
        }
        scratch.waits.clear();
        for wait in waits {
            match self.native_wait(*wait) {
                Ok(native) => scratch.waits.push(native),
                Err(error) => {
                    self.throw_away(scratch);
                    let _ = batches.drain();
                    return Err(error);
                }
            }
        }
        match self
            .bridge()
            .submit(&mut scratch.batches, &scratch.waits, &mut scratch.spent)
        {
            Ok(value) => {
                for (spent, mut pool) in scratch.spent.drain(..).zip(scratch.pools.drain(..)) {
                    self.recycle_in(&mut pool, spent);
                }
                for case in scratch.cases.drain(..) {
                    self.batches().end(case);
                }
                let _ = batches.drain();
                Ok(value)
            }
            Err(bridge::BridgeError::QueueBusy) if carrier => {
                // Nothing native was done: the empty batch that carried the value is thrown away.
                self.throw_away(scratch);
                Err(GpuError::QueueBusy)
            }
            Err(bridge::BridgeError::QueueBusy) => {
                // Nothing native was done: each batch goes back to its case, the list as it was.
                for ((batch, pool), case) in scratch
                    .batches
                    .drain(..)
                    .zip(scratch.pools.drain(..))
                    .zip(scratch.cases.drain(..))
                {
                    if let Some(held) = self.batches().cases.get(widen(case)) {
                        let _ = held.open.push(OpenBatch { pool, batch, queue });
                    }
                }
                Err(GpuError::QueueBusy)
            }
            Err(error) => {
                let refused = self.wait_refusal(error, &scratch.waits);
                self.throw_away(scratch);
                let _ = batches.drain();
                Err(refused)
            }
        }
    }
}
