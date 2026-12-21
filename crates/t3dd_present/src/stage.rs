//! The stage of one output and the graph of its image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.12, §3.13,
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

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{FrameIndex, NanoDuration, Nanos, Rate};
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
use crate::handoff::WindowEntry;
use crate::in_flight::InFlight;
use crate::settings::{
    InFlightChoice, InFlightReason, MOST_IN_FLIGHT, ModeChoice, ModeReason, OccludedPolicy,
    PresentBaseSettings, ResolvedMode, images_in_flight,
};
use crate::source::TimerSource;

/// Fixed (structure): the notices of one output, one per image that may be in flight and one
/// more: the ring cannot be full (§3.12).
const NOTICES: usize = MOST_IN_FLIGHT as usize + 1;

/// Fixed (format): the name of the root of the graph of an image.
const ROOT_NODE: &str = "present.root";
/// Fixed (format): the name of the node of the notice « image submitted ».
const NOTICE_NODE: &str = "present.notice";

/// Fixed (format): the rank of no format, past every rank of `TextureFormat::ALL`.
const NO_FORMAT: u8 = u8::MAX;

/// Fixed (format): the first byte of the word of the mode in service once one is written.
const MODE_SET: u8 = 1;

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

t3dd_base::define_choice_table!(pub(crate) OutputState {
    Creating,
    Running,
    Releasing,
    Failed,
    Ended
} read byte);

impl OutputState {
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
    /// The output of the window, its size and its format.
    output: PublishedTexture,
    /// The image shown, its size and its format.
    shown: PublishedTexture,
    /// Whether an image to show was given since the last image asked: the next image due is
    /// launched for it (amendment 25 line 1).
    shown_new: AtomicBool,
    /// Whether the output was published anew (its surface made, resized, or of another format)
    /// since the point of service of the module last looked: the module then asks the service of
    /// the producer of the images it shows (amendment 25 line 1). An atomic word, so that the
    /// thread of presentation takes no lock to say it.
    republished: AtomicBool,
    /// The thread of presentation, set as it starts.
    thread: OnceLock<Thread>,
    /// Whether no image is due while the window is hidden (`present.occluded_policy = pause`).
    pause_when_hidden: AtomicBool,
    /// `present.images_in_flight`, as the module last applied it (`InFlightChoice` by its
    /// number): read at each image due.
    in_flight_choice: AtomicU8,
    /// The images in flight the rings of the device hold: `gpu.images_in_flight_capacity` less
    /// one, the image recorded; 0 before a device is read. Read at each image due.
    device_cap: AtomicU32,
    /// `present.mode`, as the module last applied it (`ModeChoice` by its number): read at each
    /// turn of the thread of presentation.
    mode_choice: AtomicU8,
    /// The mode in service, as the thread of presentation last set it: the mode, its reason and
    /// the mode of the surface, by their numbers, one byte each, the lowest byte set once one
    /// is written; 0 before.
    mode: AtomicU32,
    /// The images in flight the surface of the window holds: the images of its layer it was made
    /// with, less one; 0 before a surface. Read at each image due: until the surface is made
    /// again with more images, more in flight would make an acquisition wait.
    layer_cap: AtomicU32,
    /// Whether a thread of presentation runs on the output: set as it starts, cleared as it ends.
    alive: AtomicBool,
    /// The class of its thread of presentation (`present.thread_class`, by its rank): the one it
    /// was opened at, written by the module as it opens it, then the one the thread poses on
    /// itself at a turn without an image waiting (amendment 28). Read by the module, which says
    /// the threads reloaded once every thread that runs holds the class asked.
    class_posed: AtomicU16,
    /// The period of the display of its window, in nanoseconds: of the display the window is on,
    /// else of the fastest display read, else of `present.fallback_refresh_hz` (amendment 28).
    /// Written by the module at each point of service, read by the stage at each refresh and by
    /// the thread at each acquisition: a new value is in force at its next use.
    period_ns: AtomicU64,
    /// `present.acquire_timeout_periods`, as the module last applied it: read at each turn.
    acquire_periods: AtomicU32,
    /// `present.rest_wake_ms`, as the module last applied it: read at each turn.
    rest_wake_ms: AtomicU32,
    state: AtomicU8,
    /// Whether the output must be built again at the next point of service: its list of tapes
    /// was lost, or its device ends.
    rebuild: AtomicBool,
    /// What asks the service of the module, which builds the output again.
    service: OnceLock<t3dd_module::ServiceRequester>,
    /// Whether the capabilities of the surface are to be read again (`present.output.reread`).
    reread: AtomicBool,
    /// What the last read of the capabilities found: the formats and the modes the surface
    /// announces, each count in its half; 0 before the first.
    capabilities: AtomicU64,
    /// The reads of the capabilities asked by `present.output.reread` and made.
    rereads: AtomicU64,
    /// Those of them that found the capabilities changed since the surface was made.
    capability_changes: AtomicU64,
    /// What its final pass reads, and what the last image holds (`crate::final_pass`).
    pub(crate) final_pass: crate::final_pass::FinalPassWords,
    /// Whether the thread of presentation panics at its next notice, for the tests.
    #[cfg(test)]
    panic_next: AtomicBool,
    /// The turns of the thread of presentation, for the tests.
    #[cfg(test)]
    pub(crate) turns: AtomicU64,
    /// The configurations of its surface a read of the capabilities made, for the tests.
    #[cfg(test)]
    pub(crate) configures: AtomicU64,
    /// What goes wrong in each read of the capabilities (`ReadFault`, by its rank), for the
    /// tests.
    #[cfg(test)]
    pub(crate) read_fault: AtomicU8,
    /// The reads of the capabilities tried, the refused ones comprised, for the tests.
    #[cfg(test)]
    pub(crate) read_attempts: AtomicU64,
    /// The images out of the outputs it shares with others, for the tests.
    #[cfg(test)]
    pub(crate) watch: OnceLock<Arc<ImagesOut>>,
    /// The case of the tapes of the stage posed last, for the tests.
    #[cfg(test)]
    slot: std::sync::Mutex<Option<ImageTapesSlot>>,
    /// The region of image the copy of the first image of the output claimed, for the tests:
    /// set once, without an allocation on the path of an image.
    #[cfg(test)]
    pub(crate) first_region: OnceLock<u32>,
    /// The thread a test expects the nodes of the module to run on, for the tests.
    #[cfg(test)]
    pub(crate) nodes_on: OnceLock<std::thread::ThreadId>,
    /// The runs of a node of the module seen on another thread than `nodes_on`, for the tests.
    #[cfg(test)]
    pub(crate) nodes_elsewhere: AtomicU64,
}

/// What goes wrong in a read of the capabilities, for the tests.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReadFault {
    /// Nothing.
    None,
    /// The system refuses to say what the surface carries.
    Refused,
    /// The surface carries no format of the standard range any more.
    NoStandardFormat,
}

#[cfg(test)]
t3dd_base::define_choice_table!(pub(crate) ReadFault { None, Refused, NoStandardFormat } read byte);

/// The images out at once of the outputs that share it, and the most ever: for the tests.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct ImagesOut {
    pub(crate) out: core::sync::atomic::AtomicU32,
    pub(crate) most: core::sync::atomic::AtomicU32,
}

impl OutputShared {
    /// The shared state of the output of `window`, under the declared defaults of the settings it
    /// reads until `apply` gives others.
    pub fn new(window: WindowId) -> Self {
        let defaults = PresentBaseSettings::default();
        let shared = Self {
            window,
            counters: OutputCounters::default(),
            in_flight: InFlight::default(),
            notices: BoundedQueue::new(
                core::num::NonZeroUsize::new(NOTICES).unwrap_or(core::num::NonZeroUsize::MIN),
            ),
            image: AtomicU64::new(0),
            copied: AtomicBool::new(false),
            output: PublishedTexture::new(),
            shown: PublishedTexture::new(),
            shown_new: AtomicBool::new(false),
            republished: AtomicBool::new(false),
            thread: OnceLock::new(),
            pause_when_hidden: AtomicBool::new(false),
            in_flight_choice: AtomicU8::new(InFlightChoice::Auto.byte()),
            device_cap: AtomicU32::new(0),
            mode_choice: AtomicU8::new(ModeChoice::Auto.byte()),
            mode: AtomicU32::new(0),
            layer_cap: AtomicU32::new(0),
            alive: AtomicBool::new(false),
            class_posed: AtomicU16::new(crate::settings::class_rank(defaults.thread_class)),
            // No display read yet: the declared cadence of fallback, until the module poses it.
            period_ns: AtomicU64::new(
                crate::source::period_of(
                    &[],
                    None,
                    Rate::whole(defaults.fallback_refresh_hz.max(1)),
                )
                .0,
            ),
            acquire_periods: AtomicU32::new(0),
            rest_wake_ms: AtomicU32::new(0),
            state: AtomicU8::new(OutputState::Creating.byte()),
            rebuild: AtomicBool::new(false),
            service: OnceLock::new(),
            reread: AtomicBool::new(false),
            capabilities: AtomicU64::new(0),
            rereads: AtomicU64::new(0),
            capability_changes: AtomicU64::new(0),
            final_pass: crate::final_pass::FinalPassWords::new(),
            #[cfg(test)]
            panic_next: AtomicBool::new(false),
            #[cfg(test)]
            turns: AtomicU64::new(0),
            #[cfg(test)]
            configures: AtomicU64::new(0),
            #[cfg(test)]
            read_fault: AtomicU8::new(ReadFault::None.byte()),
            #[cfg(test)]
            read_attempts: AtomicU64::new(0),
            #[cfg(test)]
            watch: OnceLock::new(),
            #[cfg(test)]
            first_region: OnceLock::new(),
            #[cfg(test)]
            nodes_on: OnceLock::new(),
            #[cfg(test)]
            nodes_elsewhere: AtomicU64::new(0),
            #[cfg(test)]
            slot: std::sync::Mutex::new(None),
        };
        shared.apply(&defaults);
        shared
    }

    /// Its window.
    pub fn window(&self) -> WindowId {
        self.window
    }

    /// Its state.
    pub fn state(&self) -> OutputState {
        OutputState::from_byte(self.state.load(Ordering::Acquire)).unwrap_or(OutputState::Creating)
    }

    /// Writes its state.
    pub fn set_state(&self, state: OutputState) {
        self.state.store(state.byte(), Ordering::Release);
    }

    /// Writes `ended` as its thread ends: never over `failed`, which the module may have written
    /// first (a stage refused) and which the end of a thread asked to stop keeps.
    pub fn set_ended(&self) {
        let _ = self
            .state
            .try_update(Ordering::AcqRel, Ordering::Acquire, |state| {
                (state != OutputState::Failed.byte()).then_some(OutputState::Ended.byte())
            });
    }

    /// Whether a thread of presentation runs on the output.
    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    /// Writes whether a thread of presentation runs on the output.
    pub(crate) fn set_alive(&self, alive: bool) {
        self.alive.store(alive, Ordering::Release);
    }

    /// The rank of the class its thread of presentation holds: one load, read at each turn.
    pub(crate) fn class_posed_rank(&self) -> u16 {
        self.class_posed.load(Ordering::Acquire)
    }

    /// Writes the class its thread of presentation holds, by its rank.
    pub(crate) fn set_class_posed(&self, rank: u16) {
        self.class_posed.store(rank, Ordering::Release);
    }

    /// The period of the display of its window: the cadence of its timer, the bound of its
    /// acquisitions with `present.acquire_timeout_periods`.
    pub(crate) fn period(&self) -> NanoDuration {
        NanoDuration(self.period_ns.load(Ordering::Relaxed))
    }

    /// Writes the period of the display of its window, in force at its next use.
    pub(crate) fn set_period(&self, period: NanoDuration) {
        self.period_ns.store(period.0, Ordering::Relaxed);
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

    /// The output, its size and its format, the format of the surface it is copied into, written
    /// by the thread of presentation once its surface gives that format; `None` clears it, its
    /// format kept.
    pub fn set_output(
        &self,
        output: Option<(TextureId, [u32; crate::PAIR], t3dd_gpu::TextureFormat)>,
    ) {
        self.output.publish(output);
        if output.is_some() {
            // Said by an atomic word and the service of the module asked, both without a lock:
            // the module tells the producer at its point of service.
            self.republished.store(true, Ordering::Release);
            self.ask_service();
        }
    }

    /// Whether the output was published anew since the last look, taken: read at the point of
    /// service of the module.
    pub(crate) fn take_republished(&self) -> bool {
        self.republished.swap(false, Ordering::AcqRel)
    }

    /// The format of the output, once one is made: the format of the surface of the window, which
    /// a read of its capabilities may change (`present.output.reread`). The image shown is given
    /// in it (`show`): the copy into the output takes one format, and an image of another is not
    /// copied, counted `format_mismatch`. Read without a lock, at each image.
    pub fn output_format(&self) -> Option<t3dd_gpu::TextureFormat> {
        self.output.format()
    }

    /// The output and its size.
    pub fn output(&self) -> Option<(TextureId, [u32; crate::PAIR])> {
        self.output.read().map(|(texture, size, _)| (texture, size))
    }

    /// The image the output shows, of `size`, in `format`, which is the format of the output
    /// (`output_format`); `None` shows nothing.
    /// Given one, the next image due of the output is launched for it, at the next refresh.
    pub fn show(&self, shown: Option<(TextureId, [u32; crate::PAIR], t3dd_gpu::TextureFormat)>) {
        self.shown.publish(shown);
        if shown.is_some() {
            self.shown_new.store(true, Ordering::Release);
        }
    }

    /// Asks the next image of the output launched though nothing new is shown: what fills it
    /// changed.
    pub(crate) fn ask_image(&self) {
        self.shown_new.store(true, Ordering::Release);
    }

    /// Whether an image is asked, for the tests.
    #[cfg(test)]
    pub(crate) fn image_asked(&self) -> bool {
        self.shown_new.load(Ordering::Acquire)
    }

    /// Whether the output is given an image to show.
    pub fn shows_something(&self) -> bool {
        self.shown.word.load(Ordering::Acquire) != 0
    }

    /// Applies the settings `base` the output reads while it runs: what a hidden window does,
    /// the images in flight, the bound of an acquisition, the longest sleep of its thread. Each
    /// is read at its next use: an image due, a turn of the thread.
    pub fn apply(&self, base: &PresentBaseSettings) {
        self.pause_when_hidden.store(
            base.occluded_policy == OccludedPolicy::Pause,
            Ordering::Relaxed,
        );
        self.in_flight_choice
            .store(base.images_in_flight.byte(), Ordering::Relaxed);
        self.mode_choice.store(base.mode.byte(), Ordering::Relaxed);
        self.acquire_periods
            .store(base.acquire_timeout_periods, Ordering::Relaxed);
        self.rest_wake_ms
            .store(base.rest_wake_ms, Ordering::Relaxed);
    }

    /// The images that may be in flight: `present.images_in_flight`, held one under the images of
    /// the layer of its surface and under the capacity of its device.
    pub fn in_flight_limit(&self) -> u32 {
        self.in_flight_effective().0
    }

    /// `present.images_in_flight`, as the module last applied it.
    pub fn in_flight_asked(&self) -> InFlightChoice {
        InFlightChoice::from_byte(self.in_flight_choice.load(Ordering::Relaxed))
            .unwrap_or(InFlightChoice::Auto)
    }

    /// The images that may be in flight and why (`present.status`).
    pub fn in_flight_effective(&self) -> (u32, InFlightReason) {
        images_in_flight(
            self.in_flight_asked(),
            self.layer_cap.load(Ordering::Relaxed),
            self.device_cap.load(Ordering::Relaxed),
        )
    }

    /// The images in flight the rings of its device were reserved for
    /// (`gpu.images_in_flight_capacity`): the output keeps one fewer in flight, the image
    /// recorded.
    pub(crate) fn set_device_capacity(&self, capacity: u32) {
        self.device_cap
            .store(capacity.saturating_sub(1).max(1), Ordering::Relaxed);
    }

    /// `present.mode`, as the module last applied it.
    pub fn mode_choice(&self) -> ModeChoice {
        ModeChoice::from_byte(self.mode_choice.load(Ordering::Relaxed)).unwrap_or(ModeChoice::Auto)
    }

    /// Writes the mode in service: whether it differs from the one before (a change, said).
    pub(crate) fn note_mode(&self, resolved: ResolvedMode) -> bool {
        let word = u32::from_le_bytes([
            MODE_SET,
            resolved.mode.byte(),
            resolved.reason.byte(),
            resolved.surface.byte(),
        ]);
        self.mode.swap(word, Ordering::AcqRel) != word
    }

    /// The mode in service, as the thread of presentation last set it; `None` before.
    pub fn mode(&self) -> Option<ResolvedMode> {
        let [set, mode, reason, surface] = self.mode.load(Ordering::Acquire).to_le_bytes();
        (set == MODE_SET).then(|| ResolvedMode {
            mode: ModeChoice::from_byte(mode).unwrap_or(ModeChoice::Auto),
            reason: ModeReason::from_byte(reason).unwrap_or(ModeReason::Chosen),
            surface: t3dd_gpu::PresentMode::from_byte(surface)
                .unwrap_or(t3dd_gpu::PresentMode::Fifo),
        })
    }

    /// The images of the layer the surface was made with: the images in flight are held one
    /// under them until the surface is made again.
    pub(crate) fn set_layer_images(&self, images: u32) {
        // 0, the images not said: no bound of the layer.
        let cap = if images == 0 {
            0
        } else {
            images.saturating_sub(1).max(1)
        };
        self.layer_cap.store(cap, Ordering::Relaxed);
    }

    /// The periods of the display an acquisition waits at most (`present.acquire_timeout_periods`),
    /// at least one.
    pub fn acquire_periods(&self) -> u32 {
        self.acquire_periods.load(Ordering::Relaxed).max(1)
    }

    /// The longest its thread sleeps (`present.rest_wake_ms`), in milliseconds.
    pub fn rest_wake_ms(&self) -> u32 {
        self.rest_wake_ms.load(Ordering::Relaxed)
    }

    /// Asks the service of the module: its thread ended, or its output must be built again.
    pub fn ask_service(&self) {
        if let Some(service) = self.service.get() {
            service.request();
        }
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
        *self.slot.locked() = Some(slot.clone());
    }

    /// Takes the list of the tapes out of the case of the stage posed last, as a fault of a node
    /// loses it: whether one was taken.
    #[cfg(test)]
    pub(crate) fn lose_list_for_tests(&self) -> bool {
        self.slot
            .locked()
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

    /// Notes a run of a node of the module off the thread a test expects, for the tests.
    #[cfg(test)]
    fn note_node_thread(&self) {
        if self
            .nodes_on
            .get()
            .is_some_and(|expected| *expected != std::thread::current().id())
        {
            self.nodes_elsewhere.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Asks the output built again at the next point of service.
    pub fn ask_rebuild(&self) {
        self.rebuild.store(true, Ordering::Release);
        self.ask_service();
    }

    /// Asks the capabilities of the surface read again by the thread of presentation, which it
    /// wakes.
    pub fn ask_reread(&self) {
        self.reread.store(true, Ordering::Release);
        self.wake();
    }

    /// Asks the read of the capabilities again without a wake: the thread of presentation that
    /// could not make it takes it at its next natural turn, never turning for it alone.
    pub(crate) fn rearm_reread(&self) {
        self.reread.store(true, Ordering::Release);
    }

    /// Whether a read of the capabilities is asked, lowering the ask.
    pub fn take_reread(&self) -> bool {
        self.reread.swap(false, Ordering::AcqRel)
    }

    /// Notes what a read of the capabilities found, for `present.status`: the formats and the
    /// modes the surface announces.
    pub fn note_capabilities(&self, formats: u32, modes: u32) {
        self.capabilities
            .store(t3dd_base::word_of_pair([formats, modes]), Ordering::Release);
    }

    /// Counts a read of the capabilities, asked by `present.output.reread` or caused by a change
    /// of the range of the display of the window, and whether it found a change.
    pub fn count_reread(&self, changed: bool) {
        self.rereads.fetch_add(1, Ordering::Relaxed);
        if changed {
            self.capability_changes.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// What goes wrong in each read of the capabilities, for the tests.
    #[cfg(test)]
    pub(crate) fn read_fault(&self) -> ReadFault {
        ReadFault::from_byte(self.read_fault.load(Ordering::Relaxed)).unwrap_or(ReadFault::None)
    }

    /// Sets what goes wrong in each read of the capabilities, for the tests.
    #[cfg(test)]
    pub(crate) fn set_read_fault(&self, fault: ReadFault) {
        // Every rank fits a byte (`t3dd_base::CHOICE_RANKS`).
        self.read_fault.store(fault.byte(), Ordering::Relaxed);
    }

    /// What the last read of the capabilities found (formats, modes), the reads asked and made,
    /// and those that found a change.
    pub fn capabilities(&self) -> ([u32; crate::PAIR], u64, u64) {
        (
            t3dd_base::pair_of_word(self.capabilities.load(Ordering::Acquire)),
            self.rereads.load(Ordering::Relaxed),
            self.capability_changes.load(Ordering::Relaxed),
        )
    }

    /// Its shared state, the service of the module asked through `service` when the output must
    /// be built again.
    pub fn with_service(self, service: t3dd_module::ServiceRequester) -> Self {
        let _ = self.service.set(service);
        self
    }
}

/// What asks the service of the producer of the images the outputs show (amendment 25 line 1):
/// the last one given, under a lock taken only where a producer subscribes and at the point of
/// service of the module, never on the thread of presentation nor on an image.
pub(crate) type ProducerSlot = std::sync::Mutex<Option<t3dd_module::ServiceRequester>>;

/// Asks the service of the producer of `slot`, when one is given.
pub(crate) fn ask_producer(slot: &ProducerSlot) {
    if let Some(producer) = slot.locked().as_ref() {
        producer.request();
    }
}

/// Fixed (structure): the reads of a texture published that may find it rewritten between their
/// words before one is taken whole; past them, the texture is taken as absent for this image. A
/// writer publishes once per surface made or image given, far rarer than the reads.
const CONSISTENT_READS: u32 = 4;

/// A texture published by one thread and read by others without a lock: its word, its size and
/// the rank of its format, read as one. The writer withdraws the word before it writes the size
/// and the format, then publishes the word; a reader takes the word, the size and the format,
/// then the word again, and keeps them only when the word did not change (a texture's word,
/// generational, never comes back).
#[derive(Debug)]
struct PublishedTexture {
    /// The texture, by its word; 0 for none.
    word: AtomicU64,
    /// Its size, width high.
    size: AtomicU64,
    /// Its format, by its rank in `TextureFormat::ALL`; `NO_FORMAT` before one is published.
    format: AtomicU8,
}

impl PublishedTexture {
    /// Nothing published.
    const fn new() -> Self {
        Self {
            word: AtomicU64::new(0),
            size: AtomicU64::new(0),
            format: AtomicU8::new(NO_FORMAT),
        }
    }

    /// Publishes `texture`, of its size and format; `None` withdraws it, its format kept.
    fn publish(&self, texture: Option<(TextureId, [u32; crate::PAIR], t3dd_gpu::TextureFormat)>) {
        // Withdrawn first: a reader that sees the size or the format written below then reads the
        // word changed (the stores below release this one).
        self.word.store(0, Ordering::Relaxed);
        let Some((texture, size, format)) = texture else {
            return;
        };
        self.size
            .store(t3dd_base::word_of_pair(size), Ordering::Release);
        // Its rank in `TextureFormat::ALL`, which lists the formats in the order of their numbers.
        self.format.store(format.byte(), Ordering::Release);
        self.word.store(texture.raw().to_word(), Ordering::Release);
    }

    /// The texture, its size and its format, read as one; `None` when none is published, or when
    /// it is rewritten at each read.
    fn read(
        &self,
    ) -> Option<(
        TextureId,
        [u32; crate::PAIR],
        Option<t3dd_gpu::TextureFormat>,
    )> {
        for _ in 0..CONSISTENT_READS {
            let word = self.word.load(Ordering::Acquire);
            let texture = texture_of(word)?;
            let size = self.size.load(Ordering::Acquire);
            let format = self.format.load(Ordering::Acquire);
            if self.word.load(Ordering::Relaxed) == word {
                return Some((
                    texture,
                    t3dd_base::pair_of_word(size),
                    t3dd_gpu::TextureFormat::from_byte(format),
                ));
            }
        }
        None
    }

    /// The format last published.
    fn format(&self) -> Option<t3dd_gpu::TextureFormat> {
        t3dd_gpu::TextureFormat::from_byte(self.format.load(Ordering::Acquire))
    }
}

/// The texture of a word, 0 for none.
fn texture_of(word: u64) -> Option<TextureId> {
    t3dd_base::RawHandle::from_word(word).map(TextureId::from_raw)
}

/// The stage of one output (`OutputStage`), on the thread of the conductor.
pub struct PresentStage {
    shared: Arc<OutputShared>,
    /// The entry of its window: whether it is hidden, written by the main thread.
    entry: Arc<WindowEntry>,
    access: ImageAccess,
    slot: ImageTapesSlot,
    timer: TimerSource,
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
    /// The stage of the output `shared` on the window of `entry`, its images on the device of
    /// `access` through `slot`, at the period of its display that `shared` gives at each refresh.
    pub fn new(
        shared: Arc<OutputShared>,
        entry: Arc<WindowEntry>,
        access: ImageAccess,
        slot: ImageTapesSlot,
    ) -> Self {
        Self {
            shared,
            entry,
            access,
            slot,
            timer: TimerSource::default(),
            asked: false,
            retired: false,
        }
    }

    /// Whether no image is due: retired until its output is built again, or its window hidden
    /// under `pause`.
    fn idle(&self) -> bool {
        self.retired
            || (self.entry.occluded() && self.shared.pause_when_hidden.load(Ordering::Relaxed))
    }
}

impl OutputStage for PresentStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        if self.idle() {
            return None;
        }
        // The refresh first: a request of the system waits for its refresh, never more.
        if !self.timer.take_due(now, self.shared.period()) {
            return None;
        }
        if self
            .shared
            .in_flight
            .at_least(self.shared.in_flight_limit(), &self.access)
        {
            return None;
        }
        // A request of the system, or an image to show given since the last image asked.
        // Read first, written only when set: no write of the shared word at each refresh.
        let shown_new = self.shared.shown_new.load(Ordering::Acquire)
            && self.shared.shown_new.swap(false, Ordering::AcqRel);
        let redraw = core::mem::take(&mut self.asked) | shown_new;
        Some(ImageRequest {
            at: now,
            display_at: Some(self.timer.next(now)),
            redraw,
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        if self.idle() {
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

impl RootTask {
    /// What the root does for the image of `input`, `None` outside an image of the conductor.
    fn root(&self, input: Option<&mut ImageInput>) {
        if let Some(input) = input {
            input.apply_settings();
            self.shared.image.store(input.image.0, Ordering::Relaxed);
        }
        self.shared.copied.store(false, Ordering::Relaxed);
        #[cfg(test)]
        self.shared.note_node_thread();
        #[cfg(test)]
        if let Some(watch) = self.shared.watch.get() {
            let out = watch.out.fetch_add(1, Ordering::AcqRel) + 1;
            watch.most.fetch_max(out, Ordering::AcqRel);
        }
    }
}

impl ExclusiveTask for RootTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        self.root(input.as_any_mut().downcast_mut::<ImageInput>());
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The copy of the image shown into the output: the one node that records. It takes the list of
/// the case (emptied of what a fault left), adds its tape, puts it back.
struct CopyTask {
    shared: Arc<OutputShared>,
    access: ImageAccess,
    slot: ImageTapesSlot,
    /// The images of the device of `access` that claimed their cases, every output of the
    /// device counted together: two outputs of one device never take one region.
    claims: Arc<AtomicU64>,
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

impl CopyTask {
    /// Claims the cases of image of `device` before anything is recorded (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10,
    /// amendment 10 line 212; amendment 25 line 7): the region is the number of the image among
    /// those of the device, every output of it counted together (`claims`), modulo the regions
    /// of image of the upload ring. Refused (the case of the image of its turn before still
    /// held), the image records nothing and presents nothing for it, counted `empty`.
    /// The region claimed.
    fn claim(device: &t3dd_gpu::GpuDevice, claims: &AtomicU64) -> Option<u32> {
        let regions = u64::from(device.upload_ring().regions().max(1));
        let image = claims.fetch_add(1, Ordering::Relaxed);
        let region = u32::try_from(image % regions).ok()?;
        device.claim_image_cases(region).ok()?;
        Some(region)
    }

    /// What the copy does: the image shown recorded into the output, its tape put in the list
    /// of the case.
    fn copy(&self) {
        #[cfg(test)]
        self.shared.note_node_thread();
        let Some(mut tapes) = self.slot.take_for_new_image() else {
            // Lost: the lend says it, the stage rebuilds the output.
            return;
        };
        // Each read as one: its texture, its size and its format together.
        if let (Some((shown, size, format)), Some((output, output_size, output_format))) =
            (self.shared.shown.read(), self.shared.output.read())
        {
            // One format on both sides, the copy's rule: an image of another is never recorded
            // (the card would refuse the list), counted, and nothing is presented for it.
            if format.is_some() && format == output_format {
                if let Some(device) = self.access.enter()
                    && let Some(region) = Self::claim(&device, &self.claims)
                    && let Ok(tape) = Self::record(&device, (shown, size), (output, output_size))
                    && tapes.push(ImageTape::Recorded(tape)).is_ok()
                {
                    self.shared.copied.store(true, Ordering::Relaxed);
                    #[cfg(test)]
                    let _ = self.shared.first_region.set(region);
                    #[cfg(not(test))]
                    let _ = region;
                }
            } else {
                OutputCounters::count(&self.shared.counters.format_mismatch);
            }
        }
        self.slot.put(tapes);
    }
}

impl ExclusiveTask for CopyTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        self.copy();
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The notice « image submitted », pushed to the thread of presentation, which it wakes.
struct NoticeTask {
    shared: Arc<OutputShared>,
}

impl NoticeTask {
    /// What the notice does: « image submitted » pushed to the thread of presentation, woken.
    fn notice(&self) {
        let shared = &self.shared;
        #[cfg(test)]
        shared.note_node_thread();
        #[cfg(test)]
        if let Some(watch) = shared.watch.get() {
            // Saturating: a watch posed while an image was out sees its end without its start.
            let _ = watch
                .out
                .try_update(Ordering::AcqRel, Ordering::Acquire, |out| {
                    out.checked_sub(1)
                });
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
    }
}

impl ExclusiveTask for NoticeTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        self.notice();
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
    claims: &Arc<AtomicU64>,
) -> Result<BoundGraph, t3dd_base::ErrorCode> {
    bind_chain(compiler, image_nodes(shared, access, slot, claims))
}

/// The nodes of the image of the output `shared`, in their order: the root, the copy, the four
/// nodes of the card, the notice.
fn image_nodes(
    shared: &Arc<OutputShared>,
    access: &ImageAccess,
    slot: &ImageTapesSlot,
    claims: &Arc<AtomicU64>,
) -> Vec<NodeSpec> {
    let exclusive = |name, task: Box<dyn ExclusiveTask>| {
        NodeSpec::new(name, crate::MODULE_NAME, NodeKind::Exclusive(task))
    };
    vec![
        exclusive(
            ROOT_NODE,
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
                claims: Arc::clone(claims),
            }),
        ),
        exclusive("present.lend", Box::new(LendTapesTask::new(access, slot))),
        NodeSpec::new(
            "present.encode",
            crate::MODULE_NAME,
            NodeKind::Parallel(Box::new(NativeEncodeTask::new(access))),
        ),
        exclusive("present.submit", Box::new(SubmitTask::new(access))),
        exclusive(
            "present.take_back",
            Box::new(TakeBackTapesTask::new(access, slot)),
        ),
        exclusive(
            NOTICE_NODE,
            Box::new(NoticeTask {
                shared: Arc::clone(shared),
            }),
        ),
    ]
}

/// Compiles and binds `nodes` as a chain, each after the one before it.
fn bind_chain(
    compiler: &GraphCompiler,
    mut nodes: Vec<NodeSpec>,
) -> Result<BoundGraph, t3dd_base::ErrorCode> {
    for (before, node) in nodes.iter_mut().skip(1).enumerate() {
        node.order.push(OrderConstraint::After(before));
    }
    let compiled = compiler
        .compile_graph(GraphSpec::new("present.image", nodes))
        .map_err(|error| t3dd_base::HasErrorCode::code(&error))?;
    compiled.bind(&mut ()).map_err(|error| error.error.code)
}

/// The graph of the image of the output `shared` without the root and the notice: the copy and
/// the nodes of the card alone, what a test of the allocations sets aside.
#[cfg(test)]
pub(crate) fn build_card_graph(
    compiler: &GraphCompiler,
    shared: &Arc<OutputShared>,
    access: &ImageAccess,
    slot: &ImageTapesSlot,
    claims: &Arc<AtomicU64>,
) -> Result<BoundGraph, t3dd_base::ErrorCode> {
    let mut nodes = image_nodes(shared, access, slot, claims);
    nodes.retain(|node| node.name != ROOT_NODE && node.name != NOTICE_NODE);
    bind_chain(compiler, nodes)
}
