//! The settings of the presentation, each declared once with its default, its bounds, its sources
//! and when it takes effect (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/026-presentation-surface-de-commande.md` §9; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3).

mod base;
mod final_pass;
mod in_flight;
mod painted;

pub use base::{
    FailurePolicy, InFlightChoice, LayerImagesChoice, MOST_IN_FLIGHT, ModeChoice, OccludedPolicy,
    PresentBaseSettings, PresentOutputSettings,
};
pub use final_pass::{PresentFinalSettings, StretchFilter, ToneCurve};
pub use in_flight::PresentInFlightSettings;
pub use painted::PresentPaintedSettings;

use t3dd_gpu::PresentMode;
use t3dd_settings::{SettingType, SettingValue};
use t3dd_tasks::DedicatedClass;

// The name the device of the GPU gives the most windows, which it reads without seeing the
// module `window` that declares it, beside the name of that declaration.
t3dd_base::named_below! {
    t3dd_platform::settings::WindowBaseSettings::MAX_NAME => t3dd_gpu::WINDOW_MAX,
}

/// The rank of `class` among the choices of `present.thread_class`, as a setting writes it: what
/// an atomic word of the module and of its threads holds.
pub(crate) fn class_rank(class: DedicatedClass) -> u16 {
    match class.to_value() {
        SettingValue::Choice(rank) => rank,
        // Never: a closed choice writes its rank. The rank of the declared default.
        _ => match PresentBaseSettings::default().thread_class.to_value() {
            SettingValue::Choice(rank) => rank,
            _ => u16::MIN,
        },
    }
}

/// The class of rank `rank` (`class_rank`); the declared default for a rank no class has.
pub(crate) fn class_of_rank(rank: u16) -> DedicatedClass {
    DedicatedClass::from_value(&SettingValue::Choice(rank))
        .unwrap_or_else(|_| PresentBaseSettings::default().thread_class)
}

impl InFlightChoice {
    /// The most images in flight it gives: `auto` goes up to the most. What the layer of a surface
    /// is made for, so that a switch of `auto` never makes it again.
    pub fn most_images(self) -> u32 {
        match self {
            Self::One => 1,
            Self::Auto | Self::Two => MOST_IN_FLIGHT,
        }
    }

    /// Its name, as `present.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::One => "one",
            Self::Two => "two",
        }
    }
}

/// Why the images in flight of an output are as many as they are (`present.status`,
/// `present.in_flight_changed`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum InFlightReason {
    /// As `present.images_in_flight` names them.
    Chosen,
    /// `auto`: one, the work of an image holds in a refresh.
    AutoOne,
    /// `auto`: two, images were still in flight at the refresh after theirs.
    AutoTwoLate,
    /// `auto`: two, the known work of an image passes its share of a refresh.
    AutoTwoLong,
    /// Held one under the images of the layer its surface was made with, until it is made again.
    LayerImages,
    /// Held one under the images in flight the rings of the device were reserved for
    /// (`gpu.images_in_flight_capacity`), the one left being the image recorded.
    DeviceCapacity,
}

t3dd_base::define_choice_table!(pub(crate) InFlightReason {
    Chosen,
    AutoOne,
    AutoTwoLate,
    AutoTwoLong,
    LayerImages,
    DeviceCapacity
} read byte);

impl InFlightReason {
    /// The images in flight `auto` gives for this reason of its own.
    fn auto_images(self) -> u32 {
        match self {
            Self::AutoTwoLate | Self::AutoTwoLong => MOST_IN_FLIGHT,
            Self::Chosen | Self::AutoOne | Self::LayerImages | Self::DeviceCapacity => 1,
        }
    }

    /// Its name, as `present.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Chosen => "chosen",
            Self::AutoOne => "auto_one_the_work_holds",
            Self::AutoTwoLate => "auto_two_images_late",
            Self::AutoTwoLong => "auto_two_the_work_is_long",
            Self::LayerImages => "held_under_the_images_of_the_layer",
            Self::DeviceCapacity => "held_under_gpu.images_in_flight_capacity",
        }
    }
}

/// The images in flight an output keeps: `asked` (`present.images_in_flight`), `auto` as its rule
/// last said (`auto`, one of its reasons), held under `layer_cap` (the images of the layer of its
/// surface less one; 0 before a surface) and under `device_cap` (its share of
/// `gpu.images_in_flight_capacity` less one; 0 before a device is read), and why.
/// At least one: an output with none in flight would never present.
pub fn images_in_flight(
    asked: InFlightChoice,
    auto: InFlightReason,
    layer_cap: u32,
    device_cap: u32,
) -> (u32, InFlightReason) {
    let (mut images, mut reason) = if asked == InFlightChoice::Auto {
        (auto.auto_images(), auto)
    } else {
        (asked.most_images(), InFlightReason::Chosen)
    };
    for (cap, held) in [
        (layer_cap, InFlightReason::LayerImages),
        (device_cap, InFlightReason::DeviceCapacity),
    ] {
        if cap != 0 && cap < images {
            images = cap;
            reason = held;
        }
    }
    (images.max(1), reason)
}

impl ModeChoice {
    /// Its name, as `present.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::FifoPaced => "fifo_paced",
            Self::Mailbox => "mailbox",
            Self::Fifo => "fifo",
            Self::Immediate => "immediate",
        }
    }

    /// What an output does when its surface serves `mode`.
    pub fn serving(mode: PresentMode) -> Self {
        match mode {
            PresentMode::Fifo | PresentMode::FifoLatestReady => Self::Fifo,
            PresentMode::Mailbox => Self::Mailbox,
            PresentMode::Immediate => Self::Immediate,
        }
    }

    /// The mode in service for this choice on a surface that announces `announced`, `signal`
    /// saying whether a signal of the display is read (§3.13): what the output does, the mode of
    /// the surface, and why. Never `immediate` unless chosen; a mode chosen that the surface does
    /// not carry falls back to the plain synchronisation, said.
    pub fn resolve(self, announced: &[PresentMode], signal: bool) -> ResolvedMode {
        let carries = |mode| announced.contains(&mode);
        let fifo = |reason| ResolvedMode {
            mode: Self::Fifo,
            surface: PresentMode::Fifo,
            reason,
        };
        let taken = |mode, surface, reason| ResolvedMode {
            mode,
            surface,
            reason,
        };
        match self {
            Self::Auto if signal => taken(
                Self::FifoPaced,
                PresentMode::Fifo,
                ModeReason::DisplaySignal,
            ),
            Self::Auto if carries(PresentMode::Mailbox) => taken(
                Self::Mailbox,
                PresentMode::Mailbox,
                ModeReason::NoDisplaySignal,
            ),
            Self::Auto => fifo(ModeReason::NoSignalNorMailbox),
            Self::FifoPaced if signal => {
                taken(Self::FifoPaced, PresentMode::Fifo, ModeReason::Chosen)
            }
            Self::FifoPaced => fifo(ModeReason::NoDisplaySignal),
            Self::Mailbox if carries(PresentMode::Mailbox) => {
                taken(Self::Mailbox, PresentMode::Mailbox, ModeReason::Chosen)
            }
            Self::Immediate if carries(PresentMode::Immediate) => {
                taken(Self::Immediate, PresentMode::Immediate, ModeReason::Chosen)
            }
            Self::Mailbox | Self::Immediate => fifo(ModeReason::NotCarried),
            Self::Fifo => fifo(ModeReason::Chosen),
        }
    }
}

/// Why the mode in service is the one it is (`present.status`, `present.mode_changed`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum ModeReason {
    /// As `present.mode` names it.
    Chosen,
    /// `auto`: a signal of the display is read.
    DisplaySignal,
    /// No signal of the display is read: `auto` takes the mailbox, the visible fallback; a
    /// paced synchronisation chosen takes the plain one.
    NoDisplaySignal,
    /// `auto`: neither a signal of the display nor the mailbox.
    NoSignalNorMailbox,
    /// The mode chosen is not carried by the surface: the plain synchronisation.
    NotCarried,
}

t3dd_base::define_choice_table!(pub(crate) ModeReason {
    Chosen,
    DisplaySignal,
    NoDisplaySignal,
    NoSignalNorMailbox,
    NotCarried
} read byte);

impl ModeReason {
    /// Its name, as `present.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Chosen => "chosen",
            Self::DisplaySignal => "display_signal",
            Self::NoDisplaySignal => "no_display_signal",
            Self::NoSignalNorMailbox => "no_display_signal_nor_mailbox",
            Self::NotCarried => "not_carried_by_the_surface",
        }
    }
}

/// A mode resolved for a surface.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ResolvedMode {
    /// What the output does: never `auto`.
    pub mode: ModeChoice,
    /// The mode of the surface.
    pub surface: PresentMode,
    /// Why.
    pub reason: ModeReason,
}

/// Fixed (format): the images the choice `two` names.
const TWO: u32 = 2;

/// Fixed (format): the images the choice `three` names.
const THREE: u32 = 3;

impl LayerImagesChoice {
    /// The images of the layer for `in_flight` images in flight.
    pub fn images(self, in_flight: u32) -> u32 {
        match self {
            Self::Auto => in_flight.saturating_add(1),
            Self::Two => TWO,
            Self::Three => THREE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `auto` takes, in order, the paced synchronisation on a signal of the display, the mailbox,
    /// the plain synchronisation; a mode chosen is taken when the surface carries it, the plain
    /// synchronisation otherwise, said; `immediate` never unless chosen. Faults seen failing:
    /// `auto` that takes `immediate` when the surface carries no mailbox; a mode chosen taken
    /// without a look at what the surface carries.
    #[test]
    fn the_mode_follows_the_choice_and_what_the_surface_carries() {
        let every = PresentMode::ALL;
        let metal = [PresentMode::Fifo, PresentMode::Immediate];
        let resolved = |choice: ModeChoice, announced: &[PresentMode], signal| {
            let mode = choice.resolve(announced, signal);
            (mode.mode, mode.surface, mode.reason)
        };
        assert_eq!(
            resolved(ModeChoice::Auto, &every, true),
            (
                ModeChoice::FifoPaced,
                PresentMode::Fifo,
                ModeReason::DisplaySignal
            )
        );
        assert_eq!(
            resolved(ModeChoice::Auto, &every, false),
            (
                ModeChoice::Mailbox,
                PresentMode::Mailbox,
                ModeReason::NoDisplaySignal
            )
        );
        assert_eq!(
            resolved(ModeChoice::Auto, &metal, false),
            (
                ModeChoice::Fifo,
                PresentMode::Fifo,
                ModeReason::NoSignalNorMailbox
            )
        );
        assert_eq!(
            resolved(ModeChoice::Mailbox, &metal, false),
            (ModeChoice::Fifo, PresentMode::Fifo, ModeReason::NotCarried)
        );
        assert_eq!(
            resolved(ModeChoice::Immediate, &metal, false),
            (
                ModeChoice::Immediate,
                PresentMode::Immediate,
                ModeReason::Chosen
            )
        );
        assert_eq!(
            resolved(ModeChoice::FifoPaced, &every, false),
            (
                ModeChoice::Fifo,
                PresentMode::Fifo,
                ModeReason::NoDisplaySignal
            )
        );
    }

    /// The images in flight follow the choice, held under the images of the layer and under the
    /// capacity of the device, each said; never none. Fault seen failing: the capacity of the
    /// device not read (two in flight kept on a device reserved for two, none left to record).
    #[test]
    fn the_images_in_flight_are_held_under_the_device_and_the_layer() {
        assert_eq!(
            images_in_flight(InFlightChoice::Two, InFlightReason::AutoOne, 0, 0),
            (2, InFlightReason::Chosen)
        );
        assert_eq!(
            images_in_flight(InFlightChoice::Auto, InFlightReason::AutoOne, 0, 0),
            (1, InFlightReason::AutoOne)
        );
        assert_eq!(
            images_in_flight(InFlightChoice::Auto, InFlightReason::AutoTwoLate, 2, 2),
            (2, InFlightReason::AutoTwoLate)
        );
        assert_eq!(
            images_in_flight(InFlightChoice::Two, InFlightReason::AutoOne, 1, 0),
            (1, InFlightReason::LayerImages)
        );
        assert_eq!(
            images_in_flight(InFlightChoice::Two, InFlightReason::AutoOne, 2, 1),
            (1, InFlightReason::DeviceCapacity)
        );
        assert_eq!(
            images_in_flight(InFlightChoice::Two, InFlightReason::AutoOne, 0, 2),
            (2, InFlightReason::Chosen)
        );
    }
}
