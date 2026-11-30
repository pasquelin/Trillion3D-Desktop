//! The look of the window, in one place: the colours and the measures of the style of the editor
//! (dark theme). The window is a mid-grey frame on which darker rounded panels rest; the view is
//! lighter than the panels, a place of work rather than a panel. Grey and one blue: colour shows
//! only for the accent (what is chosen, what is lit), the states, and the axes.
//!
//! Measures are in points; [`px`] gives them in pixels at a density.

use crate::canvas::{Pixel, rgb};

/// The frame of the window, the gutter between the panels, the bar of tools.
pub(crate) const CHASSIS: Pixel = rgb(0x2b, 0x2d, 0x30);
/// The surface of a panel.
pub(crate) const PANEL: Pixel = rgb(0x19, 0x1a, 0x1c);
/// A control on a panel: a button, a field, a bar.
pub(crate) const SURFACE: Pixel = rgb(0x20, 0x21, 0x24);
/// A button under the mouse or held, a tool that is on.
pub(crate) const ELEVATED: Pixel = rgb(0x3c, 0x3f, 0x44);
/// Edges and rules.
pub(crate) const BORDER: Pixel = rgb(0x34, 0x36, 0x3a);
/// The background of the view, and its grid.
pub(crate) const VIEWPORT: Pixel = rgb(0x33, 0x36, 0x3b);
pub(crate) const VIEWPORT_LINE: Pixel = rgb(0x49, 0x4d, 0x54);
/// Every fifth line of the grid, a step lighter.
pub(crate) const VIEWPORT_LINE_MAJOR: Pixel = rgb(0x5a, 0x5e, 0x66);

/// Text, and text that names or helps (a label, the status bar, what is at rest).
pub(crate) const TEXT: Pixel = rgb(0xdf, 0xe1, 0xe5);
pub(crate) const MUTED: Pixel = rgb(0x91, 0x95, 0x9b);
/// Text of what cannot be played now: the text at 40 % over a control.
pub(crate) const DISABLED: Pixel = rgb(0x6c, 0x6e, 0x71);

/// The accent: what is chosen in the view, a lit control; text on it.
pub(crate) const ACCENT: Pixel = rgb(0x34, 0x6e, 0xf2);
pub(crate) const ACCENT_CONTENT: Pixel = rgb(0xff, 0xff, 0xff);
/// The row chosen in a list: the accent at 55 % over a panel, never a second opaque blue.
pub(crate) const ACCENT_SOFT: Pixel = rgb(0x28, 0x48, 0x92);

/// States: a refusal, a warning, a success.
pub(crate) const DANGER: Pixel = rgb(0xff, 0x71, 0x5b);
pub(crate) const SUCCESS: Pixel = rgb(0x57, 0xa7, 0x73);

/// The axes x, y and z, where a field or a letter names them.
pub(crate) const AXIS_X: Pixel = rgb(0xe0, 0x31, 0x31);
pub(crate) const AXIS_Y: Pixel = rgb(0x2b, 0x8a, 0x3e);
pub(crate) const AXIS_Z: Pixel = rgb(0x19, 0x71, 0xc2);

/// The height of a control, of a row of a list, of a line of a property, of a button of a bar.
pub(crate) const CONTROL: f64 = 28.0;
/// The gutter of the frame between two panels.
pub(crate) const GUTTER: f64 = 6.0;
/// The line of the title of a panel.
pub(crate) const HEADER: f64 = 40.0;
/// The bar at the top of the window.
pub(crate) const TITLE_BAR: f64 = 40.0;
/// The status bar at the bottom.
pub(crate) const STATUS_BAR: f64 = 24.0;
/// The space inside a panel, and at the sides of a bar.
pub(crate) const INSET: f64 = 8.0;
/// The space at the start of the title of a panel.
pub(crate) const HEADER_START: f64 = 12.0;
/// The space between two controls.
pub(crate) const GAP: f64 = 8.0;
/// The space between the edge of a button and its text.
pub(crate) const BUTTON_PADDING: f64 = 12.0;

/// Rounded corners: a field or a row (small), a button or a block (middle), a panel (large).
pub(crate) const RADIUS_SMALL: f64 = 4.0;
pub(crate) const RADIUS_MIDDLE: f64 = 6.0;
pub(crate) const RADIUS_LARGE: f64 = 10.0;

/// The width of an edge or a rule, in pixels.
pub(crate) const EDGE_PIXELS: i64 = 1;

/// The share of the width of a line of property its name takes, and at most, in points.
pub(crate) const LABEL_SHARE: f64 = 0.3;
pub(crate) const LABEL_MAX: f64 = 200.0;

/// The band of an axis at the start of a field, in points.
pub(crate) const AXIS_BAND: f64 = 2.0;

/// The pixels of `points` points at `scale` pixels to the point, at least one.
pub(crate) fn px(points: f64, scale: f64) -> i64 {
    (points * scale).round().max(1.0) as i64
}
