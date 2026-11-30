//! A form drawn from a schema (the settings of the engine, the details of a thing the editor knows
//! only by its description): one line of property per field, its name in the column of names
//! (starred when the field is required), its control the one the editor draws for its kind (a
//! switch, a number with its slider when its bounds hold few enough steps, a line of text, a list,
//! a color), and the button that puts back its default at the end of the line. Nothing of its
//! own: every part is a control written elsewhere. Only the lines in view are played and drawn.

use super::Cursor;
use super::color::PickerWords;
use super::paint;
use super::scroll::Rows;
use super::surface::Surface;
use super::{
    ColorField, ColorIntent, Event, FieldKind, Intent, Look, NumberField, NumberSpec, PropertyLine,
    Rect, ResetButton, Select, Slider, SliderSpec, Small, TextField, Toggle,
};
use crate::canvas::{Canvas, Pixel};
use crate::text::Text;

/// The kind of a field of a schema, and what its control needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FormKind<'a> {
    /// On or off.
    Switch,
    /// A number; a slider beside it when it is bounded and its steps are few enough.
    Number(NumberSpec),
    /// A line of text, holding so many bytes.
    Text(usize),
    /// One of a closed list.
    Choice(&'a [&'a str]),
    /// A color.
    Color,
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
    /// The index of a choice.
    Choice(usize),
    /// A color.
    Color(Pixel),
}

/// A field of a schema.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FormField<'a> {
    /// Its name, from the table of labels.
    pub(crate) name: &'a str,
    /// Its kind.
    pub(crate) kind: FormKind<'a>,
    /// Whether the schema requires it: its name is starred.
    pub(crate) required: bool,
    /// Its default.
    pub(crate) default: FormValue<'a>,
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
    /// A list, and the choice.
    Choice(Select, usize),
    /// A color (its picker is large: held apart, so that the other fields stay small).
    Color(Box<ColorField>),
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
    /// The field of a color whose picker is open, in a window of its own: one at a time.
    picker: Option<usize>,
}

/// Fixed (format): the color of a field of a color whose schema gives none of its kind.
const NO_COLOR: Pixel = [0, 0, 0, 0];

/// Whether `value` is of the kind of the field `kind`.
fn fits(kind: FormKind<'_>, value: FormValue<'_>) -> bool {
    matches!(
        (kind, value),
        (FormKind::Switch, FormValue::On(_))
            | (FormKind::Number(_), FormValue::Number(_))
            | (FormKind::Text(_), FormValue::Text(_))
            | (FormKind::Choice(_), FormValue::Choice(_))
            | (FormKind::Color, FormValue::Color(_))
    )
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
                FormKind::Choice(_) => FormValue::Choice(0),
                FormKind::Color => FormValue::Color(NO_COLOR),
            }
        };
        self.bounded(value)
    }

    /// `value` within the bounds of the field: a number on its step and in its bounds.
    fn bounded(&self, value: FormValue<'a>) -> FormValue<'a> {
        match (self.kind, value) {
            (FormKind::Number(spec), FormValue::Number(number)) => {
                FormValue::Number(spec.constrain(number))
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
                    (FormKind::Choice(_), FormValue::Choice(chosen)) => {
                        Control::Choice(Select::default(), chosen)
                    }
                    (FormKind::Color, FormValue::Color(color)) => {
                        Control::Color(Box::new(ColorField::new(color, None)))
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
            picker: None,
        }
    }

    /// The value the field at `index` holds.
    pub(crate) fn value(&self, index: usize) -> Option<FormValue<'_>> {
        Some(match self.controls.get(index)? {
            Control::Switch(_, on) => FormValue::On(*on),
            Control::Number(field, _) => FormValue::Number(field.value()),
            Control::Text(field) => FormValue::Text(field.text()),
            Control::Choice(_, chosen) => FormValue::Choice(*chosen),
            Control::Color(field) => FormValue::Color(field.color()),
        })
    }

    /// Puts `value` back in the field at `index` (an undo, a default).
    pub(crate) fn set(&mut self, index: usize, value: FormValue<'_>) {
        match (self.controls.get_mut(index), value) {
            (Some(Control::Switch(_, on)), FormValue::On(value)) => *on = value,
            (Some(Control::Number(field, _)), FormValue::Number(value)) => field.set(value),
            (Some(Control::Text(field)), FormValue::Text(value)) => field.set(value),
            (Some(Control::Choice(_, chosen)), FormValue::Choice(value)) => *chosen = value,
            (Some(Control::Color(field)), FormValue::Color(value)) => field.set(value),
            _ => {}
        }
    }

    /// The first field of `fields` the schema requires and that is left empty: the caller refuses
    /// the form while there is one (its field shows its edge in the color of danger).
    pub(crate) fn missing(&self, fields: &[FormField<'_>]) -> Option<usize> {
        fields
            .iter()
            .enumerate()
            .find(|(index, field)| field.left_empty(self.value(*index)))
            .map(|(index, _)| index)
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

    /// What the list of the field with the focus opens over the content, if one is open.
    pub(crate) fn surface(
        &self,
        (text, look): (&Text, &Look),
        fields: &[FormField<'_>],
    ) -> Option<Surface> {
        let index = self.focus?;
        match (self.controls.get(index)?, fields.get(index)?.kind) {
            (Control::Choice(select, chosen), FormKind::Choice(options)) => {
                select.surface((text, look), (options, *chosen))
            }
            _ => None,
        }
    }

    /// Takes `event`, in the pixels of the surface of the list of the field with the focus
    /// (`size` large).
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        fields: &[FormField<'_>],
        size: (i64, i64),
    ) -> FormIntent {
        let Some(index) = self.focus else {
            return FormIntent::None;
        };
        let kind = fields.get(index).map(|field| field.kind);
        if let (Some(Control::Choice(select, chosen)), Some(FormKind::Choice(options))) =
            (self.controls.get_mut(index), kind)
            && let Intent::Chosen(value) =
                select.event_surface(event, look, (options, *chosen), size)
        {
            *chosen = value;
            return FormIntent::Committed(index);
        }
        FormIntent::None
    }

    /// Draws the list of the field with the focus at (0, 0) of the canvas of its surface, `size`
    /// large.
    pub(crate) fn draw_surface(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        fields: &[FormField<'_>],
        size: (i64, i64),
    ) {
        let Some(index) = self.focus else {
            return;
        };
        let kind = fields.get(index).map(|field| field.kind);
        if let (Some(Control::Choice(select, chosen)), Some(FormKind::Choice(options))) =
            (self.controls.get_mut(index), kind)
        {
            select.draw_surface(canvas, (text, look), (options, *chosen), size);
        }
    }

    /// The field of a color whose picker is open: the host shows it in a window of the editor of
    /// its own ([`ColorField::window_size`]), titled with the name of the field.
    pub(crate) fn picker(&self) -> Option<usize> {
        self.picker
    }

    /// The field of a color whose picker is open, and the field itself.
    fn picker_field(&mut self) -> Option<(usize, &mut ColorField)> {
        let index = self.picker?;
        match self.controls.get_mut(index)? {
            Control::Color(field) => Some((index, field)),
            _ => None,
        }
    }

    /// What `intent` of the field of a color at `index` means for the form.
    fn color_meant(index: usize, intent: ColorIntent) -> FormIntent {
        match intent {
            ColorIntent::Changed(_) => FormIntent::Changed(index),
            ColorIntent::Committed(_) => FormIntent::Committed(index),
            ColorIntent::Cancelled(_) => FormIntent::Cancelled(index),
            ColorIntent::None | ColorIntent::Opened | ColorIntent::Closed => FormIntent::None,
        }
    }

    /// What `intent` of the picker of the field at `index` means for the form; the picker closed,
    /// the form has none open.
    fn picked(&mut self, index: usize, intent: ColorIntent) -> FormIntent {
        if matches!(
            intent,
            ColorIntent::Committed(_) | ColorIntent::Cancelled(_) | ColorIntent::Closed
        ) {
            self.picker = None;
        }
        Self::color_meant(index, intent)
    }

    /// Takes `event`, in the pixels of the content of the window of the picker open (`size`
    /// large, `words` the words of its buttons).
    pub(crate) fn event_picker(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        window: ((i64, i64), PickerWords<'_>),
    ) -> FormIntent {
        let Some((index, field)) = self.picker_field() else {
            return FormIntent::None;
        };
        let intent = field.event_window(event, (text, look), window);
        self.picked(index, intent)
    }

    /// Closes the picker open keeping its color (its window closed by the system, the form gone):
    /// [`FormIntent::Committed`] when the color changed while it was open.
    pub(crate) fn close_picker(&mut self) -> FormIntent {
        let Some((index, field)) = self.picker_field() else {
            return FormIntent::None;
        };
        let intent = field.close_window();
        self.picked(index, intent)
    }

    /// Draws the content of the window of the picker open at (0, 0) of its canvas, `size` large,
    /// `words` the words of its buttons.
    pub(crate) fn draw_picker(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        window: ((i64, i64), PickerWords<'_>),
    ) {
        if let Some((_, field)) = self.picker_field() {
            field.draw_window(canvas, (text, look), window);
        }
    }

    /// What the pointer looks like over `point` of the form at `rect` (scrolled by `offset`) of
    /// `fields`: over a control what it says (the double arrow over a number, the bar of text over
    /// a line of text, the hand over a switch, a slider, a list, a color), over the button of the
    /// default the hand (not allowed while the value is its default); the arrow elsewhere.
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
            Some(Control::Choice(select, _)) if control.contains(point) => select.cursor(),
            Some(Control::Color(color)) if control.contains(point) => color.cursor(),
            _ => Cursor::Default,
        }
    }

    /// Takes `event` of the window the form at `rect` (scrolled by `offset`) of `fields` is in,
    /// what floats in a surface of its own.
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
    /// pointer to the field whose list is open first (a press away closes it), then to the lines
    /// in view.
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
        if let Some(index) = self.focus
            && self.floats(index)
        {
            return self.play(index, event, (text, look), (&rows, fields));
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

    /// Whether the field at `index` has a list open (the picker of a color, in a window of its
    /// own, leaves the form playable).
    fn floats(&self, index: usize) -> bool {
        matches!(self.controls.get(index), Some(Control::Choice(select, _)) if select.is_open())
    }

    /// Plays `event` on the field at `index`.
    fn play(
        &mut self,
        index: usize,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rows, fields): (&Rows, &[FormField<'_>]),
    ) -> FormIntent {
        let Some(field) = fields.get(index) else {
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
            (Control::Choice(select, chosen), FormKind::Choice(options)) => {
                match select.event_field(event, rect, (options, *chosen)) {
                    Intent::Chosen(value) => {
                        *chosen = value;
                        Intent::Committed(0.0)
                    }
                    other => other,
                }
            }
            (Control::Color(color), _) => {
                let intent = color.event_field(event, rect, look, text);
                return self.color_played(index, intent);
            }
            _ => Intent::None,
        };
        Self::meant(index, intent)
    }

    /// What `intent` of the field of a color at `index` means for the form: its picker opened
    /// closes the one of another field first, keeping its color (one open at a time).
    fn color_played(&mut self, index: usize, intent: ColorIntent) -> FormIntent {
        if intent != ColorIntent::Opened {
            return Self::color_meant(index, intent);
        }
        let closed = match self.picker {
            Some(other) if other != index => self.close_picker(),
            _ => FormIntent::None,
        };
        self.picker = Some(index);
        closed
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
                (Control::Choice(select, chosen), FormKind::Choice(options)) => {
                    let label = options.get(*chosen).copied().unwrap_or("");
                    select.draw(canvas, text, look, rect, label);
                }
                (Control::Color(color), _) => color.draw(canvas, text, look, rect),
                _ => {}
            }
        }
        canvas.restore(before);
    }
}
