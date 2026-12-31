//! The encoding of the first set of commands, the submission and the rings of reading back
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9, §3.10, §3.11, §3.13; F13, F15, F16, F18): copies, clears and cuts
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
    BatchKind, BatchList, BufferUsage, COPY_ACROSS_FORMATS, COPY_INSIDE_RENDER_PASS, CommandTape,
    CopyKind, EXTENT_AXES, EncodeReport, EntryPlaces, GpuError, GpuPoolSettings,
    GpuReadbackSettings, HandleTable, HandleWord, HeadCuts, KeptBatch, KeptStale, MemoryKind,
    NativeBatch, NativeQueue, NativeWait, Opcode, PASS_COMMAND_REFUSED, PLACE_FIELDS, PassKinds,
    QueueRole, READ_OF_ANOTHER_FORMAT, ReadKind, ReadRingId, ReserveCount, Resolved,
    SKIPPED_OUTSIDE_ITS_RESOURCE, SkipReason, SkippedCommand, SlotRead, StageMask, SubmitBackend,
    SyncCut, Technique, TextureFormat, TextureUsage, WaitOutcome, check_apart,
    check_copy_destination, check_copy_source, check_fill, check_inside, check_rows_hold,
    check_rows_steps, faulty_command, misused_command, places_overlap, ranges_overlap, read_cuts,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, blocked, refusal};
use crate::encode_draw::{CarriedPass, PassShare, TapeEncoding, Wanted, is_drawing, shares_pass};
use crate::table::{BufferShape, Found, Native, widen};
use crate::timing::BatchMarks;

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
    /// Its marks of timing, noted by its submission.
    marks: BatchMarks,
}

/// A texture a handle names, as the table holds it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NamedTexture {
    pub(crate) slot: bridge::NativeSlot,
    pub(crate) extent: [u32; EXTENT_AXES],
    pub(crate) format: TextureFormat,
    pub(crate) usage: TextureUsage,
    kind: MemoryKind,
}

/// A case of a batch open.
#[derive(Debug)]
struct BatchCase {
    /// The generation the layer's batch names; it moves on when the batch ends.
    generation: AtomicU32,
    /// The batch, absent while an encoding or the submission holds it.
    open: ArrayQueue<OpenBatch>,
    /// The room of the declaration of a pass, absent while an encoding reads it: reserved at the
    /// opening to the accesses of the declared entry of a list, `gpu.tape.tapes_per_image` times
    /// `gpu.validate.declared_per_pass`, the place every pass of the list shares; none when nothing
    /// is declared to the boundary (spec `331-carte-graphique-metal-dessin-et-calcul` point 10).
    room: ArrayQueue<Vec<bridge::AccessEntry>>,
}

/// What a submission on one queue reuses, reserved at the opening.
#[derive(Debug)]
struct Scratch {
    batches: Vec<bridge::NativeBatch>,
    pools: Vec<BatchPool>,
    spent: Vec<bridge::SpentBatch>,
    waits: Vec<bridge::NativeWait>,
    cases: Vec<u32>,
    /// The marks of timing of each batch.
    marks: Vec<BatchMarks>,
    /// The declared entry of the list, translated for the boundary
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/024-gpu-annexe-du-10-la-surface-des-crates-f.md`
    /// annex of §10, F18): reserved at the opening to the places of the entry of a list, none when
    /// the boundary does not check.
    declared: DeclaredScratch,
}

/// The scratch of a queue, held by its submission, given back as this falls, a panic of the submission
/// included: lost, the queue would be busy for ever, and every image after it.
struct HeldScratch<'d> {
    batches: &'d Batches,
    cell: &'d ArrayQueue<Scratch>,
    /// `Some` until this falls.
    scratch: Option<Scratch>,
}

impl Drop for HeldScratch<'_> {
    fn drop(&mut self) {
        let Some(mut scratch) = self.scratch.take() else {
            return;
        };
        // Empty but after a panic. The card may hold what was submitted: each batch dies by its own
        // end, its parts never given back to its pool.
        scratch.batches.clear();
        scratch.pools.clear();
        scratch.spent.clear();
        // The card may still write their places: they stay taken.
        scratch.marks.clear();
        for case in scratch.cases.drain(..) {
            self.batches.end(case);
        }
        // Taken from this queue of one place: it goes back.
        let _ = self.cell.push(scratch);
    }
}

/// The flat form of the declared entry of one submission, as the boundary takes it.
#[derive(Debug, Default)]
struct DeclaredScratch {
    passes: Vec<bridge::PassEntry>,
    accesses: Vec<bridge::AccessEntry>,
    cuts: Vec<bridge::CutEntry>,
    waits: Vec<bridge::WaitEntry>,
}

impl DeclaredScratch {
    /// Places for `places`, reserved now: off the image.
    fn with_places(places: EntryPlaces) -> Self {
        Self {
            passes: Vec::with_capacity(places.passes),
            accesses: Vec::with_capacity(places.uses),
            cuts: Vec::with_capacity(places.cuts),
            waits: Vec::with_capacity(t3dd_gpu::DECLARED_WAITS),
        }
    }

    /// Emptied, its places kept.
    fn clear(&mut self) {
        self.passes.clear();
        self.accesses.clear();
        self.cuts.clear();
        self.waits.clear();
    }

    /// It, as the boundary takes it.
    fn entry(&self) -> bridge::SubmitEntry<'_> {
        bridge::SubmitEntry {
            passes: &self.passes,
            accesses: &self.accesses,
            cuts: &self.cuts,
            waits: &self.waits,
        }
    }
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
    /// For the tests: the next submission panics, its batches taken out of their cases.
    #[cfg(test)]
    pub(crate) panics_next: AtomicBool,
}

impl Batches {
    /// The cases of a device tagged `device` with `queues` native queues, each with at most
    /// `per_queue` pools alive (`gpu.pools.max_per_queue`): as many batches open. Off the image.
    /// Each scratch reserves the flat form of a declared entry of `entry` places, each case the
    /// declaration of a pass of as many accesses as the entry holds: a pass may take the whole
    /// place of its list.
    pub(crate) fn new(device: u32, queues: u32, per_queue: NonZeroU32, entry: EntryPlaces) -> Self {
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
                .map(|_| {
                    let room = ArrayQueue::new(1);
                    // An empty queue of one place: the push never fails.
                    let _ = room.push(Vec::with_capacity(entry.uses));
                    BatchCase {
                        generation: AtomicU32::new(1),
                        open: ArrayQueue::new(1),
                        room,
                    }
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
                        marks: Vec::with_capacity(per_queue),
                        declared: DeclaredScratch::with_places(entry),
                    });
                    cell
                })
                .collect(),
            #[cfg(test)]
            head_cuts: core::sync::atomic::AtomicU64::new(0),
            #[cfg(test)]
            panics_next: AtomicBool::new(false),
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
            capacity: t3dd_base::saturated_u32(self.cases.len()),
            setting: GpuPoolSettings::MAX_PER_QUEUE_NAME,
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
        let mut open = held.open.pop().ok_or(BATCH_ON_TWO_THREADS)?;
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
    /// the encoding or its batch thrown away. The boundary does not know either.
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
pub(crate) fn skip(error: bridge::BridgeError) -> SkippedCommand {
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
/// path blocked, said once every fault is checked.
fn copy_uses(source: BufferUsage, target: NamedTexture) -> Result<(), SkippedCommand> {
    check_copy_source(source.contains(BufferUsage::COPY_SOURCE))?;
    copy_into(target)
}

/// A copy into `target`, refused unless a copy may write it and it is outside the memory of
/// uploads, which the boundary does not copy into.
fn copy_into(target: NamedTexture) -> Result<(), SkippedCommand> {
    check_copy_destination(target.usage.contains(TextureUsage::COPY_DESTINATION))?;
    if target.kind == MemoryKind::Upload {
        return Err(misused_command("a copy into a texture in upload memory"));
    }
    Ok(())
}

/// The skip of a command the boundary does not encode yet.
pub(crate) const fn later(capability: &'static str) -> SkippedCommand {
    (SkipReason::PathBlocked, blocked(capability))
}

/// The skip of a copy of rows into a texture of depth, which the boundary does not carry before its
/// states of depth.
fn depth_copy_blocked() -> SkippedCommand {
    later(Technique::DepthTextureCopy.name())
}

/// The skip of a copy out of a texture of depth, into a buffer, a slot or another texture: the
/// same wait for the states of depth of the boundary.
fn depth_read_blocked() -> SkippedCommand {
    later(Technique::DepthTextureRead.name())
}

/// Whether a region of `extent` holds no texel: a copy of it passes its checks and writes
/// nothing, as an empty fill does, never handed to the boundary, which refuses an empty region.
fn holds_no_texel(extent: [u32; EXTENT_AXES]) -> bool {
    extent.contains(&0)
}

/// The origin of a place on its one level and its one layer.
const fn origin(place: [u32; PLACE_FIELDS]) -> [u32; EXTENT_AXES] {
    [place[2], place[3]]
}

/// The refusal of a batch two threads encode at once.
const BATCH_ON_TWO_THREADS: GpuError = GpuError::UsageMismatch {
    what: "a batch encoded by two threads at once",
};

/// Fixed (structure): every sort of the passes this realization encodes, both sides of a head cut;
/// builds are not encoded by this realization yet.
const ENCODED_KINDS: PassKinds = PassKinds::COPY
    .with(PassKinds::RENDER)
    .with(PassKinds::COMPUTE);

/// The sorts of `kinds` this realization encodes ([`ENCODED_KINDS`]): the words of the layer, which
/// the boundary takes as they are; a sort it does not encode yet is left out, never converted.
pub(crate) const fn encoded_kinds(kinds: PassKinds) -> PassKinds {
    kinds.without(PassKinds::ALL.without(ENCODED_KINDS))
}

/// The sorts of the passes a mask of the layer names, through the sorts of passes that run them
/// (`PassKinds::of_stages`, the table of the layer), those this realization encodes.
pub(crate) const fn encoded_pass_kinds(mask: StageMask) -> PassKinds {
    encoded_kinds(PassKinds::of_stages(mask))
}

impl MetalDevice {
    /// The object a handle word names, live.
    pub(crate) fn named(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
    ) -> Result<arc_swap::Guard<Option<Arc<Native>>>, SkippedCommand> {
        self.named_as(handles, word, "resource")
    }

    /// The object a handle word names, live; a refusal names it `object`.
    pub(crate) fn named_as(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
        object: &'static str,
    ) -> Result<arc_swap::Guard<Option<Arc<Native>>>, SkippedCommand> {
        let slot = match handles.resolve(word) {
            Resolved::Live(slot) => slot,
            Resolved::Stale => {
                return Err((SkipReason::StaleHandle, GpuError::StaleHandle { object }));
            }
            Resolved::Retiring => {
                return Err((
                    SkipReason::UseAfterDestroy,
                    GpuError::UseAfterDestroy { object },
                ));
            }
        };
        match self.objects().find(slot) {
            Found::Live(held) => Ok(held),
            Found::OtherDevice => Err(faulty_command(GpuError::WrongDevice { object })),
            Found::Stale => Err((SkipReason::StaleHandle, GpuError::StaleHandle { object })),
        }
    }

    /// The buffer a handle word names: its slot, its bytes and its uses.
    pub(crate) fn buffer(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
    ) -> Result<(bridge::NativeSlot, BufferShape), SkippedCommand> {
        match self.named(handles, word)?.as_deref() {
            Some(Native::Buffer { slot, shape }) => Ok((*slot, *shape)),
            Some(Native::Ring { ring, shape }) => Ok((ring.ring.slot(), *shape)),
            // As the reference: a handle of another sort holds no range of a buffer.
            _ => Err(SKIPPED_OUTSIDE_ITS_RESOURCE),
        }
    }

    /// The texture a handle word names: its slot, its extent, its format and its uses.
    pub(crate) fn texture(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
    ) -> Result<NamedTexture, SkippedCommand> {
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
            // As the reference: a handle of another sort holds no place of a texture.
            _ => Err(SKIPPED_OUTSIDE_ITS_RESOURCE),
        }
    }

    /// The texture a handle word names (`texture`), refused unless a region at `place`, of
    /// `extent`, lies inside it, on its one level and its one layer.
    fn texture_holding(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
        place: [u32; PLACE_FIELDS],
        extent: [u32; EXTENT_AXES],
    ) -> Result<NamedTexture, SkippedCommand> {
        let named = self.texture(handles, word)?;
        let [level, layer, x, y] = place;
        let fits = |start: u32, axis: usize| {
            u64::from(start) + u64::from(extent[axis]) <= u64::from(named.extent[axis])
        };
        if level == 0 && layer == 0 && fits(x, 0) && fits(y, 1) {
            Ok(named)
        } else {
            Err(SKIPPED_OUTSIDE_ITS_RESOURCE)
        }
    }

    /// The step of rows of a copy between a buffer and a texture of `texel` bytes, at most a row of
    /// the largest side of a texture of the adapter (P53;
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/026-gpu-suite-p1-f2-l-adaptateur-existe-et-n.md`):
    /// a fault before any path blocked, and before the boundary.
    fn row_step_within_side(&self, row_bytes: u64, texel: u64) -> Result<(), SkippedCommand> {
        if row_bytes > texel.saturating_mul(u64::from(self.max_texture_side)) {
            return Err(faulty_command(GpuError::OutOfBounds {
                what: "a step of rows past a row of the largest side of a texture",
            }));
        }
        Ok(())
    }

    /// Encodes a read back into `batch`: its ring and its slot found, its source checked. Its
    /// slot is marked by `mark_read_back`, encoded or skipped.
    fn read_back(
        &self,
        handles: &HandleTable<'_>,
        mut words: t3dd_gpu::CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
        state: &TapeEncoding<'_>,
    ) -> Result<(), SkippedCommand> {
        let (ring, index) = ring_and_slot(&mut words);
        let stale = |error| (SkipReason::StaleHandle, error);
        let read = self.rings.find(ring).map_err(stale)?;
        let ring = held(&read).map_err(stale)?;
        self.read_back_into(handles, ring, index, words, (batch, state))
    }

    /// Marks the slot of the read back `words` names asked, after its command was `encoded` or
    /// skipped, as the reference marks it: a slot the boundary then holds free was never written.
    /// Encoded, it is marked. Skipped, however it was skipped (by its own checks, with a pass
    /// refused, or with its tape), it is marked only when the boundary holds it free, a slot given
    /// up whose writer is done freed first: a slot a writer before still holds, refused
    /// (`gpu.readback_in_use`) or given up while its copy runs, stays unmarked. Nothing for a
    /// ring gone.
    fn mark_read_back(
        &self,
        mut words: t3dd_gpu::CommandWords<'_>,
        encoded: &Result<(), SkippedCommand>,
    ) {
        if matches!(encoded, Err((_, GpuError::ReadbackInUse))) {
            return;
        }
        let (ring, index) = ring_and_slot(&mut words);
        let Ok(read) = self.rings.find(ring) else {
            return;
        };
        let Ok(ring) = held(&read) else {
            return;
        };
        let asked = encoded.is_ok()
            || self
                .bridge()
                .readback_slot_in(ring.native, widen(index))
                .and_then(|slot| self.bridge().readback_slot_free(slot))
                .unwrap_or(false);
        if asked {
            ring.ask(index);
        }
    }

    /// The body of `read_back`, its ring found.
    fn read_back_into(
        &self,
        handles: &HandleTable<'_>,
        ring: &HeldRing,
        index: u32,
        mut words: t3dd_gpu::CommandWords<'_>,
        (batch, state): (&mut bridge::NativeBatch, &TapeEncoding<'_>),
    ) -> Result<(), SkippedCommand> {
        let from = match ReadKind::from_word(words.word()).ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)? {
            ReadKind::Buffer => {
                let (buffer_word, offset, bytes) =
                    words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let (buffer, shape) = self.buffer(handles, buffer_word)?;
                // In the order of the reference: the range inside its buffer, then the use. Its
                // target, a case made for this use alone, is not checked.
                check_inside(offset, bytes, shape.bytes)?;
                check_copy_source(shape.usage.contains(BufferUsage::COPY_SOURCE))?;
                state.check(buffer_word, buffer, Wanted::Read)?;
                bridge::ReadSource::Buffer {
                    buffer,
                    offset,
                    bytes,
                }
            }
            ReadKind::Texture => {
                let (texture, place) = words.region().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let extent = [words.word(), words.word()];
                let declared = TextureFormat::from_word(words.word());
                let row_bytes = words.wide();
                // Every fault before a path blocked, in the order of the reference: the region
                // inside the texture, of its one level and its one layer; the use; the format;
                // the rows on a texel, each as long as a row of the region; the last one whole,
                // inside the slot.
                let named = self.texture_holding(handles, texture, place, extent)?;
                check_copy_source(named.usage.contains(TextureUsage::COPY_SOURCE))?;
                if declared != Some(named.format) {
                    return Err(faulty_command(READ_OF_ANOTHER_FORMAT));
                }
                let texel = named.format.texel_bytes();
                let row = u64::from(extent[0]) * texel;
                // The slot holds what the reader receives, a row per step, the last one whole: a
                // defense, which the recording, refusing first, makes unreachable by a tape
                // recorded.
                let slot_holds = u64::from(extent[1])
                    .checked_mul(row_bytes)
                    .is_some_and(|bytes| bytes <= ring.slot_bytes);
                if row_bytes < row || !row_bytes.is_multiple_of(texel) || !slot_holds {
                    return Err(SKIPPED_OUTSIDE_ITS_RESOURCE);
                }
                self.row_step_within_side(row_bytes, texel)?;
                if named.format.is_depth() {
                    return Err(depth_read_blocked());
                }
                state.check(texture, named.slot, Wanted::Read)?;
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
    /// texel; then the steps of the limits of the profile
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md`
    /// §4), the offset on the step of the copy `to_texture` names and the rows on the step of the
    /// rows, faults before any path blocked; then the step within the largest side (P53).
    fn rows_of(
        &self,
        handles: &HandleTable<'_>,
        (rows, offset, bytes): (HandleWord, u64, u64),
        row_bytes: u64,
        (extent, texel): ([u32; EXTENT_AXES], u64),
        to_texture: bool,
    ) -> Result<(bridge::NativeSlot, BufferShape), SkippedCommand> {
        let (buffer, shape) = self.buffer(handles, rows)?;
        check_inside(offset, bytes, shape.bytes)?;
        check_rows_hold((offset, bytes, row_bytes), (extent, texel))?;
        let steps = self.texel_copy_steps;
        let step = if to_texture {
            steps.to_texture
        } else {
            steps.from_texture
        };
        check_rows_steps((offset, row_bytes), (step, steps.rows), to_texture)?;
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
        (batch, state): (&mut bridge::NativeBatch, &TapeEncoding<'_>),
    ) -> Result<(), SkippedCommand> {
        let (rows, row_bytes) = words.texels().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let (texture, place) = words.region().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let extent = [words.word(), words.word()];
        let destination = self.texture_holding(handles, texture, place, extent)?;
        let row_bytes = u64::from(row_bytes);
        let texel = destination.format.texel_bytes();
        let (source, shape) = self.rows_of(handles, rows, row_bytes, (extent, texel), true)?;
        copy_uses(shape.usage, destination)?;
        if destination.format.is_depth() {
            return Err(depth_copy_blocked());
        }
        state.check(rows.0, source, Wanted::Read)?;
        state.check(texture, destination.slot, Wanted::Write)?;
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
        (batch, state): (&mut bridge::NativeBatch, &TapeEncoding<'_>),
    ) -> Result<(), SkippedCommand> {
        let (texture, place) = words.region().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let (rows, row_bytes) = words.texels().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let extent = [words.word(), words.word()];
        let source = self.texture_holding(handles, texture, place, extent)?;
        let row_bytes = u64::from(row_bytes);
        let texel = source.format.texel_bytes();
        let (destination, shape) =
            self.rows_of(handles, rows, row_bytes, (extent, texel), false)?;
        check_copy_source(source.usage.contains(TextureUsage::COPY_SOURCE))?;
        check_copy_destination(shape.usage.contains(BufferUsage::COPY_DESTINATION))?;
        if source.format.is_depth() {
            return Err(depth_read_blocked());
        }
        state.check(texture, source.slot, Wanted::Read)?;
        state.check(rows.0, destination, Wanted::Write)?;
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
        (batch, state): (&mut bridge::NativeBatch, &TapeEncoding<'_>),
    ) -> Result<(), SkippedCommand> {
        let (from, from_place) = words.region().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let (to, to_place) = words.region().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let extent = [words.word(), words.word()];
        let source = self.texture_holding(handles, from, from_place, extent)?;
        let destination = self.texture_holding(handles, to, to_place, extent)?;
        if source.format != destination.format {
            return Err(faulty_command(COPY_ACROSS_FORMATS));
        }
        check_copy_source(source.usage.contains(TextureUsage::COPY_SOURCE))?;
        copy_into(destination)?;
        check_apart(
            source.slot == destination.slot && places_overlap(from_place, to_place, extent),
        )?;
        if source.format.is_depth() {
            return Err(depth_read_blocked());
        }
        state.check(from, source.slot, Wanted::Read)?;
        state.check(to, destination.slot, Wanted::Write)?;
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
    /// into a buffer a copy writes. Metal fills by a byte: a word whose four bytes differ is a path
    /// blocked until the kernel of fills; an empty range fills nothing.
    fn fill(
        &self,
        handles: &HandleTable<'_>,
        mut words: t3dd_gpu::CommandWords<'_>,
        (batch, state): (&mut bridge::NativeBatch, &TapeEncoding<'_>),
    ) -> Result<(), SkippedCommand> {
        let (target, offset, bytes) = words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
        let value = words.word();
        let (buffer, shape) = self.buffer(handles, target)?;
        check_inside(offset, bytes, shape.bytes)?;
        check_fill(
            offset,
            bytes,
            shape.usage.contains(BufferUsage::COPY_DESTINATION),
        )?;
        state.check(target, buffer, Wanted::Write)?;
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

    /// Encodes one command into `open`: a command of drawing or of compute by the encoding of the
    /// drawing; a copy, its resources tested against the declaration of its pass. Every command
    /// after a refusal of the tape is skipped by it.
    fn encode_command<'r>(
        &self,
        handles: &HandleTable<'_>,
        opcode: Opcode,
        mut words: t3dd_gpu::CommandWords<'r>,
        open: &mut OpenBatch,
        state: &mut TapeEncoding<'r>,
    ) -> Result<(), SkippedCommand> {
        if let Some(refused) = state.refused() {
            return Err(refused);
        }
        let batch = &mut open.batch;
        if is_drawing(opcode) {
            return self.encode_drawing(handles, opcode, words, batch, state);
        }
        // A render pass holds draws alone, on every realization: the boundary would end it.
        if opcode.copies() && state.in_render_pass() {
            return Err(misused_command(COPY_INSIDE_RENDER_PASS));
        }
        // Each copy ends the compute pass open, in its own arm: one list of the copies.
        match opcode {
            Opcode::ChunkEnd | Opcode::Accesses | Opcode::NextPhase => Ok(()),
            Opcode::Cuts => self.cuts(words, batch, state),
            Opcode::CopyBuffer => {
                state.copy_ends_compute();
                let (from, offset, bytes) = words.range().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let to = words.handle().ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)?;
                let to_offset = words.wide();
                // In the order of the reference: the two ranges inside their buffers, the uses,
                // the two ranges apart in one buffer, then their declaration.
                let (source, from_shape) = self.buffer(handles, from)?;
                check_inside(offset, bytes, from_shape.bytes)?;
                let (destination, to_shape) = self.buffer(handles, to)?;
                check_inside(to_offset, bytes, to_shape.bytes)?;
                check_copy_source(from_shape.usage.contains(BufferUsage::COPY_SOURCE))?;
                check_copy_destination(to_shape.usage.contains(BufferUsage::COPY_DESTINATION))?;
                check_apart(source == destination && ranges_overlap(offset, to_offset, bytes))?;
                state.check(from, source, Wanted::Read)?;
                state.check(to, destination, Wanted::Write)?;
                let copy = bridge::BufferCopy {
                    source,
                    source_offset: offset,
                    destination,
                    destination_offset: to_offset,
                    bytes,
                };
                batch.copy_buffer(self.bridge(), &copy).map_err(skip)
            }
            Opcode::CopyTexture => {
                state.copy_ends_compute();
                let open = (batch, &*state);
                match CopyKind::from_word(words.word()).ok_or(SKIPPED_OUTSIDE_ITS_RESOURCE)? {
                    CopyKind::BufferToTexture => self.copy_rows_in(handles, words, open),
                    CopyKind::TextureToBuffer => self.copy_rows_out(handles, words, open),
                    CopyKind::TextureToTexture => self.copy_between_textures(handles, words, open),
                }
            }
            Opcode::FillBuffer => {
                state.copy_ends_compute();
                self.fill(handles, words, (batch, state))
            }
            Opcode::ReadBack => {
                state.copy_ends_compute();
                self.read_back(handles, words, batch, state)
            }
            // Every command of drawing and of compute went to the encoding of the drawing above.
            _ => Err(later(opcode.as_str())),
        }
    }

    /// Encodes the cuts the words of a `Cuts` command carry. Outside a render pass, each is given
    /// to the boundary. Inside one, where a card by tiles takes none, each is kept for the end of
    /// the pass, where the boundary writes it for the passes after; what it orders for the draws of
    /// the pass was written before the pass, or splits it at the next draw
    /// ([`t3dd_gpu::RenderCuts`], spec `331-carte-graphique-metal-dessin-et-calcul` point 20).
    fn cuts(
        &self,
        words: t3dd_gpu::CommandWords<'_>,
        batch: &mut bridge::NativeBatch,
        state: &mut TapeEncoding<'_>,
    ) -> Result<(), SkippedCommand> {
        let in_pass = state.in_render_pass();
        let mut written = None;
        for cut in read_cuts(words) {
            if in_pass {
                state.note_cut(&cut);
            }
            let taken = matches!(cut, SyncCut::Alias { .. });
            if let Some(SyncCut::Stages { before, after, .. }) = cut.by_stages() {
                let after = encoded_pass_kinds(after);
                let cut = bridge::Cut {
                    before: encoded_pass_kinds(before),
                    // The pass that takes a range of a heap waits, never the passes after it.
                    after: match (taken, in_pass) {
                        (false, _) => after,
                        (true, true) => PassKinds::RENDER,
                        (true, false) => after.without(PassKinds::RENDER),
                    },
                };
                // A side of builds alone orders nothing this lot encodes; a cut just written, as
                // several ranges taken at once ask, is written once.
                if cut.before.is_empty() || cut.after.is_empty() || written == Some(cut) {
                    continue;
                }
                written = Some(cut);
                if in_pass {
                    state.hold_cut(cut);
                } else {
                    batch.cut(self.bridge(), &cut).map_err(skip)?;
                }
            }
        }
        Ok(())
    }

    /// Encodes `tape` into `open`, each command skipped counted by its reason; the commands of a
    /// render pass whose opening was skipped are skipped with it. The room of the declaration of
    /// the case `case` is taken for the tape and put back after; the pass the tape opened ends
    /// with it, then the cut kept from inside it is written, unless `share` leaves the pass open
    /// for the next tape: it is given back.
    fn encode_tape(
        &self,
        tape: &CommandTape,
        handles: &HandleTable<'_>,
        (case, open): (u32, &mut OpenBatch),
        share: PassShare,
        report: &mut EncodeReport,
    ) -> Option<CarriedPass> {
        let held = self.batches().cases.get(widen(case));
        // Taken by the one encoding that holds the batch of the case; empty only for a case of
        // no room, which declares nothing.
        let mut room = held.and_then(|held| held.room.pop()).unwrap_or_default();
        let mut state = self.begin_tape(tape, handles, &mut room, share);
        state.marks = core::mem::take(&mut open.marks);
        let mut skipping = false;
        let mut commands = tape.read();
        while let Some((opcode, words)) = commands.next() {
            if opcode == Opcode::BeginRender {
                self.write_marks_ahead(&commands, &mut open.batch, &mut state);
            }
            let encoded = if skipping {
                Err(faulty_command(PASS_COMMAND_REFUSED))
            } else {
                self.encode_command(handles, opcode, words, open, &mut state)
            };
            if opcode == Opcode::ReadBack {
                self.mark_read_back(words, &encoded);
            }
            match encoded {
                Ok(()) => report.commands += 1,
                Err(skipped) => {
                    skipping |= opcode == Opcode::BeginRender;
                    report.count_skip(skipped);
                }
            }
        }
        if state.refused().is_none() && !skipping && tape.cuts_inside().left_to_next_tape() {
            report.count_skip(t3dd_gpu::SKIPPED_CUT_BEFORE_NEXT_TAPE);
        }
        let carried = self
            .end_tape(&mut open.batch, &mut state)
            .unwrap_or_else(|skipped| {
                report.count_skip(skipped);
                None
            });
        open.marks = core::mem::take(&mut state.marks);
        if let Some(held) = held {
            // Its place is empty: the push never fails.
            let _ = held.room.push(room);
        }
        carried
    }

    /// Encodes the tapes of `block` into `open`, in their order, each after the cut `cuts` gives
    /// it. The tapes of one render pass that nothing separates share one pass of the card: the
    /// first opens it, the next ones go on in it, the last ends it (request 106).
    fn encode_block(
        &self,
        block: &[&CommandTape],
        handles: &HandleTable<'_>,
        (case, open): (u32, &mut OpenBatch),
        cuts: &HeadCuts,
        report: &mut EncodeReport,
    ) {
        // Whether the tape after the one of rank `rank` goes on in the pass that one ends with.
        let goes_on = |rank: u32| {
            let pair = block.get(widen(rank)).zip(block.get(widen(rank) + 1));
            pair.is_some_and(|(before, next)| {
                shares_pass(before, next) && cuts.after_of(rank + 1).is_none()
            })
        };
        let mut carried = None;
        for (rank, tape) in (0_u32..).zip(block) {
            if let Some(after) = cuts.after_of(rank) {
                self.head_cut(open, report, after);
            }
            // The tape the pass this one opens goes on to: read by the first of them alone, a
            // tape that goes on opens nothing.
            let mut last = rank;
            while goes_on(last) && (last == rank || carried.is_none()) {
                last += 1;
            }
            let share = PassShare {
                carried: carried.take(),
                left_open: last > rank,
                stores: block
                    .get(widen(last))
                    .is_some_and(|tape| tape.cuts_inside().suspends()),
            };
            carried = self.encode_tape(tape, handles, (case, &mut *open), share, report);
        }
    }

    /// Writes the cut a tape begins with (`HeadCuts`,
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
    /// §3.9): from every stage to the stages of the sorts `after`, whatever its first command; the
    /// boundary writes it by the first command of a sort it holds back, a command of another sort
    /// passing before it. A mark whose sorts have no stage this realization encodes (compute,
    /// before the lot that opens it) is not written, and is no skip. A cut the boundary refuses is
    /// counted as a command skipped.
    fn head_cut(&self, open: &mut OpenBatch, report: &mut EncodeReport, after: PassKinds) {
        let after = encoded_kinds(after);
        if after.is_empty() {
            return;
        }
        let cut = bridge::Cut {
            before: ENCODED_KINDS,
            after,
        };
        match open.batch.cut(self.bridge(), &cut) {
            Ok(()) => {
                #[cfg(test)]
                self.batches()
                    .head_cuts
                    .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            Err(error) => report.count_skip(skip(error)),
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
                setting: GpuPoolSettings::MAX_PER_QUEUE_NAME,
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
                    size: t3dd_base::saturated_u32(exhausted.size),
                },
                bridge::BackgroundRefusal::Refused(error) => self.pool_refusal(queue, error),
            })
            .and_then(|mut pool| {
                self.bridge()
                    .open_batch(&mut pool, BatchKind::Background)
                    .map(|batch| OpenBatch {
                        pool: BatchPool::Background(pool),
                        batch,
                        queue,
                        marks: BatchMarks::default(),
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
            None => Err(BATCH_ON_TWO_THREADS),
        }
    }

    /// Opens a batch of image for `queue` and the part `part` of the image, in a case: the
    /// reserve of the case of image `(queue, region, part)` taken out by its guard for the opening,
    /// then put back
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md`
    /// §4).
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
        match self.bridge().open_batch(&mut reserve, BatchKind::Image) {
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
                    marks: BatchMarks::default(),
                },
            )),
            Err(error) => {
                // The case was free: it goes back as it was.
                let _ = self.batches().free.push(case);
                Err(self.pool_refusal(queue, error))
            }
        }
    }

    /// Gives back the places of the marks of a batch thrown away.
    fn give_marks_back(&self, marks: &BatchMarks) {
        if let Ok(times) = &self.timing {
            times.give_back(marks);
        }
    }

    /// Notes the marks of the batches submitted by `value` on `queue`, in the order of the batches.
    fn note_marks(&self, queue: NativeQueue, value: u64, batches: &mut Vec<BatchMarks>) {
        let Ok(times) = &self.timing else {
            batches.clear();
            return;
        };
        let mut whole = BatchMarks::default();
        for marks in batches.drain(..) {
            times.join(&mut whole, &marks);
        }
        times.note_submitted(queue.0, value, &whole);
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
        for marks in scratch.marks.drain(..) {
            self.give_marks_back(&marks);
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

    /// The refusals of a handle of another sort than its command names: `texture`, a word of a
    /// buffer, read where a texture is named, then `buffer`, a word of a texture, read where a
    /// buffer is named; `None` for a word read as its command names it. A recorded tape always
    /// names each resource by its sort: the encoding keeps the check as a defense, reached here.
    pub(crate) fn other_sort_refusals(
        &self,
        handles: &HandleTable<'_>,
        texture: HandleWord,
        buffer: HandleWord,
    ) -> [Option<SkippedCommand>; 2] {
        [
            self.texture(handles, texture).err(),
            self.buffer(handles, buffer).err(),
        ]
    }

    /// The report of `tapes` encoded into a background batch of `queue`, thrown away after.
    pub(crate) fn encode_report(
        &self,
        tapes: &[&CommandTape],
        handles: &HandleTable<'_>,
        queue: NativeQueue,
    ) -> EncodeReport {
        self.encode_report_holding(tapes, handles, queue, || {})
    }

    /// The report of `tapes` encoded into a background batch of `queue`, thrown away once `held`
    /// ran: `held` runs while the batch, never submitted, still holds what it writes.
    pub(crate) fn encode_report_holding(
        &self,
        tapes: &[&CommandTape],
        handles: &HandleTable<'_>,
        queue: NativeQueue,
        held: impl FnOnce(),
    ) -> EncodeReport {
        let (case, mut open) = self
            .open_background(queue)
            .unwrap_or_else(|error| panic!("a batch opens: {error:?}"));
        let mut report = EncodeReport::default();
        self.encode_block(
            tapes,
            handles,
            (case, &mut open),
            &HeadCuts::NONE,
            &mut report,
        );
        held();
        self.give_marks_back(&open.marks);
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
        self.encode_block(block, handles, (case, &mut open), &cuts, &mut report);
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
        let scratch = cell.pop().ok_or(GpuError::QueueBusy)?;
        let mut held = HeldScratch {
            batches: self.batches(),
            cell,
            scratch: Some(scratch),
        };
        let scratch = held.scratch.as_mut().ok_or(GpuError::QueueBusy)?;
        self.submit_with(queue, batches, waits, scratch)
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
                        self.give_marks_back(&open.marks);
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
        // boundary counts `gpu.device.close_wait_ms` from it
        // (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/024-gpu-annexe-du-10-la-surface-des-crates-f.md`
        // annex of §10, F3).
        self.bridge().note_stop();
        self.watch.cut();
    }

    fn wake_wait(&self) {
        self.watch.wake();
    }

    fn create_readback_ring(&self, slots: u32, slot_bytes: u64) -> Result<ReadRingId, GpuError> {
        let rank = self.rings.free.pop().ok_or(GpuError::TableFull {
            table: "rings of reading back",
            capacity: t3dd_base::saturated_u32(self.rings.cells.len()),
            setting: GpuReadbackSettings::MAX_RINGS_NAME,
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
    /// Lays the declared entry of `batches` into `out` for the boundary
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/024-gpu-annexe-du-10-la-surface-des-crates-f.md`
    /// annex of §10, F18): each access by the slot of the boundary its object holds; each cut of
    /// stages as it is, the other sorts having no meaning under Metal; the queue of each pass, and
    /// of each wait, the first logical queue its native queue serves, so that two logical queues
    /// folded on one native queue are one queue to the boundary. Nothing when the boundary does not
    /// check (no place reserved) or nothing is declared.
    ///
    /// # Errors
    ///
    /// `gpu.stale_handle` for an object gone since the filling of the entry, which the guard of
    /// the list forbids; `gpu.invalid_description` for an entry beyond the places reserved.
    fn translate_declared(
        &self,
        batches: &BatchList,
        waits: &[NativeWait],
        out: &mut DeclaredScratch,
    ) -> Result<(), GpuError> {
        out.clear();
        let declared = batches.declared();
        if declared.is_empty() || out.passes.capacity() == 0 {
            return Ok(());
        }
        let too_many = GpuError::InvalidDescription {
            reason: "a declared entry beyond the places of its queue",
        };
        for (pass, uses, cuts, _) in declared.each_pass() {
            if out.passes.len() == out.passes.capacity()
                || out.accesses.len() + uses.len() > out.accesses.capacity()
                || out.cuts.len() + cuts.len() > out.cuts.capacity()
            {
                return Err(too_many);
            }
            for used in uses {
                // Its word resolved once, at the filling of the entry: the boundary reads the
                // object again by its generation as it judges.
                let slot = self
                    .bridge()
                    .slot_of_packed(used.boundary)
                    .ok_or(GpuError::StaleHandle { object: "resource" })?;
                out.accesses.push(bridge::AccessEntry {
                    resource: slot,
                    stages: used.stages,
                    access: used.accesses,
                    write: used.writes,
                });
            }
            let mut stages = 0;
            for cut in cuts {
                if let Some(SyncCut::Stages {
                    before,
                    after,
                    before_access,
                    after_access,
                }) = cut.by_stages()
                {
                    out.cuts.push(bridge::CutEntry {
                        before,
                        after,
                        before_access,
                        after_access,
                    });
                    stages += 1;
                }
            }
            out.passes.push(bridge::PassEntry {
                queue: self.served_first(pass.queue),
                accesses: t3dd_base::saturated_u32(uses.len()),
                cuts: stages,
            });
        }
        for wait in waits {
            if let Some(queue) = self.first_on(wait.queue.0)
                && out.waits.len() < out.waits.capacity()
            {
                out.waits.push(bridge::WaitEntry {
                    queue,
                    value: wait.value,
                });
            }
        }
        Ok(())
    }

    /// The first logical queue the native queue of `role` serves.
    fn served_first(&self, role: QueueRole) -> QueueRole {
        self.first_on(self.queue_map.native(role).0).unwrap_or(role)
    }

    /// The first logical queue the native queue of rank `native` serves; `None` for a rank no
    /// logical queue is served by.
    fn first_on(&self, native: u32) -> Option<QueueRole> {
        QueueRole::ALL
            .into_iter()
            .find(|role| self.queue_map.native(*role).0 == native)
    }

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
                scratch.marks.push(open.marks);
                scratch.cases.push(case);
            }
        }
        #[cfg(test)]
        assert!(
            !self.batches().panics_next.swap(false, Ordering::AcqRel),
            "a panic of the test"
        );
        // A list without a batch signals its value after its waits: an empty batch carries it.
        let carrier = scratch.batches.is_empty();
        if carrier {
            let (case, open) = self.open_background(queue)?;
            scratch.batches.push(open.batch);
            scratch.pools.push(open.pool);
            scratch.marks.push(open.marks);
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
        if let Err(error) = self.translate_declared(batches, waits, &mut scratch.declared) {
            self.throw_away(scratch);
            let _ = batches.drain();
            return Err(error);
        }
        match self.bridge().submit_declared(
            &mut scratch.batches,
            &scratch.waits,
            &scratch.declared.entry(),
            &mut scratch.spent,
        ) {
            Ok(value) => {
                self.note_marks(queue, value, &mut scratch.marks);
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
                for (((batch, pool), marks), case) in scratch
                    .batches
                    .drain(..)
                    .zip(scratch.pools.drain(..))
                    .zip(scratch.marks.drain(..))
                    .zip(scratch.cases.drain(..))
                {
                    if let Some(held) = self.batches().cases.get(widen(case)) {
                        let _ = held.open.push(OpenBatch {
                            pool,
                            batch,
                            queue,
                            marks,
                        });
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

/// The ring and the slot the words of a read back name first.
fn ring_and_slot(words: &mut t3dd_gpu::CommandWords<'_>) -> (ReadRingId, u32) {
    (ReadRingId::new(words.word(), words.word()), words.word())
}
