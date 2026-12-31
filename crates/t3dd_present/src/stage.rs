//! The stage of one output (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.12, §3.13,
//! §4).
//!
//! **The stage** asks an image at each refresh of its timer that the bound of the images in flight
//! allows (`image_due`); the conductor launches it only when something is new. Its outputs of one
//! device share one group: never two images of one device out. As each image
//! returns, it reads how it ended, whatever form drew it (P1.8): it asks another for one that was
//! lost, says the form proved by the first that left, and gives a form up after the images
//! `render_graph.trial.lost_images` bounds. The graph of the image is in `crate::graph`.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::Thread;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{FrameIndex, MonotonicClock, NanoDuration, Nanos, Rate};
use t3dd_collections::BoundedQueue;
use t3dd_frame::conductor::{ImageGroup, ImageReport, ImageRequest, OutputStage, WakeHandle};
use t3dd_gpu::{ImageAccess, OutputLastWrite, TextureId};
use t3dd_platform::WindowId;
use t3dd_render_graph::{
    CurrentTexture, FirstEntry, ImageEnd, ImageLoss, OutputExtent, OutputOutcome, TextureCell,
};
use t3dd_settings::PublishedCopies;

use crate::auto_in_flight::{AutoInFlight, AutoRules, Refresh};
use crate::counters::{LostReason, OutputCounters, SkippedCause};
use crate::handoff::WindowEntry;
use crate::in_flight::InFlight;
use crate::settings::{
    InFlightChoice, InFlightReason, MOST_IN_FLIGHT, ModeChoice, ModeReason, OccludedPolicy,
    PresentBaseSettings, PresentInFlightSettings, ResolvedMode, images_in_flight,
};
use crate::source::{ClockState, TimerSource};

/// Fixed (structure): the notices of one output, one per image that may be in flight and one
/// more: the ring cannot be full (§3.12).
const NOTICES: usize = MOST_IN_FLIGHT as usize + 1;

/// Fixed (format): the rank of no format, past every rank of `TextureFormat::ALL`.
const NO_FORMAT: u8 = u8::MAX;

/// Fixed (format): the first byte of the word of the mode in service once one is written.
const MODE_SET: u8 = 1;

/// Fixed (format): the word of no form: the numbers of the forms begin after it.
const NO_FORM: u64 = 0;

/// The output an image was drawn into, as the graph left it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DrawnOutput {
    /// The texture.
    pub texture: TextureId,
    /// What the graph left it in, which its presentation starts from and gives it back in.
    pub left: OutputLastWrite,
}

/// The notice « image submitted », pushed by the last node of an image.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImageSubmitted {
    /// The stage of the image, by its number (`OutputShared::stage`).
    pub stage: u64,
    /// The image, by its number in that stage.
    pub image: FrameIndex,
    /// The output it was drawn into, when a pass drew into it: without one, nothing is presented;
    /// nor when the output was made again since, the one there now having received nothing.
    pub shown: Option<DrawnOutput>,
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
    /// The image the current run draws: written by the head of its graph, read by its notice.
    pub(crate) image: AtomicU64,
    /// The stage of that image, by its number: written with it. 0 before the first.
    pub(crate) stage: AtomicU64,
    /// The stages made so far.
    stages: AtomicU64,
    /// The form of the graph the current run draws, by its number: written first by the head of
    /// its graph, before anything of it may fail; `NO_FORM` before the first run.
    pub(crate) drawing: AtomicU64,
    /// The form a node of the module panicked in, by its number, since the last image whose run
    /// ended well; `NO_FORM` without one: why that form is given up.
    pub(crate) panicked: AtomicU64,
    /// The output of the window, its size and its format: made without content, its first image
    /// enters it so.
    output: TextureCell,
    /// The format of the output last made, by its rank in `TextureFormat::ALL`, kept once the
    /// output is withdrawn; `NO_FORMAT` before the first.
    output_format: AtomicU8,
    /// The image shown, its size and its format, laid out as the source of a copy by its producer.
    shown: TextureCell,
    /// The extent of the graph of the window, once open. A lock taken as the output is opened and
    /// by the thread of presentation as it makes its texture again, never on an image.
    extent: Mutex<Option<OutputExtent>>,
    /// The form an image that left proved, for the point of service of the module; `NO_FORM` once
    /// taken.
    proved_form: AtomicU64,
    /// The form whose images are lost past the bound, for the point of service; `NO_FORM` once
    /// taken.
    given_up_form: AtomicU64,
    /// The form put back in force after a rejection, proved before under another number: never on
    /// trial again. `NO_FORM` before one.
    restored_form: AtomicU64,
    /// Whether an image to show was given since the last image asked: the next image due is
    /// launched for it.
    shown_new: AtomicBool,
    /// What its painter says came before the image to show ([`crate::Lead`]), until one is asked for it.
    lead: AtomicU8,
    /// Whether the output was published anew (its surface made, resized, or of another format)
    /// since the point of service of the module last looked: the module then asks the service of
    /// the producer of the images it shows. An atomic word, so that the
    /// thread of presentation takes no lock to say it.
    republished: AtomicBool,
    /// The thread of presentation, set as it starts.
    thread: OnceLock<Thread>,
    /// Whether no image is due while the window is hidden (`present.occluded_policy = pause`).
    pause_when_hidden: AtomicBool,
    /// `present.images_in_flight`, as the module last applied it (`InFlightChoice` by its
    /// number): read at each image due.
    in_flight_choice: AtomicU8,
    /// What `auto` last said of the images in flight (`InFlightReason` by its number): written by
    /// the stage at a switch.
    auto_reason: AtomicU8,
    /// `present.in_flight.auto_budget_permille`, `hysteresis_ms` and `auto_late_images`, as the
    /// module last applied them: read at each refresh.
    auto_budget_permille: AtomicU32,
    auto_hysteresis_ms: AtomicU32,
    auto_late_images: AtomicU32,
    /// What wakes the conductor when an image in flight is over, and its clock, set as its stage is
    /// added.
    conductor: OnceLock<(WakeHandle, MonotonicClock)>,
    /// The instant the notice of the last image was pushed, on the clock of the conductor: the end
    /// of the work of the processor on it. 0 before one.
    submitted_at: AtomicU64,
    /// The share of the output in the images in flight the rings of the device hold:
    /// `gpu.images_in_flight_capacity` less one, the image recorded, over its outputs; 0 before a
    /// device is read. Read at each image due.
    device_cap: AtomicU32,
    /// The images in flight all the outputs of the device keep together: its capacity less one, at
    /// least one; 0 before a device is read. Read at each image due.
    device_total: AtomicU32,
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
    /// itself at a turn without an image waiting. Read by the module, which says
    /// the threads reloaded once every thread that runs holds the class asked.
    class_posed: AtomicU16,
    /// The period of the display of its window, in nanoseconds: of the display the window is on,
    /// else of the fastest display read, else of `present.fallback_refresh_hz`.
    /// Written by the module at each point of service, read by the stage at each refresh and by
    /// the thread at each acquisition: a new value is in force at its next use.
    period_ns: AtomicU64,
    /// Whether a display said that period; else it is `present.fallback_refresh_hz`.
    screen_says: AtomicBool,
    /// `present.acquire_timeout_periods`, as the module last applied it: read at each turn.
    acquire_periods: AtomicU32,
    /// `present.queue_retry_periods`, as the module last applied it: read at each turn.
    queue_retry_periods: AtomicU32,
    /// `present.queue_retry_pause_us`, as the module last applied it: read at each turn.
    queue_retry_pause_us: AtomicU32,
    /// `present.signal_timeout_periods` and `present.signal_fallback_after`, as the module last
    /// applied them: read at each turn.
    signal_timeout_periods: AtomicU32,
    signal_fallback_after: AtomicU32,
    /// The path of its clock and why (`ClockState`), written by the thread of presentation.
    clock: AtomicU8,
    /// When the image of the last signal of the display not taken yet is to be shown; 0 for none.
    signal: AtomicU64,
    /// Whether its stage rests, nothing new to show: the signal is stopped.
    resting: AtomicBool,
    /// Whether its thread of presentation ended: a notice pushed since is handled by nobody.
    unheard: AtomicBool,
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
    /// What each image did, for a module that measures it.
    pub events: crate::events::ImageEvents,
    /// What its final pass reads, and what the last image holds (`crate::final_pass`).
    pub(crate) final_pass: crate::final_pass::FinalPassWords,
    /// The image the processor paints for its window (`crate::painted`).
    pub(crate) painted: crate::painted::PaintedWords,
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
    /// The image of the last form made, for the tests.
    #[cfg(test)]
    form_image: Mutex<Option<Arc<t3dd_render_graph::OutputImage>>>,
    /// The region of image the copy of the first image of the output claimed, for the tests:
    /// set once, without an allocation on the path of an image.
    #[cfg(test)]
    pub(crate) first_region: OnceLock<u32>,
    /// The heads of graph that fail from now on, those of the forms made after `head_after`, for
    /// the tests.
    #[cfg(test)]
    pub(crate) head_faults: AtomicU32,
    #[cfg(test)]
    pub(crate) head_after: AtomicU64,
    /// The nodes of notice that panic from now on, for the tests.
    #[cfg(test)]
    pub(crate) notice_panics: AtomicU32,
    /// The thread a test expects the nodes of the module to run on, for the tests.
    #[cfg(test)]
    pub(crate) nodes_on: OnceLock<std::thread::ThreadId>,
    /// The runs of a node of the module seen on another thread than `nodes_on`, for the tests.
    #[cfg(test)]
    pub(crate) nodes_elsewhere: AtomicU64,
    /// Whether the allocations of the head of each image are counted, for the tests.
    #[cfg(test)]
    pub(crate) head_measured: AtomicBool,
    /// Those counted, for the tests.
    #[cfg(test)]
    pub(crate) head_allocations: AtomicU64,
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
    pub(crate) out: AtomicU32,
    pub(crate) most: AtomicU32,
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
            stage: AtomicU64::new(0),
            stages: AtomicU64::new(0),
            drawing: AtomicU64::new(NO_FORM),
            panicked: AtomicU64::new(NO_FORM),
            output: TextureCell::new(FirstEntry::WithoutContent),
            output_format: AtomicU8::new(NO_FORMAT),
            shown: TextureCell::new(FirstEntry::AsDeclared),
            extent: Mutex::new(None),
            proved_form: AtomicU64::new(NO_FORM),
            given_up_form: AtomicU64::new(NO_FORM),
            restored_form: AtomicU64::new(NO_FORM),
            shown_new: AtomicBool::new(false),
            lead: AtomicU8::new(crate::Lead::Unsaid.byte()),
            republished: AtomicBool::new(false),
            thread: OnceLock::new(),
            pause_when_hidden: AtomicBool::new(false),
            in_flight_choice: AtomicU8::new(InFlightChoice::Auto.byte()),
            auto_reason: AtomicU8::new(InFlightReason::AutoOne.byte()),
            auto_budget_permille: AtomicU32::new(0),
            auto_hysteresis_ms: AtomicU32::new(0),
            auto_late_images: AtomicU32::new(0),
            conductor: OnceLock::new(),
            submitted_at: AtomicU64::new(0),
            device_cap: AtomicU32::new(0),
            device_total: AtomicU32::new(0),
            mode_choice: AtomicU8::new(ModeChoice::Auto.byte()),
            mode: AtomicU32::new(0),
            layer_cap: AtomicU32::new(0),
            alive: AtomicBool::new(false),
            class_posed: AtomicU16::new(crate::settings::class_rank(defaults.thread_class)),
            // No display read yet: the declared cadence of fallback, until the module poses it.
            period_ns: AtomicU64::new(
                crate::source::period_of(None, Rate::whole(defaults.fallback_refresh_hz.max(1))).0,
            ),
            screen_says: AtomicBool::new(false),
            acquire_periods: AtomicU32::new(0),
            queue_retry_periods: AtomicU32::new(0),
            queue_retry_pause_us: AtomicU32::new(defaults.queue_retry_pause_us),
            signal_timeout_periods: AtomicU32::new(0),
            signal_fallback_after: AtomicU32::new(0),
            clock: AtomicU8::new(ClockState::NoSignalPath.byte()),
            signal: AtomicU64::new(0),
            resting: AtomicBool::new(false),
            unheard: AtomicBool::new(false),
            rest_wake_ms: AtomicU32::new(0),
            state: AtomicU8::new(OutputState::Creating.byte()),
            rebuild: AtomicBool::new(false),
            service: OnceLock::new(),
            reread: AtomicBool::new(false),
            capabilities: AtomicU64::new(0),
            rereads: AtomicU64::new(0),
            capability_changes: AtomicU64::new(0),
            events: crate::events::ImageEvents::default(),
            final_pass: crate::final_pass::FinalPassWords::new(),
            painted: crate::painted::PaintedWords::new(),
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
            head_faults: AtomicU32::new(0),
            #[cfg(test)]
            head_after: AtomicU64::new(NO_FORM),
            #[cfg(test)]
            notice_panics: AtomicU32::new(0),
            #[cfg(test)]
            nodes_on: OnceLock::new(),
            #[cfg(test)]
            nodes_elsewhere: AtomicU64::new(0),
            #[cfg(test)]
            head_measured: AtomicBool::new(false),
            #[cfg(test)]
            head_allocations: AtomicU64::new(0),
            #[cfg(test)]
            form_image: Mutex::new(None),
        };
        shared.apply(&defaults);
        shared.apply_in_flight(&PresentInFlightSettings::default());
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

    /// The period of the display of its window, for who measures; `None` when no display says its
    /// cadence.
    pub fn screen_period(&self) -> Option<NanoDuration> {
        self.screen_says
            .load(Ordering::Relaxed)
            .then(|| self.period())
    }

    /// Writes whether a display says the period.
    pub(crate) fn set_screen_says(&self, says: bool) {
        self.screen_says.store(says, Ordering::Relaxed);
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

    /// Pushes the notice « image submitted » of an image to its thread of presentation: whether the
    /// ring took it.
    pub(crate) fn push_notice(&self, notice: ImageSubmitted) -> bool {
        // Counted first: its thread may handle it before this returns.
        self.in_flight.notice_pushed();
        let taken = self.notices.push(notice).is_ok();
        if taken {
            // After the push, in one total order with `let_notices_go`: one of the two takes it out.
            if self.unheard.load(Ordering::SeqCst) {
                self.drop_notices();
            }
            if let Some((_, clock)) = self.conductor.get() {
                // Release: read by the stage once the image came back.
                self.submitted_at.store(clock.now().0, Ordering::Release);
            }
        } else {
            self.in_flight.notice_handled(None);
        }
        taken
    }

    /// The output, its size and its format, the format of the surface it is copied into, written
    /// by the thread of presentation once its surface gives that format; `None` withdraws it, its
    /// format kept. The next image is drawn at its size: the graph reads it, and its extent.
    pub fn set_output(
        &self,
        output: Option<(TextureId, [u32; crate::PAIR], t3dd_gpu::TextureFormat)>,
    ) {
        if let Some((_, _, format)) = output {
            // Before the texture: a reader that sees it reads its format too.
            self.output_format.store(format.byte(), Ordering::Release);
        }
        self.output.publish(output.map(current_texture));
        if let Some((_, extent, _)) = output {
            if let Some(graph) = self.extent.locked().as_ref() {
                graph.write(extent);
            }
            // Said by an atomic word and the service of the module asked, both without a lock:
            // the module tells the producer at its point of service.
            self.republished.store(true, Ordering::Release);
            self.ask_service();
            // Whoever paints the window paints the new output whole.
            self.painted.wake();
        }
    }

    /// Writes the extent of the graph of the window, `extent`, from now on: that of the output
    /// made already, then of each one made. The texture is published before its extent is written
    /// under the lock: whichever comes last here writes the last size.
    pub(crate) fn follow_extent(&self, extent: OutputExtent) {
        let mut held = self.extent.locked();
        if let Some((_, made)) = self.output() {
            extent.write(made);
        }
        *held = Some(extent);
    }

    /// The cell of the output of the window, which its graph reads at each image.
    pub fn output_cell(&self) -> &TextureCell {
        &self.output
    }

    /// The cell of the image shown, which its graph reads at each image.
    pub(crate) fn shown_cell(&self) -> &TextureCell {
        &self.shown
    }

    /// Says the form `form` proved by an image that left, for the next point of service.
    fn say_proved(&self, form: u64) {
        self.proved_form.store(form, Ordering::Release);
        self.ask_service();
    }

    /// The form proved since the last look, taken.
    pub(crate) fn take_proved_form(&self) -> Option<u64> {
        take_form(&self.proved_form)
    }

    /// Says the form `form` given up, its images lost, for the next point of service.
    fn give_up(&self, form: u64) {
        self.given_up_form.store(form, Ordering::Release);
        self.ask_service();
    }

    /// The form given up since the last look, taken.
    pub(crate) fn take_given_up_form(&self) -> Option<u64> {
        take_form(&self.given_up_form)
    }

    /// Says the form `form` in force again after a rejection, proved before.
    pub(crate) fn say_restored(&self, form: u64) {
        self.restored_form.store(form, Ordering::Release);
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
        t3dd_gpu::TextureFormat::from_byte(self.output_format.load(Ordering::Acquire))
    }

    /// The light of its images: a panel laid over them is written in it.
    pub fn light(&self) -> crate::OutputLight {
        crate::OutputLight::OF_OUTPUTS
    }

    /// The output and its size.
    pub fn output(&self) -> Option<(TextureId, [u32; crate::PAIR])> {
        self.output
            .read()
            .map(|current| (current.texture, current.extent))
    }

    /// The image the output shows, of `size`, in `format`, which is the format of the output
    /// (`output_format`); `None` shows nothing. It is laid out as the source of a copy, and stays so
    /// while it is shown: the graph reads it at each image. From any thread, one producer at a
    /// time; the same texture given again says its content changed.
    /// Given one, the next image due of the output is launched for it, at the next refresh.
    pub fn show(&self, shown: Option<(TextureId, [u32; crate::PAIR], t3dd_gpu::TextureFormat)>) {
        self.shown.publish(shown.map(current_texture));
        if shown.is_some() {
            self.ask_image();
        }
    }

    /// Asks the next image of the output launched though nothing new is shown: what fills it
    /// changed, or the image that showed it was lost. At its next refresh, at rest too; hidden, once
    /// it is shown again. From any thread.
    pub fn ask_image(&self) {
        // Ordered with the rest its stage writes before it reads this: one of the two sees the other.
        self.shown_new.store(true, Ordering::SeqCst);
        self.news();
    }

    /// Says, before an image to show is given, what came before it. Several given for one image of the
    /// output: the first says it, the others follow it.
    pub(crate) fn say_lead(&self, lead: crate::Lead) {
        let _said = self.lead.compare_exchange(
            crate::Lead::Unsaid.byte(),
            lead.byte(),
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
    }

    /// Takes what its painter said came before the image to show.
    fn take_lead(&self) -> crate::Lead {
        let unsaid = crate::Lead::Unsaid.byte();
        crate::Lead::of_byte(self.lead.swap(unsaid, Ordering::Relaxed))
    }

    /// The number of a stage made now, from 1: the numbers of its images start again.
    pub(crate) fn new_stage(&self) -> u64 {
        self.stages.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Whether the image `image` of the stage that draws now was presented: never one lost, nor one of
    /// a stage before under the same number. For a pass of the image, which writes a buffer by its
    /// images and must know that one of them left.
    pub fn was_presented(&self, image: u64) -> bool {
        self.counters
            .was_presented(self.stage.load(Ordering::Relaxed), image)
    }

    /// Takes whether an image is asked, as the stage does, for the tests of who asks it.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn take_image_asked_for_tests(&self) -> bool {
        self.shown_new.swap(false, Ordering::AcqRel)
    }

    /// Tells the image `image` handed to the system, as the thread of presentation does, for the
    /// tests of who follows the images.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn tell_presented_for_tests(&self, image: u64, clock: &t3dd_base::MonotonicClock) {
        self.events.note_presented(image, clock);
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
        self.queue_retry_periods
            .store(base.queue_retry_periods, Ordering::Relaxed);
        self.queue_retry_pause_us
            .store(base.queue_retry_pause_us, Ordering::Relaxed);
        self.signal_timeout_periods
            .store(base.signal_timeout_periods, Ordering::Relaxed);
        self.signal_fallback_after
            .store(base.signal_fallback_after, Ordering::Relaxed);
        self.rest_wake_ms
            .store(base.rest_wake_ms, Ordering::Relaxed);
    }

    /// Applies the settings of the rule of `auto`, read at the next refresh.
    pub fn apply_in_flight(&self, settings: &PresentInFlightSettings) {
        self.auto_budget_permille
            .store(settings.auto_budget_permille, Ordering::Relaxed);
        self.auto_hysteresis_ms
            .store(settings.hysteresis_ms, Ordering::Relaxed);
        self.auto_late_images
            .store(settings.auto_late_images, Ordering::Relaxed);
    }

    /// What the rule of `auto` reads at the period of the display now.
    fn auto_rules(&self) -> AutoRules {
        let permille = u64::from(self.auto_budget_permille.load(Ordering::Relaxed));
        let hysteresis = u64::from(self.auto_hysteresis_ms.load(Ordering::Relaxed));
        AutoRules {
            budget: NanoDuration(self.period().0.saturating_mul(permille) / t3dd_base::PERMILLE),
            hysteresis: NanoDuration::from_millis(hysteresis),
            late_images: self.auto_late_images.load(Ordering::Relaxed),
        }
    }

    /// Writes what wakes the conductor and its clock, once: every stage of the output is of the
    /// same one.
    pub(crate) fn set_conductor(&self, wake: WakeHandle, clock: MonotonicClock) {
        let _ = self.conductor.set((wake, clock));
    }

    /// The time the processor worked on the image of `report`: from its launch to its notice, never
    /// to its return, which the conductor reads at its next wake only. `None` when no notice of it
    /// left.
    pub(crate) fn processor_work(&self, report: &ImageReport) -> Option<u64> {
        let end = self.submitted_at.load(Ordering::Acquire);
        // Never read against the return, the instant its cycle began, which may come before.
        end.checked_sub(report.launched.0)
    }

    /// Wakes the conductor when its stage waits for the image whose notice was just handled: on
    /// the thread of presentation, two loads at each image.
    pub(crate) fn wake_held_stage(&self) {
        if self.in_flight.take_hold()
            && let Some((conductor, _)) = self.conductor.get()
        {
            conductor.wake();
        }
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
            InFlightReason::from_byte(self.auto_reason.load(Ordering::Relaxed))
                .unwrap_or(InFlightReason::AutoOne),
            self.layer_cap.load(Ordering::Relaxed),
            self.device_cap.load(Ordering::Relaxed),
        )
    }

    /// The images in flight the rings of its device were reserved for
    /// (`gpu.images_in_flight_capacity`), which `outputs` outputs share: together they keep one
    /// fewer in flight, the image recorded, counted in `device`. Each may keep at least one: more
    /// outputs than that take turns (`device_full`).
    pub(crate) fn set_device_capacity(&self, capacity: u32, outputs: u32, device: &Arc<InFlight>) {
        let total = capacity.saturating_sub(1).max(1);
        let share = total / outputs.max(1);
        self.in_flight.follow_device(device);
        self.device_total.store(total, Ordering::Relaxed);
        self.device_cap.store(share.max(1), Ordering::Relaxed);
    }

    /// The images in flight of its device, when all its outputs together keep as many as its rings
    /// hold; `None` while there is room for one more. A few loads.
    fn device_full(&self, access: &ImageAccess) -> Option<&InFlight> {
        let total = core::num::NonZeroU32::new(self.device_total.load(Ordering::Relaxed))?;
        self.in_flight.full_device(access, total)
    }

    /// Its thread of presentation ended: no thread will handle its notices, those there and the one of
    /// an image still recorded, and the other outputs of the device never wait for them.
    pub(crate) fn let_notices_go(&self) {
        self.unheard.store(true, Ordering::SeqCst);
        self.drop_notices();
    }

    /// Takes out the notices nobody will handle.
    fn drop_notices(&self) {
        while self.next_notice().is_some() {
            self.in_flight.notice_handled(None);
        }
        self.wake_held_stage();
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

    /// The periods of the display a presentation is tried again for at most on a queue held
    /// (`present.queue_retry_periods`), at least one.
    pub(crate) fn queue_retry_periods(&self) -> u32 {
        self.queue_retry_periods.load(Ordering::Relaxed).max(1)
    }

    /// The pause between two of these tries (`present.queue_retry_pause_us`), in microseconds.
    pub(crate) fn queue_retry_pause_us(&self) -> u32 {
        self.queue_retry_pause_us.load(Ordering::Relaxed)
    }

    /// The time without a signal that makes one missed (`present.signal_timeout_periods`), and the
    /// misses in a row that lose the path (`present.signal_fallback_after`).
    pub(crate) fn signal_bounds(&self) -> (core::time::Duration, u32) {
        let periods = self.signal_timeout_periods.load(Ordering::Relaxed).max(1);
        let bound = self.period().0.saturating_mul(u64::from(periods));
        (
            core::time::Duration::from_nanos(bound),
            self.signal_fallback_after.load(Ordering::Relaxed),
        )
    }

    /// The path of its clock, and why.
    pub(crate) fn clock(&self) -> ClockState {
        ClockState::from_byte(self.clock.load(Ordering::Acquire))
            .unwrap_or(ClockState::NoSignalPath)
    }

    /// Writes the path of its clock, on the thread of presentation; the conductor looks again, whose
    /// sleep followed the one before.
    pub(crate) fn set_clock(&self, clock: ClockState) {
        if self.clock.swap(clock.byte(), Ordering::AcqRel) != clock.byte() {
            self.wake_conductor();
        }
    }

    /// The display asks its next image, to be shown at `target`: the stage may let it leave.
    pub(crate) fn signal(&self, target: Nanos) {
        self.signal.store(target.0.max(1), Ordering::SeqCst);
        // At rest, the signals on their way as the link is paused wake nothing.
        if !self.resting() {
            self.wake_conductor();
        }
    }

    /// Whether its window, of `entry`, is hidden under `pause`: no image is made for it.
    pub(crate) fn hidden_paused(&self, entry: &WindowEntry) -> bool {
        entry.occluded() && self.pause_when_hidden.load(Ordering::Relaxed)
    }

    /// Whether its stage rests.
    pub(crate) fn resting(&self) -> bool {
        self.resting.load(Ordering::SeqCst)
    }

    /// Writes whether its stage rests: a change wakes the thread of presentation, which stops the
    /// signal or starts it again. One load otherwise.
    fn set_resting(&self, resting: bool) {
        if self.resting.load(Ordering::Relaxed) != resting {
            self.resting.store(resting, Ordering::SeqCst);
            self.wake();
        }
    }

    /// Wakes the conductor.
    fn wake_conductor(&self) {
        if let Some((conductor, _)) = self.conductor.get() {
            conductor.wake();
        }
    }

    /// Something new to show, written before: a stage at rest looks at it now, no signal to come.
    fn news(&self) {
        if self.resting() {
            self.wake_conductor();
        }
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
        let _ = self.push_notice(notice);
    }

    /// Writes what `auto` last said, for the tests.
    #[cfg(test)]
    pub(crate) fn say_auto_for_tests(&self, reason: InFlightReason) {
        self.auto_reason.store(reason.byte(), Ordering::Relaxed);
    }

    /// Fails the head of the form `form` while the test asks it, for the tests.
    #[cfg(test)]
    pub(crate) fn head_fault_for_tests(&self, form: u64) -> Result<(), t3dd_tasks::TaskFault> {
        if form <= self.head_after.load(Ordering::Acquire) {
            return Ok(());
        }
        if take_one_for_tests(&self.head_faults) {
            return Err(t3dd_tasks::TaskFault {
                code: crate::codes::SURFACE_REFUSED,
            });
        }
        Ok(())
    }

    /// Panics while the test asks it of the node of notice, for the tests.
    #[cfg(test)]
    pub(crate) fn notice_panic_for_tests(&self) {
        assert!(
            !take_one_for_tests(&self.notice_panics),
            "a panic of the test"
        );
    }

    /// Keeps the image of the last form made, for the tests.
    #[cfg(test)]
    pub(crate) fn keep_image_for_tests(&self, image: &Arc<t3dd_render_graph::OutputImage>) {
        *self.form_image.locked() = Some(Arc::clone(image));
    }

    /// Takes the list of the tapes away from the last form made, as a fault of a node loses it:
    /// whether one was taken.
    #[cfg(test)]
    pub(crate) fn lose_list_for_tests(&self) -> bool {
        self.form_image
            .locked()
            .as_ref()
            .is_some_and(|image| image.lose_tapes_for_tests())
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
    pub(crate) fn note_node_thread(&self) {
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

    /// What `head`, the work of the head of an image, gives, its allocations counted while
    /// `head_measured`, for the tests.
    #[cfg(test)]
    pub(crate) fn measuring<R>(&self, head: impl FnOnce() -> R) -> R {
        if !self.head_measured.load(Ordering::Acquire) {
            return head();
        }
        let mut given = None;
        let counted = t3dd_base::test_support::allocations_of!(|| given = Some(head()));
        self.head_allocations.fetch_add(counted, Ordering::AcqRel);
        given.unwrap_or_else(|| panic!("the head ran"))
    }

    /// Its shared state, the service of the module asked through `service` when the output must
    /// be built again.
    pub fn with_service(self, service: t3dd_module::ServiceRequester) -> Self {
        let _ = self.service.set(service);
        self
    }
}

/// A texture, its size and its format as its cell takes them.
fn current_texture(
    (texture, extent, format): (TextureId, [u32; crate::PAIR], t3dd_gpu::TextureFormat),
) -> CurrentTexture {
    CurrentTexture {
        texture,
        extent,
        format,
    }
}

/// Takes one of the faults a test left in `left`: whether one was there.
#[cfg(test)]
fn take_one_for_tests(left: &AtomicU32) -> bool {
    left.try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
        left.checked_sub(1)
    })
    .is_ok()
}

/// The form `word` names, taken; a load alone while it names none.
fn take_form(word: &AtomicU64) -> Option<u64> {
    if word.load(Ordering::Acquire) == NO_FORM {
        return None;
    }
    Some(word.swap(NO_FORM, Ordering::AcqRel)).filter(|form| *form != NO_FORM)
}

/// The stage of one output (`OutputStage`), on the thread of the conductor.
pub struct PresentStage {
    shared: Arc<OutputShared>,
    /// The entry of its window: whether it is hidden, written by the main thread.
    entry: Arc<WindowEntry>,
    access: ImageAccess,
    /// How its last image ended, whatever form drew it.
    outcome: OutputOutcome,
    /// The form its images proved last; `NO_FORM` before one.
    proved: u64,
    /// The images its plans began, at the last one that returned (`ImageEnd::begun`): the same
    /// again says one that ended before its plan.
    begun: u64,
    /// The form of its last image, whose rows are counted below.
    form: u64,
    /// The images of that form in a row whose run failed.
    failed_runs: u32,
    /// The images asked for that form on trial, the card having skipped some of its commands.
    asked_again: u32,
    /// Its images in a row a consumer of the simulation lost by its panic: never charged to the
    /// form.
    consumer_row: u32,
    /// Whether that row reached the bound, for the point of service of the module: a word of this
    /// stage alone, so that an image of it that returns late never fails the stage after it.
    consumers_failed: Arc<AtomicBool>,
    timer: TimerSource,
    /// The rule of `present.images_in_flight = auto`.
    auto: AutoInFlight,
    /// The known work of the last image, not read yet by that rule.
    work: Option<NanoDuration>,
    /// How long the processor worked on the last image told, in nanoseconds, when its notice left.
    worked: Option<u64>,
    /// Whether a refresh waits for an image in flight to be over: its image leaves at that end,
    /// never at the next refresh.
    held: bool,
    /// A request of the system held for the next image due.
    asked: bool,
    /// Its list of tapes lost, or its device ended: it asks no image more, its output being
    /// built again. One image lost per loss, never a run of them.
    retired: bool,
    /// Whether an image was asked and none came back since: asked again so, the one before was
    /// refused for want of news.
    offered: bool,
    /// Whether an image is out: launched, not come back.
    out: bool,
    /// What came before the next image that leaves, as its painter said it, or a rest once its window
    /// was hidden: kept until an image leaves, one refused at its launch being asked again.
    lead: crate::Lead,
    /// Whether the image asked last ends a rest.
    after_rest: bool,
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
    /// `access`, each ended as `outcome` says, at the period of its display that `shared` gives at
    /// each refresh. An image shown already is asked at once: the images a stage before it lost took
    /// the word of `show`, and its producer, at rest, gives nothing again.
    pub fn new(
        shared: Arc<OutputShared>,
        entry: Arc<WindowEntry>,
        access: ImageAccess,
        outcome: OutputOutcome,
    ) -> Self {
        let asked = shared.shown.read().is_some() || shared.painted.awaits();
        // The rule of `auto` starts again from one image with the stage: so does what it said.
        shared
            .auto_reason
            .store(InFlightReason::AutoOne.byte(), Ordering::Relaxed);
        Self {
            shared,
            entry,
            access,
            outcome,
            proved: NO_FORM,
            begun: 0,
            form: NO_FORM,
            failed_runs: 0,
            asked_again: 0,
            consumer_row: 0,
            consumers_failed: Arc::new(AtomicBool::new(false)),
            timer: TimerSource::default(),
            auto: AutoInFlight::default(),
            work: None,
            worked: None,
            held: false,
            asked,
            retired: false,
            offered: false,
            out: false,
            lead: crate::Lead::Unsaid,
            after_rest: false,
        }
    }

    /// The word that says its consumers failed the output, read by the point of service of the
    /// module.
    pub(crate) fn consumers_failed(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.consumers_failed)
    }

    /// An image a consumer lost by its panic: counted, and another asked, unless it is the last the
    /// bound of the images lost allows in a row, after which the output fails and no image more is
    /// asked. The form drew nothing: neither proved nor given up for it.
    fn lost_by_a_consumer(&mut self) {
        let shared = &self.shared;
        OutputCounters::count(&shared.counters.consumer_faults);
        shared.counters.lose(LostReason::ImageAborted);
        self.consumer_row = self.consumer_row.saturating_add(1);
        if self.consumer_row >= self.outcome.bound() {
            self.retired = true;
            self.consumers_failed.store(true, Ordering::Release);
            shared.ask_service();
        } else {
            self.asked = true;
        }
    }

    /// How the image that returned with `report` ended, and whether its run failed; the rows of
    /// images begin again with another form. One that ended before its plan left no word in the
    /// outcome, which says the image before it: it is interrupted, of the form its head said.
    fn end_of(&mut self, report: &ImageReport) -> (ImageEnd, bool) {
        let read = self.outcome.last();
        let planned = read.begun != self.begun;
        self.begun = read.begun;
        let end = if planned {
            read
        } else {
            ImageEnd {
                form: self.shared.drawing.load(Ordering::Acquire),
                lost: Some(ImageLoss::Interrupted),
                ..read
            }
        };
        if self.form != end.form {
            self.form = end.form;
            self.failed_runs = 0;
            self.asked_again = 0;
        }
        let failed = report.failed || !planned;
        self.failed_runs = if failed {
            self.failed_runs.saturating_add(1)
        } else {
            // Read first: no write of the word at each image.
            if self.shared.panicked.load(Ordering::Relaxed) != NO_FORM {
                self.shared.panicked.store(NO_FORM, Ordering::Relaxed);
            }
            0
        };
        (end, failed)
    }

    /// Follows an image, ended as `end` says, of a form on trial that the card did not run whole:
    /// shown, it proves nothing. Another is asked, as many times as a form may lose images; past them
    /// the form is given up if it names an object gone for ever, else waits for an image asked for
    /// another reason.
    fn try_again(&mut self, end: ImageEnd) {
        let form = end.form;
        if form == self.proved || form == self.shared.restored_form.load(Ordering::Acquire) {
            return;
        }
        if self.outcome.names_gone_objects() {
            self.give_up(end);
        } else if self.asked_again < self.outcome.bound() {
            self.asked_again += 1;
            self.asked = true;
        }
    }

    /// Gives up the form of `end`, by the image that ended so.
    fn give_up(&self, end: ImageEnd) {
        self.outcome.give_up(end);
        self.shared.give_up(end.form);
    }

    /// Asks no image more, the last one lost by `reason`: its output is built again.
    fn retire(&mut self, reason: LostReason) {
        self.retired = true;
        self.shared.counters.lose(reason);
        self.shared.ask_rebuild();
    }

    /// Whether no image is due: retired until its output is built again, or its window hidden
    /// under `pause`.
    fn idle(&self) -> bool {
        self.retired || self.shared.hidden_paused(&self.entry)
    }

    /// Gives the refresh at `now` to the rule of `auto`, `in_flight` images being in flight; a
    /// switch is written for the status and said by the module at its next service. Under another
    /// choice, the rule starts again from one.
    fn follow_auto(&mut self, now: Nanos, in_flight: u32) {
        let work = self.work.take();
        let shared = &self.shared;
        let switched = if shared.in_flight_asked() == InFlightChoice::Auto {
            let refresh = Refresh {
                now,
                in_flight,
                work,
            };
            self.auto.take(&refresh, &shared.auto_rules())
        } else {
            let was = self.auto.reason();
            self.auto = AutoInFlight::default();
            was != self.auto.reason()
        };
        if switched {
            shared
                .auto_reason
                .store(self.auto.reason().byte(), Ordering::Relaxed);
            shared.ask_service();
        }
    }
}

impl OutputStage for PresentStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        if self.idle() {
            // A window hidden rests: the image after it is no late image, whatever its painter said
            // of the one it handed before; of no figure unless its painter says so then.
            self.offered = true;
            self.lead = crate::Lead::Aside;
            return None;
        }
        // The refresh first: a request of the system waits for its refresh, never more. One that
        // found too many images in flight still waits for the end of one.
        let by_signal = self.shared.clock().path().reads_display_signal();
        // The last image given was refused for want of news: the stage rests, its signal stopped, and
        // offers its next image at each look of the conductor, which comes with the news.
        let resting = by_signal && self.offered;
        self.shared.set_resting(resting);
        let (refresh, display_at) = if by_signal {
            let signal = self.shared.signal.swap(0, Ordering::SeqCst);
            let next = now.saturating_add(self.shared.period());
            // At rest, a signal left from before the pause says a time long gone.
            let stale = resting || signal == 0;
            (signal != 0, if stale { next } else { Nanos(signal) })
        } else {
            let due = self.timer.take_due(now, self.shared.period());
            (due, self.timer.next(now))
        };
        if !refresh && !resting && !self.held {
            return None;
        }
        let in_flight = self.shared.in_flight.count_now(&self.access);
        if refresh {
            self.follow_auto(now, in_flight);
        }
        // Its own images first, then those of every output of the device.
        let full = if in_flight >= self.shared.in_flight_limit() {
            Some(&self.shared.in_flight)
        } else {
            self.shared.device_full(&self.access)
        };
        self.held = full.is_some();
        if let Some(full) = full {
            // Asked again at the end of the image, by the wake of the conductor: a refresh missed
            // by a hair costs that hair, never a whole period.
            if let Some((conductor, _)) = self.shared.conductor.get() {
                full.wake_when_over(&self.access, conductor);
            }
            return None;
        }
        // A request of the system, or an image to show given since the last image asked.
        // Read first, written only when set: no write of the shared word at each refresh.
        let shown_new = self.shared.shown_new.load(Ordering::SeqCst)
            && self.shared.shown_new.swap(false, Ordering::AcqRel);
        let redraw = core::mem::take(&mut self.asked) | shown_new;
        // Said before the image is given, or before what it shows is changed under its painter (the
        // camera of a view), which asks it as the system does: read with it.
        if redraw {
            self.lead = self.lead.then(self.shared.take_lead());
        }
        let lead = self.lead;
        let refused = core::mem::replace(&mut self.offered, true);
        // A rest its painter says is one, even when no refresh came between the two images.
        let said = lead.is_rest();
        self.after_rest = said || (refused && lead != crate::Lead::Work);
        if refused || said {
            self.shared.events.note_lead(lead);
        }
        Some(ImageRequest {
            at: now,
            display_at: Some(display_at),
            redraw,
        })
    }

    fn after_rest(&self) -> bool {
        self.after_rest
    }

    fn image_launched(&mut self) {
        self.out = true;
        // Out of its rest: the signal starts again now, for the image on its way to the display.
        self.shared.set_resting(false);
    }

    fn aside(&self) -> bool {
        self.lead == crate::Lead::Aside
    }

    fn processor_work(&self) -> Option<NanoDuration> {
        self.worked.map(NanoDuration)
    }

    fn next_due(&self) -> Option<Nanos> {
        if self.idle() {
            return None;
        }
        if self.shared.clock().path().reads_display_signal() {
            // The signal wakes the conductor; one not taken yet is due at once, and an image out is
            // awaited, whose return nothing else says.
            let waits = self.out || self.shared.signal.load(Ordering::SeqCst) != 0;
            return waits.then_some(Nanos(0));
        }
        // Before its first look, the timer is due at once.
        Some(self.timer.next(Nanos(0)))
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, report: &ImageReport, _copies: &PublishedCopies) {
        OutputCounters::count(&self.shared.counters.rendered);
        self.offered = false;
        self.out = false;
        self.lead = crate::Lead::Unsaid;
        self.worked = self.shared.processor_work(report);
        self.shared.events.note_worked(
            (report.image, report.returned),
            (
                report.returned.0.saturating_sub(report.launched.0),
                self.worked,
            ),
            report.gpu_ns,
        );
        // Its plan never began: no end of the graph is read for it, no row of its form moves.
        if report.consumer_fault {
            self.lost_by_a_consumer();
            return;
        }
        self.consumer_row = 0;
        self.work = self
            .worked
            .map(|processor| NanoDuration(processor.saturating_add(report.gpu_ns.unwrap_or(0))));
        let (end, failed) = self.end_of(report);
        let shared = &self.shared;
        if shared
            .painted
            .settle(end.lost.is_none() && !failed, shared.output())
        {
            self.asked = true;
        }
        // Shown all the same, without what they drew: `present.status` says so.
        if let Some(cause) = end.lost.and_then(SkippedCause::of) {
            let stage = shared.stage.load(Ordering::Acquire);
            shared.counters.note_skipped(stage, report.image, cause);
        }
        // An image whose notice never left is lost here; one whose notice left is the thread's.
        let lost = match end.lost {
            Some(ImageLoss::DeviceEnded) => {
                self.retire(LostReason::DeviceEnded);
                return;
            }
            Some(ImageLoss::TapesLost) => {
                OutputCounters::count(&shared.counters.tapes_lost);
                self.retire(LostReason::ImageAborted);
                return;
            }
            Some(ImageLoss::NoReserve) => Some(LostReason::NoReserve),
            Some(ImageLoss::LendRefused | ImageLoss::Retaken) => Some(LostReason::ImageOverlap),
            Some(ImageLoss::PassFault | ImageLoss::Interrupted) => Some(LostReason::ImageAborted),
            // It went to its end; its notice may never have left.
            ended if failed && ended.is_none_or(ImageLoss::went_to_its_end) => {
                Some(LostReason::ImageAborted)
            }
            // Its notice left: it shows, and counts against its form.
            Some(ImageLoss::CommandFault) => None,
            Some(ImageLoss::Incomplete | ImageLoss::NotResidentYet | ImageLoss::PathBlocked) => {
                self.try_again(end);
                return;
            }
            None => {
                // It drew after all: the word of images lost before it, not read yet, falls. Read
                // first: no write of the word at each image.
                if shared.given_up_form.load(Ordering::Acquire) == end.form {
                    let _ = shared.take_given_up_form();
                }
                self.outcome.drew();
                if end.form != self.proved {
                    self.proved = end.form;
                    shared.say_proved(end.form);
                }
                return;
            }
        };
        if let Some(lost) = lost {
            shared.counters.lose(lost);
        }
        if self.outcome.gives_up_after(end.form, self.failed_runs) {
            // No image more is asked for it: the point of service puts another form in its place,
            // or fails the output.
            self.give_up(end);
        } else {
            self.asked = true;
        }
    }

    fn system_image_requested(&mut self) {
        self.asked = true;
    }

    fn image_group(&self) -> Option<ImageGroup> {
        Some(ImageGroup(self.access.group()))
    }
}
