//! The controls of the window: fields, lists, switches, buttons, a bar of scrolling, a tooltip,
//! the head of a section. Each control is a few pure functions: it is given its rectangle, its
//! state (a small structure the caller keeps), its look ([`Look`], colors and measures the caller
//! fills from its settings: the defaults of the chart are [`Look::chart`]) and a simple event
//! ([`Event`]); it draws on the canvas with the smoothed text and the icons, and gives back what
//! the user meant ([`Intent`]). A control knows neither the window, nor the loop of the
//! application, nor the registry of commands.
//!
//! Drawing a control already seen allocates nothing; the text a field edits lives in storage
//! reserved when its state is made.
//!
//! No ring of focus (the chart forbids it): a field being edited shows its caret and its
//! selection.

mod button;
mod edit;
mod field;
mod number;
mod paint;
mod scroll;
mod section;
mod select;
mod slider;
mod tick;
mod tooltip;

pub(crate) use button::{Button, ButtonKind, ButtonState, ToolButton, ToolHost};
pub(crate) use field::{FieldKind, TextField};
pub(crate) use number::{NumberField, NumberSpec, Shown};
pub(crate) use scroll::ScrollBar;
pub(crate) use section::{SectionHead, SectionSpec};
pub(crate) use select::Select;
pub(crate) use slider::{Slider, SliderSpec};
pub(crate) use tick::{Checkbox, Tick, Toggle};
pub(crate) use tooltip::{Placement, Tip, Tooltip};

use crate::canvas::{Pixel, rgb};
use crate::text::Style;
use crate::theme;

/// A rectangle of the canvas, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rect {
    /// Its left.
    pub(crate) x: i64,
    /// Its top.
    pub(crate) y: i64,
    /// Its width.
    pub(crate) w: i64,
    /// Its height.
    pub(crate) h: i64,
}

impl Rect {
    /// The rectangle of corner `x`, `y` and of size `w` by `h`.
    pub(crate) const fn new(x: i64, y: i64, w: i64, h: i64) -> Self {
        Self { x, y, w, h }
    }

    /// Whether the point `x`, `y` (in pixels) is inside.
    pub(crate) fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x as f32
            && x < (self.x + self.w) as f32
            && y >= self.y as f32
            && y < (self.y + self.h) as f32
    }

    /// Its right edge.
    pub(crate) const fn right(&self) -> i64 {
        self.x + self.w
    }

    /// Its bottom edge.
    pub(crate) const fn bottom(&self) -> i64 {
        self.y + self.h
    }
}

/// The keys of modification held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mods {
    /// Shift: steps ten times larger, a selection that grows.
    pub(crate) shift: bool,
    /// Command on a Mac, Control elsewhere: the shortcuts of a field.
    pub(crate) command: bool,
    /// Option on a Mac, Alt elsewhere.
    pub(crate) alt: bool,
}

/// A key pressed, as a control reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    /// Validates.
    Enter,
    /// Cancels, closes.
    Escape,
    /// Moves the focus away.
    Tab,
    /// Removes before the caret.
    Backspace,
    /// Removes after the caret.
    Delete,
    /// Left.
    Left,
    /// Right.
    Right,
    /// Up: one step more.
    Up,
    /// Down: one step less.
    Down,
    /// The start.
    Home,
    /// The end.
    End,
    /// A space: presses a button, a switch.
    Space,
    /// A letter with Command: select all (`a`), copy (`c`), cut (`x`). Pasting is text given.
    Letter(char),
}

/// An event, in pixels of the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Event<'a> {
    /// The main button of the pointer went down at a point.
    Down((f32, f32), Mods),
    /// The pointer moved to a point.
    Move((f32, f32), Mods),
    /// The main button of the pointer went up at a point.
    Up((f32, f32), Mods),
    /// The wheel turned, in pixels down.
    Wheel((f32, f32), f32),
    /// A key went down (to the control that has the focus).
    Key(Key, Mods),
    /// Text was typed or pasted (to the control that has the focus).
    Text(&'a str),
    /// The control lost the focus to something else.
    FocusLost,
    /// Time passes: the milliseconds since an origin of the caller (for the delay of a tooltip).
    Tick(u64),
}

/// What the user meant, for the caller to act on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Intent {
    /// Nothing to do (the state may have changed: a hover, a caret).
    None,
    /// A value changed, as typed, stepped or dragged: the caller shows it; the step of undo stays
    /// open until [`Intent::Committed`] or [`Intent::Cancelled`].
    Changed(f64),
    /// The value is final: one step of undo.
    Committed(f64),
    /// The edit was undone: the value before it, to put back.
    Cancelled(f64),
    /// The text of a field changed (read it from its state).
    Edited,
    /// The text of a field is final.
    Submitted,
    /// The edit of a text was undone, its text put back.
    Reverted,
    /// The selection of a field was copied: put the clip of the field on the clipboard.
    Copy,
    /// The selection of a field was cut: put the clip of the field on the clipboard; the text
    /// changed.
    Cut,
    /// A list opened, or a section unfolded.
    Opened,
    /// A list closed, or a section folded.
    Closed,
    /// A choice of a list, by its index.
    Chosen(usize),
    /// A switch or a box turned on or off.
    Toggled(bool),
    /// A button was pressed.
    Pressed,
    /// The place of a view that scrolls, in pixels from its top.
    Scrolled(f64),
}

/// What the pointer should look like over a control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cursor {
    /// The arrow.
    Default,
    /// The hand of what can be pressed.
    Pointer,
    /// The bar of text.
    Text,
    /// The double arrow of a value that drags left and right.
    ResizeHorizontal,
    /// Not allowed.
    NotAllowed,
}

/// The look of the controls: colors and measures, in pixels at one density. The caller fills it
/// from its settings; [`Look::chart`] gives the values of the chart of the interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    /// The pixels to the point it is made for.
    pub(crate) scale: f64,
    /// The surface the controls sit on.
    pub(crate) panel: Pixel,
    /// A control: a field, a button at rest, a menu, a tooltip.
    pub(crate) surface: Pixel,
    /// A button under the pointer or held, a tool on.
    pub(crate) elevated: Pixel,
    /// Edges.
    pub(crate) border: Pixel,
    /// Text.
    pub(crate) text: Pixel,
    /// Text that names or helps, a glyph at rest.
    pub(crate) muted: Pixel,
    /// The accent.
    pub(crate) accent: Pixel,
    /// Text on the accent.
    pub(crate) accent_content: Pixel,
    /// The accent under the pointer.
    pub(crate) accent_hover: Pixel,
    /// A selection of text, a chosen row.
    pub(crate) accent_soft: Pixel,
    /// The shadow of what floats (a menu, a tooltip), its alpha its opacity.
    pub(crate) shadow: Pixel,
    /// The opacity of a control that cannot be played, out of 255.
    pub(crate) disabled_opacity: u8,
    /// The height of a control.
    pub(crate) control: i64,
    /// The height of a button in a row of a list.
    pub(crate) control_inline: i64,
    /// The side of a box to check.
    pub(crate) tick: i64,
    /// The width and the height of a switch.
    pub(crate) toggle: (i64, i64),
    /// The small radius: a field, a box, a row.
    pub(crate) radius_small: i64,
    /// The middle radius: a button, a line of a menu, a tooltip.
    pub(crate) radius_middle: i64,
    /// The large radius: a menu.
    pub(crate) radius_large: i64,
    /// An edge.
    pub(crate) edge: i64,
    /// The space between the edge of a field and its text.
    pub(crate) field_padding: i64,
    /// The space between the edge of a button and its text.
    pub(crate) button_padding: i64,
    /// The space between two things in a row.
    pub(crate) gap: i64,
    /// The space inside a menu around its lines, and between them.
    pub(crate) menu_padding: i64,
    /// The space between two lines of a menu.
    pub(crate) menu_gap: i64,
    /// The smallest width of a menu.
    pub(crate) menu_min_width: i64,
    /// A glyph of a bar of tools.
    pub(crate) glyph_bar: i64,
    /// A glyph of a row, a header, a menu, a chevron of a section.
    pub(crate) glyph_row: i64,
    /// A small glyph: the chevron of a list, a tick of a menu.
    pub(crate) glyph_small: i64,
    /// The band of an axis at the start of a field.
    pub(crate) axis_band: i64,
    /// The height of the rail of a slider.
    pub(crate) slider_rail: i64,
    /// The diameter of the thumb of a slider.
    pub(crate) slider_thumb: i64,
    /// The steps a key moves a slider without a step across its whole length.
    pub(crate) slider_keyboard_steps: f64,
    /// The width of the thumb of a bar of scrolling, and its smallest length.
    pub(crate) scroll_thumb: (i64, i64),
    /// The space between a bar of scrolling and the edge of its view.
    pub(crate) scroll_inset: i64,
    /// The opacity of the thumb of a bar of scrolling at rest, out of 255 (full under the pointer).
    pub(crate) scroll_rest_opacity: u8,
    /// The pixels the pointer moves before a press on a number becomes a drag.
    pub(crate) drag_threshold: f32,
    /// How much Shift multiplies a step.
    pub(crate) shift_factor: f64,
    /// The decimal separator shown (a comma in French); a field reads both.
    pub(crate) decimal: char,
    /// The delay before a tooltip opens, in milliseconds.
    pub(crate) tooltip_delay: u64,
    /// The space between a tooltip and what it explains.
    pub(crate) tooltip_offset: i64,
    /// The space inside a tooltip, across and down.
    pub(crate) tooltip_padding: (i64, i64),
    /// The widest a tooltip grows, in widths of a digit of its text (42 characters).
    pub(crate) tooltip_chars: i64,
    /// The blur and the drop of the shadow of what floats.
    pub(crate) float_shadow: (i64, i64),
    /// The style of the text of a field.
    pub(crate) field_style: Style,
    /// The style of the value of a number.
    pub(crate) value_style: Style,
    /// The style of a button.
    pub(crate) button_style: Style,
    /// The style of a line of a menu, a tooltip.
    pub(crate) menu_style: Style,
    /// The style of the title of a section.
    pub(crate) section_style: Style,
}

/// Default (setting): the shadow of what floats, black at 55 % (the chart's `0 8px 24px`).
const FLOAT_SHADOW: Pixel = [0, 0, 0, 140];
/// Default (setting): the accent under the pointer, as the chart gives it.
const ACCENT_HOVER: Pixel = rgb(0x2a, 0x58, 0xc2);
/// Default (setting): the opacity of what cannot be played, 40 %.
const DISABLED_OPACITY: u8 = 102;

impl Look {
    /// The values of the chart (comfortable density, dark theme) at `scale` pixels to the point.
    pub(crate) fn chart(scale: f64) -> Self {
        let px = |points: f64| theme::px(points, scale);
        Self {
            scale,
            panel: theme::PANEL,
            surface: theme::SURFACE,
            elevated: theme::ELEVATED,
            border: theme::BORDER,
            text: theme::TEXT,
            muted: theme::MUTED,
            accent: theme::ACCENT,
            accent_content: theme::ACCENT_CONTENT,
            accent_hover: ACCENT_HOVER,
            accent_soft: theme::ACCENT_SOFT,
            shadow: FLOAT_SHADOW,
            disabled_opacity: DISABLED_OPACITY,
            control: px(theme::CONTROL),
            control_inline: px(20.0),
            tick: px(16.0),
            toggle: (px(26.0), px(16.0)),
            radius_small: px(theme::RADIUS_SMALL),
            radius_middle: px(theme::RADIUS_MIDDLE),
            radius_large: px(theme::RADIUS_LARGE),
            edge: theme::EDGE_PIXELS.max(px(1.0)),
            field_padding: px(8.0),
            button_padding: px(theme::BUTTON_PADDING),
            gap: px(theme::GAP),
            menu_padding: px(4.0),
            menu_gap: px(2.0),
            menu_min_width: px(176.0),
            glyph_bar: px(16.0),
            glyph_row: px(14.0),
            glyph_small: px(12.0),
            axis_band: px(theme::AXIS_BAND),
            slider_rail: px(4.0),
            slider_thumb: px(14.0),
            slider_keyboard_steps: 100.0,
            scroll_thumb: (px(6.0), px(24.0)),
            scroll_inset: px(2.0),
            scroll_rest_opacity: 128,
            drag_threshold: (4.0 * scale) as f32,
            shift_factor: 10.0,
            decimal: ',',
            tooltip_delay: 1000,
            tooltip_offset: px(8.0),
            tooltip_padding: (px(8.0), px(4.0)),
            tooltip_chars: 42,
            float_shadow: (px(24.0), px(8.0)),
            field_style: Style::Row,
            value_style: Style::Value,
            button_style: Style::Button,
            menu_style: Style::Label,
            section_style: Style::Section,
        }
    }

    /// `color` as a control that cannot be played shows it: faded over the panel.
    pub(crate) fn faded(&self, color: Pixel, disabled: bool) -> Pixel {
        if disabled {
            crate::canvas::mix(self.panel, color, self.disabled_opacity)
        } else {
            color
        }
    }

    /// A position of the pointer, in points from a position in pixels: for rates set in points.
    fn points(&self, pixels: f32) -> f64 {
        f64::from(pixels) / self.scale.max(f64::MIN_POSITIVE)
    }
}

/// A small text written on the stack, for a number shown or read: no allocation.
#[derive(Clone, Copy)]
pub(crate) struct Small {
    /// Its bytes.
    bytes: [u8; SMALL_BYTES],
    /// The bytes used.
    len: usize,
}

/// Fixed (format): the bytes of a [`Small`]: a number of any size, with its sign and decimals.
const SMALL_BYTES: usize = 64;

impl Small {
    /// An empty text.
    pub(crate) const fn new() -> Self {
        Self {
            bytes: [0; SMALL_BYTES],
            len: 0,
        }
    }

    /// The text.
    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or_default()
    }
}

impl std::fmt::Write for Small {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let end = self.len + text.len();
        let room = self.bytes.get_mut(self.len..end).ok_or(std::fmt::Error)?;
        room.copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

impl std::fmt::Debug for Small {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(formatter)
    }
}

#[cfg(test)]
mod tests;
