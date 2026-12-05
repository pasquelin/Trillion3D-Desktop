//! What the tests of the editor share, written once: the look and the text of the controls as the
//! editor makes them, and a click. The controls' own kit is theirs alone (`t3dd_controls`, its
//! tests): this one makes what the editor makes, with what it reads of the system.

use std::path::Path;

use t3dd_controls::settings::{LookValues, TextValues};
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{Event, Look, Mods, SystemLook};

/// What the editor reads of macOS for the tests, which make no window: the system puts the buttons
/// of a window in its head, the height of its bar not read (none).
pub(crate) const SYSTEM: SystemLook = SystemLook {
    buttons: true,
    title_bar: 0.0,
};

/// The look of the chart at `scale`: the default values, with what the editor reads of the system.
pub(crate) fn look(scale: f64) -> Look {
    Look::chart(&LookValues::default(), &SYSTEM, scale)
}

/// The text of the font the editor reads by default, made with the default values, not yet made
/// ready for a density; the font of dots where it is missing.
pub(crate) fn loaded() -> Text {
    Text::load(
        Some(Path::new(crate::args::DEFAULT_FONT)),
        &TextValues::default(),
    )
}

/// The text of the font the editor reads by default, made ready for `scale`.
pub(crate) fn text(scale: f64) -> Text {
    let mut text = loaded();
    text.prepare(scale);
    text
}

/// Whether the font the editor reads by default can be read (else the font of dots draws, and a
/// test of what the fonts lay out has nothing to see).
pub(crate) fn smooth() -> bool {
    Text::try_load(
        Some(Path::new(crate::args::DEFAULT_FONT)),
        &TextValues::default(),
    )
    .is_ok()
}

/// A press and a release at `point`.
pub(crate) fn click(point: (f32, f32)) -> [Event<'static>; 2] {
    [Event::Down(point, Mods::NONE), Event::Up(point, Mods::NONE)]
}
