//! The stage of one output and the graph of its image (`docs/design/presentation.md` §3.12, §3.13,
//! §4; amendment 23 lines 2 to 5).
//!
//! **The graph**, posed by the module at its point of service, compiled by the board of the
//! outputs and handed to the conductor with the stage: the root, which applies the settings of the
//! stage first; the copy of the image shown into the output, the one node that records; the lend
//! of the tapes; their encoding; their submission; their taking back; the notice « image
//! submitted », pushed to the thread of presentation. The nodes of the card reach the device
//! through its gate only: the graph keeps no device alive.
//!
//! **The stage** asks an image at each refresh of its timer that the bound of the images in flight
//! allows (`image_due`); the conductor launches it only when something is new. Its outputs of one
//! device share one group: never two images of one device out (amendment 23 line 4).

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;

use t3dd_base::{FrameIndex, ModuleName, NanoDuration, Nanos, Rate};
use t3dd_collections::BoundedQueue;
use t3dd_frame::conductor::{ImageGroup, ImageInput, ImageReport, ImageRequest, OutputStage};
use t3dd_gpu::{
    GpuError, ImageAccess, ImageTape, ImageTapesOutcome, ImageTapesSlot, LendTapesTask,
    NativeEncodeTask, PassHeader, PassRegion, SubmitTask, TakeBackTapesTask, TextureCopy,
    TextureId, TextureRegion,
};
use t3dd_platform::WindowId;
use t3dd_settings::PublishedCopies;
use t3dd_tasks::{
    BoundGraph, ExclusiveOutcome, ExclusiveTask, GraphCompiler, GraphSpec, NodeKind, NodeSpec,
    OrderConstraint, RunInput, TaskContext, TaskFault,
};

use crate::counters::{LostReason, OutputCounters};
use crate::in_flight::InFlight;
use crate::settings::MOST_IN_FLIGHT;
use crate::source::TimerSource;

/// The module, as its nodes name it.
pub const MODULE: ModuleName = ModuleName("present");

/// Fixed (structure): the notices of one output, one per image that may be in flight and one
/// more: the ring cannot be full (§3.12).
const NOTICES: usize = MOST_IN_FLIGHT as usize + 1;

/// Fixed (format): the number of the pass of the copy into the output, as a report names it.
const COPY_PASS: u32 = 1;

/// The notice « image submitted », pushed by the last node of an image.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImageSubmitted {
    /// The image.
    pub image: FrameIndex,
    /// Whether an image was copied into the output: without one, nothing is presented.
    pub shown: bool,
}

/// What an output is now, as `present.output.list` says it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum OutputState {
    /// Its surface is being made.
    Creating,
    /// It presents.
    Running,
    /// An older surface of its window is not given back or not destroyed yet.
    Releasing,
    /// Its thread ended on an error or a panic.
    Failed,
    /// It ended: its window closed, or the module stops.
    Ended,
}

impl OutputState {
    /// Fixed (format): every state, in the order of its number.
    const ALL: [Self; 5] = [
        Self::Creating,
        Self::Running,
        Self::Releasing,
        Self::Failed,
        Self::Ended,
    ];

    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Creating => "creating",
            Self::Running => "running",
            Self::Releasing => "releasing",
            Self::Failed => "failed",
            Self::Ended => "ended",
        }
    }
}

/// What every party of one output shares: the stage, its nodes, its thread of presentation and
/// the module. Atomic words and queues of fixed places, made off the image.
#[derive(Debug)]
pub struct OutputShared {
    window: WindowId,
    /// The counts.
    pub counters: OutputCounters,
    /// The images in flight.
    pub in_flight: InFlight,
    notices: BoundedQueue<ImageSubmitted>,
    /// The image the current run draws: written by the root, read by the notice.
    image: AtomicU64,
    /// Whether the current run copied an image into the output.
    copied: AtomicBool,
    /// The output of the window, by its word; 0 for none yet.
    output: AtomicU64,
    /// Its size, width high.
    output_size: AtomicU64,
    /// The image shown, by its word; 0 for none.
    shown: AtomicU64,
    /// Its size, width high.
    shown_size: AtomicU64,
    /// The thread of presentation, set as it starts.
    thread: OnceLock<Thread>,
    /// Whether the window is hidden or minimised.
    occluded: AtomicBool,
    /// Whether no image is due while the window is hidden (`present.occluded_policy = pause`).
    pause_when_hidden: AtomicBool,
    state: AtomicU8,
    /// Whether the output must be built again at the next point of service: its list of tapes
    /// was lost, or its device ends.
    rebuild: AtomicBool,
    /// What asks the service of the module, which builds the output again.
    service: OnceLock<t3dd_module::ServiceRequester>,
    /// Whether the capabilities of the surface are to be read again (`present.output.reread`).
    reread: AtomicBool,
    /// What the last read of the capabilities found: the formats and the modes the surface
    /// announces, each count in its half, and the reads made; 0 before the first.
    capabilities: AtomicU64,
    /// The reads of the capabilities made, and those that found a change.
    rereads: AtomicU64,
    /// Whether the thread of presentation panics at its next notice, for the tests.
    #[cfg(test)]
    panic_next: AtomicBool,
    /// The images out of the outputs it shares with others, for the tests.
    #[cfg(test)]
    pub(crate) watch: OnceLock<Arc<ImagesOut>>,
    /// The case of the tapes of the stage posed last, for the tests.
    #[cfg(test)]
    slot: std::sync::Mutex<Option<ImageTapesSlot>>,
}

/// The images out at once of the outputs that share it, and the most ever: for the tests.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct ImagesOut {
    pub(crate) out: core::sync::atomic::AtomicU32,
    pub(crate) most: core::sync::atomic::AtomicU32,
}

/// Packs a size, width high.
pub(crate) fn pack(size: [u32; crate::PAIR]) -> u64 {
    (u64::from(size[0]) << u32::BITS) | u64::from(size[1])
}

/// The size `pack` wrote.
pub(crate) fn unpack(word: u64) -> [u32; crate::PAIR] {
    [
        u32::try_from(word >> u32::BITS).unwrap_or(u32::MAX),
        u32::try_from(word & u64::from(u32::MAX)).unwrap_or(u32::MAX),
    ]
}

impl OutputShared {
    /// The shared state of the output of `window`.
    pub fn new(window: WindowId) -> Self {
        Self {
            window,
            counters: OutputCounters::default(),
            in_flight: InFlight::default(),
            notices: BoundedQueue::new(
                core::num::NonZeroUsize::new(NOTICES).unwrap_or(core::num::NonZeroUsize::MIN),
            ),
            image: AtomicU64::new(0),
            copied: AtomicBool::new(false),
            output: AtomicU64::new(0),
            output_size: AtomicU64::new(0),
            shown: AtomicU64::new(0),
            shown_size: AtomicU64::new(0),
            thread: OnceLock::new(),
            occluded: AtomicBool::new(false),
            pause_when_hidden: AtomicBool::new(true),
            state: AtomicU8::new(OutputState::Creating as u8),
            rebuild: AtomicBool::new(false),
            service: OnceLock::new(),
            reread: AtomicBool::new(false),
            capabilities: AtomicU64::new(0),
            rereads: AtomicU64::new(0),
            #[cfg(test)]
            panic_next: AtomicBool::new(false),
            #[cfg(test)]
            watch: OnceLock::new(),
            #[cfg(test)]
            slot: std::sync::Mutex::new(None),
        }
    }

    /// Its window.
    pub fn window(&self) -> WindowId {
        self.window
    }

    /// Its state.
    pub fn state(&self) -> OutputState {
        OutputState::ALL
            .get(usize::from(self.state.load(Ordering::Acquire)))
            .copied()
            .unwrap_or(OutputState::Creating)
    }

    /// Writes its state.
    pub fn set_state(&self, state: OutputState) {
        self.state.store(state as u8, Ordering::Release);
    }

    /// The thread of presentation, as it starts.
    pub fn set_thread(&self, thread: Thread) {
        let _ = self.thread.set(thread);
    }

    /// Wakes the thread of presentation: an unpark, never a wait.
    pub fn wake(&self) {
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }

    /// The next notice, for the thread of presentation.
    pub fn next_notice(&self) -> Option<ImageSubmitted> {
        self.notices.pop()
    }

    /// The output and its size, written by the thread of presentation once its surface gives its
    /// format; `None` clears it.
    pub fn set_output(&self, output: Option<(TextureId, [u32; crate::PAIR])>) {
        if let Some((_, size)) = output {
            self.output_size.store(pack(size), Ordering::Relaxed);
        }
        self.output.store(
            output.map_or(0, |(texture, _)| texture.raw().to_word()),
            Ordering::Release,
        );
    }

    /// The output and its size.
    pub fn output(&self) -> Option<(TextureId, [u32; crate::PAIR])> {
        texture_of(self.output.load(Ordering::Acquire))
            .map(|texture| (texture, unpack(self.output_size.load(Ordering::Relaxed))))
    }

    /// The image the output shows, of `size`; `None` shows nothing.
    pub fn show(&self, shown: Option<(TextureId, [u32; crate::PAIR])>) {
        if let Some((_, size)) = shown {
            self.shown_size.store(pack(size), Ordering::Relaxed);
        }
        self.shown.store(
            shown.map_or(0, |(texture, _)| texture.raw().to_word()),
            Ordering::Release,
        );
    }

    /// Whether the output is given an image to show.
    pub fn shows_something(&self) -> bool {
        self.shown.load(Ordering::Acquire) != 0
    }

    /// The image shown and its size.
    fn shown(&self) -> Option<(TextureId, [u32; crate::PAIR])> {
        texture_of(self.shown.load(Ordering::Acquire))
            .map(|texture| (texture, unpack(self.shown_size.load(Ordering::Relaxed))))
    }

    /// Whether the window is hidden, as its notices say.
    pub fn set_occluded(&self, occluded: bool) {
        self.occluded.store(occluded, Ordering::Release);
    }

    /// Whether no image is due while the window is hidden.
    pub fn set_pause_when_hidden(&self, pause: bool) {
        self.pause_when_hidden.store(pause, Ordering::Relaxed);
    }

    /// Whether the output must be built again.
    pub fn take_rebuild(&self) -> bool {
        self.rebuild.swap(false, Ordering::AcqRel)
    }

    /// Pushes `notice` as the last node of an image does, for the tests.
    #[cfg(test)]
    pub(crate) fn push_notice_for_tests(&self, notice: ImageSubmitted) {
        if self.notices.push(notice).is_ok() {
            self.in_flight.notice_pushed();
        }
    }

    /// Keeps a clone of the case of the tapes of the stage posed, for the tests.
    #[cfg(test)]
    pub(crate) fn keep_slot_for_tests(&self, slot: &ImageTapesSlot) {
        *self
            .slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(slot.clone());
    }

    /// Takes the list of the tapes out of the case of the stage posed last, as a fault of a node
    /// loses it: whether one was taken.
    #[cfg(test)]
    pub(crate) fn lose_list_for_tests(&self) -> bool {
        self.slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(ImageTapesSlot::take)
            .is_some()
    }

    /// Makes the thread of presentation panic at its next notice, for the tests.
    #[cfg(test)]
    pub(crate) fn panic_at_next_notice(&self) {
        self.panic_next.store(true, Ordering::Release);
    }

    /// Whether the thread of presentation must panic now, for the tests.
    #[cfg(test)]
    pub(crate) fn take_panic(&self) -> bool {
        self.panic_next.swap(false, Ordering::AcqRel)
    }

    /// Asks the output built again at the next point of service.
    pub fn ask_rebuild(&self) {
        self.rebuild.store(true, Ordering::Release);
        if let Some(service) = self.service.get() {
            service.request();
        }
    }

    /// Asks the capabilities of the surface read again by the thread of presentation, which it
    /// wakes.
    pub fn ask_reread(&self) {
        self.reread.store(true, Ordering::Release);
        self.wake();
    }

    /// Whether a read of the capabilities is asked, lowering the ask.
    pub fn take_reread(&self) -> bool {
        self.reread.swap(false, Ordering::AcqRel)
    }

    /// Notes what a read of the capabilities found: the formats and the modes the surface
    /// announces. Whether they changed since the last read.
    pub fn note_capabilities(&self, formats: u32, modes: u32) -> bool {
        let found = pack([formats, modes]);
        let before = self.capabilities.swap(found, Ordering::AcqRel);
        self.rereads.fetch_add(1, Ordering::Relaxed);
        before != 0 && before != found
    }

    /// What the last read of the capabilities found (formats, modes), and the reads made.
    pub fn capabilities(&self) -> ([u32; crate::PAIR], u64) {
        (
            unpack(self.capabilities.load(Ordering::Acquire)),
            self.rereads.load(Ordering::Relaxed),
        )
    }

    /// Its shared state, the service of the module asked through `service` when the output must
    /// be built again.
    pub fn with_service(self, service: t3dd_module::ServiceRequester) -> Self {
        let _ = self.service.set(service);
        self
    }
}

/// The texture of a word, 0 for none.
fn texture_of(word: u64) -> Option<TextureId> {
    t3dd_base::RawHandle::from_word(word).map(TextureId::from_raw)
}

/// The stage of one output (`OutputStage`), on the thread of the conductor.
pub struct PresentStage {
    shared: Arc<OutputShared>,
    access: ImageAccess,
    slot: ImageTapesSlot,
    timer: TimerSource,
    /// `present.images_in_flight`.
    in_flight: u32,
    /// A request of the system held for the next image due.
    asked: bool,
    /// Its list of tapes lost, or its device ended: it asks no image more, its output being
    /// built again. One image lost per loss, never a run of them.
    retired: bool,
}

impl core::fmt::Debug for PresentStage {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PresentStage")
            .field("window", &self.shared.window)
            .finish_non_exhaustive()
    }
}

impl PresentStage {
    /// The stage of the output `shared`, its images on the device of `access` through `slot`, at
    /// the period `period` of its display, `in_flight` images in flight.
    pub fn new(
        shared: Arc<OutputShared>,
        access: ImageAccess,
        slot: ImageTapesSlot,
        period: NanoDuration,
        in_flight: u32,
    ) -> Self {
        Self {
            shared,
            access,
            slot,
            timer: TimerSource::new(period),
            in_flight,
            asked: false,
            retired: false,
        }
    }

    /// Whether no image is due: the window hidden under `pause`.
    fn paused(&self) -> bool {
        self.shared.occluded.load(Ordering::Acquire)
            && self.shared.pause_when_hidden.load(Ordering::Relaxed)
    }
}

impl OutputStage for PresentStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        if self.retired || self.paused() {
            return None;
        }
        // The refresh first: a request of the system waits for its refresh, never more.
        if !self.timer.take_due(now) {
            return None;
        }
        let device = self.access.enter();
        if self.shared.in_flight.count(device.as_deref()) >= self.in_flight {
            return None;
        }
        let redraw = core::mem::take(&mut self.asked);
        Some(ImageRequest {
            at: now,
            display_at: Some(self.timer.next(now)),
            redraw,
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        if self.paused() {
            return None;
        }
        // Before its first look, the timer is due at once.
        Some(self.timer.next(Nanos(0)))
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, report: &ImageReport, _copies: &PublishedCopies) {
        let shared = &self.shared;
        OutputCounters::count(&shared.counters.rendered);
        let lost = match self.slot.last_outcome() {
            ImageTapesOutcome::LendRefused => Some(LostReason::ImageOverlap),
            ImageTapesOutcome::DeviceEnded => {
                self.retired = true;
                shared.ask_rebuild();
                Some(LostReason::DeviceEnded)
            }
            ImageTapesOutcome::NoList => {
                self.retired = true;
                OutputCounters::count(&shared.counters.tapes_lost);
                shared.ask_rebuild();
                Some(LostReason::ImageAborted)
            }
            ImageTapesOutcome::NoImageYet
            | ImageTapesOutcome::Lent
            | ImageTapesOutcome::TakenBack => None,
        };
        // An image whose notice never left is lost here; one whose notice left is the thread's.
        if let Some(reason) = lost.or(report.failed.then_some(LostReason::ImageAborted)) {
            shared.counters.lose(reason);
        }
    }

    fn system_image_requested(&mut self) {
        self.asked = true;
    }

    fn image_group(&self) -> Option<ImageGroup> {
        Some(ImageGroup(self.access.group()))
    }
}

/// The root of the graph: applies the settings of the stage, notes the image.
struct RootTask {
    shared: Arc<OutputShared>,
}

impl ExclusiveTask for RootTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        if let Some(input) = input.as_any_mut().downcast_mut::<ImageInput>() {
            input.apply_settings();
            self.shared.image.store(input.image.0, Ordering::Relaxed);
        }
        self.shared.copied.store(false, Ordering::Relaxed);
        #[cfg(test)]
        if let Some(watch) = self.shared.watch.get() {
            let out = watch.out.fetch_add(1, Ordering::AcqRel) + 1;
            watch.most.fetch_max(out, Ordering::AcqRel);
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The copy of the image shown into the output: the one node that records. It takes the list of
/// the case (emptied of what a fault left), adds its tape, puts it back.
struct CopyTask {
    shared: Arc<OutputShared>,
    access: ImageAccess,
    slot: ImageTapesSlot,
}

impl CopyTask {
    /// Records the copy of `shown` into `output` on `device`.
    fn record(
        device: &t3dd_gpu::GpuDevice,
        (shown, shown_size): (TextureId, [u32; crate::PAIR]),
        (output, output_size): (TextureId, [u32; crate::PAIR]),
    ) -> Result<t3dd_gpu::CommandTape, GpuError> {
        let mut pass = device.begin_copy(&PassHeader::main(COPY_PASS, PassRegion::without()))?;
        pass.copy_texture(&TextureCopy::TextureToTexture {
            from: TextureRegion::corner(shown),
            to: TextureRegion::corner(output),
            extent: [
                shown_size[0].min(output_size[0]),
                shown_size[1].min(output_size[1]),
            ],
        });
        pass.finish()
    }
}

impl ExclusiveTask for CopyTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let Some(mut tapes) = self.slot.take_for_new_image() else {
            // Lost: the lend says it, the stage rebuilds the output.
            return Ok(ExclusiveOutcome::Continue);
        };
        if let (Some(shown), Some(output)) = (self.shared.shown(), self.shared.output())
            && let Some(device) = self.access.enter()
            && let Ok(tape) = Self::record(&device, shown, output)
            && tapes.push(ImageTape::Recorded(tape)).is_ok()
        {
            self.shared.copied.store(true, Ordering::Relaxed);
        }
        self.slot.put(tapes);
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The notice « image submitted », pushed to the thread of presentation, which it wakes.
struct NoticeTask {
    shared: Arc<OutputShared>,
}

impl ExclusiveTask for NoticeTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let shared = &self.shared;
        #[cfg(test)]
        if let Some(watch) = shared.watch.get() {
            watch.out.fetch_sub(1, Ordering::AcqRel);
        }
        let notice = ImageSubmitted {
            image: FrameIndex(shared.image.load(Ordering::Relaxed)),
            shown: shared.copied.load(Ordering::Relaxed),
        };
        if shared.notices.push(notice).is_ok() {
            shared.in_flight.notice_pushed();
            shared.wake();
        } else {
            shared.counters.lose(LostReason::NoticeRingFull);
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Builds and compiles the graph of the image of the output `shared` on the device of `access`
/// through `slot`, by `compiler`: off the image, at the point of service.
///
/// # Errors
///
/// The code of what the compiler or the binding refused.
pub fn build_graph(
    compiler: &GraphCompiler,
    shared: &Arc<OutputShared>,
    access: &ImageAccess,
    slot: &ImageTapesSlot,
) -> Result<BoundGraph, t3dd_base::ErrorCode> {
    let exclusive =
        |name, task: Box<dyn ExclusiveTask>| NodeSpec::new(name, MODULE, NodeKind::Exclusive(task));
    let mut nodes = vec![
        exclusive(
            "present.root",
            Box::new(RootTask {
                shared: Arc::clone(shared),
            }),
        ),
        exclusive(
            "present.copy",
            Box::new(CopyTask {
                shared: Arc::clone(shared),
                access: access.clone(),
                slot: slot.clone(),
            }),
        ),
        exclusive("present.lend", Box::new(LendTapesTask::new(access, slot))),
        NodeSpec::new(
            "present.encode",
            MODULE,
            NodeKind::Parallel(Box::new(NativeEncodeTask::new(access))),
        ),
        exclusive("present.submit", Box::new(SubmitTask::new(access))),
        exclusive(
            "present.take_back",
            Box::new(TakeBackTapesTask::new(access, slot)),
        ),
        exclusive(
            "present.notice",
            Box::new(NoticeTask {
                shared: Arc::clone(shared),
            }),
        ),
    ];
    // A chain: each node after the one before it.
    for (before, node) in nodes.iter_mut().skip(1).enumerate() {
        node.order.push(OrderConstraint::After(before));
    }
    let compiled = compiler
        .compile_graph(GraphSpec::new("present.image", nodes))
        .map_err(|error| t3dd_base::HasErrorCode::code(&error))?;
    compiled.bind(&mut ()).map_err(|error| error.error.code)
}
