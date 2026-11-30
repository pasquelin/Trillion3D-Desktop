//! The tests of the components made of the others: the events of a real use give the intent
//! expected, they draw again without allocating, and their sheet.

use super::test_kit::*;
use super::*;
use crate::canvas::Canvas;
use crate::text::Text;

/// A slider of 0 to 100 by ones, whose value at a point `x` is `(x - 7) / 2` at the scale 1.
const PERCENT: SliderSpec = SliderSpec {
    min: 0.0,
    max: 100.0,
    step: 1.0,
};

/// The point of the slider of [`PERCENT`] at `value`.
fn on_rail(value: f64) -> (f32, f32) {
    ((7.0 + 2.0 * value) as f32, 5.0)
}

#[test]
fn a_span_takes_the_nearer_thumb_and_its_thumbs_meet_without_crossing() {
    let look = Look::chart(1.0);
    let rect = Rect::new(0, 0, 200 + look.slider_thumb, look.control);
    let mut slider = Slider::default();
    let play =
        |slider: &mut Slider, event, span| slider.event_span(event, rect, &look, &PERCENT, span);
    let span = Span::new(60.0, 20.0);
    assert_eq!(
        span,
        Span {
            from: 20.0,
            to: 60.0
        },
        "kept in order"
    );
    assert_eq!(
        play(&mut slider, Event::Down(on_rail(70.0), NONE), span),
        SpanIntent::Changed(Span::new(20.0, 70.0)),
        "the end is nearer"
    );
    let span = Span::new(20.0, 70.0);
    assert_eq!(
        play(&mut slider, Event::Move(on_rail(10.0), NONE), span),
        SpanIntent::Changed(Span::new(20.0, 20.0)),
        "stops on the start"
    );
    let span = Span::new(20.0, 20.0);
    assert_eq!(
        play(&mut slider, Event::Up(on_rail(10.0), NONE), span),
        SpanIntent::Committed(span)
    );
    // Met, a press below them takes the start; the arrows then move it.
    assert_eq!(
        play(&mut slider, Event::Down(on_rail(10.0), NONE), span),
        SpanIntent::Changed(Span::new(10.0, 20.0))
    );
    let span = Span::new(10.0, 20.0);
    play(&mut slider, Event::Up(on_rail(10.0), NONE), span);
    assert_eq!(
        play(&mut slider, Event::Key(Key::Right, SHIFT), span),
        SpanIntent::Committed(Span::new(20.0, 20.0)),
        "ten steps, stopped on the end"
    );
    // Met at the top, only the start can part them.
    let top = Span::new(100.0, 100.0);
    assert_eq!(
        play(&mut slider, Event::Down(on_rail(100.0), NONE), top),
        SpanIntent::None
    );
    assert_eq!(
        play(&mut slider, Event::Move(on_rail(50.0), NONE), top),
        SpanIntent::Changed(Span::new(50.0, 100.0))
    );
    slider.disabled = true;
    assert_eq!(
        play(&mut slider, Event::Down(on_rail(30.0), NONE), span),
        SpanIntent::None
    );
}

/// The components drawn: once seen, drawn again with no allocation.
fn draw_composed(canvas: &mut Canvas, text: &Text, look: &Look, state: &mut ComposedState) {
    let unit = look.control;
    let rail = Rect::new(unit / 2, unit / 2, 8 * unit, unit);
    state
        .slider
        .draw_span(canvas, look, rail, &PERCENT, Span::new(25.0, 70.0));
    let readout = rail.right() + look.gap + look.readout_width;
    draw_readout(canvas, text, look, rail, readout, "25 – 70");
    let single = Rect::new(readout + unit, rail.y, 8 * unit, unit);
    state.slider.draw(canvas, look, single, &PERCENT, 40.0);
}

/// The state of the components drawn.
struct ComposedState {
    slider: Slider,
}

impl ComposedState {
    fn new() -> Self {
        Self {
            slider: Slider::default(),
        }
    }
}

#[test]
fn the_composed_components_draw_again_without_allocating() {
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut canvas = canvas(1400, 1000);
    let mut state = ComposedState::new();
    draw_composed(&mut canvas, &text, &look, &mut state);
    let counted =
        allocation_counter::measure(|| draw_composed(&mut canvas, &text, &look, &mut state));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn the_sheet_of_the_composed_components() {
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut canvas = canvas(1400, 1000);
    canvas.fill(0, 0, 1400, 1000, crate::theme::PANEL);
    let mut state = ComposedState::new();
    draw_composed(&mut canvas, &text, &look, &mut state);
    keep_sheet(&canvas, "P2_APERCU_COMPOSED_SHEET");
}
