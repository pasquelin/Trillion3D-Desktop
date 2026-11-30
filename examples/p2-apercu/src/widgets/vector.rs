//! The field of a vector: its values side by side in equal columns, a gap between them, each the
//! field of a number with the band of its axis (x red, y green, z blue) and its letter kept for
//! who does not see the color. A padlock, when asked, keeps the proportions: one value changed,
//! the others follow by the same ratio.

use super::{
    ButtonState, Event, Intent, Look, NumberField, NumberSpec, Rect, ToolButton, ToolHost,
};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::Text;

/// Fixed (format): the letters of the axes.
const LETTERS: [&str; 3] = ["X", "Y", "Z"];

/// What a field of a vector means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum VectorIntent {
    /// Nothing to do.
    None,
    /// The value of the axis at the index changed as its field says (the others followed if the
    /// proportions are kept: read them from [`VectorField::values`]).
    Axis(usize, Intent),
    /// The padlock turned: whether the proportions are kept.
    Locked(bool),
}

/// The state of the field of a vector of three values, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct VectorField {
    /// The fields of the values.
    fields: [NumberField; 3],
    /// Whether the proportions are kept.
    pub(crate) locked: bool,
    /// The padlock, if the field has one.
    lock: Option<ButtonState>,
}

impl VectorField {
    /// A field showing `values`, with a padlock if `with_lock`. Off the images: it allocates the
    /// storage of its fields.
    pub(crate) fn new(values: [f64; 3], with_lock: bool) -> Self {
        Self {
            fields: values.map(NumberField::new),
            locked: false,
            lock: with_lock.then(ButtonState::default),
        }
    }

    /// The values shown.
    pub(crate) fn values(&self) -> [f64; 3] {
        [
            self.fields[0].value(),
            self.fields[1].value(),
            self.fields[2].value(),
        ]
    }

    /// Shows `values` (from the caller), in the fields not being used.
    pub(crate) fn set(&mut self, values: [f64; 3]) {
        for (field, value) in self.fields.iter_mut().zip(values) {
            field.set(value);
        }
    }

    /// The field of each value and the padlock, in `rect`.
    fn parts(&self, look: &Look, rect: Rect) -> ([Rect; 3], Option<Rect>) {
        let lock = self.lock.map(|_| {
            let side = look.control_inline;
            Rect::new(
                rect.right() - side,
                rect.y + (rect.h - side) / 2,
                side,
                side,
            )
        });
        let room = lock.map_or(rect.w, |lock| rect.w - lock.w - look.gap);
        let width = (room - 2 * look.gap) / 3;
        let field =
            |index: i64| Rect::new(rect.x + index * (width + look.gap), rect.y, width, rect.h);
        ([field(0), field(1), field(2)], lock)
    }

    /// `spec` as the value of the axis `axis`: its band and its letter.
    fn axis_spec(spec: &NumberSpec, look: &Look, axis: usize) -> NumberSpec {
        spec.axis(look.axes[axis]).letter(LETTERS[axis])
    }

    /// Takes `event` for the field at `rect`, each value of `spec` (its axis set here).
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        spec: &NumberSpec,
        look: &Look,
        text: &Text,
    ) -> VectorIntent {
        let (fields, lock_rect) = self.parts(look, rect);
        if let (Some(state), Some(lock_rect)) = (self.lock.as_mut(), lock_rect)
            && event.is_pointer()
            && state.event(event, lock_rect) == Intent::Pressed
        {
            self.locked = !self.locked;
            return VectorIntent::Locked(self.locked);
        }
        let before = self.values();
        let mut meant = VectorIntent::None;
        for (axis, (field, field_rect)) in self.fields.iter_mut().zip(fields).enumerate() {
            let axis_spec = Self::axis_spec(spec, look, axis);
            let intent = field.event(event, field_rect, &axis_spec, look, text);
            if intent != Intent::None && meant == VectorIntent::None {
                meant = VectorIntent::Axis(axis, intent);
            }
        }
        if self.locked
            && let VectorIntent::Axis(axis, Intent::Changed(value) | Intent::Committed(value)) =
                meant
            && before[axis] != 0.0
        {
            let ratio = value / before[axis];
            for (other, field) in self.fields.iter_mut().enumerate() {
                if other != axis {
                    field.set(spec.constrain(before[other] * ratio));
                }
            }
        }
        meant
    }

    /// Draws the field at `rect`, each value of `spec` (its axis set here).
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        spec: &NumberSpec,
        rect: Rect,
    ) {
        let (fields, lock_rect) = self.parts(look, rect);
        for (axis, (field, field_rect)) in self.fields.iter_mut().zip(fields).enumerate() {
            field.draw(
                canvas,
                text,
                look,
                &Self::axis_spec(spec, look, axis),
                field_rect,
            );
        }
        if let (Some(state), Some(lock_rect)) = (self.lock.as_ref(), lock_rect) {
            let icon = if self.locked {
                Icon::Lock
            } else {
                Icon::LockOpen
            };
            ToolButton::draw(
                canvas,
                look,
                (ToolHost::Row, icon),
                (lock_rect.x, lock_rect.y),
                state,
                (self.locked, false, None),
            );
        }
    }
}
