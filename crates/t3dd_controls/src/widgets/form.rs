//! A form drawn from a schema (the settings of the engine, the properties of a thing the editor
//! knows only by its description): one line of property per field, its name in the column of names
//! (starred when the field is required), its control the one the editor draws for its kind (a
//! switch, a number, drawn as the box of a slider when its bounds hold few enough steps, a line of
//! text), and
//! the button that puts back its default at the end of the line. Nothing of its own: every part
//! is a control written elsewhere. Only the lines in view are played and drawn.
//!
//! A field refused (a field required left empty) says nothing until a sending of the form was
//! tried; from then on, and while it stays refused, a line of alert stands under it, its control
//! keeping the edge of any field: the web editor's form, validated on its sending, then again at
//! each change.

use super::Cursor;
use super::paint;
use super::property::draw_alert;
use super::{
    Checkbox, ColorField, Event, FieldKind, Intent, Look, NumberField, NumberSpec, PropertyLine,
    Rect, ResetButton, Small, TextField,
};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::{HALVES, SPAN_ENDS, TWICE};
use crate::text::Text;

/// Fixed (structure): the words of a span between two numbers: the word of each end (« from »,
/// « to ») and the unit.
pub const SPAN_WORDS: usize = 3;

/// The kind of a field of a schema, and what its control needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FormKind {
    /// On or off.
    Switch,
    /// A number; the box of a slider when it is bounded and its steps are few enough.
    Number(NumberSpec),
    /// A text, holding so many bytes, its box so many lines high. One line: a line of text beside
    /// its name, Enter asks for the form to be sent. More (a prompt): too wide for the column of
    /// the names, its name stands above it and its box takes the width of the line, with no
    /// button that puts back its default, Enter breaking a line (the web editor's `LongText`, a
    /// stacked `PropertyRow`).
    Text(usize, u8),
    /// A colour: its swatch, which opens its picker, and its value in hexadecimal.
    Colour,
    /// A span between two numbers of `spec` read as a sentence, « from \[256\] m to \[512\] m »: in
    /// each half of the control its word (« from », « to »), its number, its unit (the third word).
    Span(NumberSpec, [&'static str; SPAN_WORDS]),
}

/// A value of a field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FormValue<'a> {
    /// A switch.
    On(bool),
    /// A number.
    Number(f64),
    /// A text.
    Text(&'a str),
    /// A colour.
    Colour(Pixel),
    /// A span: where it starts, where it ends.
    Span(f64, f64),
}

/// A field of a schema.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormField<'a> {
    /// Its name, from the table of labels.
    pub name: &'a str,
    /// Its kind.
    pub kind: FormKind,
    /// Whether the schema requires it: its name is starred.
    pub required: bool,
    /// Its default.
    pub default: FormValue<'a>,
    /// Whether the engine cannot apply it yet (`unbuilt`): shown at its place, greyed, played
    /// by nothing; its tooltip says so.
    pub unbuilt: bool,
    /// The glyph of a tool of the line, in the first place of its end, before the button of the
    /// default (the eye that shows a stage of the HLOD), if it has one.
    pub tool: Option<Icon>,
}

/// What a form means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormIntent {
    /// Nothing to do.
    None,
    /// The field at the index changed, as typed or dragged: read it with [`Form::value`]; the
    /// step of undo stays open.
    Changed(usize),
    /// The field at the index is final: one step of undo.
    Committed(usize),
    /// The field at the index is put back to its value of before (Escape, a value validated
    /// unreadable): read it again; the step of undo opened by its changes closes with no step.
    Cancelled(usize),
    /// Enter in a line of text made its field final and asked for the form to be sent, and no
    /// field is refused: the caller sends it. Refused, the field is only final
    /// ([`FormIntent::Committed`]) and the refused fields say so.
    Sent,
}

/// The control of a field, holding its value.
#[derive(Clone, Debug)]
enum Control {
    /// On or off: a box to check at the start of the control, as the web editor's property that is
    /// on or off, and whether ticked.
    Switch(Checkbox, bool),
    /// A number, and whether it is drawn as the box of a slider.
    Number(NumberField, bool),
    /// A line of text.
    Text(TextField),
    /// A colour.
    /// Kept apart: it holds its picker, far larger than the other controls.
    Colour(Box<ColorField>),
    /// A span: its start, its end.
    Span([NumberField; SPAN_ENDS]),
}

/// The state of a form, kept by the caller: a control per field, holding its value.
#[derive(Clone, Debug)]
pub struct Form {
    /// The control of each field.
    controls: Vec<Control>,
    /// The button of each field that puts back its default.
    resets: Vec<ResetButton>,
    /// The field that takes the keys: the one pressed last.
    focus: Option<usize>,
    /// Whether a sending was tried: from then on a refused field says so under its line.
    tried: bool,
    /// The lines in view as an event found them, kept for the next: room for every field, made
    /// with the form.
    seen_lines: Vec<(usize, PropertyLine)>,
    /// The span whose far end a switch opens: the switch's index, the span's, and the word its far
    /// end reads while the switch is on (the last stage of the HLOD « infinite » at any distance).
    open_end: Option<(usize, usize, &'static str)>,
}

/// Where the lines of a form lie in its view: each field a control high, a gap after it, and
/// under a refused field the room of its line of alert.
#[derive(Clone, Copy, Debug)]
struct Lay {
    /// The view.
    view: Rect,
    /// The pixels the view is scrolled down.
    offset: i64,
    /// The height of a line.
    control: i64,
    /// The space after a line.
    gap: i64,
    /// The room a line of alert takes under its line: a line of its words and a gap.
    under: i64,
    /// Over a box of several lines: the height of its name, then the height of a line of its
    /// text and the room around its lines inside its frame.
    stacked: (i64, i64, i64),
}

impl Lay {
    /// The name of a field of `kind` and its box, if it stands above it: their heights.
    fn stacked(&self, kind: FormKind) -> Option<(i64, i64)> {
        let FormKind::Text(_, rows) = kind else {
            return None;
        };
        if !kind.stacks() {
            return None;
        }
        let (name, line, rim) = self.stacked;
        Some((name, i64::from(rows) * line + rim))
    }

    /// The height of the line of a field of `kind`: a control, or its name over its box.
    fn height(&self, kind: FormKind) -> i64 {
        self.stacked(kind)
            .map_or(self.control, |(name, area)| name + self.gap + area)
    }
}

impl FormKind {
    /// Whether its name stands above its control, which takes the width of the line and has no
    /// button that puts back its default.
    fn stacks(self) -> bool {
        matches!(self, Self::Text(_, rows) if rows > 1)
    }
}

/// Whether `value` is of the kind of the field `kind`.
fn fits(kind: FormKind, value: FormValue<'_>) -> bool {
    matches!(
        (kind, value),
        (FormKind::Switch, FormValue::On(_))
            | (FormKind::Number(_), FormValue::Number(_))
            | (FormKind::Text(..), FormValue::Text(_))
            | (FormKind::Colour, FormValue::Colour(_))
            | (FormKind::Span(..), FormValue::Span(..))
    )
}

/// The two halves of the control `control` of a span of `words` (from, to, unit), a gap between
/// them: in each, where its word starts, its number, where its unit starts. The word a gap before
/// its number, the unit half a gap after it, as the web editor's span.
fn span_halves(
    (text, look): (&Text, &Look),
    control: Rect,
    words: [&str; SPAN_WORDS],
) -> [(i64, Rect, i64); SPAN_ENDS] {
    let [first, second] = control.halves_apart(look.gap);
    let half = first.w;
    let unit = text.width(look.field_style, words[2]);
    let lay = |x: i64, word: &str| {
        let start = x + text.width(look.field_style, word) + look.gap;
        let end = x + half - unit - look.gap / HALVES;
        let number = Rect::new(start, control.y, (end - start).max(0), control.h);
        (x, number, number.right() + look.gap / HALVES)
    };
    [lay(first.x, words[0]), lay(second.x, words[1])]
}

impl<'a> FormField<'a> {
    /// Its default as its control holds it: the default of the schema when it is of the kind of
    /// the field, else the empty value of that kind (a schema that gives a text for a number
    /// shows nothing it did not mean); a number within its bounds.
    pub fn default_value(&self) -> FormValue<'a> {
        let value = if fits(self.kind, self.default) {
            self.default
        } else {
            match self.kind {
                FormKind::Switch => FormValue::On(false),
                FormKind::Number(_) => FormValue::Number(0.0),
                FormKind::Text(..) => FormValue::Text(""),
                FormKind::Colour => FormValue::Colour(Pixel::default()),
                FormKind::Span(..) => FormValue::Span(0.0, 0.0),
            }
        };
        self.bounded(value)
    }

    /// `value` within the bounds of the field: a number (each end of a span) on its step and in
    /// its bounds.
    fn bounded(&self, value: FormValue<'a>) -> FormValue<'a> {
        match (self.kind, value) {
            (FormKind::Number(spec), FormValue::Number(number)) => {
                FormValue::Number(spec.constrain(number))
            }
            (FormKind::Span(spec, _), FormValue::Span(from, to)) => {
                FormValue::Span(spec.constrain(from), spec.constrain(to))
            }
            _ => value,
        }
    }

    /// Whether `value` leaves the field required empty.
    fn left_empty(&self, value: Option<FormValue<'_>>) -> bool {
        self.required && matches!(value, Some(FormValue::Text("")))
    }
}

/// Whether a number of `spec` is drawn as the box of a slider: bounded, its steps at most `most`.
fn boxed(spec: &NumberSpec, most: f64) -> bool {
    let span = spec.max - spec.min;
    let bounded = span.is_finite() && span > 0.0 && spec.step > 0.0;
    bounded && span / spec.step <= most
}

impl Form {
    /// The form of `fields` holding `values` (one per field; a field with none holds its
    /// default), a number showing a slider up to the steps the look allows. Off the images: every
    /// control and its storage are made here.
    pub fn new(fields: &[FormField<'_>], values: &[FormValue<'_>], look: &Look) -> Self {
        let most = look.slider_most_steps;
        let controls = fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                // A value given of another kind than its field is the default's.
                let value = values
                    .get(index)
                    .copied()
                    .filter(|value| fits(field.kind, *value))
                    .map_or_else(|| field.default_value(), |value| field.bounded(value));
                match (field.kind, value) {
                    (FormKind::Number(spec), FormValue::Number(number)) => {
                        Control::Number(NumberField::new(number), boxed(&spec, most))
                    }
                    (FormKind::Text(capacity, _), FormValue::Text(typed)) => {
                        let kind = if field.kind.stacks() {
                            FieldKind::Lines
                        } else {
                            FieldKind::Text
                        };
                        Control::Text(TextField::new(kind, typed, capacity))
                    }
                    // Its default is put back by the button of the line, not by one of its own.
                    (_, FormValue::Colour(colour)) => {
                        Control::Colour(Box::new(ColorField::new(colour, None)))
                    }
                    (_, FormValue::Span(from, to)) => {
                        Control::Span([NumberField::new(from), NumberField::new(to)])
                    }
                    // The switch: the value fits its field, every other kind is above.
                    (_, value) => {
                        Control::Switch(Checkbox::new(), matches!(value, FormValue::On(true)))
                    }
                }
            })
            .collect();
        Self {
            controls,
            resets: vec![ResetButton::default(); fields.len()],
            focus: None,
            tried: false,
            seen_lines: Vec::with_capacity(fields.len()),
            open_end: None,
        }
    }

    /// Says which span's far end the switch at `switch` opens, and the word it then reads (in the
    /// language of the window: given again when it changes); none for no such span.
    pub fn set_open_end(&mut self, end: Option<(usize, usize, &'static str)>) {
        self.open_end = end;
    }

    /// The word the far end of the span at `index` reads instead of its number, while the switch
    /// that opens it is on.
    fn open_word(&self, index: usize) -> Option<&'static str> {
        let (switch, span, word) = self.open_end?;
        let on = matches!(self.controls.get(switch), Some(Control::Switch(_, true)));
        (on && span == index).then_some(word)
    }

    /// Tries to send the form of `fields`: whether no field is refused. From now on each refused
    /// field says so under its line, until what it holds is accepted.
    pub fn send(&mut self, fields: &[FormField<'_>]) -> bool {
        self.tried = true;
        !(0..self.controls.len()).any(|index| self.refused(fields, index))
    }

    /// Whether the field at `index` is refused and says so: a sending was tried and it is a
    /// required field left empty.
    fn refused(&self, fields: &[FormField<'_>], index: usize) -> bool {
        self.tried
            && fields
                .get(index)
                .is_some_and(|field| field.left_empty(self.value(index)))
    }

    /// The value the field at `index` holds.
    pub fn value(&self, index: usize) -> Option<FormValue<'_>> {
        Some(match self.controls.get(index)? {
            Control::Switch(_, on) => FormValue::On(*on),
            Control::Number(field, _) => FormValue::Number(field.value()),
            Control::Text(field) => FormValue::Text(field.text()),
            Control::Colour(field) => FormValue::Colour(field.color()),
            Control::Span([from, to]) => FormValue::Span(from.value(), to.value()),
        })
    }

    /// The field whose value is still being given, if one: a text or a number being typed or
    /// dragged, a colour whose picker is open or whose value is being typed. What every other
    /// field holds is final, whatever ended its edit (Tab, Enter, a press on another control, the
    /// end of a drag): the one way the caller reads what a form holds to keep.
    pub fn editing(&self) -> Option<usize> {
        let focus = self.focus?;
        let given = |field: &NumberField| field.is_editing() || field.is_pressed();
        let editing = match self.controls.get(focus)? {
            Control::Switch(..) => false,
            Control::Number(field, _) => given(field),
            Control::Text(field) => field.is_editing(),
            Control::Colour(field) => field.is_open() || field.is_typing(),
            Control::Span(ends) => ends.iter().any(given),
        };
        editing.then_some(focus)
    }

    /// Puts `value` back in the field at `index` (an undo, a default).
    pub fn set(&mut self, index: usize, value: FormValue<'_>) {
        match (self.controls.get_mut(index), value) {
            (Some(Control::Switch(_, on)), FormValue::On(value)) => *on = value,
            (Some(Control::Number(field, _)), FormValue::Number(value)) => field.set(value),
            (Some(Control::Text(field)), FormValue::Text(value)) => field.set(value),
            (Some(Control::Colour(field)), FormValue::Colour(value)) => field.set(value),
            (Some(Control::Span([start, end])), FormValue::Span(from, to)) => {
                start.set(from);
                end.set(to);
            }
            _ => {}
        }
    }

    /// Where the lines lie in `rect` scrolled by `offset`.
    fn lay((text, look): (&Text, &Look), (rect, offset): (Rect, i64)) -> Lay {
        Lay {
            view: rect,
            offset,
            control: look.control,
            gap: look.gap,
            under: text.line_height(look.menu_style) + look.gap,
            stacked: (
                text.line_height(look.form_style),
                text.line_height(look.field_style),
                TWICE * TextField::lines_rise(look),
            ),
        }
    }

    /// Each field of `fields` that has a control: its index, the top of its line from the top of
    /// the first and the height it takes with the gap after it (and its line of alert, refused).
    fn slots<'s>(
        &'s self,
        lay: Lay,
        fields: &'s [FormField<'_>],
    ) -> impl Iterator<Item = (usize, i64, i64)> + 's {
        let count = fields.len().min(self.controls.len());
        (0..count).scan(0_i64, move |top, index| {
            let alert = if self.refused(fields, index) {
                lay.under
            } else {
                0
            };
            let height = lay.height(fields[index].kind) + lay.gap + alert;
            let at = *top;
            *top += height;
            Some((index, at, height))
        })
    }

    /// The fields in view, wholly or in part (the only ones to read and draw): each with its line.
    fn seen<'s>(
        &'s self,
        (look, lay): (&'s Look, Lay),
        fields: &'s [FormField<'_>],
    ) -> impl Iterator<Item = (usize, PropertyLine)> + 's {
        let offset = lay.offset.max(0);
        self.slots(lay, fields)
            .skip_while(move |(_, top, height)| top + height <= offset)
            .take_while(move |(_, top, _)| *top < offset + lay.view.h.max(0))
            .map(move |(index, top, _)| (index, Self::line(look, lay, (top, fields[index].kind))))
    }

    /// The field under `point` and its line, if the point is in the view and a field is there.
    fn at(
        &self,
        (look, lay): (&Look, Lay),
        fields: &[FormField<'_>],
        point: (f32, f32),
    ) -> Option<(usize, PropertyLine)> {
        if !lay.view.contains(point) {
            return None;
        }
        let down = f64::from(point.1) - lay.view.y as f64 + lay.offset as f64;
        self.slots(lay, fields)
            .find(|(_, top, height)| down >= *top as f64 && down < (top + height) as f64)
            .map(|(index, top, _)| (index, Self::line(look, lay, (top, fields[index].kind))))
    }

    /// The line of the field at `index`, if it has one.
    fn line_of(
        &self,
        (look, lay): (&Look, Lay),
        fields: &[FormField<'_>],
        index: usize,
    ) -> Option<PropertyLine> {
        self.slots(lay, fields)
            .find(|(at, ..)| *at == index)
            .map(|(_, top, _)| Self::line(look, lay, (top, fields[index].kind)))
    }

    /// The control of the field at `index` of the form at `rect` scrolled by `offset` of
    /// `fields`, where a press plays it, if the field has one.
    pub fn control_of(
        &self,
        (text, look): (&Text, &Look),
        view: (Rect, i64),
        (fields, index): (&[FormField<'_>], usize),
    ) -> Option<Rect> {
        let lay = Self::lay((text, look), view);
        self.line_of((look, lay), fields, index)
            .map(|line| line.control)
    }

    /// Whether Enter breaks a line in the field with the focus: a box of several lines, edited.
    /// The edit goes on after it, where Enter ends any other.
    pub fn breaks_lines(&self) -> bool {
        self.focus
            .and_then(|index| self.controls.get(index))
            .is_some_and(|control| matches!(control, Control::Text(field) if field.breaks_lines()))
    }

    /// The line of a field of `kind` whose top lies `top` under the top of the first: a control
    /// high, or its name over its box.
    fn line(look: &Look, lay: Lay, (top, kind): (i64, FormKind)) -> PropertyLine {
        let y = lay.view.y + top - lay.offset;
        match lay.stacked(kind) {
            Some((name, area)) => {
                PropertyLine::stacked(Rect::new(lay.view.x, y, lay.view.w, name), (lay.gap, area))
            }
            None => PropertyLine::at(look, Rect::new(lay.view.x, y, lay.view.w, lay.control)),
        }
    }

    /// The height of the form of `fields`: its lines, each with its gap, and the lines of alert
    /// of the refused fields.
    pub fn height(&self, setup: (&Text, &Look), fields: &[FormField<'_>]) -> i64 {
        let lay = Self::lay(setup, (Rect::default(), 0));
        self.slots(lay, fields).map(|(.., height)| height).sum()
    }

    /// What the pointer looks like over `point` of the form at `rect` (scrolled by `offset`) of
    /// `fields`: over a control what it says (the double arrow over a number, the bar of text over
    /// a line of text, the hand over a switch, a slider), over the button of the default the hand
    /// (not allowed while the value is its default); the arrow elsewhere.
    pub fn cursor_at(
        &self,
        (text, look): (&Text, &Look),
        view: (Rect, i64),
        (fields, point): (&[FormField<'_>], (f32, f32)),
    ) -> Cursor {
        let lay = Self::lay((text, look), view);
        let Some((index, line, field)) = self
            .at((look, lay), fields, point)
            .and_then(|(index, line)| Some((index, line, fields.get(index)?)))
        else {
            return Cursor::Default;
        };
        if field.unbuilt && point.0 >= line.control.x as f32 {
            return Cursor::NotAllowed;
        }
        if !field.kind.stacks() && line.action(look, 1).contains(point) {
            return Cursor::hand(self.value(index) == Some(field.default_value()));
        }
        let control = line.control;
        // A far end opened by its switch is a word, typed nowhere.
        let played = SPAN_ENDS - usize::from(self.open_word(index).is_some());
        match self.controls.get(index) {
            Some(Control::Switch(tick, _)) if Checkbox::at_start(look, control).contains(point) => {
                tick.cursor()
            }
            Some(Control::Number(number, _)) if control.contains(point) => number.cursor(),
            Some(Control::Text(text)) if control.contains(point) => text.cursor(),
            Some(Control::Colour(colour)) if control.contains(point) => {
                colour.cursor_at(look, control, point)
            }
            Some(Control::Span(ends)) => match field.kind {
                FormKind::Span(_, words) => span_halves((text, look), control, words)
                    .iter()
                    .zip(ends.iter())
                    .take(played)
                    .find(|((_, number, _), _)| number.contains(point))
                    .map_or(Cursor::Default, |(_, end)| end.cursor()),
                _ => Cursor::Default,
            },
            _ => Cursor::Default,
        }
    }

    /// Takes `event` of the window the form at `rect` (scrolled by `offset`) of `fields` is in.
    pub fn event_form(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        fields: &[FormField<'_>],
    ) -> FormIntent {
        let lay = Self::lay((text, look), (rect, offset));
        // What the field left ends with (a text or a number typed is validated): given when the
        // press on the other line means nothing itself; when it does (a slider that jumps), the
        // field left is final all the same and the caller reads every value at the release.
        let mut left_with = FormIntent::None;
        if let Event::Down(point, _) = event
            && let Some((index, _)) = self.at((look, lay), fields, point)
        {
            if self.focus != Some(index)
                && let Some(left) = self.focus
            {
                left_with = self.play_at(left, Event::FocusLost, (text, look, lay), fields);
            }
            self.focus = Some(index);
        }
        let meant = self.take_focused(event, (text, look, lay), fields);
        if meant == FormIntent::None {
            left_with
        } else {
            meant
        }
    }

    /// Takes `event` once the focus is where it goes: the keys to the field with the focus, the
    /// pointer to the lines in view.
    fn take_focused(
        &mut self,
        event: Event<'_>,
        (text, look, lay): (&Text, &Look, Lay),
        fields: &[FormField<'_>],
    ) -> FormIntent {
        if !event.is_pointer() {
            return match self.focus {
                Some(index) => self.play_at(index, event, (text, look, lay), fields),
                None => FormIntent::None,
            };
        }
        // Where each line in view lies before any of them plays: a line of alert that comes or
        // goes moves the lines under it only at the next event.
        let mut seen = std::mem::take(&mut self.seen_lines);
        seen.clear();
        seen.extend(self.seen((look, lay), fields));
        let mut found = FormIntent::None;
        for (index, line) in seen.iter().copied() {
            let intent = self.play(index, event, (text, look), (line, fields));
            if intent != FormIntent::None {
                found = intent;
            }
        }
        self.seen_lines = seen;
        found
    }

    /// Plays `event` on the field at `index`, wherever its line lies.
    fn play_at(
        &mut self,
        index: usize,
        event: Event<'_>,
        (text, look, lay): (&Text, &Look, Lay),
        fields: &[FormField<'_>],
    ) -> FormIntent {
        match self.line_of((look, lay), fields, index) {
            Some(line) => self.play(index, event, (text, look), (line, fields)),
            None => FormIntent::None,
        }
    }

    /// Plays `event` on the field at `index`, its line `line`.
    fn play(
        &mut self,
        index: usize,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (line, fields): (PropertyLine, &[FormField<'_>]),
    ) -> FormIntent {
        let Some(field) = fields.get(index).filter(|field| !field.unbuilt) else {
            return FormIntent::None;
        };
        let default = field.default_value();
        let differs = self.value(index) != Some(default);
        if event.is_pointer()
            && !field.kind.stacks()
            && let Some(reset) = self.resets.get_mut(index)
            && reset.event(event, line.action(look, 1), differs) == Intent::Pressed
        {
            self.set(index, default);
            return FormIntent::Committed(index);
        }
        let open = self.open_word(index).is_some();
        let Some(control) = self.controls.get_mut(index) else {
            return FormIntent::None;
        };
        let rect = line.control;
        let intent = match (control, field.kind) {
            (Control::Switch(tick, on), _) => {
                let at = Checkbox::at_start(look, rect);
                match tick.event(event, at, *on) {
                    Intent::Toggled(value) => {
                        *on = value;
                        Intent::Committed(0.0)
                    }
                    other => other,
                }
            }
            (Control::Number(number, true), FormKind::Number(spec)) => {
                number.event_box(event, rect, &spec, look, text)
            }
            (Control::Number(number, false), FormKind::Number(spec)) => {
                number.event(event, rect, &spec, look, text)
            }
            // Enter asks for the form to be sent (below).
            (Control::Text(field), _) => match field.event(event, rect, look, text) {
                Intent::Edited => Intent::Changed(0.0),
                Intent::Reverted => Intent::Cancelled(0.0),
                other => other,
            },
            // Its value in hexadecimal is typed in place; its picker is the host's to open.
            (Control::Colour(field), _) => match field.event_field(event, rect, look, text) {
                super::ColorIntent::Changed(_) => Intent::Changed(0.0),
                super::ColorIntent::Committed(_) => Intent::Committed(0.0),
                super::ColorIntent::Cancelled(_) => Intent::Cancelled(0.0),
                _ => Intent::None,
            },
            (Control::Span(ends), FormKind::Span(spec, words)) => {
                let halves = span_halves((text, look), rect, words);
                let mut intent = Intent::None;
                // A far end opened by its switch is a word, typed nowhere.
                let played = if open { 1 } else { ends.len() };
                for (end, (_, number, _)) in ends.iter_mut().zip(halves).take(played) {
                    let meant = end.event(event, number, &spec, look, text);
                    if meant != Intent::None {
                        intent = meant;
                    }
                }
                intent
            }
            _ => Intent::None,
        };
        // Enter, not the field left, which only makes it final.
        if intent == Intent::Submitted && matches!(event, Event::Key(super::Key::Enter, _)) {
            return if self.send(fields) {
                FormIntent::Sent
            } else {
                FormIntent::Committed(index)
            };
        }
        Self::meant(index, intent)
    }

    /// What `intent` of the control of the field at `index` means for the form.
    fn meant(index: usize, intent: Intent) -> FormIntent {
        match intent {
            Intent::Changed(_) => FormIntent::Changed(index),
            Intent::Committed(_) | Intent::Submitted => FormIntent::Committed(index),
            Intent::Cancelled(_) => FormIntent::Cancelled(index),
            _ => FormIntent::None,
        }
    }

    /// Draws the lines in view of the form at `rect` scrolled by `offset` of `fields`, `refusal`
    /// the words of the line of alert under a refused field.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        (fields, refusal): (&[FormField<'_>], &str),
    ) {
        let lay = Self::lay((text, look), (rect, offset));
        let before = paint::clip(canvas, rect);
        let mut seen = std::mem::take(&mut self.seen_lines);
        seen.clear();
        seen.extend(self.seen((look, lay), fields));
        for (index, line) in seen.iter().copied() {
            self.draw_line(canvas, (text, look), (index, line), (fields, refusal));
        }
        self.seen_lines = seen;
        canvas.restore(before);
    }

    /// Draws the field at `index` of `fields` on `line`, and its line of alert (of `refusal`)
    /// under it while it is refused.
    fn draw_line(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (index, line): (usize, PropertyLine),
        (fields, refusal): (&[FormField<'_>], &str),
    ) {
        let Some(field) = fields.get(index).copied() else {
            return;
        };
        if self.refused(fields, index) {
            // Under the whole line, from the start of its name, as the web editor's alert under
            // a field.
            let whole = line.whole();
            let top = whole.bottom() + look.gap;
            draw_alert(canvas, text, look, (whole.x, top), whole.w, refusal);
        }
        let mut name = Small::new();
        let starred = if field.required {
            use std::fmt::Write as _;
            // A name too long for the stack is drawn without its star rather than cut.
            write!(name, "{} *", field.name).map_or(field.name, |()| name.as_str())
        } else {
            field.name
        };
        let stacked = field.kind.stacks();
        if stacked {
            let name = line.label;
            super::draw_field_name(canvas, (text, look), ((name.x, name.y), name.w), starred);
        } else {
            line.draw_label(canvas, text, look, starred, None);
        }
        let differs = self.value(index) != Some(field.default_value());
        if let Some(reset) = self.resets.get(index).filter(|_| !stacked) {
            reset.draw_kept(canvas, (text, look), line.action(look, 1), differs);
        }
        if let Some(icon) = field.tool {
            let at = line.action(look, 0);
            super::ToolButton::draw_kept(
                canvas,
                (text, look),
                (super::ToolHost::Header, icon),
                (at.x, at.y),
                &super::ButtonState::default(),
                (false, false, None),
            );
        }
        let rect = line.control;
        let open_word = self.open_word(index);
        match (&mut self.controls[index], field.kind) {
            (Control::Switch(tick, on), _) => {
                tick.draw(canvas, (text, look), Checkbox::at_start(look, rect), *on);
            }
            (Control::Number(number, true), FormKind::Number(spec)) => {
                number.draw_box(canvas, (text, look), &spec, rect);
            }
            (Control::Number(number, false), FormKind::Number(spec)) => {
                number.draw(canvas, text, look, &spec, rect);
            }
            (Control::Text(field), _) => field.draw(canvas, text, look, rect, ""),
            (Control::Colour(field), _) => field.draw(canvas, text, look, rect),
            (Control::Span(ends), FormKind::Span(spec, words)) => {
                let top = text.centred(look.field_style, rect.y, rect.h);
                let halves = span_halves((text, look), rect, words);
                let open = open_word.map(|word| (word, halves[1].0));
                let shown = if open.is_some() { 1 } else { ends.len() };
                if let Some((word, start)) = open {
                    // Its far end reads the word, muted, after the word before it.
                    let room = (rect.right() - start).max(0);
                    let before = text.width(look.field_style, words[1]) + look.gap;
                    text.draw_within(
                        canvas,
                        (start, top),
                        look.field_style,
                        look.muted,
                        words[1],
                        room,
                        crate::text::Cut::End,
                    );
                    text.draw_within(
                        canvas,
                        (start + before, top),
                        look.field_style,
                        look.text,
                        word,
                        (room - before).max(0),
                        crate::text::Cut::End,
                    );
                }
                let ends = ends.iter_mut().zip(halves).zip(words).take(shown);
                for ((end, (start, number, unit)), word) in ends {
                    // The word and the unit muted, around the number, as the web editor's span.
                    let muted = |canvas: &mut Canvas, x: i64, words: &str, room: i64| {
                        text.draw_within(
                            canvas,
                            (x, top),
                            look.field_style,
                            look.muted,
                            words,
                            room,
                            crate::text::Cut::End,
                        );
                    };
                    muted(canvas, start, word, (number.x - start).max(0));
                    end.draw(canvas, text, look, &spec, number);
                    muted(canvas, unit, words[2], (rect.right() - unit).max(0));
                }
            }
            _ => {}
        }
        if field.unbuilt {
            // Greyed as what cannot be played, its control and its end: its name stays read.
            line.grey(canvas, look, look.panel);
        }
    }

    /// The lines in view of the form at `rect` scrolled by `offset` of `fields`, whole (from the
    /// name to the end of the actions), each cut to `rect`: the field's index and its line, written
    /// in their order into `into`, as many as it holds. Gives how many were written. No allocation.
    pub fn lines_seen(
        &self,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        fields: &[FormField<'_>],
        into: &mut [(usize, Rect)],
    ) -> usize {
        let lay = Self::lay((text, look), (rect, offset));
        let seen = self.seen((look, lay), fields).map(|(index, line)| {
            let whole = line.whole();
            let top = whole.y.max(rect.y);
            let bottom = whole.bottom().min(rect.bottom());
            (
                index,
                Rect::new(whole.x, top, whole.w, (bottom - top).max(0)),
            )
        });
        let mut written = 0;
        for (line, slot) in seen.zip(into.iter_mut()) {
            *slot = line;
            written += 1;
        }
        written
    }
}
