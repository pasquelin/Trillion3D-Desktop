//! The settings `present.*` the lot of the thread of presentation reads (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/026-presentation-surface-de-commande.md`
//! §9): the mode, the images in flight, the images of the layer, the class of the thread, the bound of an
//! acquisition, what an occluded window does, and the recovery of an output that failed.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;
use t3dd_tasks::DedicatedClass;

/// `present.images_in_flight`: how many images may be in flight.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "present.images_in_flight_choice")]
#[setting_choice(table, read, byte, crate)]
pub enum InFlightChoice {
    /// By the rule of the engine (§3.12); one until the rule that switches lands
    /// (`presentation-L2`).
    #[default]
    Auto,
    /// One image in flight: the least latency.
    One,
    /// Two images in flight: the card and the processor work side by side.
    Two,
}

/// `present.layer_images`: the images of the layer of Metal.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "present.layer_images_choice")]
pub enum LayerImagesChoice {
    /// The images in flight plus one.
    #[default]
    Auto,
    /// Two images, for a measure.
    Two,
    /// Three images, for a measure.
    Three,
}

/// `present.mode`: how the images of an output are presented (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md`
/// §3.13).
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "present.mode_choice")]
#[setting_choice(table, read, byte, crate)]
pub enum ModeChoice {
    /// The first the surface carries, in the order below: paced on the signal of the display
    /// where one is read, else the mailbox, else the plain synchronisation; never without
    /// synchronisation.
    #[default]
    Auto,
    /// Vertical synchronisation paced by the engine on the signal of the display.
    FifoPaced,
    /// The latest image replaces the one waiting, without tearing.
    Mailbox,
    /// Vertical synchronisation, paced by the timer of fallback.
    Fifo,
    /// Without synchronisation, tearing allowed.
    Immediate,
}

/// `present.occluded_policy`: what an output whose window is hidden does.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "present.occluded_policy_choice")]
pub enum OccludedPolicy {
    /// No image is due while the window is hidden.
    #[default]
    Pause,
    /// The images go on: a capture of a hidden window.
    Keep,
}

/// `present.output.failure_policy`: what an output whose thread ends on an error or a panic does.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "present.output.failure_policy_choice")]
pub enum FailurePolicy {
    /// Started again, a bounded number of times.
    #[default]
    Restart,
    /// Left failed until `present.output.run` asks it again.
    StayFailed,
}

/// Fixed (structure): a decision of the maintainer (T-LAT-2, DEC-158), the most images in flight, the upper
/// bound of `present.images_in_flight`; changing it is a decision, not a setting.
pub const MOST_IN_FLIGHT: u32 = 2;

/// The settings `present.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "present.base_settings", version = 1, default)]
#[settings(domain = "present", group = none)]
pub struct PresentBaseSettings {
    /// How the images are presented: `auto` takes the first the surface carries, paced on the
    /// signal of the display, else the mailbox, else the plain synchronisation.
    #[setting(default = ModeChoice::Auto, machine = none,
              origin = "reasoning: the rule of the engine (DEC-158): a true vertical synchronisation paced on the signal of the display where one is read, the mailbox as a visible fallback, the plain synchronisation last; never without synchronisation unless chosen",
              sources = "project, platform, user, session", writer = player)]
    pub mode: ModeChoice,

    /// How many images may be in flight: an image does not start while the card has not reached
    /// the one `k` before it.
    #[setting(default = InFlightChoice::Auto, machine = none,
              origin = "reasoning: the rule of the engine, by the work of the processor and of the card together",
              sources = "project, platform, user, session", writer = player)]
    pub images_in_flight: InFlightChoice,

    /// The images of the layer under Metal, posed by the configuration of the surface; elsewhere
    /// without effect.
    #[setting(default = LayerImagesChoice::Auto, machine = none,
              origin = "reasoning: the images in flight plus one, the fewest that never makes an acquisition wait in the ordinary case",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("surface"), reason = "the images of a layer are posed when its surface is made"))]
    pub layer_images: LayerImagesChoice,

    /// The class of a thread of presentation.
    #[setting(default = DedicatedClass::Critical, machine = none,
              origin = "reasoning: its wake is on the path of the image",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("present_thread"), reason = "each thread of presentation poses the class on itself at a turn without an image waiting; the value runs once every thread holds it"))]
    pub thread_class: DedicatedClass,

    /// The periods of the display an acquisition waits at most (Metal ignores it: its layer bounds
    /// the wait).
    #[reflect(range(1..=1_000), unit = "count(periods)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: an acquisition never waits more than two images",
              sources = "project, platform, user, session", writer = author)]
    pub acquire_timeout_periods: u32,

    /// The periods of the display a presentation is tried again for at most, while another thread
    /// submits on the queue of the images; past them its image is lost and another one asked.
    #[reflect(range(1..=1_000), unit = "count(periods)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: as an acquisition, never more than two images late; a queue is held for the time of one submission",
              sources = "project, platform, user, session", writer = author)]
    pub queue_retry_periods: u32,

    /// The pause between two of these tries. Shorter, an image leaves sooner once the queue is free;
    /// longer, the thread that waits takes less of its core.
    #[reflect(range(10..=1_000), unit = "us")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: short before the time a submission holds a queue; nothing says the queue free, and a turn without a pause would take a core",
              sources = "project, platform, user, session", writer = author)]
    pub queue_retry_pause_us: u32,

    /// The periods of the display without its signal that make one missed.
    #[reflect(range(1..=1_000), unit = "count(periods)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: a signal lost shows within a few images, a late one is not taken for lost",
              sources = "project, platform, user, session", writer = author)]
    pub signal_timeout_periods: u32,

    /// The signals of the display missed in a row after which an output takes the timer of fallback;
    /// the next signal takes it back.
    #[reflect(range(1..=10_000), unit = "count(signals)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: eight misses in a row, each after `present.signal_timeout_periods` periods without a signal, are no late signal but a path lost",
              sources = "project, platform, user, session", writer = author)]
    pub signal_fallback_after: u32,

    /// What an output whose window is hidden or minimised does.
    #[setting(default = OccludedPolicy::Pause, machine = none,
              origin = "reasoning: nothing is drawn that nobody sees (D16)",
              sources = "project, platform, user, session", writer = author)]
    pub occluded_policy: OccludedPolicy,

    /// The cadence of the timer of an output whose display does not say its own, nor any display
    /// read (a system that never gives it): its refreshes, and the bound of its acquisitions.
    #[reflect(range(1..=1_000), unit = "Hz")]
    #[setting(default = 60, machine = none,
              origin = "reasoning: the cadence every display of a desktop, a laptop or a television takes; a faster display only loses the images it alone would show, a slower one sees the extra images held by the bound of the images in flight, never queued",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the module poses the period of each output again at its next point of service; the value runs once every period is posed"))]
    pub fallback_refresh_hz: u32,

    /// The longest a thread of presentation sleeps: every cause of work wakes it (an image
    /// submitted, a notice of its window, a surface given back, a stop); this bound only catches a
    /// wake missed. Also the least time between two tries of a read of the capabilities of its
    /// surface that a change of the displays caused and that the system refused, or that found
    /// the device out of reach: tried again sooner only at the next change of the displays. And the
    /// least time between two images asked in place of lost ones, once the losses in a row lasted
    /// as long.
    #[reflect(range(10..=60_000), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: a net under the wakes, never on the path of an image: one turn a second at rest costs nothing measurable, and a wake missed is caught within a second; the same second spaces the tries of a refused read of the displays, never one try per image, and the images asked of a card that refuses every one",
              sources = "project, platform, user, session", writer = author)]
    pub rest_wake_ms: u32,
}

/// The settings `present.output.*`: the recovery of an output that failed (§3.7).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "present.output_settings", version = 1, default)]
#[settings(domain = "present.output", group = none)]
pub struct PresentOutputSettings {
    /// What an output whose thread ends on an error or a panic does.
    #[setting(default = FailurePolicy::Restart, machine = none,
              origin = "reasoning: the choice of the maintainer for the loss of the card (DEC-241: open again and go on), applied to an output",
              sources = "project, platform, user, session", writer = player)]
    pub failure_policy: FailurePolicy,

    /// The restarts of an output counted since its last healthy run or the last restart asked
    /// from outside; past them it stays failed.
    #[reflect(range(0..=100), unit = "count(restarts)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: the default and the bounds of gpu.lost.max_reopens: past it the failure comes back and the restart no longer serves",
              sources = "project, platform, user, session", writer = author)]
    pub max_restarts: u32,

    /// The run without a failure after which the count of the restarts of an output starts from
    /// nothing again.
    #[reflect(range(1_000..=86_400_000), unit = "ms")]
    #[setting(default = 60_000, machine = none,
              origin = "reasoning: a failure that comes back within the minute after a restart is the same fault looping, which the bound must stop; one after a minute of healthy run is a new fault",
              sources = "project, platform, user, session", writer = author)]
    pub healthy_run_ms: u32,
}
