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
    BatchKind, BatchList, BufferUsage, CommandTape, CopyKind, EXTENT_AXES, EncodeReport, GpuError,
    HandleTable, HandleWord, KeptBatch, KeptStale, LoadAction, MemoryKind, NativeBatch,
    NativeQueue, NativeWait, Opcode, PLACE_FIELDS, ReadKind, ReadRingId, Resolved, SkipReason,
    SlotRead, StageMask, SubmitBackend, SyncCut, TextureFormat, TextureUsage, WaitOutcome,
    read_cuts,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, blocked, refusal};
use crate::table::{BufferShape, Found, Native, widen};

/// A batch open, in its case.
#[derive(Debug)]
struct OpenBatch {
    /// The pool its parts come from, back to its reservoir once the batch is spent.
    pool: bridge::BackgroundPool,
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
    pools: Vec<bridge::BackgroundPool>,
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

    /// Ends the case `case`: its generation moves on and it is free again.
    fn end(&self, case: u32) {
        if let Some(held) = self.cases.get(widen(case)) {
            held.generation.fetch_add(1, Ordering::Release);
            // The queue holds every case: none is refused.
            let _ = self.free.push(case);
        }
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
    let refused = |what| Err((SkipReason::Faulty, GpuError::UsageMismatch { what }));
    if !source.contains(BufferUsage::COPY_SOURCE) {
        return refused("a copy from a resource without copy_source");
    }
    if !target.usage.contains(TextureUsage::COPY_DESTINATION) {
        return refused("a copy into a resource without copy_destination");
    }
    if target.kind == MemoryKind::Upload {
        return refused("a copy of rows into a texture in upload memory");
    }
    Ok(())
}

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

/// The capability of a copy with a texture of depth, which the boundary does not carry before
/// its states of depth (`docs/design/gpu.md` amendment 21 line 6).
const DEPTH_TEXTURE_COPY: &str = "depth_texture_copy";

/// Why a command is skipped.
type Skip = (SkipReason, GpuError);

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

/// The stages of the boundary a mask of the layer names; compute and builds are of a later lot.
fn pass_stages(mask: StageMask) -> bridge::PassStages {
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
        match self.objects.find(slot) {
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
            Some(Native::Ring { ring, shape }) => Ok((ring.slot(), *shape)),
            _ => Err((
                SkipReason::Faulty,
                GpuError::UsageMismatch {
                    what: "a buffer named by a handle of another sort",
                },
            )),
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
            _ => Err((
                SkipReason::Faulty,
                GpuError::UsageMismatch {
                    what: "a texture named by a handle of another sort",
                },
            )),
        }
    }

    /// The colour attachments of a render pass, `colours` of them in `words`, each resolved
    /// and checked, by everything a clear of the boundary refuses, before any is cleared, its
    /// residency included: a pass refused leaves nothing in the batch.
    fn attachments(
        &self,
        handles: &HandleTable<'_>,
        mut words: t3dd_gpu::CommandWords<'_>,
        colours: u32,
    ) -> Result<(), Skip> {
        for _ in 0..colours {
            let ((target, place), _, _) = words.attachment().ok_or(OUTSIDE)?;
            let texture = self.texture(handles, target)?;
            if !texture.usage.contains(TextureUsage::RENDER_TARGET) {
                return Err((
                    SkipReason::Faulty,
                    GpuError::UsageMismatch {
                        what: "an attachment without render_target",
                    },
                ));
            }
            if texture.format == TextureFormat::Depth32Float {
                return Err((
                    SkipReason::Faulty,
                    GpuError::UsageMismatch {
                        what: "a colour attachment of a depth format",
                    },
                ));
            }
            if place != [0; PLACE_FIELDS] {
                return Err(later("attachment_place"));
            }
            // The one refusal of a clear the checks above leave: an allocation of its own named
            // before the service point that makes it resident.
            if !self.bridge.is_ready(texture.slot).map_err(skip)? {
                return Err((SkipReason::NotResidentYet, GpuError::NotResidentYet));
            }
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
                // the rows on a texel, each as long as a row of the region; the last one tight,
                // inside the slot.
                if !region_inside(place, extent, named.extent) {
                    return Err(OUTSIDE);
                }
                if !named.usage.contains(TextureUsage::COPY_SOURCE) {
                    return Err((
                        SkipReason::Faulty,
                        GpuError::UsageMismatch {
                            what: "a read from a resource without copy_source",
                        },
                    ));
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
                if row_bytes < row
                    || !row_bytes.is_multiple_of(texel)
                    || rows_span(extent[1], row_bytes, row) > ring.slot_bytes
                {
                    return Err(OUTSIDE);
                }
                if named.format == TextureFormat::Depth32Float {
                    return Err(later(DEPTH_TEXTURE_COPY));
                }
                // The boundary copies a whole texture, its rows packed: a part of one, or rows
                // spaced to the alignment of the copies past their texels, waits for its call.
                let tight = u64::from(named.extent[0]) * texel;
                if place != [0; PLACE_FIELDS] || extent != named.extent || row_bytes != tight {
                    return Err(later("read_back_texture_region"));
                }
                bridge::ReadSource::Texture {
                    texture: named.slot,
                }
            }
        };
        // The case last, as the reference takes it.
        let slot = self
            .bridge
            .readback_slot_in(ring.native, widen(index))
            .map_err(skip)?;
        batch.read_back(&self.bridge, from, slot).map_err(skip)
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
                        batch.cut(&self.bridge, &cut).map_err(skip)?;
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
                batch.copy_buffer(&self.bridge, &copy).map_err(skip)
            }
            Opcode::CopyTexture => {
                // The boundary copies rows of a buffer into a whole 2D texture alone.
                if CopyKind::of(words.word()) != Some(CopyKind::BufferToTexture) {
                    return Err(later("copy_texture"));
                }
                let ((rows, offset, bytes), row_bytes) = words.texels().ok_or(OUTSIDE)?;
                let (texture, place) = words.region().ok_or(OUTSIDE)?;
                let extent = [words.word(), words.word()];
                let destination = self.texture(handles, texture)?;
                // Before what the boundary does not carry yet: the region inside the texture,
                // of its one level and its one layer, then the buffer of the rows found and the
                // range the tape declares inside it, the rows read inside that range, each as
                // long as a row of the region, the last one tight, their start and their step
                // on a texel, then the uses of both, a texture of colour and its memory.
                if !region_inside(place, extent, destination.extent) {
                    return Err(OUTSIDE);
                }
                let (source, shape) = self.buffer(handles, rows)?;
                let texel = destination.format.texel_bytes();
                let row = u64::from(extent[0]) * texel;
                let needed = rows_span(extent[1], u64::from(row_bytes), row);
                let in_buffer = offset
                    .checked_add(bytes)
                    .is_some_and(|end| end <= shape.bytes);
                let on_texel =
                    offset.is_multiple_of(texel) && u64::from(row_bytes).is_multiple_of(texel);
                if !in_buffer || u64::from(row_bytes) < row || bytes < needed || !on_texel {
                    return Err(OUTSIDE);
                }
                copy_uses(shape.usage, destination)?;
                if destination.format == TextureFormat::Depth32Float {
                    return Err(later(DEPTH_TEXTURE_COPY));
                }
                if place != [0; PLACE_FIELDS] || extent != destination.extent {
                    return Err(later("copy_texture_region"));
                }
                let copy = bridge::BufferToTexture {
                    source,
                    source_offset: offset,
                    bytes_per_row: u64::from(row_bytes),
                    destination: destination.slot,
                };
                batch
                    .copy_buffer_to_texture(&self.bridge, &copy)
                    .map_err(skip)
            }
            Opcode::BeginRender => {
                let counts = words.word();
                let _flags = words.word();
                let colours = counts & u32::from(u16::MAX);
                if counts >> u16::BITS != 0 {
                    return Err(later("depth_attachment"));
                }
                // Every attachment checked first, on a copy of the words: nothing is cleared
                // for a pass refused.
                self.attachments(handles, words, colours)?;
                for _ in 0..colours {
                    let ((target, _), load, _) = words.attachment().ok_or(OUTSIDE)?;
                    if let LoadAction::Clear(colour) = load {
                        let slot = self.texture(handles, target)?.slot;
                        batch
                            .clear(&self.bridge, slot, colour.map(f64::from))
                            .map_err(skip)?;
                    }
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
            | Opcode::FillBuffer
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
                Err((
                    SkipReason::Faulty,
                    GpuError::UsageMismatch {
                        what: "a command of a render pass refused",
                    },
                ))
            } else {
                self.encode_command(handles, opcode, words, open)
            };
            match encoded {
                Ok(()) => report.commands += 1,
                Err((reason, error)) => {
                    skipping |= opcode == Opcode::BeginRender;
                    if let Some(count) = report.skipped.get_mut(reason as usize) {
                        *count += 1;
                    }
                    report.first_skip.get_or_insert(error);
                }
            }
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
        let case = self.batches.free.pop().ok_or(GpuError::TableFull {
            table: "batches open",
            capacity: u32::try_from(self.batches.cases.len()).unwrap_or(u32::MAX),
            setting: "gpu.pools.max_per_queue",
        })?;
        let opened = self
            .bridge
            .take_background_pool(native)
            .map_err(|refused| match refused {
                bridge::BackgroundRefusal::Exhausted(exhausted) => GpuError::PoolExhausted {
                    reservoir: "background",
                    size: u32::try_from(exhausted.size).unwrap_or(u32::MAX),
                },
                bridge::BackgroundRefusal::Refused(error) => self.pool_refusal(queue, error),
            })
            .and_then(|mut pool| {
                self.bridge
                    .open_batch(&mut pool, bridge::BatchKind::Background)
                    .map(|batch| OpenBatch { pool, batch, queue })
                    .map_err(|error| self.pool_refusal(queue, error))
            });
        match opened {
            Ok(open) => Ok((case, open)),
            Err(error) => {
                // The case was free: it goes back as it was.
                let _ = self.batches.free.push(case);
                Err(error)
            }
        }
    }

    /// The batch `out` names, taken out of its case for an encoding, or opened in a new case and
    /// named in `out` when `out` is empty.
    fn take_open(&self, out: &mut NativeBatch) -> Result<(u32, OpenBatch), GpuError> {
        // The reserves of an image come with their cases, in the second part of this lot
        // (`docs/design/gpu.md` amendment 20 lines 1 to 3): until then, an image batch is
        // refused.
        if out.kind() == BatchKind::Image {
            return Err(blocked("image_batch"));
        }
        let Some((case, generation, device)) = out.named() else {
            let (case, open) = self.open_background(out.queue())?;
            out.fill(case, self.batches.generation(case), self.batches.device)?;
            return Ok((case, open));
        };
        let held = self.batches.case(case, generation, device)?;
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

    /// Ends the batches taken out of their cases for a submission refused: each thrown away in
    /// its pool, its case free again.
    fn throw_away(&self, scratch: &mut Scratch) {
        for (batch, mut pool) in scratch.batches.drain(..).zip(scratch.pools.drain(..)) {
            // Its own pool: never refused.
            let _ = pool.discard(batch);
        }
        for case in scratch.cases.drain(..) {
            self.batches.end(case);
        }
    }
}

#[cfg(test)]
impl MetalDevice {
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
        let _ = open.pool.discard(open.batch);
        self.batches.end(case);
        report
    }
}

impl SubmitBackend for MetalDevice {
    fn encode(
        &self,
        block: &[&CommandTape],
        handles: &HandleTable<'_>,
        _part: u32,
        out: &mut NativeBatch,
    ) -> EncodeReport {
        let mut report = EncodeReport::default();
        let (case, mut open) = match self.take_open(out) {
            Ok(taken) => taken,
            Err(error) => {
                report.refused = Some(error);
                return report;
            }
        };
        for tape in block {
            self.encode_tape(tape, handles, &mut open, &mut report);
        }
        if let Some(held) = self.batches.cases.get(widen(case)) {
            // Its case is empty: the push never fails.
            let _ = held.open.push(open);
        }
        report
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
            .batches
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
            match self.batches.case(case, generation, device) {
                Ok(held) => {
                    if let Some(mut open) = held.open.pop() {
                        // Its own pool: never refused.
                        let _ = open.pool.discard(open.batch);
                    }
                    self.batches.end(case);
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
            .bridge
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
        self.bridge.release_readback_ring(native).map_err(refusal)?;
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
            .bridge
            .readback_slot_in(held.native, widen(slot))
            .map_err(refusal)?;
        match self.bridge.try_take(native) {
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
            .bridge
            .readback_slot_in(held.native, widen(slot))
            .map_err(refusal)?;
        match self.bridge.abandon(native) {
            Ok(()) => {
                held.take_mark(slot);
                Ok(())
            }
            // A slot free whose mark is set was never written: given up, once.
            Err(bridge::BridgeError::ReadbackNotRequested) if held.take_mark(slot) => Ok(()),
            Err(error) => Err(refusal(error)),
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
                .and_then(|(case, generation, device)| self.batches.case(case, generation, device));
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
                .batches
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
            .bridge
            .submit(&mut scratch.batches, &scratch.waits, &mut scratch.spent)
        {
            Ok(value) => {
                for (spent, mut pool) in scratch.spent.drain(..).zip(scratch.pools.drain(..)) {
                    // Its own pool: never refused. The pool goes back to its reservoir.
                    let _ = pool.recycle(spent);
                }
                for case in scratch.cases.drain(..) {
                    self.batches.end(case);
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
                    if let Some(held) = self.batches.cases.get(widen(case)) {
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
