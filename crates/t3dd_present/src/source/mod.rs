//! The sources of the rhythm of an output (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/016-presentation-modules-au-choix-ou-socle-dec-10.md` §3.5, line `[clock]`;
//! §3.12): the path of the clock each output takes. The signal of the display through its link
//! (`display_link`), where the system has one, Apple; the timer of fallback everywhere else, and where
//! the link is refused or its signal lost. The other signals (the object of latency of DXGI, the wait
//! of presentation of Vulkan, the choreographer of Android) come with the surfaces of their systems,
//! which no realization makes yet (`presentation-L2`).

mod display_link;
mod timer;

pub(crate) use display_link::{LinkSettings, Missing, SignalWatch, WindowLink};
pub use timer::TimerSource;
pub(crate) use timer::{cadence_of, period_of};

/// Why an output takes the path of its clock.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum ClockState {
    /// No surface yet, or a system whose signal is not read: the timer.
    NoSignalPath,
    /// The signal of its display is read.
    Signal,
    /// The link of its surface was refused: the timer.
    LinkRefused,
    /// The updates no longer came: the timer, until the next one.
    SignalLost,
}

t3dd_base::define_choice_table!(pub(crate) ClockState {
    NoSignalPath,
    Signal,
    LinkRefused,
    SignalLost
} read byte);

impl ClockState {
    /// The path of the clock.
    pub(crate) const fn path(self) -> ClockPath {
        match self {
            Self::Signal => ClockPath::DisplayLink,
            Self::NoSignalPath | Self::LinkRefused | Self::SignalLost => ClockPath::Timer,
        }
    }

    /// Its name, as `present.status` says it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::NoSignalPath => "no_signal_path",
            Self::Signal => "display_signal",
            Self::LinkRefused => "link_refused",
            Self::SignalLost => "signal_lost",
        }
    }
}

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
    /// Fixed (structure): the path an output takes first on the system built for; the timer of
    /// fallback after it.
    pub const OF_THE_TARGET: Self = if cfg!(target_vendor = "apple") {
        Self::DisplayLink
    } else {
        Self::Timer
    };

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
