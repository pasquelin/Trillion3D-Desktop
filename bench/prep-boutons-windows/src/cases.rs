//! What the bench compares: the forms of the window, the paces of present and the sizes.

use crate::settings::Settings;
use t3dd_window_frame_probe::{Buttons, Request, Surface};

/// One form of the window.
#[derive(Debug, Clone, Copy)]
pub struct Form {
    /// Its name in the settings and in the result.
    pub name: &'static str,
    /// How its image reaches the window.
    pub surface: Surface,
    /// Who draws its caption buttons.
    pub buttons: Buttons,
}

/// The form every other is compared with.
pub const REFERENCE: &str = "frameless";
/// The form with the caption buttons of Windows.
pub const SYSTEM_BUTTONS: &str = "system-buttons";

/// Fixed (structure): every form. `opaque-visual` is a witness: a visual of DirectComposition with no transparency
/// and no frame extended, it tells which of the two costs what `system-buttons` costs.
pub const FORMS: [Form; 4] = [
    Form {
        name: REFERENCE,
        surface: Surface::Window,
        buttons: Buttons::Absent,
    },
    Form {
        name: SYSTEM_BUTTONS,
        surface: Surface::TransparentVisual,
        buttons: Buttons::System,
    },
    Form {
        name: "drawn-buttons",
        surface: Surface::Window,
        buttons: Buttons::Drawn,
    },
    Form {
        name: "opaque-visual",
        surface: Surface::OpaqueVisual,
        buttons: Buttons::Absent,
    },
];

/// The pace that waits for the refresh of the screen.
pub const REFRESH_PACE: &str = "refresh";
/// The pace that does not wait.
pub const TEARING_PACE: &str = "tearing";
/// Fixed (structure): every pace.
pub const PACES: [&str; 2] = [REFRESH_PACE, TEARING_PACE];

/// The size of the settings: a window among others.
pub const WINDOW_SIZE: &str = "window";
/// The size of the screen: a window that covers it.
pub const SCREEN_SIZE: &str = "screen";
/// Fixed (structure): every size.
pub const SIZES: [&str; 2] = [WINDOW_SIZE, SCREEN_SIZE];

/// One case: a form, a pace, a size.
#[derive(Debug, Clone, Copy)]
pub struct Case {
    /// The form.
    pub form: Form,
    /// The pace, one of [`PACES`].
    pub pace: &'static str,
    /// The size, one of [`SIZES`].
    pub size: &'static str,
}

impl Case {
    /// What the boundary crate is asked for this case; `picture` for the pixels at the end.
    pub fn request(&self, s: &Settings, picture: bool) -> Request {
        Request {
            surface: self.form.surface,
            buttons: self.form.buttons,
            size: (self.size == WINDOW_SIZE).then_some((s.width, s.height)),
            place: (s.place, s.place),
            buffers: s.buffers,
            frame_latency: s.frame_latency,
            tearing: self.pace == TEARING_PACE,
            discard: s.discard,
            warmup: s.warmup,
            images: s.images,
            looked_for: s.looked_for,
            header_height: s.header_height,
            button_width: s.button_width,
            wait_limit_ms: s.wait_limit_ms,
            picture,
        }
    }
}

/// The cases of `s`: the forms side by side for each size and pace.
pub fn cases(s: &Settings) -> Vec<Case> {
    let mut all = Vec::new();
    for size in &s.sizes {
        for pace in &s.paces {
            let kept = FORMS.iter().filter(|form| s.forms.contains(&form.name));
            all.extend(kept.map(|form| Case {
                form: *form,
                pace,
                size,
            }));
        }
    }
    all
}
