//! Command pools, native batches, their commands and their submission (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/006-gpu-bandes-de-commandes-enregistrer-e.md`
//! §3.10, §3.11; F15, F16a, F16h, F16i, F16o, F18 of the audit: P37, P38, P40, P53 to P57, P67 to
//! P69, P72 to P75, P208, P209; the marks P173 and P174 of the `unsafe` of structure).
//!
//! - A [`CommandPool`] is owned by one worker. It keeps the **parts** of its batches, made once
//!   and moved whole, by one pointer, from the pool to the batch, from the batch to its
//!   submission, and back to the pool ([`CommandPool::recycle`]): the command buffer, its pass
//!   descriptor and, under Metal 4, its command allocator; the head of the chain of the readback
//!   slots it writes; the counts of the device's epochs and readback slots the batch uses. Nothing
//!   is allocated, and no shared count is touched, per batch. A spent batch that dies anywhere but
//!   in a `recycle` to its pool sends its parts home by the pool's box of one place: a pool has one
//!   set of parts, at home, out, or in that box.
//! - Under Metal 4, the allocator is reset only while its parts are in hand, so while no batch of
//!   them is open, and once Metal is done with their last submission, noted at that submission
//!   (P38): the mark of the commit feedback that submission noted returned its value, and, for
//!   parts that presented an image, the GPU reached it too. The value the GPU reached alone does
//!   not say Metal gave the memory of the command buffer back to its allocator. Under Metal 3,
//!   which resets nothing, the value reached. Parts given back to another pool are refused
//!   (`gpu.pool_mismatch`).
//! - A [`NativeBatch`] holds its parts and its epoch guard. It is `Send` and not `Sync`: one
//!   worker encodes it, then the submission takes it (P69, P173).
//! - Each command checks its slots (alive, of this device, of their generation, in the batch's
//!   guard: P68), their uses and their ranges (P53 to P57) before its native call, and reads each
//!   object for that call alone (invariant 5 (b)).
//! - [`crate::BridgeDevice::submit`] takes the queue's token (P75), signals the value the
//!   boundary gives (P73), records it, then closes the guard (§3.12 point 3).

use core::cell::Cell;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use block2::RcBlock;
use crossbeam_queue::ArrayQueue;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSRange;
use objc2_metal::{
    MTL4CommandAllocator, MTL4CommandBuffer, MTL4CommandEncoder, MTL4CommandQueue,
    MTL4CommitFeedback, MTL4CommitOptions, MTL4ComputeCommandEncoder, MTL4RenderCommandEncoder,
    MTL4RenderPassDescriptor, MTLBlitCommandEncoder, MTLBlitPassDescriptor, MTLBuffer,
    MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLDrawable,
    MTLEvent, MTLFence, MTLLoadAction, MTLOrigin, MTLRenderCommandEncoder,
    MTLRenderPassColorAttachmentDescriptor, MTLRenderPassDescriptor, MTLSharedEvent, MTLSize,
    MTLStoreAction, MTLTexture,
};

use crate::access::SubmitEntry;
use crate::cut::{Cut, PassKinds};
use crate::device::{BridgeDevice, DeviceId};
use crate::epoch::{BatchKind, EpochGuard, Epochs, KeptObjects, KeptVerifyError};
use crate::event::QueueEvents;
use crate::memory::{
    BufferObject, BufferUsage, MemoryKind, NativeObject, TextureObject, TextureUsage,
};
use crate::pool::InFlightParts;
use crate::queue::{
    FeedbackMark, FeedbackMarks, NOTHING_SUBMITTED, NativeQueue, NativeWait, PoolPlace,
    QueueObject, SubmitToken, feedback_block_work,
};
use crate::readback::{ReadChain, ReadSlot};
use crate::surface::{BridgeSurface, FinalCopy, PresentedImage, SurfaceImage};
use crate::table::{NativeRead, NativeSlot};
use crate::{BridgeError, keep_forever};

/// Fixed (standard): the multiple of bytes the offsets and the size of a copy between buffers keep
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9; page `copy(from:sourceOffset:to:destinationOffset:size:)`: "on
/// macOS … a multiple of 4, but any value on iOS and tvOS", read on 2026-11-27). The strictest
/// value holds everywhere: a binary built for iOS may run on macOS.
pub(crate) const APPLE_BUFFER_COPY_ALIGNMENT: u64 = 4;

/// Fixed (standard): the multiple of bytes the offset in the buffer of a copy from a texture to a
/// buffer keeps, on top of the size of a pixel (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9; *Metal Feature Set
/// Tables*, page 8, "Buffer alignment for copying an existing texture to a buffer": 16 bytes,
/// Apple3 to Apple11, read). Public: the backend gives it as the step of the offset of a copy from
/// a texture to a buffer of its limits
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md`
/// §4).
pub const APPLE_TEXTURE_TO_BUFFER_ALIGNMENT: u64 = 16;

/// Fixed (standard): the multiple of bytes the start and the length of the range of a fill keep
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md`
/// §4; page `fillBuffer(_:range:value:)`: "on macOS … a multiple of 4", read on 2026-12-01). The
/// strictest value holds everywhere: a binary built for iOS may run on macOS.
const APPLE_BUFFER_FILL_ALIGNMENT: u64 = 4;

/// Fixed (standard): the color targets of one render pass descriptor (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9;
/// *Metal Feature Set Tables*, page 8, "Maximum number of color render targets per render pass
/// descriptor": 8, Apple2 to Apple11, read); it bounds the index of an attachment (P40). Public:
/// the backend bounds the color attachments of a pass by it
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/026-gpu-suite-p1-f2-l-adaptateur-existe-et-n.md`
/// P40).
pub const APPLE_COLOR_TARGETS_PER_PASS: usize = 8;

/// Fixed (structure): the axes of a texel of a 2D texture, column then row: the length of an
/// origin and of an extent of a copy.
const TEXEL_AXES: usize = 2;

/// Fixed (structure): the color attachment a clearing pass writes: the first.
const CLEARED_ATTACHMENT: usize = 0;

// P40: the index of the attachment is inside the color targets of a pass.
const _: () = assert!(CLEARED_ATTACHMENT < APPLE_COLOR_TARGETS_PER_PASS);

/// Fixed (structure): the slice of a 2D texture, which has one.
const ONLY_SLICE: usize = 0;

/// Fixed (structure): the level of the 2D textures of the crate, which have one.
const ONLY_LEVEL: usize = 0;

/// Fixed (structure): the depth of a 2D texture, in texels.
const ONE_DEEP: usize = 1;

/// Fixed (format): the channels of a clearing color: red, green, blue, alpha.
const COLOR_CHANNELS: usize = 4;

/// A clearing color: red, green, blue, alpha.
pub type ClearColor = [f64; COLOR_CHANNELS];

/// The pass of copy open in a batch: copies follow each other in one pass.
#[derive(Debug)]
enum CopyEncoder {
    Metal4(Retained<ProtocolObject<dyn MTL4ComputeCommandEncoder>>),
    Metal3(Retained<ProtocolObject<dyn MTLBlitCommandEncoder>>),
}

impl CopyEncoder {
    fn end(self) {
        match self {
            Self::Metal4(encoder) => encoder.endEncoding(),
            Self::Metal3(encoder) => encoder.endEncoding(),
        }
    }
}

/// The render pass open in a batch: a clearing pass stays open until the next command or the end of
/// the batch, which ends it; a pass of drawing, until [`NativeBatch::end_render`] or the next
/// command of another pass. No cut is ever written inside it: a cut after it is written at the
/// start of the pass that follows (P139).
#[derive(Debug)]
pub(crate) enum RenderEncoder {
    Metal4(Retained<ProtocolObject<dyn MTL4RenderCommandEncoder>>),
    Metal3(Retained<ProtocolObject<dyn MTLRenderCommandEncoder>>),
}

impl RenderEncoder {
    fn end(self) {
        match self {
            Self::Metal4(encoder) => encoder.endEncoding(),
            Self::Metal3(encoder) => encoder.endEncoding(),
        }
    }
}

/// The native parts of a batch, of one path: its queue, its command buffer, its pass descriptor
/// and, under Metal 4, its command allocator; under Metal 3, the fence of its queue.
#[derive(Debug)]
pub(crate) enum Parts {
    Metal4 {
        /// The queue the batch is submitted on; `objc2-metal` marks it `Send` and `Sync`.
        queue: Retained<ProtocolObject<dyn MTL4CommandQueue>>,
        /// The allocator of the command buffer's memory (P174).
        allocator: Retained<ProtocolObject<dyn MTL4CommandAllocator>>,
        /// The command buffer, begun again at each opening.
        buffer: Retained<ProtocolObject<dyn MTL4CommandBuffer>>,
        pass: Retained<MTL4RenderPassDescriptor>,
        /// The pass's cleared attachment, its actions set once.
        attachment: Retained<MTLRenderPassColorAttachmentDescriptor>,
        /// The options of the commits these parts are first of, their block of feedback, and the
        /// mark their last submission noted.
        feedback: CommitFeedback,
        /// The argument tables of the passes of render and of compute, made with the parts, off the
        /// image, and kept by them from batch to batch (P179 held by P173;
        /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
        /// §14, lot `metal-pont-dessin`).
        tables: crate::argument_table::ArgumentTables,
    },
    Metal3 {
        /// The queue the batch is submitted on; `objc2-metal` marks it `Send` and `Sync`.
        queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
        /// The command buffer of the open batch, or of the last one: a command buffer of Metal 3
        /// is committed once, so each opening makes a new one, which replaces this one; none
        /// before the first opening, so that no command buffer is made for nothing.
        buffer: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
        /// The command buffer that holds only the waits of the last submission these parts were
        /// first of, committed just before them (P74), held until their value.
        wait_buffer: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
        pass: Retained<MTLRenderPassDescriptor>,
        /// The pass's cleared attachment, its actions set once.
        attachment: Retained<MTLRenderPassColorAttachmentDescriptor>,
        /// The fence of the queue, owned by the device and retained once with the parts: every
        /// pass updates it as it ends, the pass after a cut waits for it (P139). `objc2-metal`
        /// marks it `Send` and `Sync` (Apple declares it `Sendable`).
        fence: Retained<ProtocolObject<dyn MTLFence>>,
    },
}

/// The type of the block of a commit feedback, as Metal takes it.
type FeedbackFn = dyn Fn(NonNull<ProtocolObject<dyn MTL4CommitFeedback>>);

/// The commit feedback of a set of parts of Metal 4 (§3.10, P208, P209): the options a commit
/// these parts are first of is made with, the block set on them before each such commit, and the
/// marks.
pub(crate) struct CommitFeedback {
    /// Made with the parts, off the image; used by their one holder, the submission, under the
    /// queue's token (P208).
    options: Retained<MTL4CommitOptions>,
    /// Set on `options` by each commit that takes them, just before it (P209); held here, so that
    /// nothing rests on a copy of it by Metal.
    block: RcBlock<FeedbackFn>,
    /// The place of the parts' pool, held by the parts as by their pool, never read: the mark the
    /// commits they are first of arm, which no other parts arm while these live.
    _place: Arc<PoolPlace>,
    /// The table of the marks of the parts' queue and the index of their place, the same as the
    /// place's, copied here on purpose: the checks of an image, the commits and the submission read
    /// them in this structure, one memory read less than through the place.
    marks: FeedbackMarks,
    index: usize,
    /// The mark the last submission of these parts noted: the place of the first batch of their
    /// commit; an ordinary integer, written under the queue's token.
    noted: Cell<usize>,
}

impl CommitFeedback {
    /// Whether Metal is done with the commit of `value` these parts were last in: one atomic read
    /// of the mark noted.
    #[inline]
    fn returned(&self, value: u64) -> bool {
        self.marks
            .get(self.noted.get())
            .is_some_and(|mark| mark.returned(value))
    }

    /// Whether a commit made with these parts' options awaits its feedback: Metal may still call
    /// their block.
    fn awaited(&self) -> bool {
        self.mark().is_some_and(FeedbackMark::awaits_feedback)
    }

    /// The mark of the parts' place.
    #[inline]
    fn mark(&self) -> Option<&FeedbackMark> {
        self.marks.get(self.index)
    }

    /// Keeps the options and the block until the end of the process: Metal may still call the
    /// block (P209). The objects kept.
    fn keep(&self) -> usize {
        keep_forever(&self.options);
        let _kept: *mut block2::Block<FeedbackFn> = RcBlock::into_raw(RcBlock::clone(&self.block));
        FEEDBACK_OBJECTS
    }

    /// The same commit feedback, held a second time: one count more of the options, of the block,
    /// of the place and of the table of the marks; no message, no allocation.
    fn retained_again(&self) -> Self {
        Self {
            options: Retained::clone(&self.options),
            block: RcBlock::clone(&self.block),
            _place: Arc::clone(&self._place),
            marks: Arc::clone(&self.marks),
            index: self.index,
            noted: Cell::new(self.noted.get()),
        }
    }
}

impl core::fmt::Debug for CommitFeedback {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("CommitFeedback")
            .field("place", &self.index)
            .field("noted", &self.noted.get())
            .finish()
    }
}

/// Fixed (structure): the native objects of the commit feedback of a set of parts: the options and
/// the block.
pub(crate) const FEEDBACK_OBJECTS: usize = 2;

/// Fixed (structure): the native objects that hold the commands of a set of parts of Metal 4: the
/// allocator and the command buffer.
pub(crate) const METAL4_COMMAND_OBJECTS: usize = 2;

/// The native parts of one batch and its open pass, moved between threads (P173, P174).
#[derive(Debug)]
pub(crate) struct BatchNative {
    pub(crate) parts: Parts,
    /// The pass of copy open, if any; never open with another pass.
    copy: Option<CopyEncoder>,
    /// The render pass open, if any; never open with another pass.
    pub(crate) render: Option<RenderEncoder>,
    /// The pass of compute open, if any; never open with another pass.
    pub(crate) compute: Option<crate::compute::ComputeEncoder>,
    /// What the commands of the open pass of drawing or of compute are checked against: its
    /// targets, its pipeline, its push data.
    pub(crate) work: crate::draw::OpenWork,
    /// The targets of the last pass of drawing opened.
    pub(crate) targets: crate::draw::OpenTargets,
    /// The resources the next pass, then the open pass, declares (§3.9, "Ce que l'encodage
    /// vérifie en plus"), which its targets and its indirect arguments are tested against.
    pub(crate) declared: crate::draw::Declared,
    /// The cut given and not yet written, for the next command of the work it holds back: under
    /// Metal 3, at the start of its pass; under Metal 4, at the start of its pass, or before it in
    /// the open pass of copy.
    cut: Option<Cut>,
    /// What the cuts written inside the open pass of copy or of compute ordered of its own commands:
    /// the barrier of an encoder holds back that encoder alone, so the pass writes it for the passes
    /// after it as it ends (Metal 4).
    cut_in_pass: Option<Cut>,
    /// Whether a pass of the batch was opened.
    opened_a_pass: bool,
    /// Whether the first pass of the batch waited for a cut, given before it (§3.9): the cut
    /// orders every pass the queue ran before, so the submission drops a wait towards the batch's
    /// own queue. A cut never written (no pass, or a first pass of other work) drops nothing.
    began_with_cut: bool,
    /// The native messages written to order the passes of the batch (the updates and the waits
    /// of the fence, the barriers), for the tests.
    #[cfg(test)]
    cut_messages: u32,
    /// The waits of the chain of the passes of Metal 3 written, for the tests.
    #[cfg(test)]
    chain_waits: u32,
    /// The next encoder is refused as Metal refuses one, by giving none: the point the tests
    /// inject that refusal at, before the native call (§12).
    #[cfg(test)]
    refuse_next_encoder: bool,
}

// SAFETY: P173 — "only one thread of the processor may access a command buffer at a time" (Metal
// programming guide, read). The mark covers every part of one batch: its command buffer, the
// command buffer of the waits of Metal 3, the pass descriptor and its color attachment, the open
// pass of copy, render pass or pass of compute, under Metal 4 its two argument tables (P179, which
// Apple does not mark `Sendable`: one thread uses them, the holder of the parts), and the queue
// and the fence (which `objc2-metal` marks `Send` and
// `Sync` itself); under Metal 4, the options of the commits of the parts and their block of
// feedback, whose closure is `Send + Sync + 'static` and which Metal calls by its own reference
// (P208, P209). They are owned by one batch, which one worker encodes, then moves whole to the
// submission, or by one pool, which one worker owns; or, for parts let go before they were free to
// reopen, held a second time (a count more of each object, which the runtime takes and gives back
// atomically), as their first holder dies, by the guard of their device, which sends them no
// message and only lets them go once free, or keeps them. P174 — not verified (Apple's rule on an
// allocator used from several threads is not read): the allocator of Metal 4 moves with them, and
// only their owner calls it, at the opening of a batch. They move between threads; nothing shares
// them by reference, so no `Sync`.
unsafe impl Send for BatchNative {}

/// Fixed (structure): the sets of parts of a pool, and so the places of its box: one.
const PARTS_PER_POOL: usize = 1;

/// What a pool shares with the parts of its batches: whether its parts are out, and the box its
/// parts come home by. The parts hold it by a weak reference: no cycle.
#[derive(Debug)]
struct PoolShared {
    /// Whether the parts of the pool are out, in a batch open or submitted and not given back yet:
    /// raised by the opening of a batch, lowered by their return to the pool, by the pool's owner
    /// alone, or, on any thread, by their push into `returned` or the death of their open batch.
    parts_out: AtomicBool,
    /// The parts of a spent batch that died anywhere but in a `recycle` to this pool, until the
    /// pool, with no parts at home, takes them. Reserved at the pool's creation; never full, since
    /// the pool has one set of parts.
    returned: ArrayQueue<Box<BatchParts>>,
    /// Under Metal 4, the pool's place among the places of its queue, the mark of the commit
    /// feedback of its parts; held by this and by each set of its parts, it is given back once the
    /// last of them dies, whatever splits its owner or outlives it.
    place: Option<Arc<PoolPlace>>,
    /// The sets of parts made for the pool, for the tests.
    #[cfg(test)]
    sets_made: core::sync::atomic::AtomicUsize,
}

/// The parts of one batch: made once per pool, moved pool → batch → submission → pool.
#[derive(Debug)]
pub(crate) struct BatchParts {
    queue: NativeQueue,
    pub(crate) native: BatchNative,
    /// The chain of the readback slots the batch writes, and the device's slots.
    readbacks: ReadChain,
    /// What the pool that made the parts shares with them: the parts are of that pool alone, and
    /// go home by its box. Weak: a pool dead before its parts lets them die alone.
    lease: Weak<PoolShared>,
    /// The shared event of the parts' queue, which they signal and read their value on;
    /// `objc2-metal` marks it `Send` and `Sync`.
    event: Retained<ProtocolObject<dyn MTLSharedEvent>>,
    /// The device's epochs, lent to the guard of the open batch and given back at its closing.
    epochs: Option<Arc<Epochs>>,
    /// Whether the command buffer is begun and not committed: a batch of these parts is open.
    open: bool,
    /// Whether the times of the submission of the open batch are asked.
    timed: bool,
    /// The value the last submission of these parts signals, noted at that submission.
    value: u64,
    /// The image of a surface the open batch presents, and the time aimed at, if any: let go
    /// with the batch thrown away, it goes back to its surface, held (P150).
    presenting: Option<(SurfaceImage, Option<f64>)>,
    /// The drawable the last submission of these parts presented: kept until the GPU reached
    /// their value, never given back to its surface as an image to present (P153); then sent
    /// back to it, to be kept until its time (P149).
    shown: Option<PresentedImage>,
    /// The guard of the device that holds parts let go in play before they are free, and its
    /// counts (`gpu.pool_dropped_in_flight` in play, the objects kept at close once its
    /// destruction began), reached by their death alone.
    in_flight_parts: Arc<InFlightParts>,
    /// The event a hold of a test of another crate makes the batch of these parts wait for
    /// ([`NativeBatch::hold_until_released`]): kept until the parts reopen, the GPU past it, or
    /// with them until the end of the process if the destruction of the device keeps them, since
    /// nothing written says a queue of Metal 4 retains it (P184).
    #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
    held: Option<Retained<ProtocolObject<dyn MTLSharedEvent>>>,
}

impl BatchParts {
    /// Begins the command buffer of a new batch (P38): under Metal 4, resets the allocator and
    /// begins the command buffer with it; under Metal 3, makes a new command buffer. The caller
    /// holds the parts, and they are free to reopen ([`BatchParts::free_to_reopen`]). No wait: the
    /// waits are given at the submission (P74).
    fn begin(&mut self) -> Result<(), BridgeError> {
        self.native.reset();
        // The GPU passed the wait of the hold: its event may go.
        #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
        {
            self.held = None;
        }
        // The GPU reached the value of the submission that presented it: back to its surface.
        if let Some(shown) = self.shown.take() {
            shown.done();
        }
        match &mut self.native.parts {
            Parts::Metal4 {
                allocator, buffer, ..
            } => {
                // Nothing the allocator holds is open or in flight: its parts are in hand, so no
                // batch of them is open, and Metal gave the feedback of their last commit (P38).
                allocator.reset();
                buffer.beginCommandBufferWithAllocator(allocator);
            }
            Parts::Metal3 { queue, buffer, .. } => {
                // Given to be released later: the pool of the call (P181).
                let made = queue.commandBuffer().ok_or(BridgeError::NativeRefused)?;
                *buffer = Some(made);
            }
        }
        self.open = true;
        self.timed = false;
        Ok(())
    }

    /// Whether `wait`, of a submission these parts are first of, is dropped: a wait towards the
    /// batch's own queue (a queue folded on another) when the batch began with a cut, which orders
    /// every pass the queue ran before; else kept, an event wait, right and slower (§3.9).
    #[inline]
    fn drops(&self, wait: &NativeWait) -> bool {
        wait.queue == self.queue && self.native.began_with_cut
    }

    /// Under Metal 3, the command buffer that holds only the waits of a submission these parts
    /// are first of, made and written **before the queue's token is taken** (§10 invariant 6):
    /// Metal makes a command buffer of a queue only once one of the queue is free, and holds the
    /// calling thread until then (Apple, `makeCommandBuffer()`), a wait that must never hold the
    /// token, or every other submitter of the queue would be refused by `gpu.queue_busy` while
    /// the GPU is behind. Made, it is not enqueued: its place in the queue is its commit, under
    /// the token ([`BatchParts::commit_waits`]). None under Metal 4 (the queue itself waits, under
    /// the token), and when every wait is dropped. Refused when Metal makes no command buffer
    /// (`gpu.native_refused`): nothing native was done.
    ///
    /// Cost: for a submission that waits, one command buffer made (the pool of the call, P181)
    /// and one message per wait kept; a submission refused afterwards lets it go uncommitted.
    fn write_waits(
        &self,
        waits: &[NativeWait],
        events: &QueueEvents,
    ) -> Result<Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>, BridgeError> {
        let Parts::Metal3 { queue, .. } = &self.native.parts else {
            return Ok(None);
        };
        if waits.iter().all(|wait| self.drops(wait)) {
            return Ok(None);
        }
        // Given to be released later: the pool of the call (P181).
        let made = queue.commandBuffer().ok_or(BridgeError::NativeRefused)?;
        for wait in waits.iter().filter(|wait| !self.drops(wait)) {
            if let Some(other) = events.event(wait.queue) {
                made.encodeWaitForEvent_value(ProtocolObject::from_ref(other), wait.value);
            }
        }
        Ok(Some(made))
    }

    /// The waits of a submission these parts are first of, before any batch of it is committed
    /// (P74): under Metal 4, the queue waits each, for the command buffers committed after; under
    /// Metal 3, `written`, the command buffer that holds only the waits, made before the token
    /// ([`BatchParts::write_waits`]), is committed, and kept by these parts until their value. A
    /// wait towards the batch's own queue that is kept is counted (§3.9). Each wait was checked
    /// against this device's queues. The caller holds the queue's token; nothing here waits.
    ///
    /// The event a wait or a signal names lives until the end of that wait or signal (P184): a
    /// command buffer of Metal 3 is made with retained references, and holds what it names until it
    /// completes; that a command buffer of Metal 4 or a queue of Metal 4 retains it is not
    /// written, so the rule does not lean on either, and holds on both paths. Every event awaited
    /// here, and every event a batch signals, is a queue's, owned by the device, which gives it
    /// back only after the one wait of its destruction, and keeps it otherwise (F3); a batch let go
    /// in flight lets no event go; no event comes from the caller.
    fn commit_waits(
        &mut self,
        waits: &[NativeWait],
        events: &QueueEvents,
        own_waits_kept: &AtomicU64,
        written: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    ) {
        if !self.native.began_with_cut && waits.iter().any(|wait| wait.queue == self.queue) {
            own_waits_kept.fetch_add(1, Ordering::Relaxed);
        }
        if let Parts::Metal4 { queue, .. } = &self.native.parts {
            for wait in waits.iter().filter(|wait| !self.drops(wait)) {
                if let Some(other) = events.event(wait.queue) {
                    queue.waitForEvent_value(ProtocolObject::from_ref(other), wait.value);
                }
            }
        }
        if let (Parts::Metal3 { wait_buffer, .. }, Some(made)) = (&mut self.native.parts, written) {
            made.commit();
            *wait_buffer = Some(made);
        }
    }

    /// Ends the batch for its commit: its open pass and, under Metal 4, its command buffer.
    fn end(&mut self) {
        self.native.end_pass();
        if let Parts::Metal4 { buffer, .. } = &self.native.parts {
            buffer.endCommandBuffer();
        }
    }

    /// The event the batch signals: its queue's.
    fn event(&self) -> &ProtocolObject<dyn MTLEvent> {
        ProtocolObject::from_ref(&*self.event)
    }

    /// Whether a batch may open with these parts (P38): under Metal 4, once the mark their last
    /// submission noted returned their value (one atomic read), and, for parts that presented an
    /// image, once the GPU reached it too (one message to their event, which gives the image
    /// back); under Metal 3, once the GPU reached it (one message).
    #[inline]
    fn free_to_reopen(&self) -> bool {
        self.native
            .parts
            .free_to_reopen_at(self.value, self.shown.is_some(), &self.event)
    }

    /// The drawable the batch presents, and the time aimed at, if any.
    fn presented(&self) -> Option<(&ProtocolObject<dyn MTLDrawable>, Option<f64>)> {
        self.presenting.as_ref().and_then(|(image, at)| {
            image
                .drawable()
                .map(|drawable| (ProtocolObject::<dyn MTLDrawable>::from_ref(drawable), *at))
        })
    }

    /// The command buffer of the batch under Metal 3.
    fn metal3_buffer(&self) -> Option<&Retained<ProtocolObject<dyn MTLCommandBuffer>>> {
        match &self.native.parts {
            Parts::Metal3 { buffer, .. } => buffer.as_ref(),
            Parts::Metal4 { .. } => None,
        }
    }

    /// Commits the batch, ended, under Metal 3; the last batch of a submission signals `signal`:
    /// the signal is encoded, then the presentation, then the command buffer is committed. The
    /// caller holds the queue's token.
    fn commit_metal3(&self, signal: Option<u64>) {
        let Parts::Metal3 {
            buffer: Some(buffer),
            ..
        } = &self.native.parts
        else {
            // Never: only an open batch of Metal 3 is committed here, and its opening made its
            // command buffer.
            return;
        };
        if let Some(value) = signal {
            buffer.encodeSignalEvent_value(self.event(), value);
        }
        match self.presented() {
            Some((drawable, Some(time))) => buffer.presentDrawable_atTime(drawable, time),
            Some((drawable, None)) => buffer.presentDrawable(drawable),
            None => {}
        }
        buffer.commit();
    }

    /// The batch is submitted and signals `value`: noted, the slots of its chain turn `Written`,
    /// and the pool may open its next batch once the parts are given back to it and free to
    /// reopen (under Metal 4, the feedback of their commit came; under Metal 3, the GPU reached
    /// the value).
    fn submitted(&mut self, value: u64) {
        // Given to the API: never held nor presented again (P153).
        self.shown = self
            .presenting
            .take()
            .and_then(|(mut image, at)| image.take_presented(at));
        self.open = false;
        self.value = value;
        self.readbacks.submitted(self.queue, value);
    }

    /// The batch is thrown away, never committed: its encoder and its command buffer are ended,
    /// and the slots of its chain are free.
    fn discard(&mut self) {
        if !self.open {
            return;
        }
        self.native.abandon_pass();
        if let Parts::Metal4 { buffer, .. } = &self.native.parts {
            buffer.endCommandBuffer();
        }
        self.readbacks.discard_all();
        // The image it was to present goes back to its surface, held (P150).
        self.presenting = None;
        self.open = false;
    }
}

impl Parts {
    /// The first color attachment of the pass descriptor, which a clearing pass sets.
    pub(crate) fn clearing_attachment(&self) -> &MTLRenderPassColorAttachmentDescriptor {
        match self {
            Self::Metal4 { attachment, .. } | Self::Metal3 { attachment, .. } => attachment,
        }
    }

    /// Whether parts whose last submission signals `value` are free to reopen (P38): under Metal
    /// 4, once the mark that submission noted returned the value (one atomic read), and, for parts
    /// that `presented` an image, once the GPU reached it too; under Metal 3, once the GPU reached
    /// it. `reached` tells whether the GPU reached it, asked only when the answer needs it.
    #[inline]
    fn free_to_reopen_with(
        &self,
        value: u64,
        presented: bool,
        reached: impl FnOnce() -> bool,
    ) -> bool {
        match self {
            Self::Metal4 { feedback, .. } => feedback.returned(value) && (!presented || reached()),
            Self::Metal3 { .. } => reached(),
        }
    }

    /// Whether parts whose last submission signals `value` on `event` are free to reopen, by
    /// [`Parts::free_to_reopen_with`], the value reached read on `event` only when the answer
    /// needs it (one message): what a batch and the guard ask alike.
    #[inline]
    fn free_to_reopen_at(
        &self,
        value: u64,
        presented: bool,
        event: &ProtocolObject<dyn MTLSharedEvent>,
    ) -> bool {
        self.free_to_reopen_with(value, presented, || value_reached(event, value))
    }

    /// Under Metal 4, whether a commit made with these parts' options awaits its feedback: Metal
    /// may still call their block. Two atomic reads; none under Metal 3.
    fn feedback_awaited(&self) -> bool {
        matches!(self, Self::Metal4 { feedback, .. } if feedback.awaited())
    }

    /// Whether parts are free to let go (P4, P209): no commit made with their options awaits its
    /// feedback (two atomic reads under Metal 4, none under Metal 3), and then, asked only if so,
    /// `free_to_reopen` tells them free to reopen. The one rule of the death of parts and of the
    /// guard that holds them.
    #[inline]
    fn free_to_let_go(&self, free_to_reopen: impl FnOnce() -> bool) -> bool {
        !self.feedback_awaited() && free_to_reopen()
    }

    /// The same parts, held a second time: one count more of each native object, no message, no
    /// allocation.
    fn retained_again(&self) -> Self {
        match self {
            Self::Metal4 {
                queue,
                allocator,
                buffer,
                pass,
                attachment,
                feedback,
                tables,
            } => Self::Metal4 {
                queue: Retained::clone(queue),
                allocator: Retained::clone(allocator),
                buffer: Retained::clone(buffer),
                pass: Retained::clone(pass),
                attachment: Retained::clone(attachment),
                feedback: feedback.retained_again(),
                tables: tables.retained_again(),
            },
            Self::Metal3 {
                queue,
                buffer,
                wait_buffer,
                pass,
                attachment,
                fence,
            } => Self::Metal3 {
                queue: Retained::clone(queue),
                buffer: buffer.clone(),
                wait_buffer: wait_buffer.clone(),
                pass: Retained::clone(pass),
                attachment: Retained::clone(attachment),
                fence: Retained::clone(fence),
            },
        }
    }

    /// Under Metal 4, keeps the options and the block of a commit that awaits its feedback until
    /// the end of the process (P209). The objects kept.
    fn keep_awaited_feedback(&self) -> usize {
        match self {
            Self::Metal4 { feedback, .. } if feedback.awaited() => feedback.keep(),
            _ => 0,
        }
    }

    /// Keeps the command buffers and, under Metal 4, the allocator, which holds their commands,
    /// until the end of the process (P4). The objects kept.
    fn keep_commands(&self) -> usize {
        #[cfg(test)]
        COMMANDS_KEPT_ON_THIS_THREAD.with(|kept| kept.set(kept.get() + 1));
        match self {
            Self::Metal4 {
                allocator,
                buffer,
                tables,
                ..
            } => {
                keep_forever(allocator);
                keep_forever(buffer);
                // The tables the commands took snapshots of: kept with them.
                METAL4_COMMAND_OBJECTS + tables.keep()
            }
            Self::Metal3 {
                buffer,
                wait_buffer,
                ..
            } => {
                let mut kept = 0;
                for held in [buffer, wait_buffer].into_iter().flatten() {
                    keep_forever(held);
                    kept += 1;
                }
                kept
            }
        }
    }
}

#[cfg(test)]
std::thread_local! {
    /// The sets of commands kept until the end of the process on this thread, for the tests.
    static COMMANDS_KEPT_ON_THIS_THREAD: Cell<u64> = const { Cell::new(0) };
}

/// The sets of commands kept until the end of the process on this thread so far, for the tests.
#[cfg(test)]
pub(crate) fn commands_kept_on_this_thread() -> u64 {
    COMMANDS_KEPT_ON_THIS_THREAD.with(Cell::get)
}

/// Whether the GPU reached `value`, the value of the last submission of a set of parts, on
/// `event`, the event of their queue: one message to the event.
#[inline]
fn value_reached(event: &ProtocolObject<dyn MTLSharedEvent>, value: u64) -> bool {
    event.signaledValue() >= value
}

impl Drop for BatchParts {
    /// The parts of a batch open and let go (a fault): it is ended, never committed, and their
    /// pool, if alive, may make new ones (the weak reference raised, one store). Parts free to
    /// reopen (an open batch's were, at its opening; else under Metal 4, the feedback of their last
    /// commit came, one atomic read, under Metal 3 the GPU reached its value, one message), with
    /// no commit made with their options awaiting its feedback (two atomic reads): let go, the
    /// drawable they presented back to its surface.
    ///
    /// Parts not free (a spent batch whose pool is dead, or the pool that holds them destroyed,
    /// while it runs; or, under Metal 4, their options in a commit whose feedback has not come):
    /// their native objects, held a second time (one count more each, no allocation), their place
    /// with them, go to the guard of the parts awaiting their return of their device, which gives
    /// them back at a service point once free, never under the GPU or under Metal (P4, P209); the
    /// drawable they presented goes with them. Counted once, in play, as a set
    /// (`gpu.pool_dropped_in_flight`). Once the destruction of their device began, never a fault,
    /// what is not free is kept until the end of the process instead, and counted among the
    /// objects kept ([`crate::kept_at_close`]). The fence of Metal 3 is the queue's, owned by the
    /// device, which keeps it while the GPU works (F3). No wait, no allocation.
    fn drop(&mut self) {
        let was_open = self.open;
        if was_open {
            self.discard();
            // `Release`: what was done with the parts happens before their pool's next opening,
            // which reads the flag with `Acquire`.
            if let Some(pool) = self.lease.upgrade() {
                pool.parts_out.store(false, Ordering::Release);
            }
        }
        // An open batch's parts were free to reopen at its opening, and still are.
        if self
            .native
            .parts
            .free_to_let_go(|| was_open || self.free_to_reopen())
        {
            // Free with an image presented: the GPU reached their value. Back to its surface.
            if let Some(shown) = self.shown.take() {
                shown.done();
            }
            return;
        }
        let awaited = AwaitedParts {
            native: self.native.retained_again(),
            event: Retained::clone(&self.event),
            value: self.value,
            shown: self.shown.take(),
            #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
            held: self.held.take(),
        };
        self.in_flight_parts.hold(awaited);
    }
}

/// Parts let go in play before they were free to reopen (§3.10, P4): their native objects held a
/// second time, which the GPU or Metal may still use, with, under Metal 4, their place (held by
/// their commit feedback); the event of their queue and the value of their last submission, which
/// tell them free; and the drawable they presented. Held by the guard of the parts awaiting their
/// return of their device ([`crate::pool::InFlightParts`]) until free, then let go.
#[derive(Debug)]
pub(crate) struct AwaitedParts {
    native: BatchNative,
    event: Retained<ProtocolObject<dyn MTLSharedEvent>>,
    value: u64,
    shown: Option<PresentedImage>,
    /// The event of a hold of a test their last batch waited for, kept with them.
    #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
    held: Option<Retained<ProtocolObject<dyn MTLSharedEvent>>>,
}

impl AwaitedParts {
    /// Whether they are free now: free to reopen, as parts are, and no commit made with their
    /// options awaiting its feedback. Under Metal 4, three atomic reads (and one message to the
    /// event for parts that presented); under Metal 3, one message.
    pub(crate) fn free(&self) -> bool {
        let parts = &self.native.parts;
        parts.free_to_let_go(|| {
            parts.free_to_reopen_at(self.value, self.shown.is_some(), &self.event)
        })
    }

    /// They are free: let go, the drawable they presented back to its surface.
    pub(crate) fn let_go(mut self) {
        if let Some(shown) = self.shown.take() {
            shown.done();
        }
    }

    /// Lets go what of them is free and keeps the rest until the end of the process (P4, P209):
    /// the options and the block of a commit that awaits its feedback; the allocator and the
    /// command buffers of parts not free to reopen; the drawable presented while the GPU has not
    /// reached their value. For the destruction of their device, and a guard full. The objects
    /// kept.
    pub(crate) fn keep_what_is_busy(mut self) -> usize {
        let mut kept = self.native.parts.keep_awaited_feedback();
        // One message to the event, read once for both.
        let reached = value_reached(&self.event, self.value);
        if !self
            .native
            .parts
            .free_to_reopen_with(self.value, self.shown.is_some(), || reached)
        {
            kept += self.native.parts.keep_commands();
            // The event of a hold their batch may still wait for, kept with them (P184).
            #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
            if let Some(held) = self.held.take() {
                keep_forever(&held);
                kept += 1;
            }
        }
        if let Some(shown) = self.shown.take() {
            if reached {
                shown.done();
            } else {
                keep_forever(&shown.image.0);
                kept += 1;
            }
        }
        kept
    }
}

/// The command pool of one worker, for batches of one native queue.
#[derive(Debug)]
pub struct CommandPool {
    device: DeviceId,
    queue: NativeQueue,
    shared: Arc<PoolShared>,
    /// The parts of the next batch, while no batch of this pool holds them.
    spare: Option<Box<BatchParts>>,
}

impl CommandPool {
    /// The queue of the pool's batches.
    pub fn queue(&self) -> NativeQueue {
        self.queue
    }

    /// Whether a batch may open in it now (§3.10): its parts not out (in a batch open, or
    /// submitted and not given back), and, when home, free to reopen (under Metal 4, the feedback
    /// of their last commit came; under Metal 3, done on the GPU). Its parts in its box come home
    /// first. One atomic read; a take from its box when it has no parts at home; and, when its
    /// parts are home, one atomic read under Metal 4 (and one message to its event for parts that
    /// presented), one message under Metal 3.
    pub(crate) fn is_free(&mut self) -> bool {
        // `Acquire`: pairs with the `Release` of the return or the death of parts that were out.
        if self.shared.parts_out.load(Ordering::Acquire) {
            return false;
        }
        self.take_returned();
        self.spare
            .as_ref()
            .is_none_or(|parts| parts.free_to_reopen())
    }

    /// Takes its parts from its box when it has none at home. The caller saw the flag of its
    /// parts down (`Acquire`), which drops after their push into the box: parts that came home
    /// are in it. One take: two atomic reads, a compare-and-swap and a store when the box holds
    /// them.
    #[inline]
    fn take_returned(&mut self) {
        if self.spare.is_none() {
            self.spare = self.shared.returned.pop();
        }
    }

    /// The pool, moved out of `self`, which is left without parts: for the end of a pool of a
    /// reservoir, which goes back whole. One count of what the pool shares.
    pub(crate) fn split_off(&mut self) -> Self {
        Self {
            device: self.device,
            queue: self.queue,
            shared: Arc::clone(&self.shared),
            spare: self.spare.take(),
        }
    }

    /// Whether `parts` were made by this pool: two addresses compared, nothing read through them.
    #[inline]
    fn owns(&self, parts: &BatchParts) -> bool {
        core::ptr::eq(parts.lease.as_ptr(), Arc::as_ptr(&self.shared))
    }

    /// Gives back the parts of a batch once submitted: the pool opens its next batch with them,
    /// once they are free to reopen (under Metal 4, the feedback of their commit came; under Metal
    /// 3, the GPU reached the value they signal). Refused for the parts of another pool
    /// (`gpu.pool_mismatch`): they go home to theirs, by its box, as the spent batch dies (P38).
    pub fn recycle(&mut self, mut spent: SpentBatch) -> Result<(), BridgeError> {
        let Some(parts) = spent.parts.take_if(|parts| self.owns(parts)) else {
            return Err(BridgeError::PoolMismatch);
        };
        self.spare = Some(parts);
        // The pool's owner alone gives them back: `Relaxed`.
        self.shared.parts_out.store(false, Ordering::Relaxed);
        Ok(())
    }

    /// Throws away a batch of this pool, never submitted, and keeps its parts for the next
    /// batch: its encoder and its command buffer are ended, the slots of its chain are free, its
    /// guard closes. Refused for a batch of another pool (`gpu.pool_mismatch`), which is then
    /// thrown away as a batch that dies is. No allocation.
    pub fn discard(&mut self, batch: NativeBatch) -> Result<(), BridgeError> {
        let NativeBatch { guard, mut parts } = batch;
        if !self.owns(&parts) {
            return Err(BridgeError::PoolMismatch);
        }
        parts.discard();
        parts.epochs = guard.close();
        self.spare = Some(parts);
        // The pool's owner alone gives them back: `Relaxed`.
        self.shared.parts_out.store(false, Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
impl CommandPool {
    /// The sets of parts made for the pool so far.
    pub(crate) fn sets_made(&self) -> usize {
        self.shared.sets_made.load(Ordering::Relaxed)
    }

    /// Under Metal 4, the index of the pool's place among the marks of its queue.
    pub(crate) fn place_index(&self) -> Option<usize> {
        self.shared.place.as_deref().map(PoolPlace::index)
    }

    /// The address of the set of parts at home, if any, for the tests that follow it home.
    pub(crate) fn parts_address(&self) -> Option<usize> {
        self.spare
            .as_deref()
            .map(|parts| core::ptr::from_ref(parts).addr())
    }
}

/// A batch being encoded: its parts (its command buffer, the chain of the readback slots it
/// writes) and its epoch guard.
///
/// `batch_is_not_sync`: on the Apple systems, where the crate has its code (elsewhere the crate
/// is empty and neither example runs), a batch is `Send`:
///
/// ```
/// fn moved<T: Send>() {}
/// moved::<t3dd_metal_bridge::NativeBatch>();
/// ```
///
/// and not `Sync` (P69), so this does not compile:
///
/// ```compile_fail
/// fn shared<T: Sync>() {}
/// shared::<t3dd_metal_bridge::NativeBatch>();
/// ```
#[derive(Debug)]
pub struct NativeBatch {
    /// Declared first, so dropped first (fields drop in their order): a batch let go open ends its
    /// encoder and its command buffer before its guard gives its epoch back, as
    /// [`CommandPool::discard`] does, so that no object an open encoder names may be given back
    /// before it is ended.
    pub(crate) parts: Box<BatchParts>,
    pub(crate) guard: EpochGuard,
}

/// The parts of a submitted batch, given back to its pool by [`CommandPool::recycle`]. Let go, or
/// refused by another pool, it sends its parts home by its pool's box: never let go while the pool
/// lives (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/006-gpu-bandes-de-commandes-enregistrer-e.md` §3.10).
#[derive(Debug)]
pub struct SpentBatch {
    /// Its parts, taken by `recycle` or by its death alone.
    parts: Option<Box<BatchParts>>,
}

impl Drop for SpentBatch {
    /// Its parts go home by their pool's box, then the flag of the parts drops, last: `Release`,
    /// so that the push happens before the pool, which reads the flag with `Acquire` before it
    /// takes from the box, sees it down. The pool dead, they die alone (P4). On the thread that
    /// lets it go, eight atomic operations, three of them read-modify-writes: the weak reference
    /// raised (a read, a compare-and-swap), the push (two reads, a compare-and-swap, a store), the
    /// flag (a store), the reference given back (a decrement). No allocation, no lock.
    fn drop(&mut self) {
        let Some(parts) = self.parts.take() else {
            return;
        };
        let Some(pool) = parts.lease.upgrade() else {
            return;
        };
        // Never full: the pool has one set of parts. Were it, the parts would die alone.
        if let Err(parts) = pool.returned.push(parts) {
            drop(parts);
        }
        pool.parts_out.store(false, Ordering::Release);
    }
}

#[cfg(test)]
impl SpentBatch {
    /// The parts of the batch, for its test helpers.
    fn held(&self) -> &BatchParts {
        match &self.parts {
            Some(parts) => parts,
            None => panic!("a spent batch holds its parts until it dies"),
        }
    }

    /// The address of the set of parts of the batch, for the tests that follow it home.
    pub(crate) fn parts_address(&self) -> usize {
        core::ptr::from_ref(self.held()).addr()
    }

    /// Whether the pool of the batch's parts is alive.
    pub(crate) fn pool_alive(&self) -> bool {
        self.held().lease.strong_count() > 0
    }

    /// Under Metal 3, whether the command buffer of the batch and, if any, the one of its waits
    /// retain what they name (`retainedReferences`); `None` under Metal 4.
    pub(crate) fn metal3_retains(&self) -> Option<(bool, Option<bool>)> {
        match &self.held().native.parts {
            Parts::Metal4 { .. } => None,
            Parts::Metal3 {
                buffer,
                wait_buffer,
                ..
            } => Some((
                buffer
                    .as_ref()
                    .is_some_and(|buffer| buffer.retainedReferences()),
                wait_buffer.as_ref().map(|waits| waits.retainedReferences()),
            )),
        }
    }

    /// Weak references to the command buffer and, under Metal 4, the allocator of the batch, for
    /// the tests that watch their life.
    pub(crate) fn watch(&self) -> Vec<objc2::rc::Weak<objc2::runtime::AnyObject>> {
        use objc2::rc::Weak;
        use objc2::runtime::AnyObject;
        match &self.held().native.parts {
            Parts::Metal4 {
                allocator, buffer, ..
            } => {
                let allocator: &AnyObject = (**allocator).as_ref();
                let buffer: &AnyObject = (**buffer).as_ref();
                vec![Weak::new(allocator), Weak::new(buffer)]
            }
            Parts::Metal3 { buffer, .. } => buffer
                .iter()
                .map(|buffer| {
                    let buffer: &AnyObject = (**buffer).as_ref();
                    Weak::new(buffer)
                })
                .collect(),
        }
    }
}

/// A copy between two buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferCopy {
    /// The buffer read.
    pub source: NativeSlot,
    /// Where the copy starts in it.
    pub source_offset: u64,
    /// The buffer written.
    pub destination: NativeSlot,
    /// Where the copy starts in it.
    pub destination_offset: u64,
    /// How many bytes.
    pub bytes: u64,
}

/// A copy of rows of a buffer into a region of a 2D texture (F16h; P53, P56).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferToTexture {
    /// The buffer read.
    pub source: NativeSlot,
    /// Where its first row starts.
    pub source_offset: u64,
    /// The bytes from one row to the next.
    pub bytes_per_row: u64,
    /// The texture written.
    pub destination: NativeSlot,
    /// The first texel written, column then row: `[0, 0]` for the whole texture.
    pub origin: [u32; TEXEL_AXES],
    /// The texels written, columns then rows: the sides of the texture for the whole texture.
    pub extent: [u32; TEXEL_AXES],
}

/// A fill of a range of a buffer with one byte (F16h; P212 under Metal 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferFill {
    /// The buffer written.
    pub buffer: NativeSlot,
    /// Where the range starts, a multiple of four bytes.
    pub offset: u64,
    /// How many bytes, a multiple of four, never none.
    pub bytes: u64,
    /// The byte written in each byte of the range.
    pub byte: u8,
}

/// A copy of a region of a 2D texture into a region of another (F16h; P54, P55, P213).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureCopy {
    /// The texture read.
    pub source: NativeSlot,
    /// Its first texel read, column then row.
    pub source_origin: [u32; TEXEL_AXES],
    /// The texture written: of the format of the source.
    pub destination: NativeSlot,
    /// Its first texel written, column then row.
    pub destination_origin: [u32; TEXEL_AXES],
    /// The texels copied, columns then rows.
    pub extent: [u32; TEXEL_AXES],
}

/// A copy of a region of a 2D texture into rows of a buffer (F16h; P53, P56).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureToBuffer {
    /// The texture read.
    pub source: NativeSlot,
    /// Its first texel read, column then row.
    pub origin: [u32; TEXEL_AXES],
    /// The texels read, columns then rows.
    pub extent: [u32; TEXEL_AXES],
    /// The buffer written.
    pub destination: NativeSlot,
    /// Where the first row starts in it.
    pub destination_offset: u64,
    /// The bytes from one row to the next in it.
    pub bytes_per_row: u64,
}

/// What a readback copies into a readback slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadSource {
    /// A range of a buffer.
    Buffer {
        /// The buffer.
        buffer: NativeSlot,
        /// Where the range starts.
        offset: u64,
        /// How many bytes.
        bytes: u64,
    },
    /// A region of a 2D texture, its rows `bytes_per_row` apart in the slot from its start.
    Texture {
        /// The texture.
        texture: NativeSlot,
        /// Its first texel read, column then row: `[0, 0]` for the whole texture.
        origin: [u32; TEXEL_AXES],
        /// The texels read, columns then rows: the sides of the texture for the whole texture.
        extent: [u32; TEXEL_AXES],
        /// The bytes from one row to the next in the slot.
        bytes_per_row: u64,
    },
}

/// The range `offset .. offset + bytes` of a resource of `length` bytes, refused past it (P53).
#[inline]
pub(crate) fn range_inside(offset: u64, bytes: u64, length: u64) -> Result<(), BridgeError> {
    match offset.checked_add(bytes) {
        Some(end) if end <= length => Ok(()),
        _ => Err(BridgeError::OutOfBounds),
    }
}

#[inline]
fn aligned(value: u64) -> bool {
    value.is_multiple_of(APPLE_BUFFER_COPY_ALIGNMENT)
}

#[inline]
pub(crate) fn to_native(value: u64) -> Result<usize, BridgeError> {
    usize::try_from(value).map_err(|_| BridgeError::OutOfBounds)
}

/// The two ends of a copy, read in the guard of its batch for its native call (F16h): the source
/// first, then the destination, each refused as the table refuses a read. Two reads of the table.
fn read_copy_ends<'g>(
    device: &BridgeDevice,
    guard: &'g EpochGuard,
    source: NativeSlot,
    destination: NativeSlot,
) -> Result<(NativeRead<'g, NativeObject>, NativeRead<'g, NativeObject>), BridgeError> {
    let table = device.table();
    Ok((table.read(guard, source)?, table.read(guard, destination)?))
}

pub(crate) fn as_buffer(object: &NativeObject) -> Result<&BufferObject, BridgeError> {
    match object {
        NativeObject::Buffer(buffer) => Ok(buffer),
        _ => Err(BridgeError::UsageMismatch),
    }
}

pub(crate) fn as_texture(object: &NativeObject) -> Result<&TextureObject, BridgeError> {
    match object {
        NativeObject::Texture(texture) | NativeObject::LayerTexture(texture) => Ok(texture),
        _ => Err(BridgeError::UsageMismatch),
    }
}

/// A region of a 2D texture, in the units of the copy commands: its first texel and its size.
#[derive(Debug, Clone, Copy)]
struct TexelRegion {
    origin: MTLOrigin,
    size: MTLSize,
}

impl TexelRegion {
    /// The region of `extent` texels from `origin` in `texture` (P53): an extent of no texel, or a
    /// region past a side, is refused (`gpu.out_of_bounds`), in checked arithmetic. Four
    /// comparisons.
    fn of(
        texture: &TextureObject,
        origin: [u32; TEXEL_AXES],
        extent: [u32; TEXEL_AXES],
    ) -> Result<Self, BridgeError> {
        let inside = |from: u32, texels: u32, side: u32| {
            texels != 0 && from.checked_add(texels).is_some_and(|end| end <= side)
        };
        if !inside(origin[0], extent[0], texture.width)
            || !inside(origin[1], extent[1], texture.height)
        {
            return Err(BridgeError::OutOfBounds);
        }
        Ok(Self {
            origin: MTLOrigin {
                x: origin[0] as usize,
                y: origin[1] as usize,
                z: 0,
            },
            size: MTLSize {
                width: extent[0] as usize,
                height: extent[1] as usize,
                depth: ONE_DEEP,
            },
        })
    }

    /// Whether this region and `other`, of one texture, share no texel (P55): apart on one axis.
    fn apart_from(&self, other: &Self) -> bool {
        let apart = |from: usize, size: usize, other_from: usize, other_size: usize| {
            from + size <= other_from || other_from + other_size <= from
        };
        apart(
            self.origin.x,
            self.size.width,
            other.origin.x,
            other.size.width,
        ) || apart(
            self.origin.y,
            self.size.height,
            other.origin.y,
            other.size.height,
        )
    }
}

/// P53 for the three copies between a buffer and a region of a 2D texture (pages of the two copies,
/// read on 2026-11-27;
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/026-gpu-suite-p1-f2-l-adaptateur-existe-et-n.md`
/// P53): the offset in the buffer and the bytes of a row are multiples of the size of a pixel, the
/// bytes of a row at least the region's row and at most a pixel times the largest side of a
/// texture; towards a buffer, the offset is a multiple of [`APPLE_TEXTURE_TO_BUFFER_ALIGNMENT`]
/// too. Gives the bytes the rows span from the offset, the last row packed, `(h − 1) ×
/// bytes_per_row + ℓ` (ℓ the bytes of the region's row), in checked arithmetic: the caller checks
/// them inside its buffer. The bytes of an image are given as zero, as the pages ask of a 2D
/// texture. Six comparisons, two products.
fn rows_span(
    texture: &TextureObject,
    region: &TexelRegion,
    offset: u64,
    bytes_per_row: u64,
    largest_side: u32,
    to_buffer: bool,
) -> Result<u64, BridgeError> {
    let texel = texture.format.texel_bytes();
    let longest_row = texel.saturating_mul(u64::from(largest_side));
    // The width of a region is at most a side, a `u32`: the product holds in 64 bits.
    let row = texel * region.size.width as u64;
    let layout = offset.is_multiple_of(texel)
        && bytes_per_row.is_multiple_of(texel)
        && bytes_per_row >= row
        && bytes_per_row <= longest_row
        && (!to_buffer || offset.is_multiple_of(APPLE_TEXTURE_TO_BUFFER_ALIGNMENT));
    if !layout {
        return Err(BridgeError::OutOfBounds);
    }
    // The height of a region is at least one texel.
    let rows_before_last = region.size.height as u64 - 1;
    bytes_per_row
        .checked_mul(rows_before_last)
        .and_then(|before| before.checked_add(row))
        .ok_or(BridgeError::OutOfBounds)
}

/// Fixed (format): the bytes of an image of a copy between a buffer and a 2D texture: none, as the
/// pages of the two copies ask (P53).
const BYTES_PER_IMAGE_2D: usize = 0;

/// The order a copy keeps with the other commands of its batch on the same resources: held by the
/// cut the caller gives between them, which the boundary writes (P139); without one, two such
/// commands may overlap, a wrong image, never an access outside the ranges of the copy.
impl BatchNative {
    /// The native parts `parts`, with no pass open and no cut waiting, and the lists of the
    /// declarations `declared`.
    fn new(parts: Parts, declared: crate::draw::Declared) -> Self {
        Self {
            parts,
            copy: None,
            render: None,
            compute: None,
            work: crate::draw::OpenWork::None,
            targets: crate::draw::OpenTargets::default(),
            declared,
            cut: None,
            cut_in_pass: None,
            opened_a_pass: false,
            began_with_cut: false,
            #[cfg(test)]
            cut_messages: 0,
            #[cfg(test)]
            chain_waits: 0,
            #[cfg(test)]
            refuse_next_encoder: false,
        }
    }

    /// The same native parts, held a second time (one count more of each object, no message, no
    /// allocation), with no pass open and no cut waiting: for the guard of the parts awaiting
    /// their return, which only lets them go: no list of declarations, nothing is declared in it.
    fn retained_again(&self) -> Self {
        Self::new(
            self.parts.retained_again(),
            crate::draw::Declared::default(),
        )
    }

    /// Ends the open pass, if any: under Metal 3, the pass updates the fence of the queue as it
    /// ends, at its widest stage (P139), one message; under Metal 4, a pass of copy or of compute a
    /// cut was written inside holds back the passes after it, by one barrier.
    pub(crate) fn end_pass(&mut self) {
        self.work = crate::draw::OpenWork::None;
        let ordered = self.cut_in_pass.take();
        self.declared.pass_ended();
        let fence = match &self.parts {
            Parts::Metal3 { fence, .. } => Some(fence),
            Parts::Metal4 { .. } => None,
        };
        let mut written = 0;
        if let Some(copy) = self.copy.take() {
            match (&copy, fence, ordered) {
                (CopyEncoder::Metal3(encoder), Some(fence), _) => {
                    written += crate::cut::metal3_copy_produces(encoder, fence);
                }
                (CopyEncoder::Metal4(encoder), _, Some(cut)) => {
                    written += crate::cut::metal4_produces(encoder, cut);
                }
                _ => {}
            }
            copy.end();
        }
        if let Some(render) = self.render.take() {
            if let (RenderEncoder::Metal3(encoder), Some(fence)) = (&render, fence) {
                written += crate::cut::metal3_render_produces(encoder, fence);
            }
            render.end();
        }
        if let Some(compute) = self.compute.take() {
            match (&compute, fence, ordered) {
                (crate::compute::ComputeEncoder::Metal3(encoder), Some(fence), _) => {
                    written += crate::cut::metal3_compute_produces(encoder, fence);
                }
                (crate::compute::ComputeEncoder::Metal4(encoder), _, Some(cut)) => {
                    written += crate::cut::metal4_produces(encoder, cut);
                }
                _ => {}
            }
            compute.end();
        }
        self.count_cut_messages(written);
    }

    /// Metal 3: a pass of copy of `pass` between two passes, whose samples are the clock of the card
    /// once every pass before it is done: the wait for the fence of the queue, the fill of `scrap`
    /// that makes the card run the pass, the update of the fence. No pass is open. A cut not yet
    /// written keeps waiting for its next command.
    pub(crate) fn sample_between_passes(
        &mut self,
        pass: &MTLBlitPassDescriptor,
        scrap: &ProtocolObject<dyn MTLBuffer>,
    ) -> Result<(), BridgeError> {
        let Parts::Metal3 {
            buffer: Some(buffer),
            fence,
            ..
        } = &self.parts
        else {
            return Err(BridgeError::PathBlocked);
        };
        // The encoder is given to be released later (P181).
        let encoder =
            crate::autorelease::per_call(|| buffer.blitCommandEncoderWithDescriptor(pass))
                .ok_or(BridgeError::NativeRefused)?;
        let opened = crate::cut::metal3_copy_opens(&encoder, fence, false);
        encoder.fillBuffer_range_value(scrap, NSRange::new(0, crate::counters::SCRAP_BYTES), 0);
        let written = crate::cut::metal3_copy_produces(&encoder, fence);
        encoder.endEncoding();
        self.count_chain_waits(opened.chain);
        self.count_cut_messages(written);
        Ok(())
    }

    /// Notes that `cut` was written inside the open pass of `kind`.
    pub(crate) fn cut_written_in_pass(&mut self, cut: Cut, kind: PassKinds) {
        if cut.before.contains(kind) {
            let own = Cut {
                before: kind,
                after: cut.after,
            };
            self.cut_in_pass = Some(own.joined(self.cut_in_pass));
        }
    }

    /// Nothing of the last batch of these parts is left: no pass open, no cut waiting.
    fn reset(&mut self) {
        self.end_pass();
        self.declared.disarm();
        self.cut = None;
        self.opened_a_pass = false;
        self.began_with_cut = false;
        #[cfg(test)]
        {
            self.cut_messages = 0;
            self.chain_waits = 0;
        }
    }

    /// Counts `messages` native messages written to order the passes, for the tests.
    #[cfg(test)]
    pub(crate) fn count_cut_messages(&mut self, messages: u32) {
        self.cut_messages += messages;
    }

    /// Counts nothing outside the tests.
    #[cfg(not(test))]
    #[inline]
    pub(crate) fn count_cut_messages(&mut self, _messages: u32) {}

    /// Counts `waits` waits of the chain of the passes of Metal 3, for the tests.
    #[cfg(test)]
    fn count_chain_waits(&mut self, waits: u32) {
        self.chain_waits += waits;
    }

    /// Counts nothing outside the tests.
    #[cfg(not(test))]
    #[inline]
    fn count_chain_waits(&mut self, _waits: u32) {}

    /// Whether the tests asked the next encoder to be refused, once.
    #[cfg(test)]
    pub(crate) fn refusal_injected(&mut self) -> bool {
        core::mem::take(&mut self.refuse_next_encoder)
    }

    /// Never, outside the tests.
    #[cfg(not(test))]
    #[inline]
    pub(crate) fn refusal_injected(&mut self) -> bool {
        false
    }

    /// Ends the open pass of a batch thrown away, never committed: nothing updates the fence of
    /// the queue, so that no wait of a later pass names an update no committed pass makes.
    fn abandon_pass(&mut self) {
        self.work = crate::draw::OpenWork::None;
        self.cut_in_pass = None;
        self.declared.pass_ended();
        if let Some(copy) = self.copy.take() {
            copy.end();
        }
        if let Some(render) = self.render.take() {
            render.end();
        }
        if let Some(compute) = self.compute.take() {
            compute.end();
        }
    }

    /// A cut between the commands written so far and the next ones (F16j, P139), joined with one
    /// not yet written. Under Metal 3, the open pass of copy or render pass ends, updating the
    /// fence of the queue, and the next pass of the work it holds back waits for it; an open pass
    /// of compute stays open, its next dispatch waiting for the fence then for a barrier of memory
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
    /// §3.9). Under Metal 4, the open pass stays open: the cut is written before the next command
    /// of the work it holds back, inside the open pass of copy or of compute if that command goes
    /// in it, else at the start of its pass. Refused inside a pass of drawing
    /// (`gpu.invalid_description`): the boundary writes no cut inside a render pass; the cut goes
    /// at the border of the pass, before it begins or once it ends.
    fn cut(&mut self, cut: Cut) -> Result<(), BridgeError> {
        if matches!(self.work, crate::draw::OpenWork::Render(_)) {
            return Err(BridgeError::InvalidDescription);
        }
        if matches!(self.parts, Parts::Metal3 { .. }) && self.compute.is_none() {
            self.end_pass();
        }
        self.cut = Some(cut.joined(self.cut));
        Ok(())
    }

    /// Whether a cut not yet written holds back the work of `kind`.
    pub(crate) fn cut_holds_back(&self, kind: PassKinds) -> bool {
        self.cut.is_some_and(|cut| cut.after.contains(kind))
    }

    /// The cut a command of `kind` waits for, taken from the one not yet written if it holds back
    /// the work of `kind`; else none, and the cut keeps waiting for such a command. Under Metal 4,
    /// the barrier of the queue holds back the stages it names in the passes after it too, so the
    /// command takes the whole cut. Under Metal 3, the wait for the fence holds back only the pass
    /// that makes it, so the cut keeps waiting for the other work it holds back.
    pub(crate) fn take_cut(&mut self, kind: PassKinds) -> Option<Cut> {
        let cut = self.cut.filter(|cut| cut.after.contains(kind))?;
        self.cut = match self.parts {
            Parts::Metal4 { .. } => None,
            Parts::Metal3 { .. } => cut.left_after(kind),
        };
        Some(cut)
    }

    /// A pass is opened, waiting for a cut or not: the first one says whether the batch began with
    /// a cut.
    pub(crate) fn pass_opened(&mut self, waited: bool) {
        if !self.opened_a_pass {
            self.began_with_cut = waited;
        }
        self.opened_a_pass = true;
    }

    /// Puts back the cut a command took, its pass not made: joined with what was left waiting.
    pub(crate) fn put_back_cut(&mut self, taken: Option<Cut>) {
        if let Some(cut) = taken {
            self.cut = Some(cut.joined(self.cut));
        }
    }

    /// Opens the encoder of a pass of `kind`: the cut not yet written that holds back that work is
    /// taken and given to `make`, which makes the encoder from the parts, writes the cut at its
    /// start and says how many messages that took; a pool made around the making alone takes what
    /// Metal gives to be released later (P181). An encoder not made, or refused by the tests,
    /// puts the cut back for the next command (`gpu.native_refused`).
    pub(crate) fn open_encoder<E>(
        &mut self,
        kind: PassKinds,
        make: impl FnOnce(&Parts, Option<Cut>) -> Option<(E, crate::cut::Written)>,
    ) -> Result<E, BridgeError> {
        let refused = self.refusal_injected();
        let cut = self.take_cut(kind);
        let made = if refused {
            None
        } else {
            crate::autorelease::per_call(|| make(&self.parts, cut))
        };
        let Some((made, written)) = made else {
            self.put_back_cut(cut);
            return Err(BridgeError::NativeRefused);
        };
        self.count_cut_messages(written.cut);
        self.count_chain_waits(written.chain);
        self.pass_opened(cut.is_some());
        Ok(made)
    }

    /// The open pass of copy, opened unless one is: copies follow each other in it; an open
    /// render pass ends first. A cut not yet written that holds back the copies is written before
    /// the next copy: under Metal 4 in the open pass of copy, the barrier of the queue then the
    /// barrier of the encoder; in a new pass, the barrier of the queue (Metal 4) or the wait for
    /// the fence of the queue (Metal 3) before its first command. A pass that cannot be made keeps
    /// the cut for the next command. Metal gives the encoder to be released later: a pool made
    /// around its making alone takes it (P181).
    fn copy_encoder(&mut self) -> Result<&CopyEncoder, BridgeError> {
        if self.render.is_some() || self.compute.is_some() {
            self.end_pass();
        }
        if let Some(open) = self.copy.take() {
            // Under Metal 3 a cut ended the pass: a cut waits here only under Metal 4.
            if let CopyEncoder::Metal4(encoder) = &open
                && let Some(cut) = self.take_cut(PassKinds::COPY)
            {
                let written = crate::cut::metal4_barriers_in_pass(
                    ProtocolObject::from_ref(&**encoder),
                    cut,
                    PassKinds::COPY,
                );
                self.cut_written_in_pass(cut, PassKinds::COPY);
                self.count_cut_messages(written);
            }
            return Ok(self.copy.insert(open));
        }
        // At most one encoder per pass, nothing per command (P181).
        let made = self.open_encoder(PassKinds::COPY, |parts, cut| match parts {
            Parts::Metal4 { buffer, .. } => buffer.computeCommandEncoder().map(|encoder| {
                let written = crate::cut::Written::metal4(ProtocolObject::from_ref(&*encoder), cut);
                (CopyEncoder::Metal4(encoder), written)
            }),
            Parts::Metal3 {
                buffer: Some(buffer),
                fence,
                ..
            } => buffer.blitCommandEncoder().map(|encoder| {
                let written = crate::cut::metal3_copy_opens(&encoder, fence, cut.is_some());
                (CopyEncoder::Metal3(encoder), written)
            }),
            // Never: a command is encoded only in an open batch.
            Parts::Metal3 { buffer: None, .. } => None,
        })?;
        Ok(self.copy.insert(made))
    }

    /// Copies `bytes` bytes between two buffers, every precondition checked by the caller.
    fn copy_buffers(
        &mut self,
        source: &ProtocolObject<dyn MTLBuffer>,
        source_offset: usize,
        destination: &ProtocolObject<dyn MTLBuffer>,
        destination_offset: usize,
        bytes: usize,
    ) -> Result<(), BridgeError> {
        match self.copy_encoder()? {
            CopyEncoder::Metal4(encoder) => {
                // SAFETY: P53 — both ranges are inside their buffers and aligned (checked by
                // `copy_buffer` and `read_back`); P55 — in one buffer they do not overlap; two
                // buffers placed in one heap may share its memory (the boundary keeps no map of
                // the placements): their overlap is the caller's charge, bytes Metal leaves
                // undefined, never an access outside the heap, each range being inside its buffer
                // and each buffer inside its heap (P10); P56 — the uses are present; P68 — both
                // buffers are live slots of this device, read in the batch's open guard, so alive
                // until the GPU is done (invariant 1).
                // P139 — the order with the other commands on the same resources is given by the
                // cuts of the caller, which the boundary writes (see `impl BatchNative`): without
                // one, a wrong image, never an access outside these ranges.
                unsafe {
                    encoder.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(
                        source,
                        source_offset,
                        destination,
                        destination_offset,
                        bytes,
                    );
                }
            }
            CopyEncoder::Metal3(encoder) => {
                // SAFETY: P53, P55, P56, P68, P139 — held as for the copy of Metal 4 just above,
                // by the same checks, the overlap of two buffers of one heap the caller's charge
                // as there, on the blit encoder of Metal 3.
                unsafe {
                    encoder.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(
                        source,
                        source_offset,
                        destination,
                        destination_offset,
                        bytes,
                    );
                }
            }
        }
        Ok(())
    }

    /// Copies a region of a 2D texture into rows of a buffer, every precondition checked by the
    /// caller: the one native call of [`NativeBatch::copy_texture_to_buffer`] and of the reading
    /// of a texture into a readback slot.
    fn copy_texture_to_buffer(
        &mut self,
        texture: &TextureObject,
        region: TexelRegion,
        destination: &ProtocolObject<dyn MTLBuffer>,
        destination_offset: usize,
        bytes_per_row: usize,
    ) -> Result<(), BridgeError> {
        let source: &ProtocolObject<dyn MTLTexture> = &texture.native.0;
        let TexelRegion { origin, size } = region;
        match self.copy_encoder()? {
            CopyEncoder::Metal4(encoder) => {
                // SAFETY: P53 — the region (`origin`, `size`) is inside the texture, its extent
                // not empty, slice and level its only ones; the offset and the bytes of a row are
                // multiples of the pixel, the offset of `APPLE_TEXTURE_TO_BUFFER_ALIGNMENT`, the
                // bytes of a row at least the region's row and at most a pixel times the largest
                // side; every row is inside the destination, the last one packed, `offset +
                // (h − 1) × bytes_per_row + ℓ` at most its bytes (all checked by `rows_span` and
                // its caller); P55 — a texture and a buffer placed in one heap may share its
                // memory: their overlap is the caller's charge, bytes Metal leaves undefined,
                // never an access outside the heap (P10); P56 — the texture has the use of a copy
                // source, the buffer that of a copy destination, or it is the device's readback
                // ring, made for this; P68 — the texture is a live slot read in the open guard,
                // the buffer a live slot read in it too, or the readback ring, alive with its
                // slots, which the batch holds.
                // P139 — the order with the other commands on the same resources is given by the
                // cuts of the caller, which the boundary writes (see `impl BatchNative`): without
                // one, a wrong image, never an access outside these ranges.
                unsafe {
                    encoder.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(
                        source, ONLY_SLICE, ONLY_LEVEL, origin, size, destination,
                        destination_offset, bytes_per_row, BYTES_PER_IMAGE_2D,
                    );
                }
            }
            CopyEncoder::Metal3(encoder) => {
                // SAFETY: P53, P55, P56, P68, P139 — held as for the copy of Metal 4 just above,
                // by the same checks, the overlap in one heap the caller's charge as there, on the
                // blit encoder of Metal 3.
                unsafe {
                    encoder.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(
                        source, ONLY_SLICE, ONLY_LEVEL, origin, size, destination,
                        destination_offset, bytes_per_row, BYTES_PER_IMAGE_2D,
                    );
                }
            }
        }
        Ok(())
    }

    /// Copies rows of a buffer into a region of a 2D texture, every precondition checked by the
    /// caller.
    fn copy_buffer_to_texture(
        &mut self,
        source: &ProtocolObject<dyn MTLBuffer>,
        source_offset: usize,
        bytes_per_row: usize,
        texture: &TextureObject,
        region: TexelRegion,
    ) -> Result<(), BridgeError> {
        let destination: &ProtocolObject<dyn MTLTexture> = &texture.native.0;
        let TexelRegion { origin, size } = region;
        match self.copy_encoder()? {
            CopyEncoder::Metal4(encoder) => {
                // SAFETY: P53 — the region (`origin`, `size`) is inside the texture, its extent not
                // empty, slice and level its only ones; the offset and the bytes of a row are
                // multiples of the pixel, the bytes of a row at least the region's row and at most
                // a pixel times the largest side; every row is inside the source, the last one
                // packed, `offset + (h − 1) × bytes_per_row + ℓ` at most its bytes (checked by
                // `rows_span` and `NativeBatch::copy_buffer_to_texture`); P55 — a buffer and a
                // texture placed in one heap may share its memory: their overlap is the caller's
                // charge, bytes Metal leaves undefined, never an access outside the heap (P10);
                // P56 — the uses are present; P68 — both are live slots read in the open guard.
                // P139 — the order with the other commands on the same resources is given by the
                // cuts of the caller, which the boundary writes (see `impl BatchNative`): without
                // one, a wrong image, never an access outside these ranges.
                unsafe {
                    encoder.copyFromBuffer_sourceOffset_sourceBytesPerRow_sourceBytesPerImage_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                        source, source_offset, bytes_per_row, BYTES_PER_IMAGE_2D, size,
                        destination, ONLY_SLICE, ONLY_LEVEL, origin,
                    );
                }
            }
            CopyEncoder::Metal3(encoder) => {
                // SAFETY: P53, P55, P56, P68, P139 — held as for the copy of Metal 4 just above,
                // by the same checks, the overlap in one heap the caller's charge as there, on the
                // blit encoder of Metal 3.
                unsafe {
                    encoder.copyFromBuffer_sourceOffset_sourceBytesPerRow_sourceBytesPerImage_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                        source, source_offset, bytes_per_row, BYTES_PER_IMAGE_2D, size,
                        destination, ONLY_SLICE, ONLY_LEVEL, origin,
                    );
                }
            }
        }
        Ok(())
    }

    /// Copies a region of a 2D texture into a region of another, every precondition checked by
    /// the caller.
    fn copy_texture(
        &mut self,
        source: &TextureObject,
        from: TexelRegion,
        destination: &TextureObject,
        to: MTLOrigin,
    ) -> Result<(), BridgeError> {
        let read: &ProtocolObject<dyn MTLTexture> = &source.native.0;
        let written: &ProtocolObject<dyn MTLTexture> = &destination.native.0;
        let TexelRegion { origin, size } = from;
        match self.copy_encoder()? {
            CopyEncoder::Metal4(encoder) => {
                // SAFETY: P213 — neither texture is `framebufferOnly`: the boundary makes no such
                // texture, and the image of a layer is never a slot of the table, so never a
                // texture of this call; both have the same format (checked) and one sample, one
                // level and one slice (all the boundary makes: slice and level 0 here); no format
                // the boundary makes is compressed; both regions are inside their textures, their
                // extent not empty, and apart in one texture (checked by `TexelRegion::of`,
                // `TexelRegion::apart_from` and `NativeBatch::copy_texture`); two textures placed
                // in one heap may share its memory (the boundary keeps no map of the placements):
                // their overlap is the caller's charge, texels Metal leaves undefined, never an
                // access outside the heap, each region being inside its texture and each texture
                // inside its heap (P10); P54 — the same format and the same count of samples; P56
                // — the uses are present; P68 — both are live slots read in the open guard.
                // P139 — the order with the other commands on the same resources is given by the
                // cuts of the caller, which the boundary writes (see `impl BatchNative`): without
                // one, a wrong image, never an access outside the two regions.
                unsafe {
                    encoder.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                        read, ONLY_SLICE, ONLY_LEVEL, origin, size, written, ONLY_SLICE,
                        ONLY_LEVEL, to,
                    );
                }
            }
            CopyEncoder::Metal3(encoder) => {
                // SAFETY: P213, P54, P56, P68, P139 — held as for the copy of Metal 4 just above,
                // by the same checks, the overlap of two textures of one heap the caller's charge
                // as there, on the blit encoder of Metal 3.
                unsafe {
                    encoder.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                        read, ONLY_SLICE, ONLY_LEVEL, origin, size, written, ONLY_SLICE,
                        ONLY_LEVEL, to,
                    );
                }
            }
        }
        Ok(())
    }

    /// Writes `byte` in each byte of `range` of `buffer`, every precondition checked by the
    /// caller.
    fn fill(
        &mut self,
        buffer: &ProtocolObject<dyn MTLBuffer>,
        range: NSRange,
        byte: u8,
    ) -> Result<(), BridgeError> {
        match self.copy_encoder()? {
            CopyEncoder::Metal4(encoder) => {
                // SAFETY: P212 — the range is inside the buffer, not empty, its start and its
                // length multiples of four bytes; the buffer has the use of a copy destination and
                // is never memory the processor writes for upload (all checked by
                // `NativeBatch::fill_buffer`); P68 — it is a live slot of this device read in the
                // open guard. P139 — the order with the other commands on the buffer is given by
                // the cuts of the caller, which the boundary writes (see `impl BatchNative`):
                // without one, a wrong image, never an access outside the range.
                unsafe { encoder.fillBuffer_range_value(buffer, range, byte) };
            }
            // A safe function of the binding on the encoder of copies of Metal 3.
            CopyEncoder::Metal3(encoder) => encoder.fillBuffer_range_value(buffer, range, byte),
        }
        Ok(())
    }

    /// Copies the output image `source` into the image of a layer `destination`, every
    /// precondition checked by the caller.
    fn copy_into_drawable(
        &mut self,
        source: &ProtocolObject<dyn MTLTexture>,
        destination: &ProtocolObject<dyn MTLTexture>,
    ) -> Result<(), BridgeError> {
        match self.copy_encoder()? {
            CopyEncoder::Metal4(encoder) => {
                // SAFETY: P84 — the texture of the drawable is not `framebufferOnly` (the path
                // `copy`), read on the texture itself, whatever path the layer had when the image
                // was taken; it has the size and the format of the chain, read on it too, and the
                // source has them, one sample (all checked by `present`, `BridgeSurface::fits`);
                // P87 — the drawable is of this surface and of its chain now (checked); P68 — the
                // source is a live slot of this device read in the open guard, the drawable held
                // by the batch until the GPU reached its value. P139 — the order with the other
                // commands on the output image is given by the cuts of the caller, which the
                // boundary writes (see `impl BatchNative`): without one, a wrong image, never an
                // access outside the two images.
                unsafe { encoder.copyFromTexture_toTexture(source, destination) };
            }
            CopyEncoder::Metal3(encoder) => {
                // SAFETY: P84, P87, P68, P139 — held as for the copy of Metal 4 just above, by the
                // same checks, on the blit encoder of Metal 3.
                unsafe { encoder.copyFromTexture_toTexture(source, destination) };
            }
        }
        Ok(())
    }

    /// A pass that clears `texture` to `color` and stores it (F16a, F16i), left open until the next
    /// command; the cut not yet written is written at its start (P139).
    fn clear(&mut self, texture: &TextureObject, color: ClearColor) -> Result<(), BridgeError> {
        self.end_pass();
        let target: &ProtocolObject<dyn MTLTexture> = &texture.native.0;
        let attachment = self.parts.clearing_attachment();
        attachment.setTexture(Some(target));
        attachment.setClearColor(native_clear(color));
        let made = self.open_encoder(PassKinds::RENDER, |parts, cut| match parts {
            Parts::Metal4 { buffer, pass, .. } => buffer
                .renderCommandEncoderWithDescriptor(pass)
                .map(|encoder| {
                    let written =
                        crate::cut::Written::metal4(ProtocolObject::from_ref(&*encoder), cut);
                    (RenderEncoder::Metal4(encoder), written)
                }),
            Parts::Metal3 {
                buffer: Some(buffer),
                pass,
                fence,
                ..
            } => buffer
                .renderCommandEncoderWithDescriptor(pass)
                .map(|encoder| {
                    let written = crate::cut::metal3_render_opens(&encoder, fence, cut.is_some());
                    (RenderEncoder::Metal3(encoder), written)
                }),
            // Never: a command is encoded only in an open batch.
            Parts::Metal3 { buffer: None, .. } => None,
        });
        // The descriptor keeps no texture past the making of the pass, which copied it.
        self.parts.clearing_attachment().setTexture(None);
        self.render = Some(made?);
        Ok(())
    }
}

/// A batch held on the GPU by a test of another crate ([`NativeBatch::hold_until_released`]):
/// the batch waits until [`GpuHold::release`], or until the hold is let go, so that a test that
/// fails never leaves the GPU held until the end of the process. For the tests alone (the option
/// `hold-on-gpu`, built with the debug assertions alone).
#[cfg(all(feature = "hold-on-gpu", debug_assertions))]
#[must_use]
#[derive(Debug)]
pub struct GpuHold {
    /// The event the batch waits for the value 1 of; `objc2-metal` marks it `Send` and `Sync`.
    event: Retained<ProtocolObject<dyn MTLSharedEvent>>,
}

#[cfg(all(feature = "hold-on-gpu", debug_assertions))]
impl GpuHold {
    /// Lets the batch go: the value 1 set on the event. Nothing more a second time.
    pub fn release(&self) {
        self.event.setSignaledValue(1);
    }
}

#[cfg(all(feature = "hold-on-gpu", debug_assertions))]
impl Drop for GpuHold {
    fn drop(&mut self) {
        self.release();
    }
}

impl NativeBatch {
    /// Asks the times of the commits of the submission this batch goes with, on a device that times
    /// whole commits ([`BridgeDevice::time_commits`]). One write.
    #[inline]
    pub fn ask_times(&mut self) {
        self.parts.timed = true;
    }

    /// The device of the batch.
    pub fn device(&self) -> DeviceId {
        self.guard.device()
    }

    /// The queue the batch is submitted on.
    pub fn queue(&self) -> NativeQueue {
        self.parts.queue
    }

    /// Makes the batch wait, on the GPU, for the value 1 of a new event that the test signals
    /// from the processor (`setSignaledValue`): until then, the batch is in flight and not done,
    /// whatever the load of the machine. The one writing of the brake: a new event refused, or a
    /// batch of Metal 3 without its command buffer, is `gpu.native_refused`, never a panic.
    #[cfg(any(test, all(feature = "hold-on-gpu", debug_assertions)))]
    fn hold_event(
        &self,
        device: &BridgeDevice,
    ) -> Result<Retained<ProtocolObject<dyn MTLSharedEvent>>, BridgeError> {
        let event = device
            .native()
            .newSharedEvent()
            .ok_or(BridgeError::NativeRefused)?;
        let held: &ProtocolObject<dyn MTLEvent> = ProtocolObject::from_ref(&*event);
        match &self.parts.native.parts {
            // The queue waits before the command buffers committed after this call.
            Parts::Metal4 { queue, .. } => queue.waitForEvent_value(held, 1),
            Parts::Metal3 { buffer, .. } => buffer
                .as_ref()
                .ok_or(BridgeError::NativeRefused)?
                .encodeWaitForEvent_value(held, 1),
        }
        Ok(event)
    }

    /// The brake of the tests of this crate ([`NativeBatch::hold_event`]). The test keeps the
    /// event until the GPU is done: nothing written says a queue of Metal 4 retains it.
    #[cfg(test)]
    pub(crate) fn hold_on_gpu(
        &self,
        device: &BridgeDevice,
    ) -> Retained<ProtocolObject<dyn MTLSharedEvent>> {
        use crate::test_support::Must;
        self.hold_event(device).must()
    }

    /// For the tests of the other crates only (the option `hold-on-gpu`, built with the debug
    /// assertions alone): makes the batch wait, on the GPU, until the hold it gives is released,
    /// so that it stays in flight whatever the load of the machine. Called once on an open batch,
    /// before its submission. The parts of the batch keep the event until they reopen, the GPU
    /// past it (P184).
    ///
    /// A batch held and never submitted: under Metal 3 the wait is written in its command buffer,
    /// which never runs; under Metal 4 it is posed on the queue at this call, so every later
    /// command buffer of the queue waits until the hold is released or let go. The [`GpuHold`]
    /// signals in its `drop`, before it lets its own reference to the event go: the signal comes
    /// before the release of the event whatever the order of destruction. A test keeps its hold
    /// to the end of its body, declared after the device, so that the hold is let go, and the
    /// queue released, before the device closes.
    ///
    /// # Errors
    ///
    /// `gpu.native_refused` when Metal makes no event, or for a batch of Metal 3 without its
    /// command buffer.
    ///
    /// # Panics
    ///
    /// On a second hold of the same batch (a debug assertion, which this call is always built
    /// with): its parts keep one event, and under Metal 4 the first wait would stay posed on the
    /// queue.
    #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
    pub fn hold_until_released(&mut self, device: &BridgeDevice) -> Result<GpuHold, BridgeError> {
        debug_assert!(
            self.parts.held.is_none(),
            "a batch is held once: a second hold of the same batch"
        );
        let event = self.hold_event(device)?;
        self.parts.held = Some(Retained::clone(&event));
        Ok(GpuHold { event })
    }

    /// The native messages written so far for the cuts of the batch, for the tests.
    #[cfg(test)]
    pub(crate) fn cut_messages(&self) -> u32 {
        self.parts.native.cut_messages
    }

    /// The waits of the chain of the passes of Metal 3 written so far in the batch, for the tests.
    #[cfg(test)]
    pub(crate) fn chain_waits(&self) -> u32 {
        self.parts.native.chain_waits
    }

    /// Makes the next encoder of the batch refused, as Metal refuses one, for the tests.
    #[cfg(test)]
    pub(crate) fn refuse_next_encoder(&mut self) {
        self.parts.native.refuse_next_encoder = true;
    }

    /// A weak reference to the copy encoder open in the batch, for the tests that watch its life.
    #[cfg(test)]
    pub(crate) fn watch_encoder(&self) -> Option<objc2::rc::Weak<objc2::runtime::AnyObject>> {
        use objc2::runtime::AnyObject;
        self.parts.native.copy.as_ref().map(|encoder| {
            let object: &AnyObject = match encoder {
                CopyEncoder::Metal4(encoder) => (**encoder).as_ref(),
                CopyEncoder::Metal3(encoder) => (**encoder).as_ref(),
            };
            objc2::rc::Weak::new(object)
        })
    }

    pub(crate) fn check(&self, device: &BridgeDevice) -> Result<(), BridgeError> {
        if device.id() == self.guard.device() {
            Ok(())
        } else {
            Err(BridgeError::WrongDevice)
        }
    }

    /// Notes the objects a kept form names, in this batch's guard (F17): `R` is read first, then
    /// each object is checked live. Off the image: it allocates the list once.
    pub fn keep_objects(
        &self,
        device: &BridgeDevice,
        objects: &[NativeSlot],
    ) -> Result<KeptObjects, BridgeError> {
        self.check(device)?;
        KeptObjects::new(&self.guard, device.table(), objects)
    }

    /// Checks a kept form before this batch executes it again (F17 `verify`; P71, P78): in this
    /// batch's open guard, so in an open epoch, which the type holds.
    pub fn verify_kept(
        &self,
        device: &BridgeDevice,
        kept: &KeptObjects,
    ) -> Result<(), KeptVerifyError> {
        if self.check(device).is_err() {
            return Err(KeptVerifyError::WrongDevice);
        }
        kept.verify(&self.guard, device.table())
    }

    /// Cuts the batch between the commands written so far and the next ones (F16j, P139): the
    /// work of `cut.before` encoded before it on the queue (in this batch and in the batches
    /// submitted before on the same queue) finishes, and its writes are visible, before the work
    /// of `cut.after` written after it begins. The boundary writes both sides, at the next command
    /// of the work of `cut.after`; a command of other work passes it, and it keeps waiting: under
    /// Metal 4, the barrier of the queue at the start of the pass of that command, or, before it in
    /// the open pass of copy, the barrier of the queue then the barrier of the encoder, the pass
    /// kept open; under Metal 3, the open pass ends and updates the fence of the queue, as every
    /// pass does as it ends, and the pass of that command waits for it, as does the first pass of
    /// each other work of `cut.after`. A cut before the first pass of a batch orders the batches
    /// before it on the queue. A cut with no command of `cut.after` after it in its batch is not
    /// written: what follows in a later batch is ordered by a cut at the head of that batch.
    /// Refused with an empty side, or inside a pass of drawing (`gpu.invalid_description`).
    ///
    /// Cost: under Metal 3, the end of the open pass (its update of the fence is the one every pass
    /// pays) and one message at the start of a pass for each work of `cut.after`, or two before
    /// the next dispatch of an open pass of compute; under Metal 4, one message at the start of a
    /// pass, or two inside the open pass of copy or of compute. No allocation.
    pub fn cut(&mut self, device: &BridgeDevice, cut: &Cut) -> Result<(), BridgeError> {
        self.check(device)?;
        cut.check()?;
        self.parts.native.cut(*cut)
    }

    /// Clears the texture of `target` to `color` (F16a, F16i; P40, P57): a live texture of this
    /// device, a color render target. One read of the table, held for the pass.
    pub fn clear(
        &mut self,
        device: &BridgeDevice,
        target: NativeSlot,
        color: ClearColor,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let read = device.table().read(&self.guard, target)?;
        let texture = as_texture(&read)?;
        if !texture.usage.contains(TextureUsage::RENDER_TARGET) || texture.format.is_depth() {
            return Err(BridgeError::UsageMismatch);
        }
        self.parts.native.clear(texture, color)
    }

    /// Copies between two buffers (F16h; P53 to P56): both live, of this device, with the uses,
    /// the ranges inside them and aligned, disjoint in one buffer, the destination never memory
    /// the processor writes for upload (invariant 2): never `Upload`, and never a buffer marked as
    /// an upload ring, which has no use of destination (F6). An unmarked `DeviceVisible` buffer
    /// may be one: the processor writes no slice of it. Two buffers placed in one heap may share
    /// its memory, which the boundary does not check: their overlap is the caller's charge, bytes
    /// left undefined, never an access outside the heap. Two reads of the table, held for the
    /// native call.
    pub fn copy_buffer(
        &mut self,
        device: &BridgeDevice,
        copy: &BufferCopy,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let (source, destination) =
            read_copy_ends(device, &self.guard, copy.source, copy.destination)?;
        let (source, destination) = (as_buffer(&source)?, as_buffer(&destination)?);
        if !source.usage.contains(BufferUsage::COPY_SOURCE)
            || !destination.usage.contains(BufferUsage::COPY_DESTINATION)
            || destination.kind == MemoryKind::Upload
        {
            return Err(BridgeError::UsageMismatch);
        }
        range_inside(copy.source_offset, copy.bytes, source.bytes)?;
        range_inside(copy.destination_offset, copy.bytes, destination.bytes)?;
        let all_aligned =
            aligned(copy.source_offset) && aligned(copy.destination_offset) && aligned(copy.bytes);
        if copy.bytes == 0 || !all_aligned {
            return Err(BridgeError::OutOfBounds);
        }
        let same = copy.source == copy.destination;
        let apart = copy.source_offset + copy.bytes <= copy.destination_offset
            || copy.destination_offset + copy.bytes <= copy.source_offset;
        if same && !apart {
            return Err(BridgeError::OutOfBounds);
        }
        let (from, to, bytes) = (
            to_native(copy.source_offset)?,
            to_native(copy.destination_offset)?,
            to_native(copy.bytes)?,
        );
        self.parts
            .native
            .copy_buffers(&source.native.0, from, &destination.native.0, to, bytes)
    }

    /// Copies rows of a buffer into a region of a 2D texture (F16h; P53, P56): the region inside
    /// the texture, its extent not empty; the rows at least as long as the region's, a multiple of
    /// a texel, every row inside the buffer, the last one packed (`offset + (h − 1) ×
    /// bytes_per_row + ℓ` at most its bytes); the texture not a depth one, and never one the
    /// processor writes for upload (invariant 2). The whole texture is the origin `[0, 0]` and the
    /// extent of its sides. A buffer and a texture placed in one heap may share its memory, which
    /// the boundary does not check: their overlap is the caller's charge, texels left undefined,
    /// never an access outside the heap. Two reads of the table.
    pub fn copy_buffer_to_texture(
        &mut self,
        device: &BridgeDevice,
        copy: &BufferToTexture,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let (source, destination) =
            read_copy_ends(device, &self.guard, copy.source, copy.destination)?;
        let (source, texture) = (as_buffer(&source)?, as_texture(&destination)?);
        if !source.usage.contains(BufferUsage::COPY_SOURCE)
            || !texture.usage.contains(TextureUsage::COPY_DESTINATION)
            || texture.format.is_depth()
            || texture.kind == MemoryKind::Upload
        {
            return Err(BridgeError::UsageMismatch);
        }
        let region = TexelRegion::of(texture, copy.origin, copy.extent)?;
        let span = rows_span(
            texture,
            &region,
            copy.source_offset,
            copy.bytes_per_row,
            device.largest_texture_side(),
            false,
        )?;
        range_inside(copy.source_offset, span, source.bytes)?;
        let (offset, pitch) = (
            to_native(copy.source_offset)?,
            to_native(copy.bytes_per_row)?,
        );
        self.parts
            .native
            .copy_buffer_to_texture(&source.native.0, offset, pitch, texture, region)
    }

    /// Copies a region of a 2D texture into rows of a buffer (F16h; P53, P56): the region inside
    /// the texture, its extent not empty; the offset a multiple of
    /// `APPLE_TEXTURE_TO_BUFFER_ALIGNMENT` (16 bytes) and of a texel, the rows at least as long as
    /// the region's, a multiple of a texel, every row inside the buffer, the last one packed; the
    /// texture not a depth one; the buffer with the use of a copy destination, never one the
    /// processor writes for upload (invariant 2). The same native call as the reading of a texture
    /// into a readback slot. A texture and a buffer placed in one heap may share its memory, which
    /// the boundary does not check: their overlap is the caller's charge, bytes left undefined,
    /// never an access outside the heap. Two reads of the table.
    pub fn copy_texture_to_buffer(
        &mut self,
        device: &BridgeDevice,
        copy: &TextureToBuffer,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let (source, destination) =
            read_copy_ends(device, &self.guard, copy.source, copy.destination)?;
        let (texture, destination) = (as_texture(&source)?, as_buffer(&destination)?);
        if !texture.usage.contains(TextureUsage::COPY_SOURCE)
            || texture.format.is_depth()
            || !destination.usage.contains(BufferUsage::COPY_DESTINATION)
            || destination.kind == MemoryKind::Upload
        {
            return Err(BridgeError::UsageMismatch);
        }
        let region = TexelRegion::of(texture, copy.origin, copy.extent)?;
        let span = rows_span(
            texture,
            &region,
            copy.destination_offset,
            copy.bytes_per_row,
            device.largest_texture_side(),
            true,
        )?;
        range_inside(copy.destination_offset, span, destination.bytes)?;
        let (offset, pitch) = (
            to_native(copy.destination_offset)?,
            to_native(copy.bytes_per_row)?,
        );
        self.parts.native.copy_texture_to_buffer(
            texture,
            region,
            &destination.native.0,
            offset,
            pitch,
        )
    }

    /// Copies a region of a 2D texture into a region of another (F16h; P54, P55, P56, P213): two
    /// live 2D textures of this device, of one level, one slice and one sample, of the same format
    /// (`gpu.usage_mismatch`), the source with the use of a copy source, the destination with that
    /// of a copy destination and never one the processor writes for upload (invariant 2), neither a
    /// depth one until the boundary holds the states of depth (`gpu.usage_mismatch`); each region
    /// inside its texture, the extent not empty, two regions of one texture apart
    /// (`gpu.out_of_bounds`). Two textures placed in one heap may share its memory, which the
    /// boundary does not check: their overlap is the caller's charge, texels left undefined, never
    /// an access outside the heap. Two reads of the table.
    pub fn copy_texture(
        &mut self,
        device: &BridgeDevice,
        copy: &TextureCopy,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let (source, destination) =
            read_copy_ends(device, &self.guard, copy.source, copy.destination)?;
        let (source, destination) = (as_texture(&source)?, as_texture(&destination)?);
        if !source.usage.contains(TextureUsage::COPY_SOURCE)
            || !destination.usage.contains(TextureUsage::COPY_DESTINATION)
            || destination.kind == MemoryKind::Upload
            || source.format.is_depth()
            || destination.format != source.format
        {
            return Err(BridgeError::UsageMismatch);
        }
        let from = TexelRegion::of(source, copy.source_origin, copy.extent)?;
        let to = TexelRegion::of(destination, copy.destination_origin, copy.extent)?;
        if copy.source == copy.destination && !from.apart_from(&to) {
            return Err(BridgeError::OutOfBounds);
        }
        self.parts
            .native
            .copy_texture(source, from, destination, to.origin)
    }

    /// Writes `fill.byte` in each byte of a range of a buffer (F16h; P212 under Metal 4): a live
    /// buffer of this device with the use of a copy destination, never memory the processor writes
    /// for upload, nor an upload ring (invariant 2; `gpu.usage_mismatch`); the range not empty and
    /// inside the buffer, its start and its length multiples of four bytes (the rule of macOS,
    /// which holds everywhere; `gpu.out_of_bounds`). One read of the table.
    pub fn fill_buffer(
        &mut self,
        device: &BridgeDevice,
        fill: &BufferFill,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let read = device.table().read(&self.guard, fill.buffer)?;
        let buffer = as_buffer(&read)?;
        if !buffer.usage.contains(BufferUsage::COPY_DESTINATION)
            || buffer.kind == MemoryKind::Upload
        {
            return Err(BridgeError::UsageMismatch);
        }
        range_inside(fill.offset, fill.bytes, buffer.bytes)?;
        let fill_aligned = fill.offset.is_multiple_of(APPLE_BUFFER_FILL_ALIGNMENT)
            && fill.bytes.is_multiple_of(APPLE_BUFFER_FILL_ALIGNMENT);
        if fill.bytes == 0 || !fill_aligned {
            return Err(BridgeError::OutOfBounds);
        }
        let range = NSRange::new(to_native(fill.offset)?, to_native(fill.bytes)?);
        self.parts.native.fill(&buffer.native.0, range, fill.byte)
    }

    /// Copies into the readback slot `slot` (F16o; P67): marks the slot written by this batch
    /// first (`Free → Writing`, refused while it is borrowed or written), then encodes the copy,
    /// the range inside the slot (for a texture, its region's rows `bytes_per_row` apart from the
    /// start of the slot, the last one packed, as [`Self::copy_texture_to_buffer`] checks them;
    /// the borrow gives the bytes from the first row to the end of the last), then links the slot
    /// in the batch's chain: the submission turns it `Written`, a batch thrown away frees it. No
    /// capacity, no refusal for the count of the slots a batch writes; no count is touched.
    ///
    /// An empty source (a buffer of zero bytes, or a region with no texel on an axis) is a read of
    /// nothing: after the checks that do not depend on its extent, the slot is taken for zero bytes
    /// and linked in the chain, no copy encoded; the submission turns it `Written` and its borrow
    /// gives an empty slice. The origin of an empty region stays inside the texture on each axis.
    pub fn read_back(
        &mut self,
        device: &BridgeDevice,
        from: ReadSource,
        slot: ReadSlot,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let parts = &mut *self.parts;
        let read = parts.readbacks.slots().read(slot)?;
        let ring = read.ring()?;
        // A ring made after the opening is named once resident (P180).
        if let Some(buffer) = ring.resident_from()
            && !device.is_ready(buffer)?
        {
            return Err(BridgeError::NotResidentYet);
        }
        let (offset, room) = ring.range_of(slot)?;
        let slots_buffer = ring.buffer()?;
        let table = device.table();
        let (mark, copied) = match from {
            ReadSource::Buffer {
                buffer,
                offset: from_offset,
                bytes,
            } => {
                let read = table.read(&self.guard, buffer)?;
                let source = as_buffer(&read)?;
                if !source.usage.contains(BufferUsage::COPY_SOURCE) {
                    return Err(BridgeError::UsageMismatch);
                }
                range_inside(from_offset, bytes, source.bytes)?;
                if bytes > room || !aligned(from_offset) || !aligned(bytes) {
                    return Err(BridgeError::OutOfBounds);
                }
                if bytes == 0 {
                    let mark = ring.begin_write(slot, 0, device)?;
                    parts.readbacks.keep(mark);
                    return Ok(());
                }
                let (from_offset, to_offset, length) = (
                    to_native(from_offset)?,
                    to_native(offset)?,
                    to_native(bytes)?,
                );
                let mark = ring.begin_write(slot, bytes, device)?;
                let copied = parts.native.copy_buffers(
                    &source.native.0,
                    from_offset,
                    slots_buffer,
                    to_offset,
                    length,
                );
                (mark, copied)
            }
            ReadSource::Texture {
                texture,
                origin,
                extent,
                bytes_per_row,
            } => {
                let read = table.read(&self.guard, texture)?;
                let source = as_texture(&read)?;
                if !source.usage.contains(TextureUsage::COPY_SOURCE) || source.format.is_depth() {
                    return Err(BridgeError::UsageMismatch);
                }
                if extent.contains(&0) {
                    if origin[0] > source.width || origin[1] > source.height {
                        return Err(BridgeError::OutOfBounds);
                    }
                    let mark = ring.begin_write(slot, 0, device)?;
                    parts.readbacks.keep(mark);
                    return Ok(());
                }
                let region = TexelRegion::of(source, origin, extent)?;
                let span = rows_span(
                    source,
                    &region,
                    offset,
                    bytes_per_row,
                    device.largest_texture_side(),
                    true,
                )?;
                // The rows inside the slot, the last one packed (P53).
                if span > room {
                    return Err(BridgeError::OutOfBounds);
                }
                let (to_offset, pitch) = (to_native(offset)?, to_native(bytes_per_row)?);
                let mark = ring.begin_write(slot, span, device)?;
                let copied = parts.native.copy_texture_to_buffer(
                    source,
                    region,
                    slots_buffer,
                    to_offset,
                    pitch,
                );
                (mark, copied)
            }
        };
        match copied {
            Ok(()) => {
                parts.readbacks.keep(mark);
                Ok(())
            }
            Err(error) => {
                ring.discard(mark);
                Err(error)
            }
        }
    }

    /// Makes the batch present `image` of `surface` (F21 `present`; P84, P87, P153, P158): on the
    /// path `copy`, with the output image `output` copied into it; on the path `compose`, as the
    /// commands of this batch wrote it, nothing copied: the commands that write the texture of the
    /// image (its inscription, [`SurfaceImage::slot`]) are encoded in this batch, before its
    /// submission, so that under Metal 4 they run after the queue waited for the drawable; a write
    /// of the slot encoded in another batch, or after this presentation, is a fault of the caller
    /// the boundary does not check (the contract of [`SurfaceImage::slot`]). Refused: an image of
    /// another surface or of a generation of the chain passed (`gpu.stale_handle`); its texture not
    /// of the size, the format and the path of the layer (`BridgeSurface::fits`), or, on the path
    /// `compose`, its place no longer holding the slot the image was given at its acquisition
    /// (`BridgeSurface::keeps_inscription_of`: its inscription refused, its place retired since by
    /// a `configure` of the path or of the format, or inscribed anew), the image then let go, never
    /// held (`gpu.surface.image_stale`: made before a change of the layer, delivered after it); an
    /// output given on the path `compose` or none on the path `copy` (`gpu.invalid_description`);
    /// on the path `copy`, the output not a live texture of this device with the use of copy source
    /// and the format of the layer (`gpu.usage_mismatch`) or not of the size of the image
    /// (`gpu.out_of_bounds`); one image per batch (`gpu.invalid_description`). A time `at` is
    /// refused while the surface has a display link (`gpu.surface.target_time_with_link`: Apple
    /// asserts on a presentation at a time with the link); accepted, no link is accepted until the
    /// image is given to the API or its batch thrown away, so that no order of calls in safe code
    /// presents at a time with a link. The images presented before are not read here: they were
    /// read at the beginning of the turn (`link_update` or `acquire`, P149). The image is presented
    /// by the submission of the batch, after its commands: Metal 4, the queue waits for the
    /// drawable before the command buffer, signals it after, then the drawable is presented; Metal
    /// 3, the command buffer presents it. `at`, a time of the clock of Core Animation in seconds,
    /// is when it is to show; a time already past presents at once, counted
    /// (`SurfaceCounters::past_times`, P158).
    ///
    /// Refused, nothing native is done and the image goes back to its surface, held (P150). A
    /// batch thrown away gives it back too; once submitted, it is the API's (P153).
    ///
    /// Cost: four messages (the texture of the drawable, its two sides and its format), and one
    /// more on the path `copy` (its path); on the path `copy`, one read of the table and the copy
    /// (one message, and one more if no pass of copy is open); with a time, two atomic operations;
    /// for a surface set to estimate, one message for the identity of the drawable, and one push
    /// at the submission; at the submission, one message under Metal 3, three under Metal 4. No
    /// allocation.
    pub fn present(
        &mut self,
        device: &BridgeDevice,
        surface: &mut BridgeSurface,
        output: Option<NativeSlot>,
        mut image: SurfaceImage,
        at: Option<f64>,
    ) -> Result<(), BridgeError> {
        crate::autorelease::per_call(|| {
            self.check(device)?;
            if surface.device() != device.id() {
                return Err(BridgeError::WrongDevice);
            }
            // An image of another surface, or of a generation of the chain passed (P87).
            if !surface.owns(&image) {
                return Err(BridgeError::StaleHandle);
            }
            let desc = surface.desc();
            let output = match (desc.final_copy, output) {
                (FinalCopy::Copy, Some(output)) => Some(output),
                (FinalCopy::Compose, None) => None,
                (FinalCopy::Copy, None) | (FinalCopy::Compose, Some(_)) => {
                    return Err(BridgeError::InvalidDescription);
                }
            };
            if self.parts.presenting.is_some() {
                return Err(BridgeError::InvalidDescription);
            }
            let extent = surface.extent();
            // P84 held by the code: an image of the layer whose size, format or path is not the
            // layer's (made before a change of the layer, delivered after it) is let go, never
            // held.
            let drawn = image.texture().ok_or(BridgeError::SurfaceImageStale)?;
            if !surface.fits(&drawn) {
                image.retire();
                return Err(BridgeError::SurfaceImageStale);
            }
            // On the path `compose`, an image whose place no longer holds its slot (taken on the
            // path `copy` before a `configure`, its inscription refused, or retired since by a
            // `configure` of the path or of the format) is written by no batch through a slot
            // alive: let go, never presented with a content not drawn.
            if desc.final_copy == FinalCopy::Compose && !surface.keeps_inscription_of(&image) {
                image.retire();
                return Err(BridgeError::SurfaceImageStale);
            }
            // On the path `copy`, the output read once, held for the copy below.
            let read = output
                .map(|output| device.table().read(&self.guard, output))
                .transpose()?;
            let source = read.as_deref().map(as_texture).transpose()?;
            if let Some(source) = source {
                if !source.usage.contains(TextureUsage::COPY_SOURCE) || source.format != desc.format
                {
                    return Err(BridgeError::UsageMismatch);
                }
                if source.width != extent.width || source.height != extent.height {
                    return Err(BridgeError::OutOfBounds);
                }
            }
            // P158: a time with a link is refused; a time already past, in the clock of Metal's
            // presentations, presents at once, counted; a time ahead keeps a link out until the
            // image is given to the API. One read of the clock per presentation at a time.
            let (at, past) = match at {
                Some(_) if image.linked() => return Err(BridgeError::TargetTimeWithLink),
                Some(time) if time <= crate::surface::media_time() => (None, true),
                Some(time) => {
                    image.aim_at_a_time()?;
                    (Some(time), false)
                }
                None => (None, false),
            };
            if let Some(source) = source {
                self.parts
                    .native
                    .copy_into_drawable(&source.native.0, &drawn)?;
            }
            // Counted at the submission: a refused copy, or a batch thrown away, presents nothing.
            if past {
                image.mark_past_time();
            }
            surface.estimate_presented(&mut image, at);
            self.parts.presenting = Some((image, at));

            Ok(())
        })
    }
}

impl BridgeDevice {
    /// A command pool for batches of `queue` (F15); their parts are made at the first opening.
    /// Off the image.
    ///
    /// Under Metal 4, the pool takes a place among the places of its queue, one free and with no
    /// feedback awaited, refused when none is (`gpu.table_full`; `gpu.pools.max_per_queue`
    /// places), after every other check: the array of the submission token, reserved at the
    /// opening at that bound, is never touched (§3.11). One compare-and-swap per place tried, and
    /// one allocation more (the place, shared with the pool's parts); given back once the pool and
    /// every set of its parts died.
    pub fn create_pool(&self, queue: NativeQueue) -> Result<CommandPool, BridgeError> {
        self.timelines().queue(queue.index())?;
        let metal4 = matches!(self.queue_object(queue)?, QueueObject::Metal4(_));
        let place = if metal4 {
            Some(Arc::new(self.timelines().take_pool_place(queue)?))
        } else {
            None
        };
        Ok(CommandPool {
            device: self.id(),
            queue,
            shared: Arc::new(PoolShared {
                parts_out: AtomicBool::new(false),
                returned: ArrayQueue::new(PARTS_PER_POOL),
                place,
                #[cfg(test)]
                sets_made: core::sync::atomic::AtomicUsize::new(0),
            }),
            spare: None,
        })
    }

    /// A pool for batches of `queue` with its parts made, so that its first batch allocates
    /// nothing: the pools of the reservoirs and of the workers (F15). Off the image.
    pub(crate) fn ready_pool(&self, queue: NativeQueue) -> Result<CommandPool, BridgeError> {
        let mut pool = self.create_pool(queue)?;
        let parts = crate::autorelease::per_call(|| self.new_batch_parts(&pool))?;
        pool.spare = Some(parts);
        Ok(pool)
    }

    /// Opens a batch in `pool` (F15): refused while its parts are out (a batch of the pool open,
    /// or submitted and its parts neither given back by [`CommandPool::recycle`] nor come home by
    /// its box), or while its parts are not free to reopen (P38: under Metal 4, until the feedback
    /// of their last commit came, and, for parts that presented, the GPU reached their value, the
    /// allocator being reset only then; under Metal 3, until the GPU reached it; the worker takes a
    /// spare pool instead, without waiting). The flag is read first, then the box: a pool never
    /// makes a second set of parts while its own come home. No wait is given here: the waits of a
    /// submission are given to [`BridgeDevice::submit`] (P74).
    ///
    /// Cost on the path of an image: one atomic read of the pool; for parts come home by its box
    /// (a spent batch let go, not given back by [`CommandPool::recycle`]), the take from the box,
    /// two atomic reads, a compare-and-swap and a store; the guard's three atomic operations; under
    /// Metal 4, one atomic read of the mark noted (and one message to the event for parts that
    /// presented), the allocator's reset and the command buffer's begin, two messages; under Metal
    /// 3, one message to the event and the new command buffer, one message. No allocation, no count
    /// touched, once the pool's parts are made.
    pub fn open_batch(
        &self,
        pool: &mut CommandPool,
        kind: BatchKind,
    ) -> Result<NativeBatch, BridgeError> {
        crate::autorelease::per_call(|| {
            if pool.device != self.id() {
                return Err(BridgeError::WrongDevice);
            }
            // `Acquire`: pairs with the `Release` of the return or the death of parts that were
            // out, on another thread.
            if pool.shared.parts_out.load(Ordering::Acquire) {
                return Err(BridgeError::PoolBusy);
            }
            pool.take_returned();
            let mut parts = match pool.spare.take() {
                Some(parts) => parts,
                None => self.new_batch_parts(pool)?,
            };
            if !parts.free_to_reopen() {
                pool.spare = Some(parts);
                return Err(BridgeError::PoolBusy);
            }
            if let Err(error) = parts.begin() {
                pool.spare = Some(parts);
                return Err(error);
            }
            // The pool's owner alone raises it: `Relaxed`.
            pool.shared.parts_out.store(true, Ordering::Relaxed);
            let epochs = parts
                .epochs
                .take()
                .unwrap_or_else(|| Arc::clone(self.epochs()));
            Ok(NativeBatch {
                guard: Epochs::open_owned(epochs, kind),
                parts,
            })
        })
    }

    /// The parts of the batches of `pool`, made at its first opening, or again once a batch open
    /// was let go with them (a fault). Off the image: it allocates. What Metal gives to be
    /// released later (the array of the attachments, the attachment) goes in the pool of the
    /// opening that makes them (P181). The command buffer of Metal 3 is made at each opening, not
    /// here.
    fn new_batch_parts(&self, pool: &CommandPool) -> Result<Box<BatchParts>, BridgeError> {
        let parts = self.new_parts(pool.queue, pool.shared.place.as_ref())?;
        let event = self
            .events()
            .retained(pool.queue)
            .ok_or(BridgeError::UnknownQueue)?;
        #[cfg(test)]
        pool.shared.sets_made.fetch_add(1, Ordering::Relaxed);
        Ok(Box::new(BatchParts {
            queue: pool.queue,
            native: BatchNative::new(
                parts,
                crate::draw::Declared::reserved(self.table().capacity())?,
            ),
            readbacks: ReadChain::new(Arc::clone(self.readback_slots())),
            lease: Arc::downgrade(&pool.shared),
            event,
            epochs: Some(Arc::clone(self.epochs())),
            open: false,
            timed: false,
            value: NOTHING_SUBMITTED,
            presenting: None,
            shown: None,
            in_flight_parts: self.pool_home().in_flight_parts(),
            #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
            held: None,
        }))
    }

    /// The native parts of a batch of `queue`; under Metal 4, of the pool of the place `place`,
    /// with their commit feedback.
    fn new_parts(
        &self,
        queue: NativeQueue,
        place: Option<&Arc<PoolPlace>>,
    ) -> Result<Parts, BridgeError> {
        Ok(match self.queue_object(queue)? {
            QueueObject::Metal4(queue) => {
                // Never: a pool of Metal 4 holds its place from its creation.
                let place = place.ok_or(BridgeError::TableFull)?;
                let feedback = commit_feedback(place);
                let pass = MTL4RenderPassDescriptor::new();
                let attachments = pass.colorAttachments();
                // SAFETY: P40 — the index of the attachment, `CLEARED_ATTACHMENT`, is below
                // `APPLE_COLOR_TARGETS_PER_PASS` (checked when the crate compiles), the color
                // targets every pass descriptor of the floor has: inside the array.
                let attachment =
                    unsafe { attachments.objectAtIndexedSubscript(CLEARED_ATTACHMENT) };
                Parts::Metal4 {
                    queue: Retained::clone(queue),
                    tables: crate::argument_table::ArgumentTables::new(self.native())?,
                    allocator: self
                        .native()
                        .newCommandAllocator()
                        .ok_or(BridgeError::NativeRefused)?,
                    buffer: self
                        .native()
                        .newCommandBuffer()
                        .ok_or(BridgeError::NativeRefused)?,
                    attachment: clearing(attachment),
                    pass,
                    feedback,
                }
            }
            QueueObject::Metal3 { queue, fence } => {
                let pass = MTLRenderPassDescriptor::new();
                let attachments = pass.colorAttachments();
                // SAFETY: P40 — the index of the attachment, `CLEARED_ATTACHMENT`, is below
                // `APPLE_COLOR_TARGETS_PER_PASS` (checked when the crate compiles), the color
                // targets every pass descriptor of the floor has: inside the array.
                let attachment =
                    unsafe { attachments.objectAtIndexedSubscript(CLEARED_ATTACHMENT) };
                Parts::Metal3 {
                    wait_buffer: None,
                    fence: Retained::clone(fence),
                    buffer: None,
                    queue: Retained::clone(queue),
                    attachment: clearing(attachment),
                    pass,
                }
            }
        })
    }

    /// Submits `batches`, in their order, on their queue, with the waits of the submission (F18;
    /// P72 to P75): every batch of this device and of one queue, every wait towards a value
    /// already submitted on its queue (P74, `gpu.wait_not_submitted`); under Metal 3, the command
    /// buffer of the waits made and written, which may wait for a command buffer of the queue to
    /// free itself, never under the token (§10 invariant 6); takes the queue's token, refused while
    /// another holds it (`gpu.queue_busy`), which it holds only for calls that never wait. The
    /// array of the token holds every run by construction, with no refusal of size: each batch
    /// open holds a place of its queue (its pool's, which its parts hold even past their pool), a
    /// pool has one batch open at a time, and a queue has as many places as its array. Then: the
    /// waits (Metal 4: the queue's; Metal 3: the command buffer of them, committed first and kept
    /// by the first batch); each batch ended;
    /// Metal 4: the batches committed by one call per run, a batch that presents cutting the runs
    /// (the batches before it; the wait for its drawable, its own call, the signal of the drawable
    /// and its presentation; the batches after it), each call with the options of the parts of its
    /// run's first batch, whose mark is armed and whose block is set just before it, each batch of
    /// the run noting that mark (§3.10), then the queue signals the value the boundary gives;
    /// Metal 3: each batch committed, the last signaling that value. The value is recorded;
    /// each batch's chain of readback slots turns `Written`; each guard closes, after the value is
    /// recorded. The batches are drained into `spent`, in their order (P72: submitted once);
    /// refused, nothing native is committed and `batches` is left as it was: refused by the token
    /// under Metal 3, the command buffer of the waits was already made and written, and is let go
    /// uncommitted, never in the queue. Gives the value signaled.
    ///
    /// Cost on the path of an image: one comparison per batch and per wait; one pop and one push
    /// of the token's box; Metal 4: one message per wait, one end per batch, one write of the array
    /// and of an ordinary integer (the mark noted) per batch, per run one atomic store (the mark
    /// armed), one message (the block set) and one commit (one run for a submission that presents
    /// nothing, three around a batch that presents, with its wait, its signal and its
    /// presentation), and one signal;
    /// Metal 3: for a submission that waits, one command buffer more (its pool, one message per
    /// wait, one commit), made before the token: its making may wait for a command buffer of the
    /// queue to free itself, and a refusal by the token lets it go, made for nothing, each try
    /// again making it anew; then one commit per batch and the signal encoded; one store of the
    /// value, one read of the link and one swap per readback slot of a chain, one closing per
    /// guard. No allocation when `spent` has room for the batches.
    ///
    /// Nothing declared: the form of [`Self::submit_declared`] with [`SubmitEntry::NONE`], for the
    /// callers that have no bands (the one writing of the submission,
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/024-gpu-annexe-du-10-la-surface-des-crates-f.md`
    /// annex of §10, F18).
    pub fn submit(
        &self,
        batches: &mut Vec<NativeBatch>,
        waits: &[NativeWait],
        spent: &mut Vec<SpentBatch>,
    ) -> Result<u64, BridgeError> {
        self.submit_declared(batches, waits, &SubmitEntry::NONE, spent)
    }

    /// Submits `batches` as [`Self::submit`] says, `declared` judged first by the check of the
    /// declared accesses (§3.9, DEC-241; F18), before any native call: once the batches and the
    /// waits are checked, each access of each pass against the record of its resource, refused by
    /// `gpu.cut_missing` (the pass, the index of the access, the last access) when neither the cut
    /// at the border of its pass nor a wait of the submission orders it after the last one; the
    /// records of a pass written once all its accesses are judged, put back if the submission fails
    /// before its commit, and given the value signaled once it is committed. Nothing is judged for
    /// [`SubmitEntry::NONE`] (one read of a length), nor without a table reserved
    /// ([`Self::reserve_access_check`]). The token of the table is held from the judgment to the
    /// commit: a second submitter that declares something meanwhile is refused (`gpu.queue_busy`),
    /// nothing touched.
    ///
    /// Cost on the path of an image, beyond [`Self::submit`]: what the check costs (`crate::access`,
    /// per declared access); no allocation.
    pub fn submit_declared(
        &self,
        batches: &mut Vec<NativeBatch>,
        waits: &[NativeWait],
        declared: &SubmitEntry<'_>,
        spent: &mut Vec<SpentBatch>,
    ) -> Result<u64, BridgeError> {
        crate::autorelease::per_call(|| {
            let queue = batches
                .first()
                .map(|batch| batch.parts.queue)
                .ok_or(BridgeError::InvalidDescription)?;
            for batch in batches.iter() {
                if batch.guard.device() != self.id() {
                    return Err(BridgeError::WrongDevice);
                }
                if batch.parts.queue != queue {
                    return Err(BridgeError::InvalidDescription);
                }
            }
            for &wait in waits {
                self.timelines().check_wait(wait)?;
            }
            // The check of the declared accesses, before any native call: let go on a failure
            // below, it puts back what it wrote.
            let judged = self.judge(declared, queue.index(), waits)?;
            // Metal 3: the command buffer of the waits, made off the token (§10 invariant 6).
            let written = match batches.first() {
                Some(first) if !waits.is_empty() => {
                    first.parts.write_waits(waits, self.events())?
                }
                _ => None,
            };
            let mut token = self.timelines().take_token(queue)?;
            if !waits.is_empty()
                && let Some(first) = batches.first_mut()
            {
                first
                    .parts
                    .commit_waits(waits, self.events(), self.own_waits_kept(), written);
            }
            let value = token.next_value();
            let signaled = value.value();
            for batch in batches.iter_mut() {
                batch.parts.end();
            }
            let timed = batches.iter().any(|batch| batch.parts.timed);
            match batches.first().map(|batch| &batch.parts.native.parts) {
                Some(Parts::Metal4 { queue, .. }) => {
                    let timed = if timed { metal4_commits(batches) } else { 0 };
                    commit_metal4(queue, batches, &mut token, (signaled, timed));
                }
                _ => {
                    let last = batches.len() - 1;
                    let times = self.timelines().commit_log(queue).filter(|_| timed);
                    let commits = t3dd_base::saturated_u32(batches.len());
                    for (index, batch) in batches.iter().enumerate() {
                        if let (Some(times), Some(buffer)) = (times, batch.parts.metal3_buffer()) {
                            times.note_buffer((signaled, commits), buffer);
                        }
                        batch
                            .parts
                            .commit_metal3((index == last).then_some(signaled));
                    }
                }
            }
            token.record(value);
            drop(token);
            if let Some(judged) = judged {
                judged.commit(signaled);
            }
            for NativeBatch { guard, mut parts } in batches.drain(..) {
                parts.submitted(signaled);
                // The guard closes after the value is recorded (§3.12 point 3).
                parts.epochs = guard.close();
                spent.push(SpentBatch { parts: Some(parts) });
            }
            Ok(signaled)
        })
    }
}

/// `color` as Metal takes a value of clearing.
pub(crate) fn native_clear(color: ClearColor) -> MTLClearColor {
    let [red, green, blue, alpha] = color;
    MTLClearColor {
        red,
        green,
        blue,
        alpha,
    }
}

/// The attachment of a clearing pass: cleared at its load, stored at its end, set once, and set
/// again by a pass of drawing that used it.
fn clearing(
    attachment: Retained<MTLRenderPassColorAttachmentDescriptor>,
) -> Retained<MTLRenderPassColorAttachmentDescriptor> {
    attachment.setLoadAction(MTLLoadAction::Clear);
    attachment.setStoreAction(MTLStoreAction::Store);
    attachment
}

/// A command buffer of Metal 4, as the array of a commit names it.
type CommandBufferPointer = NonNull<ProtocolObject<dyn MTL4CommandBuffer>>;

// P72: the array of a commit holds addresses as `usize`, read by Metal as pointers to command
// buffers: the two have the same size and the same alignment.
const _: () = assert!(
    size_of::<usize>() == size_of::<CommandBufferPointer>()
        && align_of::<usize>() == align_of::<CommandBufferPointer>()
);

/// The commits [`commit_metal4`] makes of `batches`: one per batch that presents, one per run of
/// the others.
fn metal4_commits(batches: &[NativeBatch]) -> u32 {
    let mut commits = 0;
    let mut in_run = false;
    for batch in batches {
        let presents = batch.parts.presented().is_some();
        commits += u32::from(presents || !in_run);
        in_run = !presents;
    }
    commits
}

/// Commits the batches of a submission of Metal 4, ended, on `queue`, by one call per run (§3.11):
/// a batch that presents cuts the runs, the queue waiting for its drawable before its own call,
/// then signaling and presenting the drawable; after the last call, the queue signals `signal`.
/// The array of the token, reserved at the opening at the bound of the pools of the queue, holds
/// the run: no allocation. Each run is committed with the options of the parts of its first batch
/// (§3.10), and each batch of it notes the place of those parts, whose mark the feedback of the
/// commit returns. `timed` commits when their times are asked, 0 otherwise. The caller holds the
/// queue's token; the batches, each of a place of their queue, fit in its array.
fn commit_metal4(
    queue: &ProtocolObject<dyn MTL4CommandQueue>,
    batches: &[NativeBatch],
    token: &mut SubmitToken<'_>,
    (signal, timed): (u64, u32),
) {
    // The commit feedback of the first batch of the run the array holds, if any.
    let mut first: Option<&CommitFeedback> = None;
    for batch in batches {
        let Parts::Metal4 {
            buffer, feedback, ..
        } = &batch.parts.native.parts
        else {
            continue;
        };
        let address = Retained::as_ptr(buffer).expose_provenance();
        match batch.parts.presented() {
            Some((drawable, at)) => {
                if let Some(run) = first.take() {
                    commit_run(queue, token, run, (signal, false, timed));
                }
                queue.waitForDrawable(drawable);
                token.array().push(address);
                feedback.noted.set(feedback.index);
                // The last commit of the submission when no batch follows it.
                let last = core::ptr::eq(batch, batches.last().unwrap_or(batch));
                commit_run(queue, token, feedback, (signal, last, timed));
                queue.signalDrawable(drawable);
                match at {
                    Some(time) => drawable.presentAtTime(time),
                    None => drawable.present(),
                }
            }
            None => {
                let run = *first.get_or_insert(feedback);
                feedback.noted.set(run.index);
                token.array().push(address);
            }
        }
    }
    if let Some(run) = first {
        commit_run(queue, token, run, (signal, true, timed));
    }
    if let Some(batch) = batches.first() {
        queue.signalEvent_value(batch.parts.event(), signal);
    }
}

/// Commits the run of command buffers of Metal 4 the array of `token` holds, by one call with the
/// options of `first`, the commit feedback of its first batch, and empties the array. Just before
/// the call, with nothing between that may fail or give the thread back: the mark of `first` is
/// armed with `signal`, saying whether this commit is the `last` of its submission, whose
/// feedback alone raises the floor of the returns of the queue, and the `timed` commits of the
/// submission (three atomic stores), then its
/// block is set on its options (one message):
/// Metal empties the blocks of an options object when it commits it, so each commit that takes
/// them sets the block again, once. Every refusal of the submission came before.
fn commit_run(
    queue: &ProtocolObject<dyn MTL4CommandQueue>,
    token: &mut SubmitToken<'_>,
    first: &CommitFeedback,
    (signal, last, timed): (u64, bool, u32),
) {
    if let Some(mark) = first.mark() {
        mark.time(timed);
        mark.arm(signal, last);
        #[cfg(test)]
        mark.count_set();
    }
    let block = RcBlock::as_ptr(&first.block);
    // SAFETY: P209 — the block is a valid pointer, the one of `first.block`, of the type Metal
    // takes; the parts hold the block and the options as long as a commit that names them may call
    // it back; let go before its feedback, which their mark tells truly, they leave both, with
    // their place, to the guard of their device, which holds them until it came, or keep both
    // until the end of the process: the parts, then the guard, hold their place, so no other parts
    // arm that mark meanwhile, and it is taken again only once it awaits no feedback; its
    // closure is `Send + Sync + 'static` (checked when it is made), holds only a count of the marks
    // and an index read by `get`, and panics nowhere; set once per commit, here, just before the
    // commit that takes it, so never twice without a commit between.
    unsafe { first.options.addFeedbackHandler(block) };
    let array = token.array();
    let count = array.len();
    let pointer = NonNull::from(array.as_mut_slice()).cast::<CommandBufferPointer>();
    // SAFETY: P72 — each command buffer of the array is ended, of this device, and committed once:
    // its batch is consumed by `submit`; the array holds `count` addresses, taken by
    // `expose_provenance` from command buffers the batches of the submission hold alive for the
    // call, and `usize` has the size and the alignment of the pointer Metal reads (asserted when
    // the crate compiles); the options are those of the parts of the run's first batch, which the
    // submission holds, used by this one thread under the queue's token, as the header of the
    // method asks of options used again; P75 — the caller holds the queue's token.
    unsafe { queue.commit_count_options(pointer, count, &first.options) };
    array.clear();
    token.count_commit();
}

/// The commit feedback of the parts of a pool of Metal 4, of the place `place` (§3.10): its
/// options and its block, made once, off the image; the block is set on the options by each commit
/// that takes them ([`commit_run`]).
fn commit_feedback(place: &Arc<PoolPlace>) -> CommitFeedback {
    let index = place.index();
    // The block holds the table, not the place: a block kept past its parts keeps no place taken,
    // and the place, given back, is taken again only once its mark awaits no feedback.
    let shared = Arc::clone(place.marks());
    let work = move |feedback: NonNull<ProtocolObject<dyn MTL4CommitFeedback>>| {
        if let Some(asked) = shared.get(index).and_then(FeedbackMark::times_asked) {
            // SAFETY: P224 — Metal hands its feedback to the block, not null by the type of the
            // block, alive for its call; the borrow ends in this call, which reads two numbers.
            let feedback = unsafe { feedback.as_ref() };
            // Before the mark is returned: a value reached has its times noted. The mark is armed
            // again only once it is returned, so it still holds the value of this commit.
            shared.commits.note_feedback(asked, feedback);
        }
        // For the mark, that Metal called the block is the fact.
        feedback_block_work(&shared, index);
    };
    crate::event::assert_send_sync_static(&work);
    // P208 — made without a parameter, by a safe function of the bindings; not safe between
    // threads: only the holder of these parts, the submission under the queue's token, uses it,
    // never shared by reference, moved with the native parts (P173).
    let options = MTL4CommitOptions::new();
    CommitFeedback {
        options,
        block: RcBlock::new(work),
        _place: Arc::clone(place),
        marks: Arc::clone(place.marks()),
        index,
        noted: Cell::new(index),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::common::paths;
    use crate::cut::{Cut, PassKinds};
    use crate::device::OpenedDevice;
    use crate::device::tests::{open_on, send, send_declared, wait_done};
    use crate::memory::{BufferDesc, TextureDesc, TextureFormat};
    use crate::queue::ApiPath;
    use crate::readback::{ReadOutcome, ReadSlot};
    use crate::test_support::Must;
    use crate::upload::{RegionOutcome, UploadRing};

    /// The format of the textures of these tests, and the bytes of its texel.
    const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
    const TEXEL: u64 = FORMAT.texel_bytes();

    /// The bytes of the upload ring of the bench, in its one region.
    pub(crate) const RING_BYTES: u64 = 4096;

    /// A cut from the copies to the copies: what a copy wrote, the next one reads.
    const COPY_TO_COPY: Cut = Cut {
        before: PassKinds::COPY,
        after: PassKinds::COPY,
    };

    /// The texel the tests paint at column `x` and row `y`: each tells its place.
    fn texel(x: u32, y: u32) -> [u8; 4] {
        let (x, y) = (x as u8, y as u8);
        [x, y, 0x80 | (x << 3) | y, 0xFF]
    }

    /// The texels of row `y` of a painted texture `width` texels wide.
    fn painted_row(width: u32, y: u32) -> Vec<u8> {
        (0..width).flat_map(|x| texel(x, y)).collect()
    }

    /// The texels of a texture of `width` × `height` painted by [`texel`], rows packed.
    fn painting(width: u32, height: u32) -> Vec<u8> {
        (0..height).flat_map(|y| painted_row(width, y)).collect()
    }

    /// A device with what the copies and the draws need: a pool on its first queue and an
    /// upload ring, its one region open from the first service point. The one bench of the tests
    /// of the batches, the copies and the drawing (`crate::sealed_tests::DrawStage` holds one).
    pub(crate) struct Stage {
        pub(crate) opened: OpenedDevice,
        pub(crate) pool: CommandPool,
        pub(crate) ring: UploadRing,
    }

    impl Stage {
        /// The bench of the path `api`, its ring a source of copies.
        pub(crate) fn new(api: ApiPath) -> Self {
            Self::over(open_on(api), BufferUsage::COPY_SOURCE)
        }

        /// The bench over `opened`, its ring of the uses `ring_usage`.
        pub(crate) fn over(opened: OpenedDevice, ring_usage: BufferUsage) -> Self {
            let device = &opened.device;
            let pool = device.create_pool(device.queue(0).must()).must();
            let ring = device
                .create_upload_ring(
                    &BufferDesc {
                        bytes: RING_BYTES,
                        kind: MemoryKind::Upload,
                        usage: ring_usage,
                        upload_ring: true,
                    },
                    core::num::NonZeroUsize::MIN,
                )
                .must();
            Self { opened, pool, ring }
        }

        pub(crate) fn device(&self) -> &BridgeDevice {
            &self.opened.device
        }

        /// A texture of `width` × `height` texels of [`FORMAT`], a source and a destination of
        /// copies.
        fn texture(&self, width: u32, height: u32) -> NativeSlot {
            self.device()
                .create_texture(&TextureDesc {
                    width,
                    height,
                    format: FORMAT,
                    usage: TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
                    kind: MemoryKind::Device,
                })
                .must()
        }

        /// A buffer of `bytes` bytes, a source and a destination of copies.
        pub(crate) fn buffer(&self, bytes: u64) -> NativeSlot {
            self.device()
                .create_buffer(&BufferDesc {
                    bytes,
                    kind: MemoryKind::Device,
                    usage: BufferUsage::COPY_SOURCE.with(BufferUsage::COPY_DESTINATION),
                    upload_ring: false,
                })
                .must()
        }

        /// The service point that makes what was created resident, and the region of the ring
        /// open.
        pub(crate) fn ready(&mut self) {
            self.opened.service.service(&self.opened.device).must();
            assert_eq!(
                self.ring.begin_region(self.device(), 0, None),
                Ok(RegionOutcome::Opened)
            );
        }

        pub(crate) fn batch(&mut self) -> NativeBatch {
            self.opened
                .device
                .open_batch(&mut self.pool, BatchKind::Image)
                .must()
        }

        /// `bytes` written in a slice of the ring: its offset in the ring's buffer.
        fn upload(&self, bytes: &[u8]) -> u64 {
            let mut slice = self.ring.upload_slice(0, bytes.len()).must();
            for (to, from) in slice.bytes().iter_mut().zip(bytes) {
                to.write(*from);
            }
            slice.offset()
        }

        /// Writes `bytes` at the start of `buffer`, in `batch`, then cuts: the next copy reads
        /// them.
        fn write_buffer(&self, batch: &mut NativeBatch, buffer: NativeSlot, bytes: &[u8]) {
            let copy = BufferCopy {
                source: self.ring.slot(),
                source_offset: self.upload(bytes),
                destination: buffer,
                destination_offset: 0,
                bytes: bytes.len() as u64,
            };
            batch.copy_buffer(self.device(), &copy).must();
            batch.cut(self.device(), &COPY_TO_COPY).must();
        }

        /// Writes `bytes`, rows packed, into the whole of `texture` of `sides`, in `batch`, then
        /// cuts.
        pub(crate) fn write_texture(
            &self,
            batch: &mut NativeBatch,
            texture: NativeSlot,
            sides: [u32; TEXEL_AXES],
            bytes: &[u8],
        ) {
            let copy = BufferToTexture {
                source: self.ring.slot(),
                source_offset: self.upload(bytes),
                bytes_per_row: u64::from(sides[0]) * TEXEL,
                destination: texture,
                origin: [0, 0],
                extent: sides,
            };
            batch.copy_buffer_to_texture(self.device(), &copy).must();
            batch.cut(self.device(), &COPY_TO_COPY).must();
        }

        /// Submits `batch`, waits until the GPU is done, and gives its parts back to the pool.
        pub(crate) fn run(&mut self, batch: NativeBatch) {
            self.run_declared(batch, &SubmitEntry::NONE);
        }

        /// Submits `batch` with what it `declared`, waits until the GPU is done, and gives its
        /// parts back to the pool.
        pub(crate) fn run_declared(&mut self, batch: NativeBatch, declared: &SubmitEntry<'_>) {
            let queue = batch.queue();
            let sent = send_declared(&self.opened.device, batch, &[], declared);
            wait_done(&self.opened, queue, sent.value);
            self.pool.recycle(sent.spent).must();
        }

        /// The bytes of `slot`, written by a batch the GPU is done with; the slot is free again.
        pub(crate) fn read(&self, slot: ReadSlot) -> Vec<u8> {
            let ReadOutcome::Ready(borrow) = self.device().try_take(slot).must() else {
                panic!("the slot is written and its writer done");
            };
            borrow.bytes().to_vec()
        }

        /// The whole of `texture` of `sides` read into `slot`, rows packed, in a batch of its
        /// own.
        pub(crate) fn read_texture(
            &mut self,
            texture: NativeSlot,
            sides: [u32; TEXEL_AXES],
            slot: ReadSlot,
        ) -> Vec<u8> {
            let mut batch = self.batch();
            let whole = ReadSource::Texture {
                texture,
                origin: [0, 0],
                extent: sides,
                bytes_per_row: u64::from(sides[0]) * TEXEL,
            };
            batch.read_back(self.device(), whole, slot).must();
            self.run(batch);
            self.read(slot)
        }

        /// The first `bytes` bytes of `buffer` read into `slot`, in a batch of its own.
        pub(crate) fn read_buffer(
            &mut self,
            buffer: NativeSlot,
            bytes: u64,
            slot: ReadSlot,
        ) -> Vec<u8> {
            let mut batch = self.batch();
            let from = ReadSource::Buffer {
                buffer,
                offset: 0,
                bytes,
            };
            batch.read_back(self.device(), from, slot).must();
            self.run(batch);
            self.read(slot)
        }
    }

    /// `a_fill_writes_its_byte_on_both_paths` (F16h, P212): a buffer written to zero, then filled
    /// with one byte over its whole length, reads that byte in every byte; a range not aligned,
    /// empty or past the buffer, a buffer without the use of a copy destination, or an upload
    /// ring, is refused before any native call. On each path. Fault seen failing: the range given
    /// to Metal in words (`bytes / 4`), the last three quarters of the buffer keep their zeros.
    #[test]
    fn a_fill_writes_its_byte_on_both_paths() {
        const BYTES: u64 = 64;
        const BYTE: u8 = 0xA5;
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let buffer = stage.buffer(BYTES);
            let source_only = stage
                .device()
                .create_buffer(&BufferDesc {
                    bytes: BYTES,
                    kind: MemoryKind::Device,
                    usage: BufferUsage::COPY_SOURCE,
                    upload_ring: false,
                })
                .must();
            stage.ready();
            let mut batch = stage.batch();
            stage.write_buffer(&mut batch, buffer, &[0; BYTES as usize]);
            let fill = |offset, bytes| BufferFill {
                buffer,
                offset,
                bytes,
                byte: BYTE,
            };
            let device = stage.device();
            for refused in [fill(2, 8), fill(0, 6), fill(0, 0), fill(4, BYTES)] {
                assert_eq!(
                    batch.fill_buffer(device, &refused),
                    Err(BridgeError::OutOfBounds),
                    "{api:?}: {refused:?}"
                );
            }
            for not_a_destination in [source_only, stage.ring.slot()] {
                let refused = BufferFill {
                    buffer: not_a_destination,
                    ..fill(0, BYTES)
                };
                assert_eq!(
                    batch.fill_buffer(device, &refused),
                    Err(BridgeError::UsageMismatch),
                    "{api:?}"
                );
            }
            batch.fill_buffer(device, &fill(0, BYTES)).must();
            stage.run(batch);
            let slot = stage.device().readback_slot(0).must();
            let read = stage.read_buffer(buffer, BYTES, slot);
            assert_eq!(read, [BYTE; BYTES as usize], "{api:?}");
        }
    }

    /// `a_texture_region_copy_keeps_its_texels` (F16h, P213): a square of 2 × 2 texels copied
    /// from the corner of a painted texture of 4 × 4 into the middle of a texture of 4 × 4 written
    /// to zero, read back whole: the square holds the texels of the source, every other texel its
    /// zero. On each path. Fault seen failing: the origin of the destination ignored, the square
    /// lands in the corner.
    #[test]
    fn a_texture_region_copy_keeps_its_texels() {
        const SIDES: [u32; 2] = [4, 4];
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let (source, destination) = (stage.texture(4, 4), stage.texture(4, 4));
            stage.ready();
            let mut batch = stage.batch();
            stage.write_texture(&mut batch, source, SIDES, &painting(4, 4));
            stage.write_texture(&mut batch, destination, SIDES, &[0; 64]);
            let copy = TextureCopy {
                source,
                source_origin: [0, 0],
                destination,
                destination_origin: [1, 1],
                extent: [2, 2],
            };
            batch.copy_texture(stage.device(), &copy).must();
            stage.run(batch);
            let slot = stage.device().readback_slot(0).must();
            let read = stage.read_texture(destination, SIDES, slot);
            for y in 0..4 {
                for x in 0..4 {
                    let at = ((y * 4 + x) * 4) as usize;
                    let inside = (1..3).contains(&x) && (1..3).contains(&y);
                    let expected = if inside { texel(x - 1, y - 1) } else { [0; 4] };
                    assert_eq!(read[at..at + 4], expected, "{api:?}: texel ({x}, {y})");
                }
            }
        }
    }

    /// `overlapping_regions_of_one_texture_are_refused` (P55, P54, P53): in one texture, two
    /// regions that share a texel are refused, two apart are copied; a region past a side, an
    /// extent of no texel and two formats are refused, each before any native call. Fault seen
    /// failing: the check of P55 taken out, the overlapping copy passes.
    #[test]
    fn overlapping_regions_of_one_texture_are_refused() {
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let texture = stage.texture(4, 4);
            let other_format = stage
                .device()
                .create_texture(&TextureDesc {
                    width: 4,
                    height: 4,
                    format: TextureFormat::R32Float,
                    usage: TextureUsage::COPY_DESTINATION,
                    kind: MemoryKind::Device,
                })
                .must();
            stage.ready();
            let mut batch = stage.batch();
            let device = stage.device();
            let copy = |destination, destination_origin, extent| TextureCopy {
                source: texture,
                source_origin: [0, 0],
                destination,
                destination_origin,
                extent,
            };
            for refused in [
                copy(texture, [1, 1], [2, 2]),
                copy(texture, [1, 0], [2, 1]),
                copy(texture, [3, 3], [2, 2]),
                copy(texture, [2, 2], [0, 2]),
                copy(texture, [u32::MAX, 0], [2, 2]),
            ] {
                assert_eq!(
                    batch.copy_texture(device, &refused),
                    Err(BridgeError::OutOfBounds),
                    "{api:?}: {refused:?}"
                );
            }
            assert_eq!(
                batch.copy_texture(device, &copy(other_format, [0, 0], [2, 2])),
                Err(BridgeError::UsageMismatch),
                "{api:?}"
            );
            for apart in [copy(texture, [2, 2], [2, 2]), copy(texture, [0, 2], [2, 2])] {
                assert_eq!(batch.copy_texture(device, &apart), Ok(()), "{api:?}");
            }
            stage.run(batch);
        }
    }

    /// `a_part_of_a_texture_is_read_back` (F16o, P53): the square of 2 × 2 texels from (1, 2) of
    /// a painted texture of 4 × 4, read into a slot with rows of its own width: the slot holds its
    /// texels, the borrow its bytes alone; a region past a side is refused. On each path. Fault
    /// seen failing: the size of the texture taken for the extent, the rows of the whole texture
    /// pass the region's and the read is refused.
    #[test]
    fn a_part_of_a_texture_is_read_back() {
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let texture = stage.texture(4, 4);
            stage.ready();
            let mut batch = stage.batch();
            stage.write_texture(&mut batch, texture, [4, 4], &painting(4, 4));
            let slot = stage.device().readback_slot(0).must();
            let part = |origin, extent| ReadSource::Texture {
                texture,
                origin,
                extent,
                bytes_per_row: 2 * TEXEL,
            };
            let device = stage.device();
            assert_eq!(
                batch.read_back(device, part([3, 2], [2, 2]), slot),
                Err(BridgeError::OutOfBounds),
                "{api:?}"
            );
            batch.read_back(device, part([1, 2], [2, 2]), slot).must();
            stage.run(batch);
            let expected: Vec<u8> = [(1, 2), (2, 2), (1, 3), (2, 3)]
                .into_iter()
                .flat_map(|(x, y)| texel(x, y))
                .collect();
            assert_eq!(stage.read(slot), expected, "{api:?}");
        }
    }

    /// `an_empty_read_back_is_written_empty` (F16o): a read of a buffer of zero bytes and one of a
    /// region of width zero, alone in their batch: no pass is opened, and after the submission each
    /// slot is written, its borrow an empty slice. On each path. Fault seen failing: the slot not
    /// taken for an empty source, the slot stays free and its reading says it was never written.
    #[test]
    fn an_empty_read_back_is_written_empty() {
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let texture = stage.texture(4, 4);
            let buffer = stage.buffer(16);
            stage.ready();
            let (from_buffer, from_texture) = (
                stage.device().readback_slot(0).must(),
                stage.device().readback_slot(1).must(),
            );
            let mut batch = stage.batch();
            let device = stage.device();
            let empty_buffer = ReadSource::Buffer {
                buffer,
                offset: 0,
                bytes: 0,
            };
            let empty_region = ReadSource::Texture {
                texture,
                origin: [1, 2],
                extent: [0, 2],
                bytes_per_row: 0,
            };
            batch.read_back(device, empty_buffer, from_buffer).must();
            batch.read_back(device, empty_region, from_texture).must();
            assert!(
                !batch.parts.native.opened_a_pass,
                "{api:?}: no copy encoded"
            );
            stage.run(batch);
            for slot in [from_buffer, from_texture] {
                assert_eq!(stage.read(slot), Vec::<u8>::new(), "{api:?}");
            }
        }
    }

    /// `a_texture_is_copied_into_a_buffer` (F16h, P53): the square of 2 × 2 texels from (2, 1) of
    /// a painted texture of 4 × 4 copied into a buffer from the offset 16, its rows 16 bytes
    /// apart, then the buffer read back: each row at its place, the bytes around them kept; an
    /// offset not a multiple of 16, a region past a side, an upload ring as the destination, are
    /// refused. On each path. Fault seen failing: the size of the texture taken for the extent,
    /// the rows of the whole texture pass the region's and the copy is refused.
    #[test]
    fn a_texture_is_copied_into_a_buffer() {
        const BYTES: u64 = 48;
        const MARK: u8 = 0x3C;
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let texture = stage.texture(4, 4);
            let buffer = stage.buffer(BYTES);
            stage.ready();
            let mut batch = stage.batch();
            stage.write_texture(&mut batch, texture, [4, 4], &painting(4, 4));
            stage.write_buffer(&mut batch, buffer, &[MARK; BYTES as usize]);
            let copy = |destination, destination_offset, origin| TextureToBuffer {
                source: texture,
                origin,
                extent: [2, 2],
                destination,
                destination_offset,
                bytes_per_row: 16,
            };
            let device = stage.device();
            for refused in [copy(buffer, 8, [2, 1]), copy(buffer, 16, [3, 1])] {
                assert_eq!(
                    batch.copy_texture_to_buffer(device, &refused),
                    Err(BridgeError::OutOfBounds),
                    "{api:?}: {refused:?}"
                );
            }
            assert_eq!(
                batch.copy_texture_to_buffer(device, &copy(stage.ring.slot(), 16, [2, 1])),
                Err(BridgeError::UsageMismatch),
                "{api:?}"
            );
            batch
                .copy_texture_to_buffer(device, &copy(buffer, 16, [2, 1]))
                .must();
            stage.run(batch);
            let slot = stage.device().readback_slot(0).must();
            let read = stage.read_buffer(buffer, BYTES, slot);
            let mut expected = vec![MARK; BYTES as usize];
            for (row, y) in [1, 2].into_iter().enumerate() {
                let at = 16 + row * 16;
                expected[at..at + 4].copy_from_slice(&texel(2, y));
                expected[at + 4..at + 8].copy_from_slice(&texel(3, y));
            }
            assert_eq!(read, expected, "{api:?}");
        }
    }

    /// `a_whole_texture_is_read_with_spaced_rows` (F16o, P53;
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/026-gpu-suite-p1-f2-l-adaptateur-existe-et-n.md`):
    /// a painted texture of 3 × 3 `rgba8_unorm` read whole into a slot that holds a mark, its rows
    /// 16 bytes apart: row i is at the bytes [16 i, 16 i + 12) with its texels, the four bytes
    /// after each of the first two rows keep the mark, and the borrow ends with the last row. On
    /// each path. Fault seen failing: `bytes_per_row` ignored, the rows packed 12 bytes apart.
    #[test]
    fn a_whole_texture_is_read_with_spaced_rows() {
        const STEP: u64 = 16;
        const MARK: u8 = 0xEE;
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let texture = stage.texture(3, 3);
            let marks = stage.buffer(3 * STEP);
            stage.ready();
            let slot = stage.device().readback_slot(0).must();
            // The mark in the slot, by a fill read back into it.
            let mut batch = stage.batch();
            let fill = BufferFill {
                buffer: marks,
                offset: 0,
                bytes: 3 * STEP,
                byte: MARK,
            };
            batch.fill_buffer(stage.device(), &fill).must();
            batch.cut(stage.device(), &COPY_TO_COPY).must();
            stage.write_texture(&mut batch, texture, [3, 3], &painting(3, 3));
            let marked = ReadSource::Buffer {
                buffer: marks,
                offset: 0,
                bytes: 3 * STEP,
            };
            batch.read_back(stage.device(), marked, slot).must();
            stage.run(batch);
            assert_eq!(stage.read(slot), [MARK; 3 * STEP as usize], "{api:?}");
            let mut batch = stage.batch();
            let spaced = ReadSource::Texture {
                texture,
                origin: [0, 0],
                extent: [3, 3],
                bytes_per_row: STEP,
            };
            batch.read_back(stage.device(), spaced, slot).must();
            stage.run(batch);
            let read = stage.read(slot);
            assert_eq!(read.len(), 2 * STEP as usize + 12, "{api:?}");
            for y in 0..3 {
                let at = y as usize * STEP as usize;
                assert_eq!(read[at..at + 12], painted_row(3, y), "{api:?}: row {y}");
                if y < 2 {
                    assert_eq!(read[at + 12..at + 16], [MARK; 4], "{api:?}: after row {y}");
                }
            }
        }
    }

    /// `a_packed_last_row_is_copied` (P53;
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/026-gpu-suite-p1-f2-l-adaptateur-existe-et-n.md`):
    /// the three copies between a buffer and a texture take rows `step` apart whose last one holds
    /// only the texels of its row: a buffer of exactly `(h − 1) × step + ℓ` bytes copied into a
    /// texture of 3 × 3, read back; the texture copied into such a buffer, read back; two rows of
    /// it read into a slot of `(h − 1) × step + ℓ` bytes. On each path. Fault seen failing: the
    /// bound `h × step`, each copy refused.
    #[test]
    fn a_packed_last_row_is_copied() {
        const STEP: u64 = 16;
        const ROW: u64 = 3 * TEXEL;
        const PACKED: u64 = 2 * STEP + ROW;
        // Two rows 36 bytes apart fill a slot of 48 bytes, the last one packed.
        const SLOT_STEP: u64 = 36;
        const SLOT_BYTES: u64 = SLOT_STEP + ROW;
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let texture = stage.texture(3, 3);
            let (rows_in, rows_out) = (stage.buffer(PACKED), stage.buffer(PACKED));
            let ring = stage.device().create_readback_ring(1, SLOT_BYTES).must();
            stage.ready();
            let small = stage.device().readback_slot_in(ring, 0).must();
            let mut spaced = vec![0; PACKED as usize];
            for y in 0..3 {
                let at = y as usize * STEP as usize;
                spaced[at..at + ROW as usize].copy_from_slice(&painted_row(3, y));
            }
            let mut batch = stage.batch();
            stage.write_buffer(&mut batch, rows_in, &spaced);
            let into_texture = BufferToTexture {
                source: rows_in,
                source_offset: 0,
                bytes_per_row: STEP,
                destination: texture,
                origin: [0, 0],
                extent: [3, 3],
            };
            batch
                .copy_buffer_to_texture(stage.device(), &into_texture)
                .must();
            batch.cut(stage.device(), &COPY_TO_COPY).must();
            let out_of_texture = TextureToBuffer {
                source: texture,
                origin: [0, 0],
                extent: [3, 3],
                destination: rows_out,
                destination_offset: 0,
                bytes_per_row: STEP,
            };
            batch
                .copy_texture_to_buffer(stage.device(), &out_of_texture)
                .must();
            let two_rows = ReadSource::Texture {
                texture,
                origin: [0, 1],
                extent: [3, 2],
                bytes_per_row: SLOT_STEP,
            };
            batch.read_back(stage.device(), two_rows, small).must();
            stage.run(batch);
            let slot = stage.device().readback_slot(0).must();
            let whole = stage.read_texture(texture, [3, 3], slot);
            assert_eq!(whole, painting(3, 3), "{api:?}");
            let read = stage.read_buffer(rows_out, PACKED, slot);
            for y in 0..3 {
                let at = y as usize * STEP as usize;
                assert_eq!(
                    read[at..at + ROW as usize],
                    painted_row(3, y),
                    "{api:?}: row {y}"
                );
            }
            let read = stage.read(small);
            let last = SLOT_STEP as usize;
            assert_eq!(read.len(), SLOT_BYTES as usize, "{api:?}");
            assert_eq!(read[..ROW as usize], painted_row(3, 1), "{api:?}");
            assert_eq!(read[last..], painted_row(3, 2), "{api:?}");
        }
    }

    /// `a_last_row_past_the_buffer_is_refused` (P53): the same three copies, the buffer one byte
    /// short of `(h − 1) × step + ℓ`, or, for the slot, whose bytes are a multiple of 16, the
    /// rows four bytes further apart than those that fill it: each is refused
    /// (`gpu.out_of_bounds`), before any native call. On each path. Fault seen failing: the last
    /// row not counted (`(h − 1) × step`), the copies pass.
    #[test]
    fn a_last_row_past_the_buffer_is_refused() {
        const STEP: u64 = 16;
        const ROW: u64 = 3 * TEXEL;
        const SHORT: u64 = 2 * STEP + ROW - 1;
        const SLOT_BYTES: u64 = 48;
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let texture = stage.texture(3, 3);
            let short = stage.buffer(SHORT);
            let ring = stage.device().create_readback_ring(1, SLOT_BYTES).must();
            stage.ready();
            let mut batch = stage.batch();
            let device = stage.device();
            let small = device.readback_slot_in(ring, 0).must();
            let into_texture = BufferToTexture {
                source: short,
                source_offset: 0,
                bytes_per_row: STEP,
                destination: texture,
                origin: [0, 0],
                extent: [3, 3],
            };
            assert_eq!(
                batch.copy_buffer_to_texture(device, &into_texture),
                Err(BridgeError::OutOfBounds),
                "{api:?}"
            );
            let out_of_texture = TextureToBuffer {
                source: texture,
                origin: [0, 0],
                extent: [3, 3],
                destination: short,
                destination_offset: 0,
                bytes_per_row: STEP,
            };
            assert_eq!(
                batch.copy_texture_to_buffer(device, &out_of_texture),
                Err(BridgeError::OutOfBounds),
                "{api:?}"
            );
            let two_rows = ReadSource::Texture {
                texture,
                origin: [0, 1],
                extent: [3, 2],
                bytes_per_row: SLOT_BYTES - ROW + TEXEL,
            };
            assert_eq!(
                batch.read_back(device, two_rows, small),
                Err(BridgeError::OutOfBounds),
                "{api:?}"
            );
            stage.pool.discard(batch).must();
        }
    }

    /// `metal3_wait_buffer_is_made_off_the_token` (§10 invariant 6, P74): under Metal 3, making the
    /// command buffer of the waits of a submission waits while its queue has no command buffer
    /// free (Apple, `makeCommandBuffer()`: it "blocks the calling CPU thread when the queue
    /// doesn't have any free command buffers"); that making comes before the token of the queue
    /// is taken, so that a submission held there never makes another refused by
    /// `gpu.queue_busy`. The queue is filled with command buffers held on the GPU behind a brake,
    /// until a making waits; a submission with a wait is held making its command buffer of waits;
    /// all that time the token stays free; the brake released, the submission ends.
    ///
    /// That the queue was full is proven, not guessed: behind the brake no command buffer of the
    /// queue completes, so a making that waits waits until the brake is released, and the filler
    /// makes nothing between the start of the submission and that release; Metal gives neither
    /// the number of free command buffers of a queue nor a making that does not wait, so the
    /// start is when the filler stays in one making (`FILLER_STILL`), and a start too early
    /// fails the test with its reason. Every way out of the scope, a failure included, releases
    /// the brake and stops the filler first (`Unbrake`): a failure never hangs the run.
    #[test]
    fn metal3_wait_buffer_is_made_off_the_token() {
        use core::sync::atomic::AtomicUsize;
        use core::time::Duration;
        use std::time::Instant;
        /// How long the token is looked at while the submission is held: long against the
        /// native calls of a submission, short against the delay of a fault.
        const LOOKED_AT: Duration = Duration::from_millis(300);
        /// How long the filler stays in one making before the submission starts: long against
        /// a making of a queue with a command buffer free, short against the delay of a fault.
        const FILLER_STILL: Duration = Duration::from_millis(200);
        /// Releases the brake, then stops the filler, when it dies: at the end of the scope, or
        /// during a failure, before the scope joins its threads.
        struct Unbrake<'t> {
            stop: &'t AtomicBool,
            brake: &'t ProtocolObject<dyn MTLSharedEvent>,
        }
        impl Drop for Unbrake<'_> {
            fn drop(&mut self) {
                self.stop.store(true, Ordering::Release);
                self.brake.setSignaledValue(1);
            }
        }
        for (_, api) in paths()
            .into_iter()
            .filter(|(_, api)| *api == ApiPath::Metal3)
        {
            let opened = open_on(api);
            let device = &opened.device;
            let queue = device.queue(0).must();
            let (mut pool, mut brake_pool) = (
                device.create_pool(queue).must(),
                device.create_pool(queue).must(),
            );
            // A value of the queue already submitted, for the wait; the batch that waits for it
            // opened now, its own command buffer made before the queue is full. Begun without a
            // cut, its wait towards its own queue is kept: a command buffer of waits is made.
            let first = send(
                device,
                device.open_batch(&mut pool, BatchKind::Image).must(),
                &[],
            );
            let wait = NativeWait {
                queue,
                value: first.value,
            };
            wait_done(&opened, queue, first.value);
            pool.recycle(first.spent).must();
            let waiting = device.open_batch(&mut pool, BatchKind::Image).must();
            let Parts::Metal3 { queue: native, .. } = &waiting.parts.native.parts else {
                panic!("a batch of Metal 3");
            };
            let native = Retained::clone(native);
            let brake = device.open_batch(&mut brake_pool, BatchKind::Image).must();
            let held = brake.hold_on_gpu(device);
            let braked = send(device, brake, &[]);
            let (entered, made) = (AtomicUsize::new(0), AtomicUsize::new(0));
            let (stop, started, ended) = (
                AtomicBool::new(false),
                AtomicBool::new(false),
                AtomicBool::new(false),
            );
            let mut busy = 0_u64;
            let after = std::thread::scope(|scope| {
                let unbrake = Unbrake {
                    stop: &stop,
                    brake: &held,
                };
                // The filler: command buffers of the queue, each committed behind the brake,
                // until a making waits for one to free itself.
                let filler = scope.spawn(|| {
                    while !stop.load(Ordering::Acquire) {
                        objc2::rc::autoreleasepool(|_| {
                            entered.fetch_add(1, Ordering::AcqRel);
                            let buffer = native.commandBuffer().must();
                            made.fetch_add(1, Ordering::AcqRel);
                            buffer.commit();
                        });
                    }
                });
                let filling = Instant::now();
                let mut last = made.load(Ordering::Acquire);
                let mut still = Instant::now();
                let full_at = loop {
                    assert!(
                        filling.elapsed() < crate::common::FAULT_DELAY,
                        "the queue never filled"
                    );
                    let now_made = made.load(Ordering::Acquire);
                    let inside = entered.load(Ordering::Acquire) > now_made;
                    if now_made != last || !inside {
                        last = now_made;
                        still = Instant::now();
                    } else if still.elapsed() >= FILLER_STILL {
                        break now_made;
                    }
                    std::thread::yield_now();
                };
                // The submission with a wait: held while it makes its command buffer of waits.
                let submitter = scope.spawn(|| {
                    let mut batches = vec![waiting];
                    let mut spent = Vec::with_capacity(1);
                    started.store(true, Ordering::Release);
                    let value = device.submit(&mut batches, &[wait], &mut spent).must();
                    ended.store(true, Ordering::Release);
                    (value, spent.pop().must())
                });
                crate::test_support::wait_until("the submission never started", || {
                    started.load(Ordering::Acquire)
                });
                let looking = Instant::now();
                while looking.elapsed() < LOOKED_AT {
                    match device.timelines().take_token(queue) {
                        Ok(token) => drop(token),
                        Err(BridgeError::QueueBusy) => busy += 1,
                        Err(error) => panic!("{error:?}"),
                    }
                    std::thread::yield_now();
                }
                let (made_then, ended_then) =
                    (made.load(Ordering::Acquire), ended.load(Ordering::Acquire));
                drop(unbrake);
                assert_eq!(
                    made_then, full_at,
                    "the filler made more after the start: the queue was not full"
                );
                assert!(
                    !ended_then,
                    "the submission was not held: its making did not wait"
                );
                filler.join().must();
                submitter.join().must()
            });
            assert_eq!(
                busy, 0,
                "the token was held while the command buffer of the waits was made"
            );
            wait_done(&opened, queue, after.0);
            pool.recycle(after.1).must();
            brake_pool.recycle(braked.spent).must();
        }
    }
}
