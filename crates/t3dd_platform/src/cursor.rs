//! The cursor over a window (`docs/design/presentation.md` §3.18): always the system's, never one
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

impl CursorMode {
    /// Every mode, in the order of their names.
    pub const ALL: &[Self] = &[Self::Visible, Self::Hidden, Self::Confined, Self::Locked];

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

    /// Fixed (format): its number in the table of the windows.
    pub(crate) const fn number(self) -> u8 {
        self as u8
    }

    /// The mode of its number.
    pub(crate) fn of_number(number: u8) -> Self {
        Self::ALL
            .get(usize::from(number))
            .copied()
            .unwrap_or_default()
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
    use super::{CursorGrab, CursorMode, cursor_plan};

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
            assert_eq!(CursorMode::of_name(mode.name()), Some(*mode));
            assert_eq!(CursorMode::of_number(mode.number()), *mode);
            if *mode != CursorMode::Locked {
                assert!(!cursor_plan(*mode, false).recenter);
            }
        }
    }
}
