//! The tests of the controls: the events of a real use give the intent expected, and the sheet of
//! every control in its states.

use std::path::Path;

use super::*;
use crate::canvas::Canvas;
use crate::text::Text;

/// The font of the system the preview reads by default.
const SYSTEM_FONT: &str = "/System/Library/Fonts/SFNS.ttf";

const NONE: Mods = Mods {
    shift: false,
    command: false,
    alt: false,
};
const SHIFT: Mods = Mods {
    shift: true,
    command: false,
    alt: false,
};

/// The text at `scale`: the fonts of the system, or the font of dots where they are missing (the
/// controls work the same).
fn text(scale: f64) -> Text {
    let mut text = Text::load(Path::new(SYSTEM_FONT));
    text.prepare(scale);
    text
}

/// The events of a press at `from`, a move to `to`, and a release there.
fn drag(from: (f32, f32), to: (f32, f32), mods: Mods) -> [Event<'static>; 3] {
    [
        Event::Down(from, mods),
        Event::Move(to, mods),
        Event::Up(to, mods),
    ]
}

/// Plays `events` on the field of a number; gives the intents that are not `None`.
fn play_number(
    field: &mut NumberField,
    events: &[Event<'_>],
    spec: &NumberSpec,
    look: &Look,
    text: &Text,
) -> Vec<Intent> {
    let rect = Rect::new(10, 10, 120, look.control);
    events
        .iter()
        .map(|event| field.event(*event, rect, spec, look, text))
        .filter(|intent| *intent != Intent::None)
        .collect()
}

#[test]
fn typing_a_number_then_enter_gives_it() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let spec = NumberSpec::new(0.1, 2);
    let mut field = NumberField::new(3.0);
    let inside = (40.0, 20.0);
    let intents = play_number(
        &mut field,
        &[
            Event::Down(inside, NONE),
            Event::Up(inside, NONE),
            Event::Key(
                Key::Letter('a'),
                Mods {
                    command: true,
                    ..NONE
                },
            ),
            Event::Text("1"),
            Event::Text("2"),
            Event::Text(","),
            Event::Text("5"),
            Event::Key(Key::Enter, NONE),
        ],
        &spec,
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![
            Intent::Changed(1.0),
            Intent::Changed(12.0),
            Intent::Changed(12.0),
            Intent::Changed(12.5),
            Intent::Committed(12.5),
        ]
    );
    assert!(!field.is_editing());
    assert_eq!(field.value(), 12.5);
}

#[test]
fn a_drag_moves_the_value_by_its_step_per_point_and_shift_by_ten() {
    let look = Look::chart(1.0);
    let text = text(1.0);
    let spec = NumberSpec::new(0.1, 2);
    let mut field = NumberField::new(1.0);
    let intents = play_number(
        &mut field,
        &drag((40.0, 20.0), (80.0, 20.0), NONE),
        &spec,
        &look,
        &text,
    );
    assert_eq!(intents, vec![Intent::Changed(5.0), Intent::Committed(5.0)]);
    assert!(!field.is_editing(), "a drag does not edit");
    // At two pixels to the point, forty pixels are twenty points.
    let look = Look::chart(2.0);
    let mut field = NumberField::new(1.0);
    let intents = play_number(
        &mut field,
        &drag((40.0, 20.0), (80.0, 20.0), NONE),
        &spec,
        &look,
        &text,
    );
    assert_eq!(intents.last(), Some(&Intent::Committed(3.0)));
    // With Shift, ten steps a point; changing Shift starts again from the value reached.
    let look = Look::chart(1.0);
    let mut field = NumberField::new(0.0);
    let intents = play_number(
        &mut field,
        &[
            Event::Down((40.0, 20.0), SHIFT),
            Event::Move((50.0, 20.0), SHIFT),
            Event::Move((60.0, 20.0), NONE),
            Event::Move((70.0, 20.0), NONE),
            Event::Up((70.0, 20.0), NONE),
        ],
        &spec,
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![
            Intent::Changed(10.0),
            Intent::Changed(11.0),
            Intent::Committed(11.0)
        ]
    );
}

#[test]
fn a_press_under_the_threshold_is_a_click_that_edits() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let spec = NumberSpec::new(0.1, 1);
    let mut field = NumberField::new(2.0);
    let intents = play_number(
        &mut field,
        &drag((40.0, 20.0), (42.0, 20.0), NONE),
        &spec,
        &look,
        &text,
    );
    assert!(intents.is_empty(), "{intents:?}");
    assert!(field.is_editing());
    assert_eq!(field.cursor(), Cursor::Text);
}

#[test]
fn escape_puts_back_the_value_of_before() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let spec = NumberSpec::new(0.1, 2);
    let mut field = NumberField::new(7.17);
    let inside = (40.0, 20.0);
    let intents = play_number(
        &mut field,
        &[
            Event::Down(inside, NONE),
            Event::Up(inside, NONE),
            Event::Key(Key::Up, NONE),
            Event::Key(Key::Up, SHIFT),
            Event::Key(Key::Escape, NONE),
        ],
        &spec,
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![
            Intent::Changed(7.27),
            Intent::Changed(8.27),
            Intent::Cancelled(7.17)
        ]
    );
    assert_eq!(field.value(), 7.17);
}

#[test]
fn a_press_outside_validates_and_a_value_out_of_bounds_is_brought_back() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let spec = NumberSpec::new(1.0, 0).within(0.0, 100.0);
    let mut field = NumberField::new(50.0);
    let inside = (40.0, 20.0);
    let intents = play_number(
        &mut field,
        &[
            Event::Down(inside, NONE),
            Event::Up(inside, NONE),
            Event::Key(
                Key::Letter('a'),
                Mods {
                    command: true,
                    ..NONE
                },
            ),
            Event::Text("250"),
            Event::Down((500.0, 500.0), NONE),
        ],
        &spec,
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![Intent::Changed(100.0), Intent::Committed(100.0)]
    );
    // A drag below the bound stops at it; losing the focus validates an edit too.
    let mut field = NumberField::new(3.0);
    let intents = play_number(
        &mut field,
        &drag((80.0, 20.0), (10.0, 20.0), NONE),
        &spec,
        &look,
        &text,
    );
    assert_eq!(intents.last(), Some(&Intent::Committed(0.0)));
    let intents = play_number(
        &mut field,
        &[
            Event::Down(inside, NONE),
            Event::Up(inside, NONE),
            Event::Text("-"),
            Event::FocusLost,
        ],
        &spec,
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![Intent::Committed(0.0)],
        "a lone sign does not read"
    );
}

#[test]
fn a_disabled_field_takes_nothing() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let spec = NumberSpec::new(0.1, 2);
    let mut field = NumberField::new(1.0);
    field.disabled = true;
    let intents = play_number(
        &mut field,
        &drag((40.0, 20.0), (90.0, 20.0), NONE),
        &spec,
        &look,
        &text,
    );
    assert!(intents.is_empty());
    assert_eq!(field.cursor(), Cursor::NotAllowed);
}

#[test]
fn a_number_is_written_with_the_separator_of_the_look() {
    let spec = NumberSpec::new(0.01, 2);
    let mut look = Look::chart(1.0);
    assert_eq!(number::format(7.17, &spec, &look).as_str(), "7,17");
    assert_eq!(number::format(-0.0, &spec, &look).as_str(), "0,00");
    assert_eq!(number::format(0.0, &spec, &look).as_str(), "0,00");
    look.decimal = '.';
    assert_eq!(number::format(5.24, &spec, &look).as_str(), "5.24");
    let half = NumberSpec::new(0.5, 1).within(-1.0, 1.0);
    assert_eq!(
        (half.snap(0.74), half.constrain(0.74), half.snap(9.0)),
        (0.5, 0.7, 1.0)
    );
}

/// Plays `events` on a field of text at its rectangle; gives the intents that are not `None`.
fn play_text(field: &mut TextField, events: &[Event<'_>], look: &Look, text: &Text) -> Vec<Intent> {
    let rect = Rect::new(10, 10, 200, look.control);
    events
        .iter()
        .map(|event| field.event(*event, rect, look, text))
        .filter(|intent| *intent != Intent::None)
        .collect()
}

#[test]
fn a_field_of_text_is_edited_copied_and_validated_or_put_back() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let mut field = TextField::new(FieldKind::Text, "Main", 64);
    let end = (200.0, 20.0);
    let command = Mods {
        command: true,
        ..NONE
    };
    let intents = play_text(
        &mut field,
        &[
            Event::Down(end, NONE),
            Event::Up(end, NONE),
            Event::Text(" scène"),
            Event::Key(Key::Backspace, NONE),
            Event::Key(Key::Letter('a'), command),
            Event::Key(Key::Letter('c'), command),
            Event::Key(Key::Enter, NONE),
        ],
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![
            Intent::Edited,
            Intent::Edited,
            Intent::Copy,
            Intent::Submitted
        ]
    );
    assert_eq!((field.text(), field.clip()), ("Main scèn", "Main scèn"));
    // Escape puts back the text of when the edit began.
    let intents = play_text(
        &mut field,
        &[
            Event::Down(end, NONE),
            Event::Up(end, NONE),
            Event::Key(Key::Letter('x'), command),
            Event::Key(Key::Escape, NONE),
        ],
        &look,
        &text,
    );
    assert_eq!(intents, vec![Intent::Reverted]);
    assert_eq!(field.text(), "Main scèn");
    let intents = play_text(
        &mut field,
        &[
            Event::Down(end, NONE),
            Event::Key(Key::Letter('a'), command),
            Event::Key(Key::Letter('x'), command),
            Event::Text("Sol"),
            Event::Down((600.0, 20.0), NONE),
        ],
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![Intent::Cut, Intent::Edited, Intent::Submitted]
    );
    assert_eq!((field.text(), field.clip()), ("Sol", "Main scèn"));
}

#[test]
fn a_search_clears_by_escape_and_by_its_button() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let mut field = TextField::new(FieldKind::Search, "", 64);
    let inside = (60.0, 20.0);
    let intents = play_text(
        &mut field,
        &[
            Event::Down(inside, NONE),
            Event::Text("cube"),
            Event::Key(Key::Enter, NONE),
            Event::Key(Key::Escape, NONE),
        ],
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![Intent::Edited, Intent::Submitted, Intent::Edited]
    );
    assert_eq!(field.text(), "");
    assert_eq!(
        field.event(
            Event::FocusLost,
            Rect::new(10, 10, 200, look.control),
            &look,
            &text
        ),
        Intent::Submitted
    );
    field.set("sol");
    // The button that clears sits at the end of the field.
    let button = (
        (10 + 200 - look.field_padding / 2 - look.glyph_row / 2) as f32,
        (10 + look.control / 2) as f32,
    );
    let intents = play_text(&mut field, &[Event::Down(button, NONE)], &look, &text);
    assert_eq!(intents, vec![Intent::Edited]);
    assert_eq!(field.text(), "");
}

#[test]
fn a_section_folds_by_its_row_and_turns_by_its_switch() {
    let look = Look::chart(1.0);
    let row = Rect::new(0, 0, 300, look.control);
    let mut head = SectionHead::new(true);
    let spec = SectionSpec {
        title: "Atmosphère",
        aside: "",
        enable: Some(true),
    };
    let middle = (100.0, 14.0);
    let mut intents = Vec::new();
    for event in [Event::Down(middle, NONE), Event::Up(middle, NONE)] {
        intents.push(head.event(event, row, &look, &spec));
    }
    assert_eq!(intents, vec![Intent::None, Intent::Closed]);
    assert!(!head.open);
    let switch = Toggle::at_end(&look, row, look.field_padding);
    let on_switch = (
        (switch.x + switch.w / 2) as f32,
        (switch.y + switch.h / 2) as f32,
    );
    let mut intents = Vec::new();
    for event in [Event::Down(on_switch, NONE), Event::Up(on_switch, NONE)] {
        intents.push(head.event(event, row, &look, &spec));
    }
    assert_eq!(intents, vec![Intent::None, Intent::Toggled(false)]);
    assert!(!head.open, "the switch does not fold");
    // A press that leaves the row before its release does nothing.
    head.event(Event::Down(middle, NONE), row, &look, &spec);
    assert_eq!(
        head.event(Event::Up((100.0, 90.0), NONE), row, &look, &spec),
        Intent::None
    );
}

#[test]
fn a_switch_and_a_box_turn_on_a_click_on_them() {
    let look = Look::chart(1.0);
    let rect = Rect::new(0, 0, look.toggle.0, look.toggle.1);
    let mut toggle = Toggle::new();
    let inside = (5.0, 5.0);
    assert_eq!(
        toggle.event(Event::Down(inside, NONE), rect, false),
        Intent::None
    );
    assert_eq!(
        toggle.event(Event::Up(inside, NONE), rect, false),
        Intent::Toggled(true)
    );
    assert_eq!(
        toggle.event(Event::Key(Key::Space, NONE), rect, true),
        Intent::Toggled(false)
    );
    let mut tick = Checkbox::default();
    let box_rect = Rect::new(0, 0, look.tick, look.tick);
    tick.event(Event::Down(inside, NONE), box_rect, Tick::Mixed);
    assert_eq!(
        tick.event(Event::Up(inside, NONE), box_rect, Tick::Mixed),
        Intent::Toggled(true)
    );
    tick.disabled = true;
    tick.event(Event::Down(inside, NONE), box_rect, Tick::On);
    assert_eq!(
        tick.event(Event::Up(inside, NONE), box_rect, Tick::On),
        Intent::None
    );
}

/// Draws every control in its states on `canvas` at `scale` from `x`, `y`.
fn sheet(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    (x, y): (i64, i64),
    state: &mut SheetState,
) {
    let at = |points: f64| crate::theme::px(points, look.scale);
    let width = at(300.0);
    canvas.fill(x, y, width, at(440.0), look.panel);
    let left = x + at(8.0);
    let field_width = width - at(16.0);
    let row = |n: f64| y + at(8.0 + 32.0 * n);
    state.search.draw(
        canvas,
        text,
        look,
        Rect::new(left, row(0.0), field_width, look.control),
        "Rechercher…",
    );
    state.typed.draw(
        canvas,
        text,
        look,
        Rect::new(left, row(1.0), field_width, look.control),
        "Nom",
    );
    let third = (field_width - 2 * look.gap) / 3;
    for (index, (field, spec)) in state.numbers.iter_mut().zip(&state.specs).enumerate() {
        let column = i64::try_from(index).unwrap_or_default();
        let rect = Rect::new(
            left + column * (third + look.gap),
            row(2.0),
            third,
            look.control,
        );
        field.draw(canvas, text, look, spec, rect);
    }
    let spec = NumberSpec::new(1.0, 0).within(0.0, 100.0).unit("%");
    state.disabled.draw(
        canvas,
        text,
        look,
        &spec,
        Rect::new(left, row(3.0), third, look.control),
    );
    state.follows.draw(
        canvas,
        text,
        look,
        &spec,
        Rect::new(left + third + look.gap, row(3.0), third, look.control),
    );
    state.mixed.draw(
        canvas,
        text,
        look,
        &spec,
        Rect::new(left + 2 * (third + look.gap), row(3.0), third, look.control),
    );
    for (index, (open, enable)) in [(true, None), (false, Some(true)), (false, Some(false))]
        .into_iter()
        .enumerate()
    {
        let n = 4.0 + index as f64;
        let rect = Rect::new(x, row(n), width, look.control);
        let head = SectionHead::new(open);
        let spec = SectionSpec {
            title: ["Arrière-plan", "Atmosphère", "Brouillard de hauteur"][index],
            aside: if index == 0 { "100 m" } else { "" },
            enable,
        };
        head.draw(canvas, text, look, rect, &spec);
        SectionHead::draw_rule(canvas, look, rect);
    }
    let mut toggle = Toggle::new();
    let ticks_y = row(7.0) + (look.control - look.toggle.1) / 2;
    toggle.draw(
        canvas,
        look,
        Rect::new(left, ticks_y, look.toggle.0, look.toggle.1),
        true,
    );
    toggle.draw(
        canvas,
        look,
        Rect::new(left + at(36.0), ticks_y, look.toggle.0, look.toggle.1),
        false,
    );
    toggle.disabled = true;
    toggle.draw(
        canvas,
        look,
        Rect::new(left + at(72.0), ticks_y, look.toggle.0, look.toggle.1),
        true,
    );
    let tick_y = row(7.0) + (look.control - look.tick) / 2;
    let mut checkbox = Checkbox::default();
    for (index, tick) in [Tick::Off, Tick::On, Tick::Mixed].into_iter().enumerate() {
        let column = i64::try_from(index).unwrap_or_default();
        checkbox.draw(
            canvas,
            look,
            (left + at(120.0) + column * at(28.0), tick_y),
            tick,
        );
    }
    checkbox.disabled = true;
    checkbox.draw(canvas, look, (left + at(204.0), tick_y), Tick::On);
}

/// The controls of the sheet, kept from one drawing to the next as a caller keeps them.
struct SheetState {
    search: TextField,
    typed: TextField,
    numbers: [NumberField; 3],
    specs: [NumberSpec; 3],
    disabled: NumberField,
    follows: NumberField,
    mixed: NumberField,
}

impl SheetState {
    fn new(look: &Look, text: &Text) -> Self {
        let spec = NumberSpec::new(0.01, 2);
        let specs = [
            spec.axis(crate::theme::AXIS_X),
            spec.axis(crate::theme::AXIS_Y),
            spec.axis(crate::theme::AXIS_Z),
        ];
        let mut typed = TextField::new(FieldKind::Text, "Scenes/Main.scene.json", 128);
        // Edited, part of its text selected: the caret and the selection show.
        let rect = Rect::new(0, 0, 200, look.control);
        typed.event(Event::Down((150.0, 5.0), NONE), rect, look, text);
        typed.event(Event::Up((150.0, 5.0), NONE), rect, look, text);
        typed.event(Event::Key(Key::Left, SHIFT), rect, look, text);
        typed.event(Event::Key(Key::Left, SHIFT), rect, look, text);
        let mut disabled = NumberField::new(40.0);
        disabled.disabled = true;
        let mut follows = NumberField::new(60.0);
        follows.shown = Shown::Follows;
        let mut mixed = NumberField::new(0.0);
        mixed.shown = Shown::Mixed;
        Self {
            search: TextField::new(FieldKind::Search, "", 64),
            typed,
            numbers: [
                NumberField::new(7.17),
                NumberField::new(5.24),
                NumberField::new(6.99),
            ],
            specs,
            disabled,
            follows,
            mixed,
        }
    }
}

#[test]
fn the_sheet_of_the_controls() {
    let mut canvas = Canvas::with_capacity(1000 * 940);
    canvas.resize(1000, 940);
    canvas.fill(0, 0, 1000, 940, crate::theme::CHASSIS);
    for (scale, x) in [(1.0, 10), (2.0, 330)] {
        let look = Look::chart(scale);
        let text = text(scale);
        let mut state = SheetState::new(&look, &text);
        sheet(&mut canvas, &text, &look, (x, 10), &mut state);
    }
    if let Some(path) = std::env::var_os("P2_APERCU_WIDGET_SHEET")
        && let Err(error) = crate::snapshot::write(&canvas, Path::new(&path))
    {
        panic!("{error}");
    }
}
