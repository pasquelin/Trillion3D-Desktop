//! A slider: a rounded rail, filled with the accent up to a round thumb. A press on it moves the
//! thumb there and drags it; the release ends the gesture, one step of undo. The arrows step it
//! when the caller gives it the keys. The caller pairs it with the field of its number, read and
//! typed, at its end.

use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;

/// What a slider moves over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SliderSpec {
    /// The value at its start.
    pub(crate) min: f64,
    /// The value at its end.
    pub(crate) max: f64,
    /// The step the value lands on (none when zero).
    pub(crate) step: f64,
}

impl SliderSpec {
    /// The value at `t` of the way, on the step.
    fn at(&self, t: f64) -> f64 {
        let value = self.min + t.clamp(0.0, 1.0) * (self.max - self.min);
        self.within(value)
    }

    /// `value` on the step, within the ends.
    fn within(&self, value: f64) -> f64 {
        let stepped = if self.step > 0.0 {
            self.min + ((value - self.min) / self.step).round() * self.step
        } else {
            value
        };
        stepped.clamp(self.min.min(self.max), self.max.max(self.min))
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
pub(crate) struct Slider {
    /// Whether the thumb is dragged.
    dragging: bool,
    /// Whether the pointer is over it.
    hover: bool,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

impl Slider {
    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        if self.disabled {
            Cursor::NotAllowed
        } else {
            Cursor::Pointer
        }
    }

    /// The value under the point `x` of the slider at `rect`.
    fn value_at(look: &Look, rect: Rect, spec: &SliderSpec, x: f32) -> f64 {
        let reach = (rect.w - look.slider_thumb).max(1) as f32;
        let t = (x - rect.x as f32 - look.slider_thumb as f32 / 2.0) / reach;
        spec.at(f64::from(t))
    }

    /// Takes `event` for the slider at `rect` holding `value`; gives [`Intent::Changed`] while it
    /// moves and [`Intent::Committed`] when it is let go (or stepped by a key).
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        look: &Look,
        spec: &SliderSpec,
        value: f64,
    ) -> Intent {
        if self.disabled {
            self.dragging = false;
            return Intent::None;
        }
        match event {
            Event::Down(point, _) if rect.contains(point) => {
                self.dragging = true;
                Intent::Changed(Self::value_at(look, rect, spec, point.0))
            }
            Event::Move(point, _) => {
                self.hover = rect.contains(point);
                if !self.dragging {
                    return Intent::None;
                }
                let moved = Self::value_at(look, rect, spec, point.0);
                if moved == value {
                    Intent::None
                } else {
                    Intent::Changed(moved)
                }
            }
            Event::Up(point, _) | Event::Down(point, _) if self.dragging => {
                self.dragging = false;
                Intent::Committed(Self::value_at(look, rect, spec, point.0))
            }
            Event::FocusLost if std::mem::take(&mut self.dragging) => Intent::Committed(value),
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
                    -1.0
                };
                Intent::Committed(spec.within(value + sign * step * factor))
            }
            _ => Intent::None,
        }
    }

    /// Draws the slider at `rect` holding `value`: its rail across the middle, its thumb at the
    /// value.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        rect: Rect,
        spec: &SliderSpec,
        value: f64,
    ) {
        let disabled = self.disabled;
        let thumb = look.slider_thumb;
        let rail_y = rect.y + (rect.h - look.slider_rail) / 2;
        let rail = Rect::new(rect.x, rail_y, rect.w, look.slider_rail);
        paint::rounded(
            canvas,
            rail,
            look.slider_rail / 2,
            Some(look.faded(look.surface, disabled)),
            None,
        );
        let reach = (rect.w - thumb).max(0) as f64;
        let center = rect.x as f64 + thumb as f64 / 2.0 + spec.share(value) * reach;
        let filled = Rect::new(
            rect.x,
            rail_y,
            (center - rect.x as f64).round() as i64,
            look.slider_rail,
        );
        let accent = look.faded(look.accent, disabled);
        paint::rounded(canvas, filled, look.slider_rail / 2, Some(accent), None);
        paint::disc(
            canvas,
            (center as f32, rect.y as f32 + rect.h as f32 / 2.0),
            thumb as f32 / 2.0,
            accent,
        );
    }
}
