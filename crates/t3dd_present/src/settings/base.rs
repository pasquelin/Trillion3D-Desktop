//! The settings `present.*` the lot of the thread of presentation reads (`docs/design/presentation.md`
//! §9): the images in flight, the images of the layer, the class of the thread, the bound of an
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
    /// Left failed until `present.output.restart` asks it again.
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
              takes_effect = reload(module, reason = "the images of a layer are posed when its surface is made"))]
    pub layer_images: LayerImagesChoice,

    /// The class of a thread of presentation.
    #[setting(default = DedicatedClass::Critical, machine = none,
              origin = "reasoning: its wake is on the path of the image",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the class is posed when the thread starts"))]
    pub thread_class: DedicatedClass,

    /// The periods of the display an acquisition waits at most (Metal ignores it: its layer bounds
    /// the wait).
    #[reflect(range(1..=1_000), unit = "count(periods)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: an acquisition never waits more than two images",
              sources = "project, platform, user, session", writer = author)]
    pub acquire_timeout_periods: u32,

    /// What an output whose window is hidden or minimised does.
    #[setting(default = OccludedPolicy::Pause, machine = none,
              origin = "reasoning: nothing is drawn that nobody sees (D16)",
              sources = "project, platform, user, session", writer = author)]
    pub occluded_policy: OccludedPolicy,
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
