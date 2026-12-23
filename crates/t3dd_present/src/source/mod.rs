//! The sources of the rhythm of an output (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/016-presentation-modules-au-choix-ou-socle-dec-10.md` §3.5, line `[clock]`;
//! §3.12): the path of the clock each output takes, and the timer of fallback, the one source of
//! this lot. The signals of the displays (the display link of Metal, the object of latency of
//! DXGI, the wait of presentation of Vulkan, the choreographer of Android) come with
//! `presentation-L2`.

mod timer;

pub use timer::TimerSource;
pub(crate) use timer::{cadence_of, period_of};

/// Fixed (structure): the path of the clock every output takes in this lot, the timer of
/// fallback: the signals of the displays come with `presentation-L2`.
pub const CLOCK: ClockPath = ClockPath::Timer;

/// The path of the clock of an output.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClockPath {
    /// The display link of Metal.
    DisplayLink,
    /// The waitable object of DXGI.
    Waitable,
    /// The clock of the compositor of Windows.
    CompositorClock,
    /// The wait of presentation of Vulkan.
    PresentWait,
    /// The timing of presentation of Vulkan.
    PresentTiming,
    /// The choreographer of Android.
    Choreographer,
    /// The runtime of a headset.
    XrRuntime,
    /// The timer of fallback, at the cadence of the display read.
    Timer,
}

impl ClockPath {
    /// Fixed (format): every path, in the order of the line `[clock]`.
    pub const ALL: [Self; 8] = [
        Self::DisplayLink,
        Self::Waitable,
        Self::CompositorClock,
        Self::PresentWait,
        Self::PresentTiming,
        Self::Choreographer,
        Self::XrRuntime,
        Self::Timer,
    ];

    /// Whether it reads a signal of the display: every path but the timer of fallback.
    pub const fn reads_display_signal(self) -> bool {
        !matches!(self, Self::Timer)
    }

    /// Its name, as `present.path.list` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::DisplayLink => "display_link",
            Self::Waitable => "waitable",
            Self::CompositorClock => "compositor_clock",
            Self::PresentWait => "present_wait",
            Self::PresentTiming => "present_timing",
            Self::Choreographer => "choreographer",
            Self::XrRuntime => "xr_runtime",
            Self::Timer => "timer",
        }
    }
}
