//! A slider: a rounded rail, filled with the accent up to a round thumb. A press on it moves the
//! thumb there and drags it; the release ends the gesture, one step of undo. The arrows step it
//! when the caller gives it the keys. The caller pairs it with the field of its number, read and
//! typed, at its end.
//!
//! The same slider holds a span with two thumbs on its one rail (from so much to so much): the
//! rail filled between them; a press takes the nearer thumb; they meet and never cross, a drag
//! past the other stopping on it; the arrows move the thumb pressed last.

use super::number::on_step;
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

/// The two ends of a span, kept in order: `from` is never above `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    /// Where it starts.
    pub(crate) from: f64,
    /// Where it stops.
    pub(crate) to: f64,
}

impl Span {
    /// The span between `a` and `b`, in order whichever comes first.
    pub(crate) fn new(a: f64, b: f64) -> Self {
        Self {
            from: a.min(b),
            to: a.max(b),
        }
    }
}

/// What a slider of a span means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SpanIntent {
    /// Nothing to do.
    None,
    /// The span moved, as dragged: the step of undo stays open.
    Changed(Span),
    /// The span is final: one step of undo.
    Committed(Span),
}

/// The state of a slider, kept by the caller with its value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Slider {
    /// Whether the thumb is dragged.
    dragging: bool,
    /// The thumb pressed last (0 for a single thumb, or the start of a span; 1 for its end).
    thumb: usize,
    /// Whether the two thumbs of a span met under the press: the first move chooses the one it
    /// drags, by its way.
    meeting: bool,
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

    /// The center across of the thumb at `value` on the slider at `rect`.
    fn center(look: &Look, rect: Rect, spec: &SliderSpec, value: f64) -> f64 {
        let reach = (rect.w - look.slider_thumb).max(0) as f64;
        rect.x as f64 + look.slider_thumb as f64 / 2.0 + spec.share(value) * reach
    }

    /// The thumb of `ends` a press at `value` takes: the nearer; where they meet, the end of the
    /// span, unless it stands at the top, where only the start can part them.
    fn nearer(ends: &[f64], spec: &SliderSpec, value: f64) -> usize {
        let [from, to] = ends else {
            return 0;
        };
        let (below, above) = (value - from, to - value);
        let top = spec.max.max(spec.min);
        if above < 0.0 || (below >= 0.0 && (below > above || (below == above && *to < top))) {
            1
        } else {
            0
        }
    }

    /// Takes `event` for the slider at `rect` whose thumbs stand at `ends` (one or two): the new
    /// value of the thumb it moves, and whether it is final.
    fn play(
        &mut self,
        event: Event<'_>,
        (rect, look, spec): (Rect, &Look, &SliderSpec),
        ends: &[f64],
    ) -> Option<(f64, bool)> {
        if self.disabled {
            self.dragging = false;
            return None;
        }
        self.thumb = self.thumb.min(ends.len().saturating_sub(1));
        let now = ends.get(self.thumb).copied().unwrap_or(spec.min);
        match event {
            Event::Down(point, _) if rect.contains(point) => {
                let value = Self::value_at(look, rect, spec, point.0);
                self.thumb = Self::nearer(ends, spec, value);
                self.meeting = matches!(ends, [from, to] if from == to && *from == value);
                self.dragging = true;
                Some((value, false))
            }
            Event::Move(point, _) if self.dragging => {
                let moved = Self::value_at(look, rect, spec, point.0);
                if moved == now {
                    return None;
                }
                if std::mem::take(&mut self.meeting) {
                    // The thumbs met: the one on the side of the move parts.
                    self.thumb = usize::from(moved > now);
                }
                Some((moved, false))
            }
            Event::Up(point, _) | Event::Down(point, _) if self.dragging => {
                self.dragging = false;
                Some((Self::value_at(look, rect, spec, point.0), true))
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
                    -1.0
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
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        look: &Look,
        spec: &SliderSpec,
        value: f64,
    ) -> Intent {
        match self.play(event, (rect, look, spec), &[value]) {
            Some((moved, true)) => Intent::Committed(moved),
            Some((moved, false)) => Intent::Changed(moved),
            None => Intent::None,
        }
    }

    /// Takes `event` for the slider of a span at `rect` holding `span`; gives
    /// [`SpanIntent::Changed`] while a thumb moves and [`SpanIntent::Committed`] when it is let go
    /// (or stepped by a key). A thumb dragged past the other stops on it.
    pub(crate) fn event_span(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        look: &Look,
        spec: &SliderSpec,
        span: Span,
    ) -> SpanIntent {
        let span = Span::new(span.from, span.to);
        let Some((value, last)) = self.play(event, (rect, look, spec), &[span.from, span.to])
        else {
            return SpanIntent::None;
        };
        let moved = if self.thumb == 0 {
            Span {
                from: value.min(span.to),
                to: span.to,
            }
        } else {
            Span {
                from: span.from,
                to: value.max(span.from),
            }
        };
        match (last, moved == span) {
            // A key against the other thumb moves nothing: no step of undo.
            (true, true) if matches!(event, Event::Key(..)) => SpanIntent::None,
            (true, _) => SpanIntent::Committed(moved),
            (false, true) => SpanIntent::None,
            (false, false) => SpanIntent::Changed(moved),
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
        self.paint(canvas, look, (rect, spec), &[value]);
    }

    /// Draws the slider of a span at `rect` holding `span`: its rail, filled between its thumbs.
    pub(crate) fn draw_span(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        rect: Rect,
        spec: &SliderSpec,
        span: Span,
    ) {
        let span = Span::new(span.from, span.to);
        self.paint(canvas, look, (rect, spec), &[span.from, span.to]);
    }

    /// Draws the rail at `rect`, filled from the first of `ends` (or the start, for one) to the
    /// last, and a thumb at each.
    fn paint(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        (rect, spec): (Rect, &SliderSpec),
        ends: &[f64],
    ) {
        let disabled = self.disabled;
        let rail_y = rect.y + (rect.h - look.slider_rail) / 2;
        let rail = Rect::new(rect.x, rail_y, rect.w, look.slider_rail);
        let round = look.slider_rail / 2;
        paint::rounded(
            canvas,
            rail,
            round,
            Some(look.faded(look.surface, disabled)),
            None,
        );
        let centers = ends.iter().map(|end| Self::center(look, rect, spec, *end));
        let start = match ends {
            [_, _] => centers.clone().next().unwrap_or(rect.x as f64),
            _ => rect.x as f64,
        };
        let stop = centers.clone().next_back().unwrap_or(rect.x as f64);
        let filled = Rect::new(
            start.round() as i64,
            rail_y,
            (stop - start).round() as i64,
            look.slider_rail,
        );
        let accent = look.faded(look.accent, disabled);
        paint::rounded(canvas, filled, round, Some(accent), None);
        let middle = rect.y as f32 + rect.h as f32 / 2.0;
        for center in centers {
            paint::disc(
                canvas,
                (center as f32, middle),
                look.slider_thumb as f32 / 2.0,
                accent,
            );
        }
    }
}
