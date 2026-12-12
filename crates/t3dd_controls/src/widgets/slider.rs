//! A slider: a rounded rail, filled with the accent up to a round thumb. A press on it moves the
//! thumb there and drags it; the release ends the gesture, one step of undo. The arrows step it
//! when the caller gives it the keys. The caller pairs it with the field of its number, read and
//! typed, at its end, or with its readout ([`Slider::draw_readout`]): its value, then its unit.

use super::number::{on_step, unit_width, write_unit};
use super::property::draw_figures;
use super::{Cursor, Event, Intent, Key, Look, NumberField, NumberSpec, Rect, paint};
use crate::canvas::Canvas;
use crate::numbers::{BACKWARD_F64, HALF, HALF_WIDE, HALVES, TWICE};
use crate::text::Text;

/// Fixed (math): how far from a whole number of steps a value may be, in steps, and still be on a
/// step: the error of rounding of a double divided by a step, far under any step a person sets.
const ON_STEP_SLACK: f64 = 1e-9;

/// What a slider moves over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderSpec {
    /// The value at its start.
    pub min: f64,
    /// The value at its end.
    pub max: f64,
    /// The step the value lands on (none when zero).
    pub step: f64,
    /// The unit its readout writes after the value (none when empty): words the caller keeps, in
    /// the language of the interface.
    pub unit: &'static str,
}

impl SliderSpec {
    /// A slider from `min` to `max`, landing on `step`, without unit.
    pub const fn new(min: f64, max: f64, step: f64) -> Self {
        Self {
            min,
            max,
            step,
            unit: "",
        }
    }

    /// The same, its readout writing `unit` after the value.
    pub const fn unit(self, unit: &'static str) -> Self {
        Self { unit, ..self }
    }

    /// The value at `t` of the way, on the step.
    fn at(&self, t: f64) -> f64 {
        let value = self.min + t.clamp(0.0, 1.0) * (self.max - self.min);
        self.within(value)
    }

    /// `value` on the step, counted from zero (the values a person reads: 0.25, never 0.251 on a
    /// slider whose start is 0.001), within the ends.
    fn within(&self, value: f64) -> f64 {
        on_step(value, self.step, 0.0).clamp(self.min.min(self.max), self.max.max(self.min))
    }

    /// The value `steps` steps from `now` on the steps counted from zero: from a value on a step,
    /// that many steps further; from a value between two (typed), the step next to it that way
    /// counts as the first. Its rounding error is taken away by [`Self::within`].
    fn step_from(&self, now: f64, steps: f64) -> f64 {
        let at = now / self.step;
        let base = if steps > 0.0 {
            (at + ON_STEP_SLACK).floor()
        } else {
            (at - ON_STEP_SLACK).ceil()
        };
        (base + steps) * self.step
    }

    /// How far along `value` is, 0 to 1.
    fn share(&self, value: f64) -> f64 {
        let span = self.max - self.min;
        if span == 0.0 {
            0.0
        } else {
            ((value - self.min) / span).clamp(0.0, 1.0)
        }
    }
}

/// The state of a slider, kept by the caller with its value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slider {
    /// Whether the thumb is dragged.
    dragging: bool,
    /// Whether it cannot be played.
    pub disabled: bool,
}

impl Slider {
    /// What the pointer looks like over it.
    pub fn cursor(&self) -> Cursor {
        Cursor::hand(self.disabled)
    }

    /// How far the center of the thumb travels on the slider at `rect`, in pixels: never below
    /// zero, the one bound of both ways (a value to a point, a point to a value).
    fn reach(look: &Look, rect: Rect) -> i64 {
        (rect.w - look.slider_thumb).max(0)
    }

    /// The value under the point `x` of the slider at `rect` holding `now`; `now` itself on a
    /// slider no wider than its thumb, where the thumb has no way to travel.
    fn value_at(look: &Look, rect: Rect, spec: &SliderSpec, (x, now): (f32, f64)) -> f64 {
        let reach = Self::reach(look, rect);
        if reach == 0 {
            return now;
        }
        spec.at((f64::from(x) - Self::first_center(look, rect)) / reach as f64)
    }

    /// The center across of the thumb at the start of the slider at `rect`: half a thumb in.
    fn first_center(look: &Look, rect: Rect) -> f64 {
        rect.x as f64 + look.slider_thumb as f64 * HALF_WIDE
    }

    /// The center across of the thumb at `value` on the slider at `rect`.
    fn center(look: &Look, rect: Rect, spec: &SliderSpec, value: f64) -> f64 {
        Self::first_center(look, rect) + spec.share(value) * Self::reach(look, rect) as f64
    }

    /// Takes `event` for the slider at `rect` whose thumb stands at `now`: its new value, and
    /// whether it is final.
    fn play(
        &mut self,
        event: Event<'_>,
        (rect, look, spec): (Rect, &Look, &SliderSpec),
        now: f64,
    ) -> Option<(f64, bool)> {
        if self.disabled {
            self.dragging = false;
            return None;
        }
        match event {
            Event::Down(point, _) if rect.contains(point) => {
                self.dragging = true;
                Some((Self::value_at(look, rect, spec, (point.0, now)), false))
            }
            Event::Move(point, _) if self.dragging => {
                let moved = Self::value_at(look, rect, spec, (point.0, now));
                (moved != now).then_some((moved, false))
            }
            Event::Up(point, _) | Event::Down(point, _) if self.dragging => {
                self.dragging = false;
                Some((Self::value_at(look, rect, spec, (point.0, now)), true))
            }
            Event::FocusLost if std::mem::take(&mut self.dragging) => Some((now, true)),
            Event::Key(key @ (Key::Left | Key::Right | Key::Up | Key::Down), mods) => {
                let factor = if mods.shift { look.shift_factor } else { 1.0 };
                let step = if spec.step > 0.0 {
                    spec.step
                } else {
                    (spec.max - spec.min) / look.slider_keyboard_steps
                };
                let sign = if matches!(key, Key::Right | Key::Up) {
                    1.0
                } else {
                    BACKWARD_F64
                };
                // At its end, a key moves nothing: no step of undo. On a step, to the next step
                // that way (from a value typed between two, the nearest that way).
                let moved = if spec.step > 0.0 {
                    spec.within(spec.step_from(now, sign * factor))
                } else {
                    spec.within(now + sign * step * factor)
                };
                (moved != now).then_some((moved, true))
            }
            _ => None,
        }
    }

    /// Takes `event` for the slider at `rect` holding `value`; gives [`Intent::Changed`] while it
    /// moves and [`Intent::Committed`] when it is let go (or stepped by a key).
    pub fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        look: &Look,
        spec: &SliderSpec,
        value: f64,
    ) -> Intent {
        match self.play(event, (rect, look, spec), value) {
            Some((moved, true)) => Intent::Committed(moved),
            Some((moved, false)) => Intent::Changed(moved),
            None => Intent::None,
        }
    }

    /// Draws the slider at `rect` holding `value`: its rail across the middle, its thumb at the
    /// value.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        rect: Rect,
        spec: &SliderSpec,
        value: f64,
    ) {
        let disabled = self.disabled;
        let rail_y = rect.centred_y(look.slider_rail);
        let rail = Rect::new(rect.x, rail_y, rect.w, look.slider_rail);
        let round = look.slider_rail / HALVES;
        paint::rounded(
            canvas,
            rail,
            round,
            Some(look.faded(look.surface, disabled)),
            None,
        );
        let center = Self::center(look, rect, spec, value);
        let filled = Rect::new(
            rect.x,
            rail_y,
            (center - rect.x as f64).round() as i64,
            look.slider_rail,
        );
        let accent = look.faded(look.accent, disabled);
        paint::rounded(canvas, filled, round, Some(accent), None);
        let middle = rect.centre().1 as f32;
        paint::disc(
            canvas,
            (center as f32, middle),
            look.slider_thumb as f32 * HALF,
            accent,
        );
    }

    /// Draws the readout of a slider of `spec` in the middle of `row`, ending at its end: `words`
    /// (its value, written by the caller) muted, digits of one width, then, if it has one, a space
    /// and its unit, muted in the style of a value: the space lies between the value and the unit;
    /// the three within the row, the value cut with an ellipsis first. The slider writes its unit; the panel that places it never does.
    pub fn draw_readout(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        row: Rect,
        spec: &SliderSpec,
        words: &str,
    ) {
        let value = write_unit(canvas, text, row, (look.value_style, look.muted), spec.unit);
        // The row is the readout's own room: its value takes all of it before its unit.
        let right = value.right();
        draw_figures(
            canvas,
            (text, look),
            row,
            (right, (right - row.x).max(0)),
            words,
        );
    }
}

/// A slider and, at its end, the field of its number: the pair a panel of properties shows, a
/// value dragged on the rail or typed exactly in the field, both showing the one value the field
/// holds. Its number ([`NumberSpec`]: bounds, step, decimals, unit) is the one spec of both: the
/// rail runs between its bounds on its step, the field writes its decimals and its unit.
#[derive(Debug)]
pub struct SliderField {
    slider: Slider,
    /// The field, which holds the value.
    pub field: NumberField,
}

impl SliderField {
    /// The pair holding `value`.
    pub fn new(value: f64) -> Self {
        Self {
            slider: Slider::default(),
            field: NumberField::new(value),
        }
    }

    /// The value it holds.
    pub fn value(&self) -> f64 {
        self.field.value()
    }

    /// It holds `value`.
    pub fn set(&mut self, value: f64) {
        self.field.set(value);
    }

    /// Whether neither part can be played.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.slider.disabled = disabled;
        self.field.disabled = disabled;
    }

    /// What the pointer looks like over the part at `point` of the pair at `rect`, its field
    /// `field` wide.
    pub fn cursor(&self, look: &Look, (rect, field): (Rect, i64), point: (f32, f32)) -> Cursor {
        let (_, room) = Self::parts(look, rect, field);
        if room.contains(point) {
            self.field.cursor()
        } else {
            self.slider.cursor()
        }
    }

    /// The width of a field that holds `widest`, the widest value of `spec` as the field writes it
    /// ([`super::number::format`]), and its unit, within the padding of a field: never less than
    /// `least`. Measured once, with the line that shows it, never at an image.
    pub fn field_width(text: &Text, look: &Look, spec: &NumberSpec, least: i64) -> i64 {
        let widest = [spec.min, spec.max]
            .map(|bound| super::number::format(bound, spec, look))
            .into_iter()
            .map(|written| text.width(look.value_style, written.as_str()))
            .max()
            .unwrap_or(0);
        let inner = widest + unit_width(text, look.value_style, spec.unit);
        (inner + TWICE * look.input_padding).max(least)
    }

    /// The rail and the field in `rect`, the field `field` wide at its end, a rail at least one
    /// control long kept before it.
    pub fn parts(look: &Look, rect: Rect, field: i64) -> (Rect, Rect) {
        let field = field.min(rect.w - look.gap - look.control).max(0);
        (
            Rect::new(rect.x, rect.y, (rect.w - field - look.gap).max(0), rect.h),
            Rect::new(rect.right() - field, rect.y, field, rect.h),
        )
    }

    /// Takes `event` for the pair at `rect`, its field `field` wide: the field first while it is
    /// typed (the arrows move its caret), else the rail, then the field. A value dragged is
    /// `Changed`, the drag let go `Committed`, as a value typed and validated.
    pub fn event(
        &mut self,
        event: Event<'_>,
        (rect, field): (Rect, i64),
        spec: &NumberSpec,
        (text, look): (&Text, &Look),
    ) -> Intent {
        let (rail, room) = Self::parts(look, rect, field);
        if !self.field.is_editing() {
            let slider = Self::slider_spec(spec);
            match self
                .slider
                .event(event, rail, look, &slider, self.field.value())
            {
                Intent::None => {}
                Intent::Changed(now) => {
                    self.field.set(now);
                    return Intent::Changed(now);
                }
                Intent::Committed(now) => {
                    self.field.set(now);
                    return Intent::Committed(now);
                }
                other => return other,
            }
        }
        self.field.event(event, room, spec, look, text)
    }

    /// Draws the pair at `rect`, its field `field` wide.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, field): (Rect, i64),
        spec: &NumberSpec,
    ) {
        let (rail, room) = Self::parts(look, rect, field);
        self.slider.draw(
            canvas,
            look,
            rail,
            &Self::slider_spec(spec),
            self.field.value(),
        );
        self.field.draw(canvas, text, look, spec, room);
    }

    /// The rail of `spec`: its bounds and its step; its unit is the field's.
    fn slider_spec(spec: &NumberSpec) -> SliderSpec {
        SliderSpec::new(spec.min, spec.max, spec.step)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Rect;
    use super::super::test_kit::{canvas, changed_box, look, text};
    use super::{Slider, SliderSpec};

    #[test]
    fn a_readout_keeps_its_value_and_its_unit_within_its_row() {
        let (look, text) = (look(1.0), text(1.0));
        // A row narrower than a readout: the value gives way, never the row.
        let row = Rect::new(100, 0, 40, look.control);
        assert!(row.w < look.readout_width);
        let spec = SliderSpec::new(0.0, 1.0, 0.01).unit("ms");
        let blank = canvas(200, 40);
        let mut sheet = canvas(200, 40);
        Slider::draw_readout(&mut sheet, (&text, &look), row, &spec, "0.25");
        let changed = changed_box(&blank, &sheet);
        assert!(
            changed.is_some_and(|changed| changed.within(&row)),
            "{changed:?} out of {row:?}"
        );
    }
}
