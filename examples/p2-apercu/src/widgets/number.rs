//! The field of a number, the most typical control of the editor: it looks like a field of text,
//! its value is dragged left and right on the field itself, typed with the keyboard, stepped with
//! the arrows.
//!
//! - A press that moves less than the threshold is a click: it places the caret and the field is
//!   edited. Past the threshold it is a drag: the value moves by its step for each point the
//!   pointer moves, ten steps with Shift (changing Shift during the drag starts again from the
//!   value reached); the release ends it, one step of undo.
//! - Typing gives the value at each keystroke that reads as a number; Enter, Tab, or a press
//!   outside the field validate it; Escape puts back the value of before.
//! - The arrows up and down step it while it is edited.
//! - Bounds apply to what is dragged, stepped and typed; what is typed lands on the step too (but
//!   where the spec asks to keep it exactly). The decimal separator of the look is shown; both are
//!   read.

use std::fmt::Write;

use super::edit::{Edit, Edited};
use super::{Cursor, Event, Intent, Key, Look, Rect, Small, paint};
use crate::canvas::{Canvas, Pixel};
use crate::text::{Cut, Text};

/// Fixed (format): the bytes a typed number holds.
const NUMBER_BYTES: usize = 48;

/// What a number is and how it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NumberSpec {
    /// The smallest value.
    pub(crate) min: f64,
    /// The largest value.
    pub(crate) max: f64,
    /// The step of the arrows, and of a drag per point.
    pub(crate) step: f64,
    /// The decimals shown.
    pub(crate) decimals: usize,
    /// A unit shown after the value, in the muted color (none when empty: the unit is usually in
    /// the label).
    pub(crate) unit: &'static str,
    /// The color of the band of an axis at the start of the field, if it is one.
    pub(crate) axis: Option<Pixel>,
    /// The letter of the axis, written muted before the value (the color alone names nothing).
    pub(crate) letter: &'static str,
    /// Whether what is typed is kept as typed (bounds and step apply to drags and arrows only).
    pub(crate) exact_typing: bool,
}

impl NumberSpec {
    /// A number without bounds, of `step` and `decimals`.
    pub(crate) const fn new(step: f64, decimals: usize) -> Self {
        Self {
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
            step,
            decimals,
            unit: "",
            axis: None,
            letter: "",
            exact_typing: false,
        }
    }

    /// The same, within `min` and `max`.
    pub(crate) const fn within(self, min: f64, max: f64) -> Self {
        Self { min, max, ..self }
    }

    /// The same, the field of the axis of `color`.
    pub(crate) const fn axis(self, color: Pixel) -> Self {
        Self {
            axis: Some(color),
            ..self
        }
    }

    /// The same, the letter `letter` of its axis written before the value.
    pub(crate) const fn letter(self, letter: &'static str) -> Self {
        Self { letter, ..self }
    }

    /// The same, `unit` shown after the value.
    pub(crate) const fn unit(self, unit: &'static str) -> Self {
        Self { unit, ..self }
    }

    /// `value` within the bounds, its decimals rounded: what a drag or an arrow gives.
    pub(crate) fn constrain(&self, value: f64) -> f64 {
        if !value.is_finite() {
            return value;
        }
        round_to(
            value.clamp(self.min.min(self.max), self.max.max(self.min)),
            self.decimals,
        )
    }

    /// `value` on the step, within the bounds: what typing gives, unless it is kept exactly.
    pub(crate) fn snap(&self, value: f64) -> f64 {
        if self.exact_typing || !value.is_finite() {
            return value;
        }
        let stepped = if self.step > 0.0 {
            (value / self.step).round() * self.step
        } else {
            value
        };
        self.constrain(stepped)
    }
}

/// `value` rounded to `decimals`.
fn round_to(value: f64, decimals: usize) -> f64 {
    let power = 10f64.powi(i32::try_from(decimals).unwrap_or(i32::MAX).min(15));
    let rounded = (value * power).round() / power;
    if rounded.is_finite() { rounded } else { value }
}

/// What a field shows of its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    /// The value.
    Value,
    /// The value is not the same over all that is chosen: a dash.
    Mixed,
    /// No value: empty.
    Unset,
    /// The value is inherited: shown muted.
    Follows,
}

/// A press on the field, until it is released.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    /// Where the press went down.
    from: f32,
    /// Where the drag counts from (the press, or where Shift changed).
    base: f32,
    /// The value the drag counts from.
    base_value: f64,
    /// Whether it became a drag.
    dragging: bool,
    /// Whether Shift is held.
    shift: bool,
}

/// The state of the field of a number, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct NumberField {
    /// The value shown.
    value: f64,
    /// The value before the gesture or the edit, put back by Escape.
    before: f64,
    /// The text, while edited.
    edit: Edit,
    /// Whether it is edited (it has the focus).
    editing: bool,
    /// The press under way, if any.
    press: Option<Press>,
    /// Whether the pointer is over it.
    hover: bool,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
    /// What it shows of its value.
    pub(crate) shown: Shown,
}

impl NumberField {
    /// A field showing `value`. Off the images: it allocates the storage of its text.
    pub(crate) fn new(value: f64) -> Self {
        Self {
            value,
            before: value,
            edit: Edit::with_capacity(NUMBER_BYTES),
            editing: false,
            press: None,
            hover: false,
            disabled: false,
            shown: Shown::Value,
        }
    }

    /// The value shown.
    pub(crate) fn value(&self) -> f64 {
        self.value
    }

    /// Shows `value` (from the caller: an undo, another field), unless the field is being used.
    pub(crate) fn set(&mut self, value: f64) {
        if !self.editing && self.press.is_none() {
            self.value = value;
        }
    }

    /// Whether it is being edited.
    pub(crate) fn is_editing(&self) -> bool {
        self.editing
    }

    /// The text last copied or cut.
    pub(crate) fn clip(&self) -> &str {
        self.edit.clip()
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        if self.disabled {
            Cursor::NotAllowed
        } else if self.editing {
            Cursor::Text
        } else {
            Cursor::ResizeHorizontal
        }
    }

    /// Takes `event` for the field at `rect`; gives what the user meant.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        spec: &NumberSpec,
        look: &Look,
        text: &Text,
    ) -> Intent {
        if self.disabled {
            self.press = None;
            self.editing = false;
            return Intent::None;
        }
        match event {
            Event::Down(point, mods) => {
                if !rect.contains(point) {
                    return if self.editing {
                        self.commit(spec)
                    } else {
                        Intent::None
                    };
                }
                if self.editing {
                    let at =
                        self.edit
                            .hit(text, look.value_style, inner(rect, spec, look).x, point.0);
                    self.edit.place(at, mods.shift);
                } else {
                    self.before = self.value;
                }
                self.press = Some(Press {
                    from: point.0,
                    base: point.0,
                    base_value: self.value,
                    dragging: false,
                    shift: mods.shift,
                });
                Intent::None
            }
            Event::Move(point, mods) => {
                self.hover = rect.contains(point);
                let Some(mut press) = self.press else {
                    return Intent::None;
                };
                if self.editing {
                    let at =
                        self.edit
                            .hit(text, look.value_style, inner(rect, spec, look).x, point.0);
                    self.edit.place(at, true);
                    return Intent::None;
                }
                if !press.dragging && (point.0 - press.from).abs() >= look.drag_threshold {
                    press.dragging = true;
                }
                if !press.dragging {
                    return Intent::None;
                }
                if mods.shift != press.shift {
                    press = Press {
                        base: point.0,
                        base_value: self.value,
                        shift: mods.shift,
                        ..press
                    };
                }
                self.press = Some(press);
                let factor = if press.shift { look.shift_factor } else { 1.0 };
                let moved = look.points(point.0 - press.base);
                let value = spec.constrain(press.base_value + spec.step * factor * moved);
                if value == self.value {
                    return Intent::None;
                }
                self.value = value;
                Intent::Changed(value)
            }
            Event::Up(point, _) => {
                let Some(press) = self.press.take() else {
                    return Intent::None;
                };
                if press.dragging {
                    return Intent::Committed(self.value);
                }
                if !self.editing {
                    // A click: the field is edited, the caret where it was clicked.
                    self.editing = true;
                    let formatted = format(self.value, spec, look);
                    self.edit.set(formatted.as_str());
                    self.edit.begin();
                    let at =
                        self.edit
                            .hit(text, look.value_style, inner(rect, spec, look).x, point.0);
                    self.edit.place(at, false);
                }
                Intent::None
            }
            Event::Key(key, mods) if self.editing => match key {
                Key::Enter | Key::Tab => self.commit(spec),
                Key::Escape => {
                    self.editing = false;
                    self.value = self.before;
                    Intent::Cancelled(self.before)
                }
                Key::Up | Key::Down => {
                    let factor = if mods.shift { look.shift_factor } else { 1.0 };
                    let sign = if key == Key::Up { 1.0 } else { -1.0 };
                    self.value = spec.constrain(self.value + sign * spec.step * factor);
                    let formatted = format(self.value, spec, look);
                    self.edit.set(formatted.as_str());
                    self.edit.select_all();
                    Intent::Changed(self.value)
                }
                _ => {
                    let edited = self.edit.key(key, mods);
                    self.edited(edited, spec)
                }
            },
            Event::Text(typed) if self.editing => {
                let edited = if self.edit.insert(typed) {
                    Edited::Changed
                } else {
                    Edited::Nothing
                };
                self.edited(edited, spec)
            }
            Event::FocusLost => {
                let dragged = self.press.take().is_some_and(|press| press.dragging);
                if self.editing {
                    self.commit(spec)
                } else if dragged {
                    Intent::Committed(self.value)
                } else {
                    Intent::None
                }
            }
            _ => Intent::None,
        }
    }

    /// The value typed, read with either separator, if it reads as a number.
    fn typed(&self, spec: &NumberSpec) -> Option<f64> {
        let mut plain = Small::new();
        for character in self.edit.text().chars() {
            let character = match character {
                ',' => '.',
                '\u{2212}' => '-',
                other => other,
            };
            if !character.is_whitespace() && plain.write_char(character).is_err() {
                return None;
            }
        }
        let value: f64 = plain.as_str().parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        Some(spec.snap(value))
    }

    /// The intent of an edit of the text: the value typed when it reads.
    fn edited(&mut self, edited: Edited, spec: &NumberSpec) -> Intent {
        match edited {
            Edited::Changed => match self.typed(spec) {
                Some(value) => {
                    self.value = value;
                    Intent::Changed(value)
                }
                None => Intent::None,
            },
            other => other.intent(),
        }
    }

    /// Ends the edit with the value typed (or the last that read).
    fn commit(&mut self, spec: &NumberSpec) -> Intent {
        self.editing = false;
        self.press = None;
        if let Some(value) = self.typed(spec) {
            self.value = value;
        }
        Intent::Committed(self.value)
    }

    /// Draws the field at `rect`.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        spec: &NumberSpec,
        rect: Rect,
    ) {
        let disabled = self.disabled;
        paint::rounded(
            canvas,
            rect,
            look.radius_small,
            Some(look.faded(look.surface, disabled)),
            Some((look.faded(look.border, disabled), look.edge)),
        );
        if let Some(axis) = spec.axis {
            draw_axis_band(canvas, look, rect, look.faded(axis, disabled));
        }
        let inner = inner(rect, spec, look);
        let style = look.value_style;
        if !spec.letter.is_empty() {
            let slot = look.gap;
            let letter_x = inner.x - look.gap / 4 - slot;
            let width = text.width(style, spec.letter);
            text.draw(
                canvas,
                (
                    letter_x + (slot - width) / 2,
                    text.centred(style, inner.y, inner.h),
                ),
                style,
                look.faded(look.muted, disabled),
                spec.letter,
            );
        }
        let unit_width = if spec.unit.is_empty() {
            0
        } else {
            text.width(style, spec.unit) + look.gap / 2
        };
        let value_room = Rect::new(inner.x, inner.y, inner.w - unit_width, inner.h);
        if self.editing {
            self.edit.draw(
                canvas,
                text,
                style,
                value_room,
                look.text,
                look.accent_soft,
                Some(look.edge),
            );
        } else {
            let top = text.centred(style, inner.y, inner.h);
            let formatted = format(self.value, spec, look);
            let (shown, color) = match self.shown {
                Shown::Value => (formatted.as_str(), look.text),
                Shown::Follows => (formatted.as_str(), look.muted),
                Shown::Mixed => (MIXED, look.muted),
                Shown::Unset => ("", look.muted),
            };
            text.draw_within(
                canvas,
                (inner.x, top),
                style,
                look.faded(color, disabled),
                shown,
                value_room.w,
                Cut::End,
            );
        }
        if !spec.unit.is_empty() {
            let top = text.centred(style, inner.y, inner.h);
            text.draw_right(
                canvas,
                (inner.right(), top),
                style,
                look.faded(look.muted, disabled),
                spec.unit,
            );
        }
    }
}

/// Fixed (format): what a field shows of values that differ.
const MIXED: &str = "\u{2014}";

/// The room of the text of the field at `rect`.
fn inner(rect: Rect, spec: &NumberSpec, look: &Look) -> Rect {
    let band = if spec.axis.is_some() {
        look.axis_band
    } else {
        0
    };
    // The letter of an axis: a slot before the value.
    let letter = if spec.letter.is_empty() {
        0
    } else {
        look.gap + look.gap / 4
    };
    Rect::new(
        rect.x + look.field_padding + band + letter,
        rect.y,
        rect.w - 2 * look.field_padding - band - letter,
        rect.h,
    )
}

/// The band of an axis on the start edge of the field at `rect`, following its rounded corners.
pub(crate) fn draw_axis_band(canvas: &mut Canvas, look: &Look, rect: Rect, color: Pixel) {
    let radius = look.radius_small;
    let corner = Rect::new(rect.x, rect.y, 2 * radius + look.axis_band, rect.h);
    paint::rounded(canvas, corner, radius, Some(color), None);
    let inside = Rect::new(
        rect.x + look.axis_band,
        rect.y + look.edge,
        2 * radius + look.axis_band,
        rect.h - 2 * look.edge,
    );
    paint::rounded(
        canvas,
        inside,
        (radius - look.axis_band).max(0),
        Some(look.surface),
        None,
    );
}

/// `value` written with the decimals of `spec` and the separator of `look`.
pub(crate) fn format(value: f64, spec: &NumberSpec, look: &Look) -> Small {
    let mut written = Small::new();
    // No negative zero: `-0,00` reads as a value below zero.
    let value = if value == 0.0 { 0.0 } else { value };
    if write!(written, "{value:.*}", spec.decimals).is_err() {
        return written;
    }
    if look.decimal != '.' && look.decimal.is_ascii() {
        let separator = look.decimal as u8;
        for byte in &mut written.bytes[..written.len] {
            if *byte == b'.' {
                *byte = separator;
            }
        }
    }
    written
}
