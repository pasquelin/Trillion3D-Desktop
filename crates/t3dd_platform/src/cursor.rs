//! The cursor over a window (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/023-presentation-la-latence-mesuree-marqueurs-er.md` §3.18): always the system's, never one
//! the engine draws, so it has no image of delay. Visible, hidden, confined to the window, or
//! locked in place; what each asks of the system, chosen here once for every realisation.
//!
//! **Locked where the system only confines** (Windows): the cursor is confined and hidden, and
//! the realisation puts it back at the centre of the window after each move of the pointer. The
//! motion the game reads is the raw motion of the device (`PlatformEvent::Motion`), never the
//! position of the pointer: putting the pointer back writes no motion, so the view never jumps.

/// How the cursor behaves over a window.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CursorMode {
    /// Shown, free.
    #[default]
    Visible,
    /// Hidden over the window, free.
    Hidden,
    /// Shown, kept inside the window.
    Confined,
    /// Hidden and held in place: only the raw motion of the device moves the view.
    Locked,
}

t3dd_base::define_choice_table!(pub(crate) CursorMode {
    Visible,
    Hidden,
    Confined,
    Locked
} read byte);

impl CursorMode {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Visible => "visible",
            Self::Hidden => "hidden",
            Self::Confined => "confined",
            Self::Locked => "locked",
        }
    }

    /// The mode of its name.
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|mode| mode.name() == name)
    }
}

/// The shape of the cursor over a window, drawn by the system: the shapes every desktop system
/// has.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CursorIcon {
    /// The arrow.
    #[default]
    Default,
    /// A hand that points: something to click.
    Pointer,
    /// A bar: text to select.
    Text,
    /// A cross: a precise place.
    Crosshair,
    /// Four arrows: something to move.
    Move,
    /// An open hand: something to grab.
    Grab,
    /// A closed hand: something grabbed.
    Grabbing,
    /// The system is busy.
    Wait,
    /// The system works, the window still answers.
    Progress,
    /// The action is refused here.
    NotAllowed,
    /// Help is available.
    Help,
    /// A resize left and right.
    EwResize,
    /// A resize up and down.
    NsResize,
    /// A resize along the diagonal from the top right.
    NeswResize,
    /// A resize along the diagonal from the top left.
    NwseResize,
    /// The edge between two columns, moved left and right.
    ColResize,
    /// The edge between two rows, moved up and down.
    RowResize,
}

t3dd_base::define_choice_table!(pub(crate) CursorIcon {
    Default,
    Pointer,
    Text,
    Crosshair,
    Move,
    Grab,
    Grabbing,
    Wait,
    Progress,
    NotAllowed,
    Help,
    EwResize,
    NsResize,
    NeswResize,
    NwseResize,
    ColResize,
    RowResize
} read byte);

impl CursorIcon {
    /// Fixed (format): its name in a command, as the style sheets of the web name it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Pointer => "pointer",
            Self::Text => "text",
            Self::Crosshair => "crosshair",
            Self::Move => "move",
            Self::Grab => "grab",
            Self::Grabbing => "grabbing",
            Self::Wait => "wait",
            Self::Progress => "progress",
            Self::NotAllowed => "not-allowed",
            Self::Help => "help",
            Self::EwResize => "ew-resize",
            Self::NsResize => "ns-resize",
            Self::NeswResize => "nesw-resize",
            Self::NwseResize => "nwse-resize",
            Self::ColResize => "col-resize",
            Self::RowResize => "row-resize",
        }
    }

    /// The shape of its name.
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|icon| icon.name() == name)
    }
}

/// How the cursor is held by the system.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CursorGrab {
    /// Not held.
    Free,
    /// Kept inside the window.
    Confined,
    /// Held in place by the system.
    Locked,
}

/// What a mode asks of the system: how it holds the cursor, whether it shows it, and whether the
/// realisation puts it back at the centre after each move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CursorPlan {
    /// How the system holds it.
    pub grab: CursorGrab,
    /// Whether it is shown.
    pub visible: bool,
    /// Whether the realisation puts it back at the centre of the window after each move.
    pub recenter: bool,
}

/// What `mode` asks of a system that holds a cursor in place (`locks`) or only confines it.
pub fn cursor_plan(mode: CursorMode, locks: bool) -> CursorPlan {
    match mode {
        CursorMode::Visible => CursorPlan {
            grab: CursorGrab::Free,
            visible: true,
            recenter: false,
        },
        CursorMode::Hidden => CursorPlan {
            grab: CursorGrab::Free,
            visible: false,
            recenter: false,
        },
        CursorMode::Confined => CursorPlan {
            grab: CursorGrab::Confined,
            visible: true,
            recenter: false,
        },
        CursorMode::Locked if locks => CursorPlan {
            grab: CursorGrab::Locked,
            visible: false,
            recenter: false,
        },
        CursorMode::Locked => CursorPlan {
            grab: CursorGrab::Confined,
            visible: false,
            recenter: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{CursorGrab, CursorIcon, CursorMode, cursor_plan};

    #[test]
    fn every_shape_of_the_cursor_reads_back_by_its_name_and_its_number() {
        for icon in CursorIcon::ALL {
            assert_eq!(CursorIcon::of_name(icon.name()), Some(icon));
            assert_eq!(CursorIcon::from_rank(icon.rank()), Some(icon));
        }
        assert_eq!(CursorIcon::of_name("pointing"), None);
    }

    /// A lock the system cannot hold is confined, hidden and put back at the centre; the motion
    /// the game reads is the raw motion of the device, which the putting back never writes (the
    /// realisation hands no position of the pointer to the shared code).
    #[test]
    fn cursor_recenter_never_jumps() {
        let held = cursor_plan(CursorMode::Locked, true);
        assert_eq!(held.grab, CursorGrab::Locked);
        assert!(!held.recenter && !held.visible);
        let confined = cursor_plan(CursorMode::Locked, false);
        assert_eq!(confined.grab, CursorGrab::Confined);
        assert!(confined.recenter && !confined.visible);
        for mode in CursorMode::ALL {
            assert_eq!(CursorMode::of_name(mode.name()), Some(mode));
            assert_eq!(CursorMode::from_rank(mode.rank()), Some(mode));
            if mode != CursorMode::Locked {
                assert!(!cursor_plan(mode, false).recenter);
            }
        }
    }
}
