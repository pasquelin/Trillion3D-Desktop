//! A form drawn from a schema (the settings of the engine, the details of a thing the editor knows
//! only by its description): one line of property per field, its name in the column of names
//! (starred when the field is required), its control the one the editor draws for its kind (a
//! switch, a number with its slider when its bounds hold few enough steps, a line of text, a list,
//! a color), and the button that puts back its default at the end of the line. Nothing of its
//! own: every part is a control written elsewhere. Only the lines in view are played and drawn.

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
}

/// The value of `value` as a number, or zero.
fn number(value: FormValue<'_>) -> f64 {
    match value {
        FormValue::Number(number) => number,
        _ => 0.0,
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
                let value = values.get(index).copied().unwrap_or(field.default);
                match field.kind {
                    FormKind::Switch => {
                        Control::Switch(Toggle::new(), matches!(value, FormValue::On(true)))
                    }
                    FormKind::Number(spec) => {
                        let rail = slider_of(&spec, most);
                        Control::Number(
                            NumberField::new(number(value)),
                            rail.map(|rail| (Slider::default(), rail)),
                        )
                    }
                    FormKind::Text(capacity) => {
                        let typed = match value {
                            FormValue::Text(typed) => typed,
                            _ => "",
                        };
                        Control::Text(TextField::new(FieldKind::Text, typed, capacity))
                    }
                    FormKind::Choice(_) => {
                        let chosen = match value {
                            FormValue::Choice(chosen) => chosen,
                            _ => 0,
                        };
                        Control::Choice(Select::default(), chosen)
                    }
                    FormKind::Color => {
                        let color = match value {
                            FormValue::Color(color) => color,
                            _ => [0, 0, 0, 255],
                        };
                        Control::Color(Box::new(ColorField::new(color, None)))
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

    /// Takes `event` for the form at `rect` scrolled by `offset` of `fields`, what floats within
    /// `bounds`.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        fields: &[FormField<'_>],
        bounds: Rect,
    ) -> FormIntent {
        self.take(event, (text, look), (rect, offset), fields, Some(bounds))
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
        self.take(event, (text, look), (rect, offset), fields, None)
    }

    /// What the list or the picker of the field with the focus opens over the content, if one is
    /// open: its anchor the control of its line in the form at `rect` scrolled by `offset`.
    pub(crate) fn surface(
        &self,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        fields: &[FormField<'_>],
    ) -> Option<Surface> {
        let index = self.focus?;
        let rows = self.rows(look, (rect, offset), fields);
        let line = Self::line(look, &rows, index);
        match (self.controls.get(index)?, fields.get(index)?.kind) {
            (Control::Choice(select, chosen), FormKind::Choice(options)) => {
                select.surface((text, look), (options, *chosen))
            }
            (Control::Color(color), _) => color.surface(look, line.control),
            _ => None,
        }
    }

    /// Takes `event`, in the pixels of the surface of the field with the focus (`size` large).
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        fields: &[FormField<'_>],
        size: (i64, i64),
    ) -> FormIntent {
        let Some(index) = self.focus else {
            return FormIntent::None;
        };
        let kind = fields.get(index).map(|field| field.kind);
        let intent = match (self.controls.get_mut(index), kind) {
            (Some(Control::Choice(select, chosen)), Some(FormKind::Choice(options))) => {
                match select.event_surface(event, look, (options, *chosen), size) {
                    Intent::Chosen(value) => {
                        *chosen = value;
                        Intent::Committed(0.0)
                    }
                    _ => Intent::None,
                }
            }
            (Some(Control::Color(color)), _) => {
                match color.event_surface(event, (text, look), size) {
                    ColorIntent::Changed(_) => Intent::Changed(0.0),
                    ColorIntent::Cancelled(_) => Intent::Cancelled(0.0),
                    ColorIntent::Committed(_) => Intent::Committed(0.0),
                    _ => Intent::None,
                }
            }
            _ => Intent::None,
        };
        Self::meant(index, intent)
    }

    /// Draws the list or the picker of the field with the focus at (0, 0) of the canvas of its
    /// surface, `size` large.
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
        match (self.controls.get_mut(index), kind) {
            (Some(Control::Choice(select, chosen)), Some(FormKind::Choice(options))) => {
                select.draw_surface(canvas, (text, look), (options, *chosen), size);
            }
            (Some(Control::Color(color)), _) => color.draw_surface(canvas, (text, look), size),
            _ => {}
        }
    }

    /// Takes `event` for the form, what floats drawn in its window within `bounds`, or in a
    /// surface of its own when `None`.
    fn take(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        fields: &[FormField<'_>],
        bounds: Option<Rect>,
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
                left_with = self.play(
                    left,
                    Event::FocusLost,
                    (text, look),
                    (&rows, fields),
                    bounds,
                );
            }
            self.focus = Some(index);
        }
        let meant = self.take_focused(event, (text, look), (&rows, fields), bounds);
        if meant == FormIntent::None {
            left_with
        } else {
            meant
        }
    }

    /// Takes `event` once the focus is where it goes: the keys to the field with the focus, the
    /// pointer to what floats first, then to the lines in view.
    fn take_focused(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rows, fields): (&Rows, &[FormField<'_>]),
        bounds: Option<Rect>,
    ) -> FormIntent {
        let rows = *rows;
        if !event.is_pointer() {
            return match self.focus {
                Some(index) => self.play(index, event, (text, look), (&rows, fields), bounds),
                None => FormIntent::None,
            };
        }
        // A list or a picker open floats over the lines under it: it takes the pointer first.
        if let Some(index) = self.focus
            && self.floats(index)
        {
            return self.play(index, event, (text, look), (&rows, fields), bounds);
        }
        let mut found = FormIntent::None;
        for index in rows.seen() {
            let intent = self.play(index, event, (text, look), (&rows, fields), bounds);
            if intent != FormIntent::None {
                found = intent;
            }
        }
        found
    }

    /// Whether the field at `index` has a list or a picker open.
    fn floats(&self, index: usize) -> bool {
        match self.controls.get(index) {
            Some(Control::Choice(select, _)) => select.is_open(),
            Some(Control::Color(field)) => field.is_open(),
            _ => false,
        }
    }

    /// Plays `event` on the field at `index`.
    fn play(
        &mut self,
        index: usize,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rows, fields): (&Rows, &[FormField<'_>]),
        bounds: Option<Rect>,
    ) -> FormIntent {
        let Some(field) = fields.get(index) else {
            return FormIntent::None;
        };
        let line = Self::line(look, rows, index);
        let differs = self.value(index) != Some(field.default);
        if event.is_pointer()
            && let Some(reset) = self.resets.get_mut(index)
            && reset.event(event, line.action(look, 1), differs) == Intent::Pressed
        {
            self.set(index, field.default);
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
                let choices = (options, *chosen);
                let intent = match bounds {
                    Some(bounds) => select.event(event, rect, (text, look), choices, bounds),
                    None => select.event_field(event, rect, choices),
                };
                match intent {
                    Intent::Chosen(value) => {
                        *chosen = value;
                        Intent::Committed(0.0)
                    }
                    other => other,
                }
            }
            (Control::Color(color), _) => match match bounds {
                Some(bounds) => color.event(event, rect, look, text, bounds),
                None => color.event_field(event, rect, look, text),
            } {
                ColorIntent::Changed(_) => Intent::Changed(0.0),
                ColorIntent::Cancelled(_) => Intent::Cancelled(0.0),
                ColorIntent::Committed(_) => Intent::Committed(0.0),
                _ => Intent::None,
            },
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
            let differs = self.value(index) != Some(field.default);
            if let Some(reset) = self.resets.get(index) {
                reset.draw(canvas, look, line.action(look, 1), differs);
            }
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
                (Control::Text(field), _) => field.draw(canvas, text, look, rect, ""),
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

    /// Draws what floats of the field that has the focus (its list, its picker), after
    /// everything else, within `bounds`.
    pub(crate) fn draw_floating(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, offset): (Rect, i64),
        fields: &[FormField<'_>],
        bounds: Rect,
    ) {
        let Some(index) = self.focus else {
            return;
        };
        let rows = self.rows(look, (rect, offset), fields);
        let line = Self::line(look, &rows, index);
        match (
            self.controls.get_mut(index),
            fields.get(index).map(|field| field.kind),
        ) {
            (Some(Control::Choice(select, chosen)), Some(FormKind::Choice(options))) => {
                select.draw_menu(canvas, text, look, (options, *chosen), bounds);
            }
            (Some(Control::Color(color)), _) => {
                color.draw_picker(canvas, text, look, line.control, bounds)
            }
            _ => {}
        }
    }
}
