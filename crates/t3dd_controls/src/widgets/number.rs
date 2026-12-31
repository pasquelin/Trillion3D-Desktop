//! The field of a number, the most typical control of the editor: it looks like a field of text,
//! its value is dragged left and right on the field itself, typed with the keyboard, stepped with
//! the arrows.
//!
//! - A press that moves less than the threshold is a click: it places the caret and the field is
//!   edited. Past the threshold it is a drag: the value moves by its step for each point the
//!   pointer moves, ten steps with Shift, a tenth of one with Option (changing one of them during
//!   the drag starts again from the value reached); the release ends it, one step of undo.
//! - Typing gives the value at each keystroke that reads as a number; Enter, Tab, or a press
//!   outside the field validate it; Escape puts back the value of before.
//! - The arrows up and down step it while it is edited, by as much with Shift or Option.
//! - Bounded, it may be drawn as the box of a slider ([`NumberField::draw_box`]): the same frame,
//!   a lighter fill behind its value up to the share of its bounds; a drag puts the value where
//!   the pointer stands, given at the release; the arrows, the page keys, Home and End step it
//!   without typing, a run of them one gesture.
//! - A unit given by its spec ([`NumberSpec::unit`]) is written muted at the end of the field, at
//!   rest and while typed, at least one space after the room of the value: the field draws it, never
//!   the panel that places it.
//! - Bounds apply to what is dragged, stepped and typed; what is typed lands on the step too (but
//!   where the spec asks to keep it exactly). The decimal sign of the look (that of the regional
//!   format, given by the host) is shown; it and a point are read as the decimal sign, a comma
//!   that is not it is no number. What cannot be in a number nor an expression (a letter, a space)
//!   is refused as it is typed: it changes nothing and does not move the caret. A
//!   simple expression is worked out (`2*3`, `+=5` from the value of before).

use super::{
    Cursor, Event, FieldKind, Intent, Key, Look, Mods, Rect, Small, TextField, Words, paint,
    read_number, write_number,
};
use crate::canvas::{Canvas, Pixel};
use crate::numbers::{BACKWARD_F64, DECIMAL_BASE_F64, TWICE, centred_in};
use crate::text::{Cut, Style, Text};

/// Fixed (format): the bytes a typed number holds: those of a number written, so that the value
/// a typing starts from is never cut.
const NUMBER_BYTES: usize = super::SMALL_BYTES;

/// What a number is and how it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberSpec {
    /// The smallest value.
    pub min: f64,
    /// The largest value.
    pub max: f64,
    /// The step of the arrows, and of a drag per point.
    pub step: f64,
    /// The decimals shown.
    pub decimals: usize,
    /// The color of the band of an axis at the start of the field, if it is one.
    pub axis: Option<Pixel>,
    /// The letter of the axis, written muted before the field, out of its frame (the color alone
    /// names nothing).
    pub letter: &'static str,
    /// Whether what is typed is kept as typed (bounds and step apply to drags and arrows only).
    pub exact_typing: bool,
    /// The unit, written muted at the end of the field (none when empty): words the caller keeps,
    /// in the language of the interface, as the letter of an axis.
    pub unit: &'static str,
    /// Where its steps are counted from: its least value when none (a drag lands on a whole
    /// number of steps from it), or the value given ([`Self::steps_from`]).
    pub step_base: Option<f64>,
    /// Whether the zeros that end its decimals are left out: `0.0015` and `1`, never `1.0000`.
    pub trimmed: bool,
}

impl NumberSpec {
    /// A number without bounds, of `step` and `decimals`.
    pub const fn new(step: f64, decimals: usize) -> Self {
        Self {
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
            step,
            decimals,
            axis: None,
            letter: "",
            exact_typing: false,
            unit: "",
            step_base: None,
            trimmed: false,
        }
    }

    /// The same, its steps counted from `base` rather than from its least value (zero: the values
    /// a person reads, 0.25 on a number whose least value is 0.001).
    pub const fn steps_from(self, base: f64) -> Self {
        Self {
            step_base: Some(base),
            ..self
        }
    }

    /// Where its steps are counted from.
    fn base(&self) -> f64 {
        self.step_base.unwrap_or(self.min)
    }

    /// The value `steps` steps from `now`, within its bounds: what an arrow gives. A number told
    /// where its steps count from ([`Self::steps_from`]) moves on those steps as a slider does
    /// ([`step_from`], the value told on a step at its decimals); another moves by its step from
    /// where it is, as it always did.
    fn stepped(&self, now: f64, steps: f64) -> f64 {
        match self.step_base {
            Some(base) => self.constrain(step_from(now, (self.step, base, self.decimals), steps)),
            None => self.constrain(now + steps * self.step),
        }
    }

    /// The value an arrow (`sign`: up or down) gives from `now` at `pace` steps. A share of a step
    /// is a step of its own, never under the last decimal shown.
    fn arrowed(&self, now: f64, (sign, pace): (f64, f64)) -> f64 {
        if pace >= 1.0 {
            return self.stepped(now, sign * pace);
        }
        let last = DECIMAL_BASE_F64.powi(-i32::try_from(self.decimals).unwrap_or(0));
        let step = (self.step * pace).max(last.min(self.step));
        Self { step, ..*self }.stepped(now, sign)
    }

    /// The width of a field of this number that holds its widest bound as the field writes it
    /// ([`format`]) and its unit, within its padding and the band of its axis (the frame
    /// `padded` takes): never less than `least`. Measured once, with the line that shows it,
    /// never at an image.
    pub fn width_holding(&self, (text, look): (&Text, &Look), least: i64) -> i64 {
        let widest = [self.min, self.max]
            .map(|bound| format(bound, self, look))
            .into_iter()
            .map(|written| text.width(look.value_style, written.as_str()))
            .max()
            .unwrap_or(0);
        // What the frame takes around the value: a field of no width, padded.
        let frame = -padded(Rect::new(0, 0, 0, 0), self, look).w;
        (widest + unit_width(text, look.value_style, self.unit) + frame).max(least)
    }

    /// The same, within `min` and `max`.
    pub const fn within(self, min: f64, max: f64) -> Self {
        Self { min, max, ..self }
    }

    /// The same, the field of the axis of `color`.
    pub const fn axis(self, color: Pixel) -> Self {
        Self {
            axis: Some(color),
            ..self
        }
    }

    /// The same, the letter `letter` of its axis written before the field, in a slot of the room
    /// the field is given.
    pub const fn letter(self, letter: &'static str) -> Self {
        Self { letter, ..self }
    }

    /// The same, `unit` written muted at the end of the field.
    pub const fn unit(self, unit: &'static str) -> Self {
        Self { unit, ..self }
    }

    /// The frame of a field of this number given `rect`: all of it with no letter, else what the
    /// slot of the letter and the space after it leave.
    pub fn framed(&self, look: &Look, rect: Rect) -> Rect {
        if self.letter.is_empty() {
            return rect;
        }
        let (slot, space) = look.letter_slot;
        Rect::new(
            rect.x + slot + space,
            rect.y,
            (rect.w - slot - space).max(0),
            rect.h,
        )
    }

    /// `value` within the bounds, its decimals rounded: what a drag or an arrow gives.
    pub fn constrain(&self, value: f64) -> f64 {
        if !value.is_finite() {
            return value;
        }
        round_to(
            value.clamp(self.min.min(self.max), self.max.max(self.min)),
            self.decimals,
        )
    }

    /// `value` on the step, within the bounds: what typing gives, unless it is kept exactly.
    pub fn snap(&self, value: f64) -> f64 {
        if self.exact_typing || !value.is_finite() {
            return value;
        }
        self.constrain(on_step(value, self.step, self.base()))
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

/// The value `steps` steps of `step` from `now`, its steps counted from `base`: from a value on a
/// step as it is shown (at `shown` decimals: 0.7000000001 shown « 0.700 » is on 0.7), that many
/// steps further; from a value between two (typed), the step next to it that way counts as the
/// first, as the web steps a value on no step. The one stepping of a key, of a slider and of the
/// field of a number; its rounding error is the caller's to take away.
pub(super) fn step_from(now: f64, (step, base, shown): (f64, f64, usize), steps: f64) -> f64 {
    if step <= 0.0 || !now.is_finite() {
        return now;
    }
    let base = if base.is_finite() { base } else { 0.0 };
    let nearest = on_step(now, step, base);
    let from = if round_to(now, shown) == round_to(nearest, shown) {
        nearest
    } else if steps > 0.0 {
        base + ((now - base) / step).floor() * step
    } else {
        base + ((now - base) / step).ceil() * step
    };
    from + steps * step
}

/// Fixed (format): the most decimals a value of a double holds exactly enough to be told apart.
pub(super) const MOST_DECIMALS: usize = 15;

/// Fixed (math): the units of rounding of a double a value scaled by a power of ten may be off by
/// and still be whole: each step of the scaling rounds once.
const ROUNDING_SLACK: f64 = 8.0;

/// The decimals `value` is written with, at most [`MOST_DECIMALS`]: 0.25 has two.
fn step_decimals(value: f64) -> usize {
    (0..MOST_DECIMALS)
        .find(|decimals| {
            let scaled = value * DECIMAL_BASE_F64.powi(i32::try_from(*decimals).unwrap_or(0));
            (scaled - scaled.round()).abs() < f64::EPSILON * scaled.abs().max(1.0) * ROUNDING_SLACK
        })
        .unwrap_or(MOST_DECIMALS)
}

/// Fixed (format): what may be typed in a field of a number besides the digits and the decimal
/// signs: the operators of an expression, its brackets, the sign of an operation on the value of
/// before (`+=`), and the letter of an exponent.
const IN_A_NUMBER: &str = "+-*/()=eE";

/// Whether `typed` may be typed in a field of a number whose decimal sign is `sign`: a digit, a
/// point, `sign`, or what an expression holds.
pub(super) fn in_a_number(typed: char, sign: char) -> bool {
    typed.is_ascii_digit() || typed == '.' || typed == sign || IN_A_NUMBER.contains(typed)
}

/// `value` rounded to `decimals`.
pub(super) fn round_to(value: f64, decimals: usize) -> f64 {
    let power = DECIMAL_BASE_F64.powi(i32::try_from(decimals.min(MOST_DECIMALS)).unwrap_or(0));
    let rounded = (value * power).round() / power;
    if rounded.is_finite() { rounded } else { value }
}

/// What is seen of the field of a number: its value, and the face of its text.
pub(super) type NumberFace = (u64, (bool, bool, bool, (usize, usize, usize)));

/// A press on the field, until it is released.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    /// Where the press went down.
    from: f32,
    /// Where the drag counts from (the press, or where its pace changed).
    base: f32,
    /// The value the drag counts from.
    base_value: f64,
    /// Whether it became a drag.
    dragging: bool,
    /// The steps it moves by for each point ([`pace`]).
    pace: f64,
}

/// The state of the field of a number, kept by the caller.
#[derive(Clone, Debug)]
pub struct NumberField {
    /// The value shown.
    value: f64,
    /// The value before the gesture or the edit, put back by Escape.
    before: f64,
    /// The text, while edited: the one field of text, without its frame.
    field: TextField,
    /// The press under way, if any.
    press: Option<Press>,
    /// Whether a run of keys steps it as a slider: one gesture, closed by the next other event.
    run: bool,
    /// Whether it cannot be played.
    pub disabled: bool,
}

impl NumberField {
    /// A field showing `value`. Off the images: it allocates the storage of its text.
    pub fn new(value: f64) -> Self {
        Self {
            value,
            before: value,
            field: TextField::new(FieldKind::Bare, "", NUMBER_BYTES),
            press: None,
            run: false,
            disabled: false,
        }
    }

    /// Takes `event` for the field at `rect` drawn as the box of a slider ([`Self::draw_box`]):
    /// a drag past the threshold puts the value where the pointer stands across the box, shown as
    /// it moves and given once at the release; a click without moving, Enter or F2 types it, as
    /// the field does; the arrows step it (Shift ten steps), the page keys ten steps, Home and End
    /// put it at its bounds, a run of them one gesture, given once by the next other event.
    pub fn event_box(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        spec: &NumberSpec,
        look: &Look,
        text: &Text,
    ) -> Intent {
        if self.disabled || self.is_editing() {
            self.run = false;
            return self.event(event, rect, spec, look, text);
        }
        if let Event::Key(key, mods) = event
            && let Some(next) = box_step((key, mods.shift), spec, look, self.value)
        {
            if !self.run {
                self.run = true;
                self.before = self.value;
            }
            if next == self.value {
                return Intent::None;
            }
            self.value = next;
            return Intent::Changed(next);
        }
        let closed = self.run && !matches!(event, Event::Move(..) | Event::Tick(_));
        // Read before the event: a press or a typing it starts takes the value as its own start.
        let moved = self.value != self.before;
        let meant = self.box_pointer(event, spec.framed(look, rect), spec, look);
        if closed {
            self.run = false;
            if meant == Intent::None && moved {
                return Intent::Committed(self.value);
            }
        }
        meant
    }

    /// Takes `event` other than a step for the box at `rect`.
    fn box_pointer(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        spec: &NumberSpec,
        look: &Look,
    ) -> Intent {
        match event {
            Event::Key(Key::Enter | Key::Rename, _) => {
                self.start_typing(spec, look);
                Intent::None
            }
            Event::Down(point, mods) if rect.contains(point) => {
                self.press_at(point.0, pace(mods, look));
                Intent::None
            }
            // The pointer gone from every window: no point to drag to.
            Event::Move(..) if event.is_pointer_gone() => Intent::None,
            Event::Move(point, _) => {
                let Some(mut press) = self.press else {
                    return Intent::None;
                };
                if !press.dragging && (point.0 - press.from).abs() >= look.drag_threshold {
                    press.dragging = true;
                    self.press = Some(press);
                }
                if press.dragging {
                    // Where the pointer stands across the box from its start edge, whichever way
                    // it went.
                    let along = if look.right_to_left {
                        rect.right() as f32 - point.0
                    } else {
                        point.0 - rect.x as f32
                    };
                    let share = f64::from(along / rect.w.max(1) as f32);
                    let along = spec.min + share.clamp(0.0, 1.0) * (spec.max - spec.min);
                    self.value = spec.constrain(on_step(along, spec.step, spec.base()));
                }
                Intent::None
            }
            Event::Up(point, _) => match self.press.take() {
                Some(press) if press.dragging => Intent::Committed(self.value),
                // A click without moving: the value typed, all of it selected; let go off the
                // field (out of the window), the click is given up.
                Some(_) if rect.contains(point) => {
                    self.start_typing(spec, look);
                    Intent::None
                }
                _ => Intent::None,
            },
            Event::FocusLost if self.press.take().is_some_and(|press| press.dragging) => {
                Intent::Committed(self.value)
            }
            _ => Intent::None,
        }
    }

    /// A press goes down at `x`, moving `pace` steps a point: the gesture starts from the value shown, the one
    /// writing of a press of the field and of its box.
    fn press_at(&mut self, x: f32, pace: f64) {
        self.before = self.value;
        self.press = Some(Press {
            from: x,
            base: x,
            base_value: self.value,
            dragging: false,
            pace,
        });
    }

    /// The value shown.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Whether the value shown is not the one its last gesture or edit started from: one given
    /// back as it started changed nothing.
    pub fn changed(&self) -> bool {
        self.value != self.before
    }

    /// Shows `value` (from the caller: an undo, another field), unless the field is being used.
    pub fn set(&mut self, value: f64) {
        if !self.field.is_editing() && self.press.is_none() {
            self.value = value;
        }
    }

    /// Whether it is being edited.
    pub fn is_editing(&self) -> bool {
        self.field.is_editing()
    }

    /// Whether a press on it is under way: a drag that gives its value, or a click not let go.
    pub fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    /// Gives up the press, the run of keys or the typing under way, if one is: the value it
    /// started from is shown again, none of it given. Whether one was.
    pub fn give_up(&mut self) -> bool {
        let typed = self.field.give_up();
        let pressed = self.press.take().is_some();
        let run = std::mem::take(&mut self.run);
        let under_way = typed || pressed || run;
        if under_way {
            self.value = self.before;
        }
        under_way
    }

    /// Its window got the focus back: typed, it keeps the keys with all its text selected
    /// ([`TextField::focus_back`]).
    pub fn focus_back(&mut self) {
        self.field.focus_back();
    }

    /// What is seen of it: its value, and the face of its text (edited, its caret and its
    /// selection). Two equal faces draw the same.
    pub(super) fn face(&self) -> NumberFace {
        (self.value.to_bits(), self.field.face())
    }

    /// What the pointer looks like over it.
    pub fn cursor(&self) -> Cursor {
        if self.disabled {
            Cursor::NotAllowed
        } else if self.is_editing() {
            Cursor::Text
        } else {
            Cursor::ResizeHorizontal
        }
    }

    /// Takes `event` for the field at `rect`; gives what the user meant.
    pub fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        spec: &NumberSpec,
        look: &Look,
        text: &Text,
    ) -> Intent {
        let rect = spec.framed(look, rect);
        self.field.set_style(look.value_style);
        // What cannot be in a number, typed or pasted, is refused by the edit: nothing changes,
        // the caret stays.
        self.field.take_numbers(look.decimal);
        if self.disabled {
            self.press = None;
            self.field.disabled = true;
            // Greyed while it was typed: its typing is undone, the value of before given back to
            // be put back, never left shown.
            if self.field.event(event, rect, look, text) == Intent::Reverted {
                self.value = self.before;
                return Intent::Cancelled(self.before);
            }
            return Intent::None;
        }
        self.field.disabled = false;
        if self.is_editing() {
            return self.edit_event(event, rect, spec, look, text);
        }
        match event {
            Event::Down(point, mods) if rect.contains(point) => {
                self.press_at(point.0, pace(mods, look));
                Intent::None
            }
            // The pointer gone from every window: no point to drag to.
            Event::Move(..) if event.is_pointer_gone() => Intent::None,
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
                let pace = pace(mods, look);
                if pace != press.pace {
                    press = Press {
                        base: point.0,
                        base_value: self.value,
                        pace,
                        ..press
                    };
                }
                self.press = Some(press);
                let moved = look.points(point.0 - press.base);
                let value = spec.constrain(press.base_value + spec.step * press.pace * moved);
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
                // Let go off the field (out of the window): the click is given up.
                if !rect.contains(point) {
                    return Intent::None;
                }
                // A click: the field is edited, the caret where it was clicked.
                self.set_typed_from(spec, look);
                let room = inner(rect, spec, (text, look));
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
        self.field.set(formatted.as_str());
    }

    /// Begins its editing, all its text selected, as Tab reaches it from the field before; nothing
    /// when it cannot be played.
    pub fn start_typing(&mut self, spec: &NumberSpec, look: &Look) {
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
            let sign = if key == Key::Up { 1.0 } else { BACKWARD_F64 };
            self.value = spec.arrowed(self.value, (sign, pace(mods, look)));
            self.field.replace(format(self.value, spec, look).as_str());
            return Intent::Changed(self.value);
        }
        let room = inner(rect, spec, (text, look));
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
                    // Validated as it was written: the value of before, whole, never cut to the
                    // decimals the field writes.
                    let kept = self.field.text() == format(self.before, spec, look).as_str();
                    self.value = if kept { self.before } else { value };
                    Intent::Committed(self.value)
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

    /// Draws the field at `rect`: the letter of its axis in its slot, if it has one, then its
    /// frame.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        spec: &NumberSpec,
        rect: Rect,
    ) {
        let disabled = self.disabled;
        let rect = self.draw_frame(canvas, (text, look), spec, rect);
        if let Some(axis) = spec.axis {
            draw_axis_band(canvas, look, rect, (axis, disabled));
        }
        self.draw_value(canvas, (text, look), spec, rect);
    }

    /// Draws what every way of showing the field starts with: the letter of its axis, if it has
    /// one, then the frame of the field (edged while it is typed in); sets the style its value will
    /// be drawn in. Gives the frame.
    fn draw_frame(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        spec: &NumberSpec,
        rect: Rect,
    ) -> Rect {
        // The letter: muted, centred in its slot, in the words of a label (the color alone names
        // nothing).
        if !spec.letter.is_empty() {
            let style = look.menu_style;
            let slot = look.letter_slot.0;
            let width = text.width(style, spec.letter);
            text.draw(
                canvas,
                (
                    centred_in(rect.x, slot, width),
                    text.centred(style, rect.y, rect.h),
                ),
                style,
                look.faded(look.muted, self.disabled),
                spec.letter,
            );
        }
        let rect = spec.framed(look, rect);
        self.field.set_style(look.value_style);
        let edge = self.is_editing().then_some(look.text);
        paint::field_frame(canvas, look, rect, self.disabled, edge);
        rect
    }

    /// Draws the field at `rect` as the box of a slider: the one frame of a field and, behind its
    /// value written at its start, a lighter fill from its start edge to the share of its value
    /// between its bounds; no rail, no thumb. Typed, it is the field of a number.
    pub fn draw_box(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        spec: &NumberSpec,
        rect: Rect,
    ) {
        let disabled = self.disabled;
        let rect = self.draw_frame(canvas, (text, look), spec, rect);
        if !self.is_editing() {
            let span = spec.max - spec.min;
            let share = if span > 0.0 {
                ((self.value - spec.min) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let inside = rect.inset(look.edge);
            let filled = (share * inside.w as f64).round() as i64;
            // From the start edge: the right one in a language written from right to left.
            let start = if look.right_to_left {
                inside.right() - filled
            } else {
                inside.x
            };
            // Cut square at the value, rounded only where the box is.
            let before = paint::clip(canvas, Rect::new(start, inside.y, filled, inside.h));
            let radius = (look.radius_small - look.edge).max(0);
            let fill = look.faded(look.elevated, disabled);
            paint::rounded(canvas, inside, radius, Some(fill), None);
            canvas.restore(before);
        }
        self.draw_value(canvas, (text, look), spec, rect);
    }

    /// Draws what the field framed at `rect` holds: its unit, muted, at its end, if it has one; in
    /// the room before it, its text being typed, or its value written.
    fn draw_value(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        spec: &NumberSpec,
        rect: Rect,
    ) {
        let disabled = self.disabled;
        let style = look.value_style;
        // The unit written, the room it leaves before it: that of `inner`, by the one split.
        let room = write_unit(
            canvas,
            text,
            padded(rect, spec, look),
            (style, look.faded(look.muted, disabled)),
            spec.unit,
        );
        if self.is_editing() {
            self.field.draw_text(canvas, text, look, room, "");
        } else {
            let top = text.centred(style, room.y, room.h);
            let formatted = format(self.value, spec, look);
            text.draw_within(
                canvas,
                (room.x, top),
                style,
                look.faded(look.text, disabled),
                formatted.as_str(),
                room.w,
                Cut::End,
            );
        }
    }
}

/// The steps a drag or an arrow moves the field of a number by, `mods` held: many with Shift, a share
/// of one with Option.
fn pace(mods: Mods, look: &Look) -> f64 {
    if mods.shift {
        look.shift_factor
    } else if mods.alt {
        look.fine_factor
    } else {
        1.0
    }
}

/// The value a key moves the box of a slider of `spec` holding `value` to, `shift` held, if the key
/// moves it: an arrow a step (Shift ten), a page key ten steps, Home and End the bounds. Left and
/// right are the sides of the box: in a language written from right to left, the left arrow grows
/// it.
fn box_step((key, shift): (Key, bool), spec: &NumberSpec, look: &Look, value: f64) -> Option<f64> {
    let fast = look.shift_factor;
    let sideways = if look.right_to_left {
        BACKWARD_F64
    } else {
        1.0
    };
    let arrow = match key {
        Key::Home => return Some(spec.min),
        Key::End => return Some(spec.max),
        Key::PageUp => return Some(spec.stepped(value, fast)),
        Key::PageDown => return Some(spec.stepped(value, -fast)),
        Key::Right => sideways,
        Key::Left => -sideways,
        Key::Up => 1.0,
        Key::Down => BACKWARD_F64,
        _ => return None,
    };
    let steps = if shift { arrow * fast } else { arrow };
    Some(spec.stepped(value, steps))
}

/// The room of the text of the field framed at `rect`: inside its padding and the band of its axis,
/// short of the room its unit keeps at its end.
fn inner(rect: Rect, spec: &NumberSpec, (text, look): (&Text, &Look)) -> Rect {
    unit_split(text, look.value_style, padded(rect, spec, look), spec.unit).0
}

/// Inside the padding and the band of the axis of the field framed at `rect`: where its value and
/// its unit lie.
fn padded(rect: Rect, spec: &NumberSpec, look: &Look) -> Rect {
    let band = if spec.axis.is_some() {
        look.axis_band
    } else {
        0
    };
    Rect::new(
        rect.x + look.input_padding + band,
        rect.y,
        rect.w - TWICE * look.input_padding - band,
        rect.h,
    )
}

/// Fixed (format): what parts a number from its unit, as the International System of Units writes
/// it (« 12 ms », « 50 % »): one space.
const UNIT_SPACE: &str = " ";

/// The width of the space that parts a number from its unit in `style`.
fn unit_space(text: &Text, style: Style) -> i64 {
    text.width(style, UNIT_SPACE)
}

/// The room `unit` takes after a number in `style`: the space before it and its words; nothing
/// without a unit. What [`unit_split`] leaves the unit and its space, for a caller that sizes a
/// room to hold a number and its unit.
fn unit_width(text: &Text, style: Style, unit: &str) -> i64 {
    if unit.is_empty() {
        0
    } else {
        unit_space(text, style) + text.width(style, unit)
    }
}

/// The room of a number and that of its `unit` in `style` within `room`: the unit at its end, as
/// wide as its words and never wider than `room`; the number from its start to a space before the
/// unit, never less than nothing wide (all of `room` when there is no unit). The one split of the
/// field of a number, of the digits of an entry and of the readout of a slider.
pub(super) fn unit_split(text: &Text, style: Style, room: Rect, unit: &str) -> (Rect, Rect) {
    let whole = room.w.max(0);
    if unit.is_empty() {
        return (
            Rect { w: whole, ..room },
            Rect::new(room.x + whole, room.y, 0, room.h),
        );
    }
    let width = text.width(style, unit).min(whole);
    let unit_room = Rect::new(room.x + whole - width, room.y, width, room.h);
    let end = (unit_room.x - unit_space(text, style)).max(room.x);
    (
        Rect {
            w: end - room.x,
            ..room
        },
        unit_room,
    )
}

/// Writes `unit` in `style` and `ink` at the end of `room`, in the middle of its height, cut with
/// an ellipsis when `room` is narrower ([`unit_split`]); the room of the number before it.
pub(super) fn write_unit(
    canvas: &mut Canvas,
    text: &Text,
    room: Rect,
    (style, ink): (Style, Pixel),
    unit: &str,
) -> Rect {
    let (number, unit_room) = unit_split(text, style, room, unit);
    if !unit.is_empty() {
        let top = text.centred(style, unit_room.y, unit_room.h);
        Words::write_at(
            canvas,
            text,
            (unit_room.x, top),
            (style, ink),
            unit,
            (unit_room.w, Cut::End),
        );
    }
    number
}

/// The band of an axis of `color` on the start edge of the field at `rect`, following its rounded
/// corners; both faded when the field cannot be played. Never past the field, however narrow.
fn draw_axis_band(canvas: &mut Canvas, look: &Look, rect: Rect, (color, disabled): (Pixel, bool)) {
    let radius = look.radius_small;
    let corner = rect.span_x(rect.x, TWICE * radius + look.axis_band);
    paint::rounded(
        canvas,
        corner,
        radius,
        Some(look.faded(color, disabled)),
        None,
    );
    let inside = rect
        .inset_y(look.edge)
        .span_x(rect.x + look.axis_band, TWICE * radius + look.axis_band);
    paint::rounded(
        canvas,
        inside,
        (radius - look.axis_band).max(0),
        Some(look.faded(look.surface, disabled)),
        None,
    );
}

/// `value` written with the decimals of `spec` and the separator of `look`.
pub fn format(value: f64, spec: &NumberSpec, look: &Look) -> Small {
    let mut written = Small::new();
    if write_number(&mut written, value, spec.decimals, look.decimal).is_err() {
        return Small::new();
    }
    let digits = written.as_str();
    if !spec.trimmed || !digits.contains(look.decimal) || digits.contains('e') {
        return written;
    }
    let digits = digits.trim_end_matches('0').trim_end_matches(look.decimal);
    let mut trimmed = Small::new();
    if std::fmt::Write::write_str(&mut trimmed, digits).is_err() {
        return written;
    }
    trimmed
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{canvas, changed_box, look, text};
    use super::super::{NumberField, NumberSpec, Rect};
    use crate::canvas::Canvas;

    /// A field of an axis narrower than its two rounded corners and its band: the band stays
    /// within the field. Fault caught: the coloured corner kept its width and painted past the
    /// end of the field.
    #[test]
    fn the_band_of_an_axis_stays_within_a_narrow_field() {
        let (look, text) = (look(2.0), text(2.0));
        let narrow = look.radius_small + look.axis_band;
        let rect = Rect::new(10, 10, narrow, look.control);
        let spec = NumberSpec::new(0.1, 2).axis([200, 40, 40, 255]);
        let mut field = NumberField::new(1.0);
        let blank = canvas(80, 80);
        let mut sheet = canvas(80, 80);
        field.draw(&mut sheet, &text, &look, &spec, rect);
        let Some(changed) = changed_box(&blank, &sheet) else {
            panic!("the field draws nothing");
        };
        assert!(changed.within(&rect), "{changed:?} out of {rect:?}");
    }

    #[test]
    fn a_number_shows_its_unit_and_draws_again_without_allocating() {
        let (look, text) = (look(2.0), text(2.0));
        let rect = Rect::new(10, 10, 240, look.control);
        let (width, height) = (260, 80);
        let plain = NumberSpec::new(0.1, 2).within(0.0, 100.0);
        let timed = plain.unit("ms");
        // The unit lies at the end of the field, inside its padding.
        let unit_width = text.width(look.value_style, "ms");
        let end = rect.right() - look.input_padding;
        let place = Rect::new(end - unit_width, rect.y, unit_width, rect.h);
        let mut field = NumberField::new(12.5);
        let drawn = |spec: &NumberSpec, field: &mut NumberField, boxed: bool| {
            let mut sheet = canvas(width, height);
            if boxed {
                field.draw_box(&mut sheet, (&text, &look), spec, rect);
            } else {
                field.draw(&mut sheet, &text, &look, spec, rect);
            }
            sheet
        };
        for boxed in [false, true] {
            let alone = drawn(&plain, &mut field, boxed);
            let Some(changed) = changed_box(&alone, &drawn(&timed, &mut field, boxed)) else {
                panic!("the field draws no unit (boxed: {boxed})");
            };
            assert!(changed.within(&place), "{changed:?} out of {place:?}");
        }
        // Typed, the unit stays at the end, and the text typed has the room before it.
        field.start_typing(&timed, &look);
        let alone = drawn(&plain, &mut field, false);
        let changed = changed_box(&alone, &drawn(&timed, &mut field, false));
        assert!(
            changed.is_some_and(|changed| changed.within(&place)),
            "{changed:?} typed"
        );
        assert!(field.give_up());

        // Drawn again, nothing is allocated.
        let mut sheet = canvas(width, height);
        let mut draw_all = |sheet: &mut Canvas| {
            field.draw(sheet, &text, &look, &timed, rect);
            field.draw_box(sheet, (&text, &look), &timed, rect);
        };
        draw_all(&mut sheet);
        let counted = allocation_counter::measure(|| draw_all(&mut sheet));
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }
}
