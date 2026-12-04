//! The encoding of the first set of commands, the submission and the rings of reading back
//! (`docs/design/gpu.md` §3.9, §3.10, §3.11, §3.13; F13, F15, F16, F18): copies, clears and cuts
//! into a native batch opened in a pool of the boundary, then submitted on its queue.
//!
//! A batch open lives in a case of its own, a queue of one place taken and given back by
//! possession (the batch of the boundary is not `Sync`): the encoding of a block takes it, writes
//! into it and puts it back; the submission takes it out for good. Nothing here waits, locks or
//! allocates once the device is open.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use crossbeam_queue::ArrayQueue;
use t3dd_gpu::{
    BatchKind, BatchList, CommandTape, CopyKind, EncodeReport, GpuError, HandleTable, HandleWord,
    KeptBatch, KeptStale, LoadAction, NativeBatch, NativeQueue, NativeWait, Opcode, ReadKind,
    ReadRingId, Resolved, SkipReason, SlotRead, StageMask, SubmitBackend, SyncCut, WaitOutcome,
    read_cuts,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, refusal};
use crate::table::{Found, Native, widen};

/// Fixed (structure): the reason a command the boundary does not encode yet is skipped with.
const LATER_LOT: &str = "not carried by the boundary of Metal yet";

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
        let per_queue = widen(per_queue.get());
        let count = widen(queues).saturating_mul(per_queue).max(1);
        let free = ArrayQueue::new(count);
        for case in 0..u32::try_from(count).unwrap_or(u32::MAX) {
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

/// A ring of readback slots, as the layer names it.
#[derive(Debug)]
struct RingCell {
    generation: AtomicU32,
    ring: ArcSwapOption<bridge::ReadRingId>,
}

/// The rings of readback slots the layer made, and the buffers of those it let go, which the
/// service point gives back once their epoch is reached.
#[derive(Debug)]
pub(crate) struct ReadRings {
    cells: Box<[RingCell]>,
    free: ArrayQueue<u32>,
    pending: ArrayQueue<bridge::NativeSlot>,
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

    /// The ring of the boundary the layer names `ring`.
    fn find(&self, ring: ReadRingId) -> Result<bridge::ReadRingId, GpuError> {
        let cell = self
            .cells
            .get(widen(ring.rank()))
            .ok_or(GpuError::StaleHandle { object: "a ring" })?;
        if cell.generation.load(Ordering::Acquire) != ring.generation() {
            return Err(GpuError::StaleHandle { object: "a ring" });
        }
        cell.ring
            .load()
            .as_deref()
            .copied()
            .ok_or(GpuError::StaleHandle { object: "a ring" })
    }

    /// Gives back the buffers of the rings let go whose epoch is reached, at the service point.
    pub(crate) fn release_pending(
        &self,
        device: &bridge::BridgeDevice,
        service: &mut bridge::ServicePoint,
    ) {
        for _ in 0..self.pending.len() {
            let Some(slot) = self.pending.pop() else {
                return;
            };
            if let Err(bridge::ReleaseRefusal::NotYet(_)) = service.release(device, slot) {
                // Taken from this queue just now: its place is free.
                let _ = self.pending.push(slot);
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

/// The skip of a command the boundary does not encode yet.
const fn later(capability: &'static str) -> (SkipReason, GpuError) {
    (
        SkipReason::PathBlocked,
        GpuError::PathBlocked {
            capability,
            reason: LATER_LOT,
        },
    )
}

/// The skip of a command whose words do not hold its format.
const OUTSIDE: (SkipReason, GpuError) = (
    SkipReason::Faulty,
    GpuError::OutOfBounds {
        what: "a command outside its format",
    },
);

/// The stages of the boundary a mask of the layer names; compute and builds are of a later lot.
fn pass_stages(mask: StageMask) -> bridge::PassStages {
    let render = StageMask::INDIRECT.0
        | StageMask::VERTEX.0
        | StageMask::FRAGMENT.0
        | StageMask::COLOR_OUTPUT.0
        | StageMask::DEPTH.0;
    let mut stages = bridge::PassStages::default();
    if mask.0 & StageMask::COPY.0 != 0 {
        stages = stages.with(bridge::PassStages::COPY);
    }
    if mask.0 & render != 0 {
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
    ) -> Result<arc_swap::Guard<Option<Arc<Native>>>, (SkipReason, GpuError)> {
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

    /// The slot of the buffer a handle word names.
    fn buffer(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
    ) -> Result<bridge::NativeSlot, (SkipReason, GpuError)> {
        match self.named(handles, word)?.as_deref() {
            Some(Native::Buffer { slot }) => Ok(*slot),
            Some(Native::Ring { ring }) => Ok(ring.slot()),
            _ => Err((
                SkipReason::Faulty,
                GpuError::UsageMismatch {
                    what: "a buffer named by a texture's handle",
                },
            )),
        }
    }

    /// The slot and the extent of the texture a handle word names.
    fn texture(
        &self,
        handles: &HandleTable<'_>,
        word: HandleWord,
    ) -> Result<(bridge::NativeSlot, [u32; 2], t3dd_gpu::TextureFormat), (SkipReason, GpuError)>
    {
        match self.named(handles, word)?.as_deref() {
            Some(Native::Texture {
                slot,
                extent,
                format,
                ..
            }) => Ok((*slot, *extent, *format)),
            _ => Err((
                SkipReason::Faulty,
                GpuError::UsageMismatch {
                    what: "a texture named by a buffer's handle",
                },
            )),
        }
    }

    /// Encodes one command into `open`.
    fn encode_command(
        &self,
        handles: &HandleTable<'_>,
        opcode: Opcode,
        mut words: t3dd_gpu::CommandWords<'_>,
        open: &mut OpenBatch,
    ) -> Result<(), (SkipReason, GpuError)> {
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
                    source: self.buffer(handles, from)?,
                    source_offset: offset,
                    destination: self.buffer(handles, to)?,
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
                let ((rows, offset, _), row_bytes) = words.texels().ok_or(OUTSIDE)?;
                let (texture, place) = words.region().ok_or(OUTSIDE)?;
                let extent = [words.word(), words.word()];
                let (destination, whole, _) = self.texture(handles, texture)?;
                if place != [0; 4] || extent != whole {
                    return Err(later("copy_texture_region"));
                }
                let copy = bridge::BufferToTexture {
                    source: self.buffer(handles, rows)?,
                    source_offset: offset,
                    bytes_per_row: u64::from(row_bytes),
                    destination,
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
                for _ in 0..colours {
                    let ((target, place), load, _stored) = words.attachment().ok_or(OUTSIDE)?;
                    let (slot, _, _) = self.texture(handles, target)?;
                    if place != [0; 4] {
                        return Err(later("attachment_place"));
                    }
                    if let LoadAction::Clear(colour) = load {
                        batch
                            .clear(&self.bridge, slot, colour.map(f64::from))
                            .map_err(skip)?;
                    }
                }
                Ok(())
            }
            Opcode::ReadBack => {
                let ring = ReadRingId::new(words.word(), words.word());
                let index = words.word();
                let ring = self
                    .rings
                    .find(ring)
                    .map_err(|error| (SkipReason::StaleHandle, error))?;
                let slot = self
                    .bridge
                    .readback_slot_in(ring, widen(index))
                    .map_err(skip)?;
                let from = match ReadKind::of(words.word()).ok_or(OUTSIDE)? {
                    ReadKind::Buffer => {
                        let (buffer, offset, bytes) = words.range().ok_or(OUTSIDE)?;
                        bridge::ReadSource::Buffer {
                            buffer: self.buffer(handles, buffer)?,
                            offset,
                            bytes,
                        }
                    }
                    ReadKind::Texture => {
                        let (texture, place) = words.region().ok_or(OUTSIDE)?;
                        let extent = [words.word(), words.word()];
                        let _format = words.word();
                        let row_bytes = words.wide();
                        let (slot, whole, format) = self.texture(handles, texture)?;
                        let tight = u64::from(whole[0]) * format.texel_bytes();
                        if place != [0; 4] || extent != whole || row_bytes != tight {
                            return Err(later("read_back_texture_region"));
                        }
                        bridge::ReadSource::Texture { texture: slot }
                    }
                };
                batch.read_back(&self.bridge, from, slot).map_err(skip)
            }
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
                bridge::BackgroundRefusal::Refused(error) => refusal(error),
            })
            .and_then(|mut pool| {
                self.bridge
                    .open_batch(&mut pool, bridge::BatchKind::Background)
                    .map(|batch| OpenBatch { pool, batch, queue })
                    .map_err(refusal)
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

impl SubmitBackend for MetalDevice {
    fn encode(
        &self,
        block: &[&CommandTape],
        handles: &HandleTable<'_>,
        _part: u32,
        out: &mut NativeBatch,
    ) -> EncodeReport {
        let mut report = EncodeReport::default();
        // The reserves of an image wait for the decision on their cases (stop of the author of
        // `metal-L1`, `docs/design/gpu.md` amendment 10 line 218): an image batch is refused.
        if out.kind() == BatchKind::Image {
            report.refused = Some(GpuError::PathBlocked {
                capability: "image_batch",
                reason: LATER_LOT,
            });
            return report;
        }
        let (case, mut open) = match out.named() {
            None => match self.open_background(out.queue()) {
                Ok((case, open)) => {
                    let filled = out.fill(case, self.batches.generation(case), self.batches.device);
                    if let Err(error) = filled {
                        report.refused = Some(error);
                        return report;
                    }
                    (case, open)
                }
                Err(error) => {
                    report.refused = Some(error);
                    return report;
                }
            },
            Some((case, generation, device)) => {
                let held = match self.batches.case(case, generation, device) {
                    Ok(held) => held,
                    Err(error) => {
                        report.refused = Some(error);
                        return report;
                    }
                };
                match held.open.pop() {
                    Some(open) if open.queue == out.queue() => (case, open),
                    Some(open) => {
                        let _ = held.open.push(open);
                        report.refused = Some(GpuError::UsageMismatch {
                            what: "a batch continued on another queue",
                        });
                        return report;
                    }
                    None => {
                        report.refused = Some(GpuError::UsageMismatch {
                            what: "a batch encoded by two threads at once",
                        });
                        return report;
                    }
                }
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
        Err(GpuError::PathBlocked {
            capability: "kept_tape",
            reason: LATER_LOT,
        })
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
        Err(KeptStale::Refused(GpuError::PathBlocked {
            capability: "kept_tape",
            reason: LATER_LOT,
        }))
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
        let made = self
            .bridge
            .create_readback_ring(widen(slots), slot_bytes)
            .map_err(refusal);
        let (Ok(ring), Some(cell)) = (made, self.rings.cells.get(widen(rank))) else {
            let _ = self.rings.free.push(rank);
            return Err(made
                .err()
                .unwrap_or(GpuError::OutOfBounds { what: "a ring" }));
        };
        cell.ring.store(Some(Arc::new(ring)));
        Ok(ReadRingId::new(
            rank,
            cell.generation.load(Ordering::Acquire),
        ))
    }

    fn release_readback_ring(&self, ring: ReadRingId) -> Result<(), GpuError> {
        let native = self.rings.find(ring)?;
        self.bridge.release_readback_ring(native).map_err(refusal)?;
        if let Some(cell) = self.rings.cells.get(widen(ring.rank())) {
            cell.ring.store(None);
            cell.generation.fetch_add(1, Ordering::Release);
            let _ = self.rings.free.push(ring.rank());
        }
        // Its places hold every ring: the push never fails.
        let _ = self.rings.pending.push(native.buffer_slot());
        Ok(())
    }

    fn read_slot(
        &self,
        ring: ReadRingId,
        slot: u32,
        read: &mut dyn FnMut(&[u8]),
    ) -> Result<SlotRead, GpuError> {
        let native = self.rings.find(ring)?;
        let slot = self
            .bridge
            .readback_slot_in(native, widen(slot))
            .map_err(refusal)?;
        match self.bridge.try_take(slot).map_err(refusal)? {
            bridge::ReadOutcome::Ready(mapped) => {
                read(mapped.bytes());
                Ok(SlotRead::Read)
            }
            bridge::ReadOutcome::NotYet => Ok(SlotRead::NotYet),
        }
    }

    fn abandon_slot(&self, ring: ReadRingId, slot: u32) -> Result<(), GpuError> {
        let native = self.rings.find(ring)?;
        let slot = self
            .bridge
            .readback_slot_in(native, widen(slot))
            .map_err(refusal)?;
        self.bridge.abandon(slot).map_err(refusal)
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
            return Err(GpuError::PathBlocked {
                capability: "kept_tape",
                reason: LATER_LOT,
            });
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
                for mut batch in batches.drain() {
                    let _ = batch.take();
                }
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
                self.throw_away(scratch);
                for mut batch in batches.drain() {
                    let _ = batch.take();
                }
                Err(refusal(error))
            }
        }
    }
}
