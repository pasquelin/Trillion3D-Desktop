//! A slider: a rounded rail, filled with the accent up to a round thumb. A press on it moves the
//! thumb there and drags it; the release ends the gesture, one step of undo. The arrows step it
//! when the caller gives it the keys. The caller pairs it with its readout
//! ([`Slider::draw_readout`]), or, for a value also typed, with the field of its number
//! ([`SliderField`], the field writing its unit).

use super::number::{MOST_DECIMALS, on_step, step_from};
use super::property::draw_figures;
use super::{Cursor, Event, Intent, Key, Look, NumberField, NumberSpec, Rect, paint};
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
    /// Where its steps are counted from: its start when none.
    pub(super) step_base: Option<f64>,
    /// The decimals its value is shown with: a value that shows as a step is on it.
    pub(super) shown: usize,
}

impl SliderSpec {
    /// A slider from `min` to `max`, landing on `step` counted from `min`, its value told on a
    /// step at the full precision of a double (the field of its number tells it at its decimals,
    /// `SliderSpec::of_number`).
    pub const fn new(min: f64, max: f64, step: f64) -> Self {
        Self {
            min,
            max,
            step,
            step_base: None,
            shown: MOST_DECIMALS,
        }
    }

    /// The rail of the slider of the field of `spec`: its bounds, its step counted from where the
    /// number's are, its value shown with the decimals of the field.
    pub(super) fn of_number(spec: &NumberSpec) -> Self {
        Self {
            step_base: spec.step_base,
            shown: spec.decimals,
            ..Self::new(spec.min, spec.max, spec.step)
        }
    }

    /// Where its steps are counted from.
    fn base(&self) -> f64 {
        self.step_base.unwrap_or(self.min)
    }

    /// The value at `t` of the way, on the step.
    fn at(&self, t: f64) -> f64 {
        let value = self.min + t.clamp(0.0, 1.0) * (self.max - self.min);
        self.within(value)
    }

    /// `value` on the step, within the ends.
    fn within(&self, value: f64) -> f64 {
        on_step(value, self.step, self.base()).clamp(self.min.min(self.max), self.max.max(self.min))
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
    /// While the thumb is dragged, the value at the start of the drag: a drag let go where it
    /// began commits nothing.
    began: Option<f64>,
    /// Where the thumb was taken, from its center, in pixels: the drag follows the pointer less
    /// that offset (zero for the rail pressed away from the thumb).
    grab: f32,
    /// Whether it cannot be played.
    pub disabled: bool,
}

impl Slider {
    /// What the pointer looks like over it.
    pub fn cursor(&self) -> Cursor {
        Cursor::hand(self.disabled)
    }

    /// Whether its thumb is dragged: a gesture holds it.
    pub fn is_dragging(&self) -> bool {
        self.began.is_some()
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

    /// A press at `x` on the slider at `rect` whose thumb stands at `now`: on the thumb, the
    /// thumb taken with the offset of the press from its center (true); elsewhere, no offset, the
    /// thumb going to the point (false).
    fn take_thumb(
        &mut self,
        x: f32,
        (rect, look, spec): (Rect, &Look, &SliderSpec),
        now: f64,
    ) -> bool {
        let center = Self::center(look, rect, spec, now) as f32;
        let on_thumb = (x - center).abs() <= look.slider_thumb as f32 * HALF;
        self.grab = if on_thumb { x - center } else { 0.0 };
        on_thumb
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
            self.began = None;
            return None;
        }
        // The life of a drag, one rule: it ends by putting down the last value dragged, final only
        // when that value moved since it began (a click on the thumb, or a drag brought back,
        // commits nothing: no « Apply », no step of undo); it never puts down a value the person
        // did not drag to. Its release where the pointer is; a release lost (a press while it
        // lasts, the pointer gone, the focus lost) ends it on the value it holds.
        let ended = |began: f64, last: f64| Some((last, last != began));
        match event {
            // A press while a drag lasts, its release lost: that drag ends on what it dragged to.
            // On the rail, the next drag begins from that value, the thumb kept where it stands
            // and taken with the offset of the press (none off the thumb: the move that follows
            // brings it to the pointer).
            Event::Down(..) if self.began.is_some() => {
                let began = self.began.take()?;
                if let Event::Down(point, _) = event
                    && rect.contains(point)
                {
                    self.began = Some(now);
                    self.take_thumb(point.0, (rect, look, spec), now);
                }
                ended(began, now)
            }
            // The thumb pressed is taken where it is held, its offset kept: no jump, and a click on
            // it puts down nothing; the rail pressed elsewhere sends the thumb there.
            Event::Down(point, _) if rect.contains(point) => {
                self.began = Some(now);
                if self.take_thumb(point.0, (rect, look, spec), now) {
                    return Some((now, false));
                }
                Some((Self::value_at(look, rect, spec, (point.0, now)), false))
            }
            // The pointer gone (out of every window): no point to drag to; the drag keeps its
            // value until its release, its end or the focus lost.
            Event::Move(..) if event.is_pointer_gone() => None,
            Event::Move(point, _) if self.began.is_some() => {
                let moved = Self::value_at(look, rect, spec, (point.0 - self.grab, now));
                (moved != now).then_some((moved, false))
            }
            Event::Up(point, _) => {
                let began = self.began.take()?;
                ended(
                    began,
                    Self::value_at(look, rect, spec, (point.0 - self.grab, now)),
                )
            }
            Event::FocusLost => ended(self.began.take()?, now),
            Event::Key(key @ (Key::Left | Key::Right | Key::Up | Key::Down), mods) => {
                let factor = if mods.shift { look.shift_factor } else { 1.0 };
                let sign = if matches!(key, Key::Right | Key::Up) {
                    1.0
                } else {
                    BACKWARD_F64
                };
                // At its end, a key moves nothing: no step of undo. On a step, to the next step
                // that way (from a value typed between two, the nearest that way).
                let moved = spec.within(if spec.step > 0.0 {
                    step_from(now, (spec.step, spec.base(), spec.shown), sign * factor)
                } else {
                    now + sign * factor * (spec.max - spec.min) / look.slider_keyboard_steps
                });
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

    /// Draws the readout of a slider in the middle of `row`, ending at its end: `words` (its value,
    /// written by the caller) muted, digits of one width, within the row and the width of a
    /// readout (`controls.look.readout_width`), cut with an ellipsis. A value with a unit is a
    /// slider and its field ([`SliderField`]), the field writing the unit.
    pub fn draw_readout(canvas: &mut Canvas, (text, look): (&Text, &Look), row: Rect, words: &str) {
        let room = look.readout_width.min(row.w).max(0);
        draw_figures(canvas, (text, look), row, (row.right(), room), words);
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

    /// Whether neither part can be played.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.slider.disabled = disabled;
        self.field.disabled = disabled;
    }

    /// What the pointer looks like over the part at `point` of the pair at `rect`, its field
    /// `field` wide.
    pub fn cursor(&self, look: &Look, (rect, field): (Rect, i64), point: (f32, f32)) -> Cursor {
        // A part held by the pointer keeps its look wherever the pointer goes.
        if self.field.is_pressed() {
            return self.field.cursor();
        }
        if self.slider.is_dragging() {
            return self.slider.cursor();
        }
        let (_, room) = Self::parts(look, rect, field);
        if room.contains(point) {
            self.field.cursor()
        } else {
            self.slider.cursor()
        }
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
            // The rail and the field commit a value only when it moved: each its own rule.
            let slider = SliderSpec::of_number(spec);
            match self
                .slider
                .event(event, rail, look, &slider, self.field.value())
            {
                Intent::None => {}
                intent => {
                    if let Intent::Changed(now) | Intent::Committed(now) = intent {
                        self.field.set(now);
                    }
                    // A press away from the rail ends its drag and is the field's too: the first
                    // click in the field is not lost. That press only starts its own gesture.
                    if let Event::Down(point, _) = event
                        && !rail.contains(point)
                    {
                        let _ = self.field.event(event, room, spec, look, text);
                    }
                    return intent;
                }
            }
        }
        match self.field.event(event, room, spec, look, text) {
            // A field left as it was (a click in it, then away) ends its edit by `Committed`
            // with `changed()` false, the contract of the field: the pair commits nothing then.
            Intent::Committed(_) if !self.field.changed() => Intent::None,
            intent => intent,
        }
    }

    /// Whether a gesture of the pointer holds it: its rail dragged, or its field pressed or
    /// dragged (a field typed is not pressed). The value its caller reads meanwhile from elsewhere
    /// is not to be put in it.
    pub fn is_held(&self) -> bool {
        self.slider.is_dragging() || self.field.is_pressed()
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
            &SliderSpec::of_number(spec),
            self.field.value(),
        );
        self.field.draw(canvas, text, look, spec, room);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Rect;
    use super::super::test_kit::{canvas, changed_box, look, text};
    use super::Slider;

    #[test]
    fn a_readout_keeps_its_value_within_its_row() {
        let (look, text) = (look(1.0), text(1.0));
        // A row narrower than the value: the value gives way, never the row.
        let row = Rect::new(100, 0, 20, look.control);
        let blank = canvas(200, 40);
        let mut sheet = canvas(200, 40);
        Slider::draw_readout(&mut sheet, (&text, &look), row, "0.2500");
        let changed = changed_box(&blank, &sheet);
        assert!(
            changed.is_some_and(|changed| changed.within(&row)),
            "{changed:?} out of {row:?}"
        );
    }
}
