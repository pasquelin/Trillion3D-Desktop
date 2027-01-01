//! The window of a panel taken out of the main one: the frame every window shares, its head alone, the
//! panel in the room under it.

use t3dd_controls::canvas::Canvas;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{FrameSpec, Look, WindowFrame, WindowPlaces};

use crate::labels::Language;
use crate::session::PanelId;
use crate::ui::Rect;

/// What the frame of the window of `panel` shows in `language`: its title.
fn spec(panel: PanelId, language: Language) -> FrameSpec<'static> {
    FrameSpec {
        title: crate::command::panel_title(panel).text(language),
        ..FrameSpec::default()
    }
}

/// Where the parts of the window of `panel` lie in `room`.
pub(crate) fn places(
    setup: (&Text, &Look),
    room: Rect,
    (panel, language): (PanelId, Language),
) -> WindowPlaces {
    WindowFrame::WINDOW.places(setup, room, &spec(panel, language))
}

/// Draws the frame of the window of `panel` in `room`: the room left to the panel.
pub(super) fn draw(
    canvas: &mut Canvas,
    setup: (&Text, &Look),
    room: Rect,
    (panel, language): (PanelId, Language),
) -> Rect {
    let places = places(setup, room, (panel, language));
    let spec = spec(panel, language);
    WindowFrame::WINDOW.draw(canvas, setup, room, (&places, &spec));
    places.content
}

/// The least size of the window of `panel`, in points, at the zoom of the interface `zoom`: its
/// chart's, or what its frame needs, its title whole.
pub(crate) fn least(
    setup: (&Text, &Look),
    zoom: f64,
    (panel, language): (PanelId, Language),
) -> (f64, f64) {
    let needed = WindowFrame::WINDOW.least(setup, &spec(panel, language), (0, 0));
    let chart = crate::theme::chart().panel_window_least;
    crate::editor_windows::no_smaller(chart, needed, (zoom, setup.1))
}
