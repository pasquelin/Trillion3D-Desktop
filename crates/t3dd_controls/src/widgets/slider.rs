//! A slider: a rounded rail, filled with the accent up to a round thumb. A press on it moves the
//! thumb there and drags it; the release ends the gesture, one step of undo. The arrows step it
//! when the caller gives it the keys. The caller pairs it with the field of its number, read and
//! typed, at its end, or with its readout ([`Slider::draw_readout`]): its value, then its unit.

use super::number::{on_step, unit_width, write_unit};
use super::property::draw_figures;
use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::numbers::{BACKWARD_F64, HALF, HALF_WIDE, HALVES};
use crate::text::Text;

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

    /// The width of a readout that holds `widest`, the widest value it may show (written by the
    /// caller as it writes its value), then a space and its unit: never less than a readout of the
    /// look. Measured once, with the line that shows it, never at an image.
    pub fn readout_width(&self, text: &Text, look: &Look, widest: &str) -> i64 {
        let value = text.width(crate::text::Style::Figures, widest);
        (value + unit_width(text, look.value_style, self.unit)).max(look.readout_width)
    }

    /// The value at `t` of the way, on the step.
    fn at(&self, t: f64) -> f64 {
        let value = self.min + t.clamp(0.0, 1.0) * (self.max - self.min);
        self.within(value)
    }

    /// `value` on the step, within the ends.
    fn within(&self, value: f64) -> f64 {
        on_step(value, self.step, self.min).clamp(self.min.min(self.max), self.max.max(self.min))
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
                // At its end, a key moves nothing: no step of undo.
                let moved = spec.within(now + sign * step * factor);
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
