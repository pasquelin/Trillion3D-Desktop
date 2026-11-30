//! The field of a vector: its values side by side in equal columns, a gap between them, each the
//! field of a number with the band of its axis (x red, y green, z blue) and its letter kept for
//! who does not see the color. A link, when asked, keeps the proportions: one value changed, the
//! others follow by the same ratio. Tab validates a value and types the next.
//!
//! In a line of property ([`VectorField::event_line`], [`VectorField::draw_line`]) the values
//! take the control and the column of actions at the end holds the link and the button that puts
//! back the defaults, played only while a value differs from its default.

use super::property::{PropertyLine, ResetButton};
use super::{
    ButtonState, Cursor, Event, Intent, Key, Look, NumberField, NumberSpec, Rect, Shown,
    ToolButton, ToolHost,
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
    /// The link turned: whether the proportions are kept.
    Locked(bool),
    /// The values are put back to their defaults: read them from [`VectorField::values`].
    Reset,
}

/// The state of the field of a vector of three values, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct VectorField {
    /// The fields of the values.
    fields: [NumberField; 3],
    /// Whether the proportions are kept.
    pub(crate) locked: bool,
    /// The link, if the field has one.
    lock: Option<ButtonState>,
    /// The values at the start of the gesture or the typing on an axis while the proportions
    /// are kept: what the other axes follow, until it ends.
    base: Option<[f64; 3]>,
    /// The defaults the button at the end of a line puts back, if any.
    defaults: Option<[f64; 3]>,
    /// The button that puts back the defaults, in a line.
    reset: ResetButton,
}

impl VectorField {
    /// A field showing `values`, with a link if `with_lock`. Off the images: it allocates the
    /// storage of its fields.
    pub(crate) fn new(values: [f64; 3], with_lock: bool) -> Self {
        Self {
            fields: values.map(NumberField::new),
            locked: false,
            lock: with_lock.then(ButtonState::default),
            base: None,
            defaults: None,
            reset: ResetButton::default(),
        }
    }

    /// The same, `defaults` put back by the button at the end of its line.
    pub(crate) fn with_defaults(self, defaults: [f64; 3]) -> Self {
        Self {
            defaults: Some(defaults),
            ..self
        }
    }

    /// Whether a value differs from its default (none without defaults), the field played.
    fn differs(&self) -> bool {
        let disabled = self.fields.iter().any(|field| field.disabled);
        self.defaults
            .is_some_and(|defaults| !disabled && self.values() != defaults)
    }

    /// The fields of the values side by side in `rect`, a gap between them.
    fn columns(look: &Look, rect: Rect) -> [Rect; 3] {
        let width = (rect.w - 2 * look.gap) / 3;
        let field =
            |index: i64| Rect::new(rect.x + index * (width + look.gap), rect.y, width, rect.h);
        [field(0), field(1), field(2)]
    }

    /// The fields, the link and the button of the defaults in the line `line`: the link in the
    /// column of actions before the button, which is last.
    fn line_parts(&self, look: &Look, line: &PropertyLine) -> ([Rect; 3], Option<Rect>, Rect) {
        let last = (look.line_actions - 1).max(0);
        let lock = self.lock.map(|_| line.action(look, (last - 1).max(0)));
        (
            Self::columns(look, line.control),
            lock,
            line.action(look, last),
        )
    }

    /// What the pointer looks like over `point` in the line `line`: the hand over the link and
    /// over the button of the defaults (not allowed while nothing differs), the arrow elsewhere;
    /// over a value, ask its field.
    pub(crate) fn cursor_line(
        &self,
        look: &Look,
        line: &PropertyLine,
        point: (f32, f32),
    ) -> Cursor {
        let (fields, lock, reset) = self.line_parts(look, line);
        if reset.contains(point) {
            return Cursor::hand(!self.differs());
        }
        if lock.is_some_and(|lock| lock.contains(point)) {
            return Cursor::hand(self.lock.is_some_and(|state| state.disabled));
        }
        fields
            .iter()
            .zip(&self.fields)
            .find(|(rect, _)| rect.contains(point))
            .map_or(Cursor::Default, |(_, field)| field.cursor())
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

    /// Shows the value of the axis `axis` as `shown`: values that differ over what is chosen, or
    /// none, or inherited.
    pub(crate) fn set_shown(&mut self, axis: usize, shown: Shown) {
        if let Some(field) = self.fields.get_mut(axis) {
            field.shown = shown;
        }
    }

    /// Makes the whole field playable or not: its three values and its padlock.
    pub(crate) fn set_disabled(&mut self, disabled: bool) {
        for field in &mut self.fields {
            field.disabled = disabled;
        }
        if let Some(lock) = self.lock.as_mut() {
            lock.disabled = disabled;
        }
    }

    /// The axis whose value is being typed, if any.
    pub(crate) fn editing(&self) -> Option<usize> {
        self.fields.iter().position(NumberField::is_editing)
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
        (
            Self::columns(look, Rect::new(rect.x, rect.y, room, rect.h)),
            lock,
        )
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
        self.play(event, (fields, lock_rect, None), spec, (look, text))
    }

    /// Takes `event` for the field in the line `line`, each value of `spec` (its axis set here):
    /// the values in its control, the link and the button of the defaults in its column of
    /// actions.
    pub(crate) fn event_line(
        &mut self,
        event: Event<'_>,
        line: &PropertyLine,
        spec: &NumberSpec,
        (look, text): (&Look, &Text),
    ) -> VectorIntent {
        let (fields, lock, reset) = self.line_parts(look, line);
        self.play(event, (fields, lock, Some(reset)), spec, (look, text))
    }

    /// Takes `event` for the values at `fields`, the link at `lock_rect` and the button of the
    /// defaults at `reset_rect` if any.
    fn play(
        &mut self,
        event: Event<'_>,
        (fields, lock_rect, reset_rect): ([Rect; 3], Option<Rect>, Option<Rect>),
        spec: &NumberSpec,
        (look, text): (&Look, &Text),
    ) -> VectorIntent {
        let differs = self.differs();
        if let (Some(reset_rect), Some(defaults)) = (reset_rect, self.defaults)
            && event.is_pointer()
            && self.reset.event(event, reset_rect, differs) == Intent::Pressed
        {
            self.set(defaults);
            self.base = None;
            return VectorIntent::Reset;
        }
        if let (Some(state), Some(lock_rect)) = (self.lock.as_mut(), lock_rect)
            && event.is_pointer()
            && state.event(event, lock_rect) == Intent::Pressed
        {
            self.locked = !self.locked;
            self.base = None;
            return VectorIntent::Locked(self.locked);
        }
        let before = self.values();
        // Tab goes from one axis to the next, Shift and Tab to the one before; past the ends, the
        // focus leaves the field, for the caller to move.
        let tabbed = match event {
            Event::Key(Key::Tab, mods) => self.editing().and_then(|axis| {
                if mods.shift {
                    axis.checked_sub(1)
                } else {
                    Some(axis + 1).filter(|next| *next < self.fields.len())
                }
            }),
            _ => None,
        };
        let mut meant = VectorIntent::None;
        for (axis, (field, field_rect)) in self.fields.iter_mut().zip(fields).enumerate() {
            let axis_spec = Self::axis_spec(spec, look, axis);
            let intent = field.event(event, field_rect, &axis_spec, look, text);
            if intent != Intent::None && meant == VectorIntent::None {
                meant = VectorIntent::Axis(axis, intent);
            }
        }
        if let Some(next) = tabbed
            && self.editing().is_none()
        {
            self.fields[next].start_typing(&Self::axis_spec(spec, look, next), look);
        }
        if let (true, VectorIntent::Axis(axis, intent)) = (self.locked, meant) {
            // The others follow the values at the start of the gesture or of the typing, never
            // the last step: no rounding piles up, a value passing by zero loses nothing, and
            // Escape puts them back.
            let base = *self.base.get_or_insert(before);
            let scaled = |other: usize, value: f64| {
                if base[axis] == 0.0 {
                    base[other]
                } else {
                    spec.constrain(base[other] * value / base[axis])
                }
            };
            let follow = match intent {
                Intent::Changed(value) | Intent::Committed(value) => Some(value),
                Intent::Cancelled(_) => None,
                _ => return meant,
            };
            for (other, field) in self.fields.iter_mut().enumerate() {
                if other != axis {
                    field.set(follow.map_or(base[other], |value| scaled(other, value)));
                }
            }
            if !matches!(intent, Intent::Changed(_)) {
                self.base = None;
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
        self.paint(canvas, (text, look), spec, (fields, lock_rect));
    }

    /// Draws the field in the line `line`, each value of `spec` (its axis set here): the values
    /// in its control, the link and the button of the defaults in its column of actions. The name
    /// of the line is the caller's ([`PropertyLine::draw_label`]).
    pub(crate) fn draw_line(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        spec: &NumberSpec,
        line: &PropertyLine,
    ) {
        let (fields, lock, reset) = self.line_parts(look, line);
        self.paint(canvas, (text, look), spec, (fields, lock));
        if self.defaults.is_some() {
            let differs = self.differs();
            self.reset.draw_kept(canvas, (text, look), reset, differs);
        }
    }

    /// Draws the values at `fields` and the link at `lock_rect`, if any.
    fn paint(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        spec: &NumberSpec,
        (fields, lock_rect): ([Rect; 3], Option<Rect>),
    ) {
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
                Icon::Link
            } else {
                Icon::LinkOff
            };
            ToolButton::draw_kept(
                canvas,
                (text, look),
                (ToolHost::Row, icon),
                (lock_rect.x, lock_rect.y),
                state,
                (self.locked, false, None),
            );
        }
    }
}
