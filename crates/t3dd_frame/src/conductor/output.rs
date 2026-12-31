//! The output stages (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.6, §3.16 points 5 and 8): what a stage says
//! of its images, what an image reports, and the load of each stage, published at each image.

use std::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{ErrorCode, HasErrorCode, NanoDuration, Nanos, Rate};
use t3dd_tasks::{BoundGraph, GraphError, GraphSlot, InstallRefused, Scheduler};

/// The identifier of an output stage: its place among the stages. A place given back when its
/// stage leaves is taken again by a stage added later, with a generation one higher
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5):
/// an `OutputId` kept past the removal of its stage may name the stage that took its
/// place again.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct OutputId(pub(crate) u16);

impl OutputId {
    /// The number of the stage.
    #[inline]
    pub const fn to_raw(self) -> u16 {
        self.0
    }

    /// The stage of number `raw`: what a test of the services of a host names; a host takes its
    /// stages from the conductor as it adds them.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    #[inline]
    pub const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }
}

/// An image a stage asks for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageRequest {
    /// The instant the image starts at: what its interpolation shows, less the delay.
    pub at: Nanos,
    /// The instant it is aimed to be shown at, when the platform says it.
    pub display_at: Option<Nanos>,
    /// Draw it even with nothing new to show (an animation of the stage itself, a request of the
    /// system).
    pub redraw: bool,
}

impl ImageRequest {
    /// An image that starts at `at`, without a display instant, drawn only with news.
    pub const fn at(at: Nanos) -> Self {
        Self {
            at,
            display_at: None,
            redraw: false,
        }
    }
}

/// What an image reports when it comes back, given to its stage.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageReport {
    /// The number of the image.
    pub image: u64,
    /// The instant its lot left.
    pub launched: Nanos,
    /// The instant its lot came back, read at the cycle that took it.
    pub returned: Nanos,
    /// The time the graphics card spent on it, when known (P2; none in P1).
    pub gpu_ns: Option<u64>,
    /// The buffers of settings it applied at its start.
    pub settings_applied: u32,
    /// Whether it failed: a fault of a node, said by `frame.stage_failed`.
    pub failed: bool,
    /// Whether a consumer of the slots panicked in its call (`ImageInput::feed_consumers`): the
    /// image is lost by the consumer, never by the graph of the stage, and it submitted nothing.
    pub consumer_fault: bool,
}

/// An output stage: the test stage of P1, the preparation of the render in P3, a window of
/// the editor. It decides when its images are due; the conductor decides whether one leaves
/// (only with news or a request of the system, and never two of a stage at once). The conductor
/// holds the graph of its image, given with the stage when it is added
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A39.6).
///
/// Its `Drop` waits for nothing and joins no thread: a stage removed falls on the thread of the
/// conductor, between two cycles (`002-architecture-conducteur-et-lots.md` A39.4).
pub trait OutputStage: Send {
    /// The image due at `now`, if one is: the stage moves its own schedule on.
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest>;
    /// When its next image is due, for the conductor's sleep; `None`: only on news.
    fn next_due(&self) -> Option<Nanos>;
    /// Its cadence (`frame.output.rate_hz` of its scope); `None`: no cadence of its own. It
    /// changes only in `image_done`, where the conductor reads it again.
    fn rate(&self) -> Option<Rate>;
    /// The image `image_due` gave, or one led by the host, left: it comes back by `image_done`. Until
    /// then, a time given by `next_due` asks the conductor to wake at its return. Nothing by default.
    fn image_launched(&mut self) {}
    /// An image came back: what it reports, and the copies of its settings, which the
    /// image's root node may have changed (its cadence, its redraw).
    fn image_done(&mut self, report: &ImageReport, copies: &t3dd_settings::PublishedCopies);
    /// Whether it must show every step (a recording): read when it is added. Too slow, it holds the
    /// track by two back-pressures, counted apart: its steps count in `max_pending_ticks`, and its
    /// slots may all be out
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A9.28 and 30). No by default: any other stage, the phase master too, may
    /// skip steps rather than hold the track; late, it is given the recent state and every event.
    fn every_step(&self) -> bool {
        false
    }
    /// The system asked for an image of this stage (`ImageRequestHandle`): a window exposed,
    /// resized, a surface made again, a resource of the graphics card made ready. Called by the
    /// conductor at most once per cycle, before `image_due`, however many requests came. The
    /// stage asks its next image with `redraw` set; the conductor draws that image even without
    /// a new step, from the last state published, and only one until it leaves. Nothing by
    /// default.
    ///
    /// A mark the stage keeps for the request is lowered in `image_due`, never in `image_done`:
    /// a request that comes while its image is out would be lost. The phase master's image may
    /// leave without `image_due` while the lockstep, the beats of an external clock or the host
    /// lead it; the conductor's own mark then answers the request, and the stage's mark waits
    /// for its next `image_due`, which may draw one image more when that lead ends. The stage is
    /// called all the same: were it not, a request served while it is led would be lost when
    /// the lead ends before the led image leaves.
    fn system_image_requested(&mut self) {}

    /// The system asked an image of this stage for the time of display `display_at`
    /// (`ImageRequestHandle::request_at`): the image of a video. The stage serves it at its first
    /// due image whose time of display aimed at is not earlier than `display_at` by more than half
    /// its period, and once; at rest too, which it does not leave for it. Called by the conductor
    /// at most once per cycle, with the nearest time asked. Whether the stage keeps the time to
    /// serve it; `false` by default, for a stage that knows nothing of the time: the conductor then
    /// takes the request as one for an image at once (`system_image_requested`, out of the rest),
    /// and holds no time for it.
    ///
    /// A stage that keeps the time serves it by the conductor's rule, which binds it: the image
    /// that serves the time is the first due image it asks whose time of display (its start when
    /// it says none) is not earlier than the time by more than half its period (`rate`); the
    /// conductor lets the time go at the departure of that image, or when it refuses such an
    /// image for want of news.
    ///
    /// A stage that follows `next_due` and holds a dated time while at rest gives in `next_due`
    /// the deadline of the first due image that serves it: the conductor counts it again until
    /// that image leaves, or until a due image that serves it is refused for want of news.
    fn system_image_requested_at(&mut self, display_at: Nanos) -> bool {
        let _ = display_at;
        false
    }

    /// How the stage draws (`frame.output.redraw`): read when it is added and again after each of
    /// its images. `WhileAwake` by default, the rule of transition that keeps the rule of the
    /// conductor before the drawing on demand, until the presentation gives each stage its
    /// setting and replaces it
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A36.1).
    fn redraw(&self) -> OutputRedraw {
        OutputRedraw::WhileAwake
    }

    /// What the stage shows of the time of the simulation lags behind the start of its image: the
    /// delay of display of its interpolation, read with `redraw`. A stage that draws on demand
    /// draws, after the last step that changed something, until its image shows the end of that
    /// step. None by default: a stage that shows the newest step it takes.
    fn shown_delay(&self) -> NanoDuration {
        NanoDuration(0)
    }

    /// Told by the conductor alone, for a stage that draws on demand: `true` once, at a due image
    /// refused for want of news; `false` at the first news. At rest, the stage lowers what would
    /// make it due without a new signal (a window pauses its signal and lowers its flag of
    /// departure), never a dated time it holds. Nothing by default.
    fn rest(&mut self, resting: bool) {
        let _ = resting;
    }

    /// Whether the image `image_due` just gave ends a rest: the time since the one before it is then no
    /// time of an image. Kept in its record of `frame.history.read`. Never by default.
    fn after_rest(&self) -> bool {
        false
    }

    /// Whether the image `image_due` just gave shows nothing new of what is measured, as who paints
    /// it says: its times are of no figure. Kept in the same record. Never by default.
    fn aside(&self) -> bool {
        false
    }

    /// How long the processor worked on the image `image_done` was just told of, from its launch until
    /// it was handed to the graphics card: the rest of its time it waited for its return. Kept in its
    /// record of `frame.history.read`. `None` by default: not known.
    fn processor_work(&self) -> Option<NanoDuration> {
        None
    }

    /// The group of its images, read when it is added: never two images of one group out at
    /// once, and the stages of a group take turns
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md`
    /// A39.7): the outputs of one graphics card, which encodes and submits one image
    /// at a time. None by default: a stage of no group, whose images wait for no other stage.
    fn image_group(&self) -> Option<ImageGroup> {
        None
    }
}

/// What an exchange of the graph of the image of a stage gave (`swap_image_graph`).
pub(crate) enum GraphSwap {
    /// The new graph is in the slot; the one before goes to the retired ones of the scheduler,
    /// freed by a worker of the service.
    Done,
    /// Refused for now, the graph before in place: a worker still holds the slot, or the list of
    /// the retired graphs is full. The new graph comes back, to try again.
    PutOff(BoundGraph),
    /// Refused for good by this code, the graph before in place: the new graph comes back.
    Refused(ErrorCode, BoundGraph),
}

/// Exchanges the graph of the image of a living stage, held in `slot`, for `graph`: the one
/// writing of that exchange (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` F1.6), the image of the stage home. A
/// swap of pointer; no allocation, and no lock once the names of the nodes are kept
/// (`BoundGraph::keep_names`). Refused, the slot is as it was.
pub(crate) fn swap_image_graph(
    scheduler: &Scheduler,
    slot: GraphSlot,
    graph: BoundGraph,
) -> GraphSwap {
    match scheduler.install_graph(slot, graph) {
        Ok(()) => GraphSwap::Done,
        Err(InstallRefused { error, graph }) => match error {
            GraphError::Busy | GraphError::RetiredFull => GraphSwap::PutOff(graph),
            error => GraphSwap::Refused(error.code(), graph),
        },
    }
}

/// A group of output stages whose images never are out together (`OutputStage::image_group`): the
/// stages of one graphics card. The conductor launches the image of one of them at a time, the
/// stage after the last that left asked first, so that each one draws.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageGroup(pub u32);

/// How an output stage draws (`frame.output.redraw`,
/// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` A22.1 and 2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OutputRedraw {
    /// An image only with news: a step published that changed something and is not shown yet,
    /// an instant shown that has not reached the last such step, an input for the image, an
    /// activity held, a request of the system or of the stage. Otherwise the stage rests.
    OnDemand,
    /// An image at each due image of the stage, at each refresh, at rest too: the choice a
    /// project makes for a bench or for effects of output it does not declare (§9).
    Continuous,
    /// The rule of transition, the conductor's before the drawing on demand: an image when a
    /// track is awake or a slot waits for the stage, as well as with an input or a request. The
    /// presentation replaces it when it gives each stage `frame.output.redraw`
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A36.1).
    WhileAwake,
}

// Every rule at its rank, as the board of the state keeps it.
t3dd_base::define_choice_table!(pub(crate) OutputRedraw {
    OnDemand,
    Continuous,
    WhileAwake
} read wide);

impl OutputRedraw {
    /// The name of the rule, as `frame.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::OnDemand => "on_demand",
            Self::Continuous => "continuous",
            Self::WhileAwake => "while_awake",
        }
    }
}

/// Why an image of a stage left, as `frame.status` says it
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` A22.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ImageReason {
    /// A step published that changed something, not yet shown.
    ChangedStep,
    /// The instant shown had not reached the last step that changed something.
    Interpolating,
    /// An input arrived for the image.
    Input,
    /// An activity of the stage was held.
    Activity,
    /// The system or the stage asked an image.
    Request,
    /// An image asked for its time of display.
    DatedRequest,
    /// The stage draws continuously.
    Continuous,
    /// A track was awake or a slot waited for the stage (the rule of transition).
    Awake,
}

impl ImageReason {
    /// The name of the reason, as `frame.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ChangedStep => "changed_step",
            Self::Interpolating => "interpolating",
            Self::Input => "input",
            Self::Activity => "activity",
            Self::Request => "request",
            Self::DatedRequest => "dated_request",
            Self::Continuous => "continuous",
            Self::Awake => "awake",
        }
    }
}

// Every reason at its rank, as the board of the state keeps it.
t3dd_base::define_choice_table!(pub(crate) ImageReason {
    ChangedStep,
    Interpolating,
    Input,
    Activity,
    Request,
    DatedRequest,
    Continuous,
    Awake
} read wide);

/// Which side limits a stage's images.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LoadLimit {
    /// The processor's share of an image is the longer.
    Cpu,
    /// The graphics card's is.
    Gpu,
}

crate::commands::in_words! {
    /// The load of a stage at its last image (DEC-173): the processor's time, the graphics
    /// card's when known, and the period of the stage. Read without a lock by the dispatcher of
    /// P2; kept in the record of the stage on the board, and flattened into the outputs of
    /// `frame.status`.
    ///
    /// The processor's time (`cpu_ns`) runs from the launch of the image lot to its return, not
    /// the time it computed; the period (`period_ns`) runs from the start of the previous image
    /// to the start of this one.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.frame_load", default)]
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
    pub struct FrameLoad {
        /// The time of its last image on the processor, in nanoseconds.
        pub cpu_ns: u64,
        /// The time of its last image on the graphics card, when the stage reported it.
        pub gpu_ns: Option<u64>,
        /// The time between the starts of its last two images, in nanoseconds.
        pub period_ns: u64,
    }
}

impl FrameLoad {
    /// The side that limits: the graphics card when its time is known and the longer.
    pub fn limit(&self) -> LoadLimit {
        match self.gpu_ns {
            Some(gpu) if gpu > self.cpu_ns => LoadLimit::Gpu,
            _ => LoadLimit::Cpu,
        }
    }
}

/// The marker of an absent time of the graphics card in the cell.
const NO_GPU: u64 = u64::MAX;

/// The published load of a stage: three words and a sequence, written by the conductor at
/// each image, read by anyone without a lock; a reader that sees the sequence move reads
/// again.
#[derive(Debug, Default)]
pub(crate) struct FrameLoadCell {
    sequence: AtomicU64,
    cpu_ns: AtomicU64,
    gpu_ns: AtomicU64,
    period_ns: AtomicU64,
}

impl FrameLoadCell {
    /// Publishes `load`: the conductor alone writes.
    pub(crate) fn publish(&self, load: FrameLoad) {
        self.sequence.fetch_add(1, Ordering::AcqRel);
        self.cpu_ns.store(load.cpu_ns, Ordering::Release);
        self.gpu_ns
            .store(load.gpu_ns.unwrap_or(NO_GPU), Ordering::Release);
        self.period_ns.store(load.period_ns, Ordering::Release);
        self.sequence.fetch_add(1, Ordering::AcqRel);
    }

    /// The last load published, whole.
    pub(crate) fn read(&self) -> FrameLoad {
        loop {
            let before = self.sequence.load(Ordering::Acquire);
            let load = FrameLoad {
                cpu_ns: self.cpu_ns.load(Ordering::Acquire),
                gpu_ns: match self.gpu_ns.load(Ordering::Acquire) {
                    NO_GPU => None,
                    gpu => Some(gpu),
                },
                period_ns: self.period_ns.load(Ordering::Acquire),
            };
            // An odd sequence: a write is under way.
            if before & 1 == 0 && self.sequence.load(Ordering::Acquire) == before {
                return load;
            }
            core::hint::spin_loop();
        }
    }
}
