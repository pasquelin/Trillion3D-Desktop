//! A form drawn from a schema (the settings of the engine, the details of a thing the editor knows
//! only by its description): one line of property per field, its name in the column of names
//! (starred when the field is required), its control the one the editor draws for its kind (a
//! switch, a number with its slider when its bounds hold few enough steps, a line of text), and
//! the button that puts back its default at the end of the line. Nothing of its own: every part
//! is a control written elsewhere. Only the lines in view are played and drawn.

use super::Cursor;
use super::paint;
use super::scroll::Rows;
use super::{
    ColorField, Event, FieldKind, Intent, Look, NumberField, NumberSpec, PropertyLine, Rect,
    ResetButton, Slider, SliderSpec, Small, TextField, Toggle,
};
use crate::canvas::{Canvas, Pixel};
use crate::text::Text;

/// The kind of a field of a schema, and what its control needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FormKind {
    /// On or off.
    Switch,
    /// A number; a slider beside it when it is bounded and its steps are few enough.
    Number(NumberSpec),
    /// A line of text, holding so many bytes.
    Text(usize),
    /// A colour: its swatch, which opens its picker, and its value in hexadecimal.
    Colour,
    /// A span between two numbers of `spec`, each written after its word (« from », « to »): the
    /// two halves of the control.
    Span(NumberSpec, [&'static str; 2]),
}

/// A value of a field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FormValue<'a> {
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
pub(crate) struct FormField<'a> {
    /// Its name, from the table of labels.
    pub(crate) name: &'a str,
    /// Its kind.
    pub(crate) kind: FormKind,
    /// Whether the schema requires it: its name is starred.
    pub(crate) required: bool,
    /// Its default.
    pub(crate) default: FormValue<'a>,
    /// Whether the preview cannot apply it yet (`unbuilt`): shown at its place, greyed, played
    /// by nothing; its tooltip says so.
    pub(crate) unbuilt: bool,
}

/// What a form means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormIntent {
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
}

/// The control of a field, holding its value.
#[derive(Clone, Debug)]
enum Control {
    /// A switch, and whether on.
    Switch(Toggle, bool),
    /// A number, and its slider and what it moves over if it has one.
    Number(NumberField, Option<(Slider, SliderSpec)>),
    /// A line of text.
    Text(TextField),
    /// A colour.
    /// Kept apart: it holds its picker, far larger than the other controls.
    Colour(Box<ColorField>),
    /// A span: its start, its end.
    Span([NumberField; 2]),
}

/// The state of a form, kept by the caller: a control per field, holding its value.
#[derive(Clone, Debug)]
pub(crate) struct Form {
    /// The control of each field.
    controls: Vec<Control>,
    /// The button of each field that puts back its default.
    resets: Vec<ResetButton>,
    /// The field that takes the keys: the one pressed last.
    focus: Option<usize>,
}

/// Whether `value` is of the kind of the field `kind`.
fn fits(kind: FormKind, value: FormValue<'_>) -> bool {
    matches!(
        (kind, value),
        (FormKind::Switch, FormValue::On(_))
            | (FormKind::Number(_), FormValue::Number(_))
            | (FormKind::Text(_), FormValue::Text(_))
            | (FormKind::Colour, FormValue::Colour(_))
            | (FormKind::Span(..), FormValue::Span(..))
    )
}

/// The two halves of the control `control` of a span, a gap between them.
fn span_halves(look: &Look, control: Rect) -> [Rect; 2] {
    let half = ((control.w - look.gap) / 2).max(0);
    [
        Rect::new(control.x, control.y, half, control.h),
        Rect::new(control.right() - half, control.y, half, control.h),
    ]
}

impl<'a> FormField<'a> {
    /// Its default as its control holds it: the default of the schema when it is of the kind of
    /// the field, else the empty value of that kind (a schema that gives a text for a number
    /// shows nothing it did not mean); a number within its bounds.
    fn default_value(&self) -> FormValue<'a> {
        let value = if fits(self.kind, self.default) {
            self.default
        } else {
            match self.kind {
                FormKind::Switch => FormValue::On(false),
                FormKind::Number(_) => FormValue::Number(0.0),
                FormKind::Text(_) => FormValue::Text(""),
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

/// The slider of a number of `spec`, when it is bounded and its steps are at most `most`.
fn slider_of(spec: &NumberSpec, most: f64) -> Option<SliderSpec> {
    let span = spec.max - spec.min;
    let bounded = span.is_finite() && span > 0.0 && spec.step > 0.0;
    (bounded && span / spec.step <= most).then_some(SliderSpec {
        min: spec.min,
        max: spec.max,
        step: spec.step,
    })
}

impl Form {
    /// The form of `fields` holding `values` (one per field; a field with none holds its
    /// default), a number showing a slider up to the steps the look allows. Off the images: every
    /// control and its storage are made here.
    pub(crate) fn new(fields: &[FormField<'_>], values: &[FormValue<'_>], look: &Look) -> Self {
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
                        let rail = slider_of(&spec, most);
                        Control::Number(
                            NumberField::new(number),
                            rail.map(|rail| (Slider::default(), rail)),
                        )
                    }
                    (FormKind::Text(capacity), FormValue::Text(typed)) => {
                        Control::Text(TextField::new(FieldKind::Text, typed, capacity))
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
                        Control::Switch(Toggle::new(), matches!(value, FormValue::On(true)))
                    }
                }
            })
            .collect();
        Self {
            controls,
            resets: vec![ResetButton::default(); fields.len()],
            focus: None,
        }
    }

    /// The value the field at `index` holds.
    pub(crate) fn value(&self, index: usize) -> Option<FormValue<'_>> {
        Some(match self.controls.get(index)? {
            Control::Switch(_, on) => FormValue::On(*on),
            Control::Number(field, _) => FormValue::Number(field.value()),
            Control::Text(field) => FormValue::Text(field.text()),
            Control::Colour(field) => FormValue::Colour(field.color()),
            Control::Span([from, to]) => FormValue::Span(from.value(), to.value()),
        })
    }

    /// Puts `value` back in the field at `index` (an undo, a default).
    pub(crate) fn set(&mut self, index: usize, value: FormValue<'_>) {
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

    /// The lines of `fields` (those that have a control) in `rect` scrolled by `offset`.
    fn rows(&self, look: &Look, (rect, offset): (Rect, i64), fields: &[FormField<'_>]) -> Rows {
        Rows {
            view: rect,
            pitch: look.control + look.gap,
            count: fields.len().min(self.controls.len()),
            offset,
        }
    }

    /// The line of the field at `index`, its height a control.
    fn line(look: &Look, rows: &Rows, index: usize) -> PropertyLine {
        let place = rows.place(index);
        PropertyLine::at(look, Rect::new(place.x, place.y, place.w, look.control))
    }

    /// The slider and the number of a number with a slider, in `control`: the number at the end,
    /// the width of a readout.
    fn split(look: &Look, control: Rect) -> (Rect, Rect) {
        let width = look.readout_width.min(control.w);
        let number = Rect::new(control.right() - width, control.y, width, control.h);
        let slider = Rect::new(
            control.x,
            control.y,
            (number.x - look.gap - control.x).max(0),
            control.h,
        );
        (slider, number)
    }

    /// What the pointer looks like over `point` of the form at `rect` (scrolled by `offset`) of
    /// `fields`: over a control what it says (the double arrow over a number, the bar of text over
    /// a line of text, the hand over a switch, a slider), over the button of the default the hand
    /// (not allowed while the value is its default); the arrow elsewhere.
    pub(crate) fn cursor_at(
        &self,
        look: &Look,
        (rect, offset): (Rect, i64),
        (fields, point): (&[FormField<'_>], (f32, f32)),
    ) -> Cursor {
        let rows = self.rows(look, (rect, offset), fields);
        let Some((index, field)) = rows
            .at(point)
            .and_then(|index| Some((index, fields.get(index)?)))
        else {
            return Cursor::Default;
        };
        let line = Self::line(look, &rows, index);
        if field.unbuilt && point.0 >= line.control.x as f32 {
            return Cursor::NotAllowed;
        }
        if line.action(look, 1).contains(point) {
            return Cursor::hand(self.value(index) == Some(field.default_value()));
        }
        let control = line.control;
        match self.controls.get(index) {
            Some(Control::Switch(toggle, _))
                if Toggle::at_end(look, control, 0).contains(point) =>
            {
                toggle.cursor()
            }
            Some(Control::Number(number, slider)) if control.contains(point) => {
                let (rail, typed) = match slider {
                    Some(_) => Self::split(look, control),
                    None => (Rect::default(), control),
                };
                match slider {
                    Some((slider, _)) if rail.contains(point) => slider.cursor(),
                    _ if typed.contains(point) => number.cursor(),
                    _ => Cursor::Default,
                }
            }
            Some(Control::Text(text)) if control.contains(point) => text.cursor(),
            Some(Control::Colour(colour)) if control.contains(point) => colour.cursor(),
            Some(Control::Span(ends)) => span_halves(look, control)
                .iter()
                .zip(ends.iter())
                .find(|(half, _)| half.contains(point))
                .map_or(Cursor::Default, |(_, end)| end.cursor()),
            _ => Cursor::Default,
        }
    }

    /// Takes `event` of the window the form at `rect` (scrolled by `offset`) of `fields` is in.
    pub(crate) fn event_form(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        fields: &[FormField<'_>],
    ) -> FormIntent {
        let rows = self.rows(look, (rect, offset), fields);
        // What the field left ends with (a text or a number typed is validated): given when the
        // press on the other line means nothing itself; when it does (a slider that jumps), the
        // field left is final all the same and the caller reads every value at the release.
        let mut left_with = FormIntent::None;
        if let Event::Down(point, _) = event
            && let Some(index) = rows.at(point)
        {
            if self.focus != Some(index)
                && let Some(left) = self.focus
            {
                left_with = self.play(left, Event::FocusLost, (text, look), (&rows, fields));
            }
            self.focus = Some(index);
        }
        let meant = self.take_focused(event, (text, look), (&rows, fields));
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
        (text, look): (&Text, &Look),
        (rows, fields): (&Rows, &[FormField<'_>]),
    ) -> FormIntent {
        let rows = *rows;
        if !event.is_pointer() {
            return match self.focus {
                Some(index) => self.play(index, event, (text, look), (&rows, fields)),
                None => FormIntent::None,
            };
        }
        let mut found = FormIntent::None;
        for index in rows.seen() {
            let intent = self.play(index, event, (text, look), (&rows, fields));
            if intent != FormIntent::None {
                found = intent;
            }
        }
        found
    }

    /// Plays `event` on the field at `index`.
    fn play(
        &mut self,
        index: usize,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rows, fields): (&Rows, &[FormField<'_>]),
    ) -> FormIntent {
        let Some(field) = fields.get(index).filter(|field| !field.unbuilt) else {
            return FormIntent::None;
        };
        let line = Self::line(look, rows, index);
        let default = field.default_value();
        let differs = self.value(index) != Some(default);
        if event.is_pointer()
            && let Some(reset) = self.resets.get_mut(index)
            && reset.event(event, line.action(look, 1), differs) == Intent::Pressed
        {
            self.set(index, default);
            return FormIntent::Committed(index);
        }
        let Some(control) = self.controls.get_mut(index) else {
            return FormIntent::None;
        };
        let rect = line.control;
        let intent = match (control, field.kind) {
            (Control::Switch(toggle, on), _) => {
                let at = Toggle::at_end(look, rect, 0);
                match toggle.event(event, at, *on) {
                    Intent::Toggled(value) => {
                        *on = value;
                        Intent::Committed(0.0)
                    }
                    other => other,
                }
            }
            (Control::Number(number, slider), FormKind::Number(spec)) => {
                let (rail, typed) = match slider {
                    Some(_) => Self::split(look, rect),
                    None => (Rect::default(), rect),
                };
                let mut intent = number.event(event, typed, &spec, look, text);
                if let Some((slider, rail_spec)) = slider
                    && intent == Intent::None
                {
                    intent = slider.event(event, rail, look, rail_spec, number.value());
                    if let Intent::Changed(value) | Intent::Committed(value) = intent {
                        number.set(value);
                    }
                }
                intent
            }
            (Control::Text(field), _) => match field.event(event, rect, look, text) {
                Intent::Edited => Intent::Changed(0.0),
                Intent::Reverted => Intent::Cancelled(0.0),
                Intent::Submitted => Intent::Committed(0.0),
                other => other,
            },
            // Its value in hexadecimal is typed in place; its picker is the host's to open.
            (Control::Colour(field), _) => match field.event_field(event, rect, look, text) {
                super::ColorIntent::Changed(_) => Intent::Changed(0.0),
                super::ColorIntent::Committed(_) => Intent::Committed(0.0),
                super::ColorIntent::Cancelled(_) => Intent::Cancelled(0.0),
                _ => Intent::None,
            },
            (Control::Span(ends), FormKind::Span(spec, _)) => {
                let halves = span_halves(look, rect);
                let mut intent = Intent::None;
                for (end, half) in ends.iter_mut().zip(halves) {
                    let meant = end.event(event, half, &spec, look, text);
                    if meant != Intent::None {
                        intent = meant;
                    }
                }
                intent
            }
            _ => Intent::None,
        };
        Self::meant(index, intent)
    }

    /// What `intent` of the control of the field at `index` means for the form.
    fn meant(index: usize, intent: Intent) -> FormIntent {
        match intent {
            Intent::Changed(_) => FormIntent::Changed(index),
            Intent::Committed(_) => FormIntent::Committed(index),
            Intent::Cancelled(_) => FormIntent::Cancelled(index),
            _ => FormIntent::None,
        }
    }

    /// Draws the lines in view of the form at `rect` scrolled by `offset` of `fields`.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        fields: &[FormField<'_>],
    ) {
        let rows = self.rows(look, (rect, offset), fields);
        let before = paint::clip(canvas, rect);
        for index in rows.seen() {
            let field = fields[index];
            let line = Self::line(look, &rows, index);
            let mut name = Small::new();
            let starred = if field.required {
                use std::fmt::Write as _;
                // A name too long for the stack is drawn without its star rather than cut.
                write!(name, "{} *", field.name).map_or(field.name, |()| name.as_str())
            } else {
                field.name
            };
            line.draw_label(canvas, text, look, starred, None);
            let value = self.value(index);
            let differs = value != Some(field.default_value());
            if let Some(reset) = self.resets.get(index) {
                reset.draw_kept(canvas, (text, look), line.action(look, 1), differs);
            }
            let left_empty = field.left_empty(value);
            let rect = line.control;
            match (&mut self.controls[index], field.kind) {
                (Control::Switch(toggle, on), _) => {
                    toggle.draw(canvas, look, Toggle::at_end(look, rect, 0), *on);
                }
                (Control::Number(number, slider), FormKind::Number(spec)) => match slider {
                    Some((slider, rail_spec)) => {
                        let (rail, typed) = Self::split(look, rect);
                        slider.draw(canvas, look, rail, rail_spec, number.value());
                        number.draw(canvas, text, look, &spec, typed);
                    }
                    None => number.draw(canvas, text, look, &spec, rect),
                },
                (Control::Text(field), _) => {
                    // A field required left empty says so, except while it is being typed into.
                    field.alert = left_empty && !field.is_editing();
                    field.draw(canvas, text, look, rect, "");
                }
                (Control::Colour(field), _) => field.draw(canvas, text, look, rect),
                (Control::Span(ends), FormKind::Span(spec, words)) => {
                    for ((end, half), word) in
                        ends.iter_mut().zip(span_halves(look, rect)).zip(words)
                    {
                        end.draw(canvas, text, look, &spec.letter(word), half);
                    }
                }
                _ => {}
            }
            if field.unbuilt {
                // Greyed as what cannot be played, its control and its end: its name stays read.
                line.grey(canvas, look, look.panel);
            }
        }
        canvas.restore(before);
    }

    /// The lines in view of the form at `rect` scrolled by `offset` of `fields`, whole (from the
    /// name to the end of the actions), each cut to `rect`: the field's index and its line.
    pub(crate) fn lines_seen<'s>(
        &'s self,
        look: &'s Look,
        (rect, offset): (Rect, i64),
        fields: &'s [FormField<'_>],
    ) -> impl Iterator<Item = (usize, Rect)> + 's {
        let rows = self.rows(look, (rect, offset), fields);
        rows.seen().map(move |index| {
            let whole = Self::line(look, &rows, index).whole();
            let top = whole.y.max(rect.y);
            let bottom = whole.bottom().min(rect.bottom());
            (
                index,
                Rect::new(whole.x, top, whole.w, (bottom - top).max(0)),
            )
        })
    }
}
