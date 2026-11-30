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
//!   where the spec asks to keep it exactly). The decimal sign of the look (that of the regional
//!   format, given by the host) is shown; it and a point are read as the decimal sign, a comma
//!   that is not it is no number. What cannot be in a number nor an expression (a letter, a space)
//!   is refused as it is typed: it changes nothing and does not move the caret. A
//!   simple expression is worked out (`2*3`, `+=5` from the value of before).

use super::{
    Cursor, Event, FieldKind, Intent, Key, Look, Rect, Small, TextField, paint, read_number,
    write_number,
};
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
        self.constrain(on_step(value, self.step, self.min))
    }
}

/// `value` on the nearest step of `step` counted from `low` (from zero when `low` is not a
/// number), its error of rounding taken away: the one landing on a step of a number typed and of a
/// slider. No step (zero) leaves it as it is.
pub(super) fn on_step(value: f64, step: f64, low: f64) -> f64 {
    if step <= 0.0 || !value.is_finite() {
        return value;
    }
    let origin = if low.is_finite() { low } else { 0.0 };
    let stepped = origin + ((value - origin) / step).round() * step;
    round_to(stepped, step_decimals(step).max(step_decimals(origin)))
}

/// Fixed (format): the most decimals a value of a double holds exactly enough to be told apart.
const MOST_DECIMALS: usize = 15;

/// The decimals `value` is written with, at most [`MOST_DECIMALS`]: 0.25 has two.
fn step_decimals(value: f64) -> usize {
    (0..MOST_DECIMALS)
        .find(|decimals| {
            let scaled = value * 10f64.powi(i32::try_from(*decimals).unwrap_or(0));
            (scaled - scaled.round()).abs() < f64::EPSILON * scaled.abs().max(1.0) * 8.0
        })
        .unwrap_or(MOST_DECIMALS)
}

/// Fixed (format): what may be typed in a field of a number besides the digits and the decimal
/// signs: the operators of an expression, its brackets, the sign of an operation on the value of
/// before (`+=`), and the letter of an exponent.
const IN_A_NUMBER: &str = "+-*/()=eE";

/// Whether `typed` may be typed in a field of a number whose decimal sign is `sign`: a digit, a
/// point, `sign`, or what an expression holds.
fn in_a_number(typed: char, sign: char) -> bool {
    typed.is_ascii_digit() || typed == '.' || typed == sign || IN_A_NUMBER.contains(typed)
}

/// `value` rounded to `decimals`.
fn round_to(value: f64, decimals: usize) -> f64 {
    let power = 10f64.powi(i32::try_from(decimals.min(MOST_DECIMALS)).unwrap_or(0));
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

/// What is seen of the field of a number: its value, and the face of its text.
pub(super) type NumberFace = (u64, (bool, bool, bool, (usize, usize, usize)));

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
    /// The text, while edited: the one field of text, without its frame.
    field: TextField,
    /// The press under way, if any.
    press: Option<Press>,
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
            field: TextField::new(FieldKind::Bare, "", NUMBER_BYTES),
            press: None,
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
        if !self.field.is_editing() && self.press.is_none() {
            self.value = value;
        }
    }

    /// Whether it is being edited.
    pub(crate) fn is_editing(&self) -> bool {
        self.field.is_editing()
    }

    /// Its window got the focus back: typed, it keeps the keys with all its text selected
    /// ([`TextField::focus_back`]).
    pub(crate) fn focus_back(&mut self) {
        self.field.focus_back();
    }

    /// What is seen of it: its value, and the face of its text (edited, its caret and its
    /// selection). Two equal faces draw the same.
    pub(super) fn face(&self) -> NumberFace {
        (self.value.to_bits(), self.field.face())
    }

    /// The text last copied or cut.
    pub(crate) fn clip(&self) -> &str {
        self.field.clip()
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        if self.disabled {
            Cursor::NotAllowed
        } else if self.is_editing() {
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
        self.field.set_style(look.value_style);
        if self.disabled {
            self.press = None;
            self.field.disabled = true;
            self.field.event(event, rect, look, text);
            return Intent::None;
        }
        self.field.disabled = false;
        if self.is_editing() {
            if let Event::Text(typed) = event
                && !typed.chars().all(|typed| in_a_number(typed, look.decimal))
            {
                // Refused as typed: nothing changes, the caret stays.
                return Intent::None;
            }
            return self.edit_event(event, rect, spec, look, text);
        }
        match event {
            Event::Down(point, mods) if rect.contains(point) => {
                self.before = self.value;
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
                let Some(mut press) = self.press else {
                    return Intent::None;
                };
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
                // A click: the field is edited, the caret where it was clicked.
                self.set_typed_from(spec, look);
                let room = value_room(rect, spec, look, text);
                self.field.start(room, look, text, point.0);
                Intent::None
            }
            Event::FocusLost if self.press.take().is_some_and(|press| press.dragging) => {
                Intent::Committed(self.value)
            }
            _ => Intent::None,
        }
    }

    /// Puts in its text what the typing starts from: its value written, or nothing for values
    /// that differ or none, never a value unseen.
    fn set_typed_from(&mut self, spec: &NumberSpec, look: &Look) {
        let formatted = format(self.value, spec, look);
        let shown = match self.shown {
            Shown::Value | Shown::Follows => formatted.as_str(),
            Shown::Mixed | Shown::Unset => "",
        };
        self.field.set(shown);
    }

    /// Begins its editing, all its text selected, as Tab reaches it from the field before; nothing
    /// when it cannot be played.
    pub(crate) fn start_typing(&mut self, spec: &NumberSpec, look: &Look) {
        if self.disabled || self.is_editing() {
            return;
        }
        self.press = None;
        self.before = self.value;
        self.set_typed_from(spec, look);
        self.field.start_selected();
    }

    /// Takes `event` while the text is edited: the arrows step the value, the rest is the field
    /// of text's (typing, selecting, copying, validating, putting back).
    fn edit_event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        spec: &NumberSpec,
        look: &Look,
        text: &Text,
    ) -> Intent {
        if let Event::Key(key @ (Key::Up | Key::Down), mods) = event {
            let factor = if mods.shift { look.shift_factor } else { 1.0 };
            let sign = if key == Key::Up { 1.0 } else { -1.0 };
            self.value = spec.constrain(self.value + sign * spec.step * factor);
            self.field.replace(format(self.value, spec, look).as_str());
            return Intent::Changed(self.value);
        }
        let room = value_room(rect, spec, look, text);
        match self.field.event_in(event, (rect, room), look, text) {
            Intent::Edited => match self.typed(spec, look) {
                Some(value) => {
                    self.value = value;
                    Intent::Changed(value)
                }
                None => Intent::None,
            },
            Intent::Submitted => match self.typed(spec, look) {
                Some(value) => {
                    self.value = value;
                    Intent::Committed(value)
                }
                // Validated unreadable (emptied, a sign alone): the value of before comes back,
                // never one no longer seen.
                None => {
                    self.value = self.before;
                    self.field.set(format(self.before, spec, look).as_str());
                    Intent::Cancelled(self.before)
                }
            },
            Intent::Reverted => {
                self.value = self.before;
                Intent::Cancelled(self.before)
            }
            other => other,
        }
    }

    /// The value typed, if it reads as a number or a simple expression ([`read_number`]), an
    /// expression that acts on the value starting from the value of before the edit.
    fn typed(&self, spec: &NumberSpec, look: &Look) -> Option<f64> {
        let value = read_number(self.field.text(), look.decimal, self.before)?;
        Some(spec.snap(value))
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
        self.field.set_style(look.value_style);
        let edge = self.is_editing().then_some(look.text);
        paint::field_frame(canvas, look, rect, disabled, edge);
        if let Some(axis) = spec.axis {
            draw_axis_band(canvas, look, rect, (axis, disabled));
        }
        let inner = inner(rect, spec, look);
        let style = look.value_style;
        if !spec.letter.is_empty() {
            let (slot, space) = look.letter_slot;
            let letter_x = inner.x - space - slot;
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
        let value_room = value_room(rect, spec, look, text);
        if self.is_editing() {
            self.field.draw_text(canvas, text, look, value_room, "");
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

/// The room of the value of the field at `rect`: its text, without its unit.
fn value_room(rect: Rect, spec: &NumberSpec, look: &Look, text: &Text) -> Rect {
    let inner = inner(rect, spec, look);
    let unit = if spec.unit.is_empty() {
        0
    } else {
        text.width(look.value_style, spec.unit) + look.gap / 2
    };
    Rect::new(inner.x, inner.y, inner.w - unit, inner.h)
}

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
        look.letter_slot.0 + look.letter_slot.1
    };
    Rect::new(
        rect.x + look.input_padding + band + letter,
        rect.y,
        rect.w - 2 * look.input_padding - band - letter,
        rect.h,
    )
}

/// The band of an axis of `color` on the start edge of the field at `rect`, following its rounded
/// corners; both faded when the field cannot be played.
fn draw_axis_band(canvas: &mut Canvas, look: &Look, rect: Rect, (color, disabled): (Pixel, bool)) {
    let radius = look.radius_small;
    let corner = Rect::new(rect.x, rect.y, 2 * radius + look.axis_band, rect.h);
    paint::rounded(
        canvas,
        corner,
        radius,
        Some(look.faded(color, disabled)),
        None,
    );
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
        Some(look.faded(look.surface, disabled)),
        None,
    );
}

/// `value` written with the decimals of `spec` and the separator of `look`.
pub(crate) fn format(value: f64, spec: &NumberSpec, look: &Look) -> Small {
    let mut written = Small::new();
    if write_number(&mut written, value, spec.decimals, look.decimal).is_err() {
        return Small::new();
    }
    written
}
