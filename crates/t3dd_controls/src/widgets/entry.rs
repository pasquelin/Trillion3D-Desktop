//! One value typed or dragged in its frame, whatever it holds: a number, a text, or the digits of
//! a number no field of a number writes (a rate `24000/1001`, a whole number of 64 bits), its unit
//! at its end. The one field a line of a list and a value that may be absent both place: it is the
//! field of a number or the field of a text, never another.

use super::number::{unit_split, write_unit};
use super::{
    Cursor, Event, FieldKind, Intent, Look, NumberField, NumberSpec, Rect, TextField, paint,
};
use crate::canvas::Canvas;
use crate::text::Text;

/// What an entry holds and how it is typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EntrySpec {
    /// A number, dragged or typed.
    Number(NumberSpec),
    /// A text of at most so many bytes.
    Text {
        /// The bytes it holds.
        bytes: usize,
    },
    /// The digits of a number written as a text (a rate, a whole number of 64 bits): only what a
    /// number holds is typed.
    Digits {
        /// The bytes it holds.
        bytes: usize,
        /// Its unit, written muted at the end of the field (none when empty).
        unit: &'static str,
    },
}

/// The value of an entry.
#[derive(Clone, Debug, PartialEq)]
pub enum EntryValue {
    /// Of [`EntrySpec::Number`].
    Number(f64),
    /// Of [`EntrySpec::Text`] and [`EntrySpec::Digits`].
    Text(String),
}

/// What an event did to an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EntryIntent {
    /// Nothing ended.
    None,
    /// A typing or a drag ended on another value.
    Given,
    /// A typing ended on the value it began with.
    Kept,
    /// A typing was given up: the value it began with is back.
    GivenUp,
}

/// The field of the kind of an entry.
#[derive(Clone, Debug)]
enum Field {
    Number(NumberField),
    Text(TextField),
}

/// The state of an entry, kept by the control that places it.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    field: Field,
}

/// The room of the digits in the frame of a field at `rect`, and that of their unit after them.
fn digits_room(rect: Rect, (text, look): (&Text, &Look), unit: &str) -> Rect {
    unit_split(
        text,
        look.value_style,
        rect.inset_x(look.input_padding),
        unit,
    )
    .0
}

impl Entry {
    /// An entry of `spec`, empty, or at the value nearest to zero for a number. Off the images: it
    /// allocates the storage of its text.
    pub(super) fn new(spec: &EntrySpec) -> Self {
        Self {
            field: match *spec {
                EntrySpec::Number(number) => Field::Number(NumberField::new(number.constrain(0.0))),
                EntrySpec::Text { bytes } => {
                    Field::Text(TextField::new(FieldKind::Text, "", bytes))
                }
                EntrySpec::Digits { bytes, .. } => {
                    Field::Text(TextField::new(FieldKind::Bare, "", bytes))
                }
            },
        }
    }

    /// Shows `value`, unless it is being used; a value of another kind changes nothing.
    pub(super) fn set(&mut self, value: &EntryValue) {
        match (&mut self.field, value) {
            (Field::Number(field), EntryValue::Number(number)) => field.set(*number),
            (Field::Text(field), EntryValue::Text(words)) => field.set_whole(words),
            _ => {}
        }
    }

    /// The value shown.
    pub(super) fn value(&self) -> EntryValue {
        match &self.field {
            Field::Number(field) => EntryValue::Number(field.value()),
            Field::Text(field) => EntryValue::Text(field.text().to_owned()),
        }
    }

    /// The value shown, in words.
    pub(super) fn words(&self) -> String {
        match &self.field {
            Field::Number(field) => field.value().to_string(),
            Field::Text(field) => field.text().to_owned(),
        }
    }

    /// Whether it holds nothing: a text without a letter. A number always holds one.
    pub(super) fn is_empty(&self) -> bool {
        matches!(&self.field, Field::Text(field) if field.text().is_empty())
    }

    /// Whether it is typed in.
    pub(super) fn is_editing(&self) -> bool {
        match &self.field {
            Field::Number(field) => field.is_editing(),
            Field::Text(field) => field.is_editing(),
        }
    }

    /// Whether the pointer holds it: a number pressed or dragged, not typed in.
    pub(super) fn is_held(&self) -> bool {
        matches!(&self.field, Field::Number(field) if field.is_pressed())
    }

    /// Begins its typing, all its text selected.
    pub(super) fn start(&mut self, spec: &EntrySpec, look: &Look) {
        match (&mut self.field, spec) {
            (Field::Number(field), EntrySpec::Number(number)) => field.start_typing(number, look),
            (Field::Text(field), _) if !field.disabled => field.start_selected(),
            _ => {}
        }
    }

    /// Its window got the focus back: typed in, it keeps the keys, all its text selected.
    pub(super) fn focus_back(&mut self) {
        match &mut self.field {
            Field::Number(field) => field.focus_back(),
            Field::Text(field) => field.focus_back(),
        }
    }

    /// Makes it inactive (`disabled`) or active again.
    pub(super) fn set_disabled(&mut self, disabled: bool) {
        match &mut self.field {
            Field::Number(field) => field.disabled = disabled,
            Field::Text(field) => field.disabled = disabled,
        }
    }

    /// What the pointer looks like over it.
    pub(super) fn cursor(&self) -> Cursor {
        match &self.field {
            Field::Number(field) => field.cursor(),
            Field::Text(field) => field.cursor(),
        }
    }

    /// Takes `event` for the entry of `spec` at `rect`.
    pub(super) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        spec: &EntrySpec,
        (text, look): (&Text, &Look),
    ) -> EntryIntent {
        let (intent, changed) = match (&mut self.field, spec) {
            (Field::Number(field), EntrySpec::Number(number)) => {
                let intent = field.event(event, rect, number, look, text);
                (intent, field.changed())
            }
            (Field::Text(field), EntrySpec::Digits { unit, .. }) => {
                field.set_style(look.value_style);
                field.take_numbers(look.decimal);
                let room = digits_room(rect, (text, look), unit);
                let intent = field.event_in(event, (rect, room), look, text);
                (intent, field.changed())
            }
            (Field::Text(field), _) => {
                let intent = field.event(event, rect, look, text);
                (intent, field.changed())
            }
            _ => return EntryIntent::None,
        };
        match intent {
            Intent::Submitted | Intent::Committed(_) if changed => EntryIntent::Given,
            Intent::Submitted | Intent::Committed(_) => EntryIntent::Kept,
            Intent::Reverted | Intent::Cancelled(_) => EntryIntent::GivenUp,
            _ => EntryIntent::None,
        }
    }

    /// Draws the entry of `spec` at `rect`.
    pub(super) fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        spec: &EntrySpec,
    ) {
        match (&mut self.field, spec) {
            (Field::Number(field), EntrySpec::Number(number)) => {
                field.draw(canvas, text, look, number, rect);
            }
            (Field::Text(field), EntrySpec::Digits { unit, .. }) => {
                let edge = field.is_editing().then_some(look.text);
                paint::field_frame(canvas, look, rect, field.disabled, edge);
                field.set_style(look.value_style);
                let ink = look.faded(look.muted, field.disabled);
                let inside = rect.inset_x(look.input_padding);
                let room = write_unit(canvas, text, inside, (look.value_style, ink), unit);
                field.draw_text(canvas, text, look, room, "");
            }
            (Field::Text(field), _) => field.draw(canvas, text, look, rect, ""),
            _ => {}
        }
    }
}
