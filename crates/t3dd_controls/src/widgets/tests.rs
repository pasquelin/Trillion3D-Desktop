//! The tests of the controls: the events of a real use give the intent expected, and the sheet of
//! every control in its states.

use super::test_kit::*;
use super::*;
use crate::canvas::Canvas;
use crate::text::{Style, Text};

#[test]
fn a_chip_cuts_its_word_within_its_rectangle_and_fades_its_ground_when_it_cannot_play() {
    let (look, text) = look_and_text();
    let rect = Rect::new(0, 0, 40, look.control);
    let mut canvas = canvas(200, look.control as u32);
    let ground = canvas.pixel(0, 0);
    let mut state = ButtonState::default();
    state.set_disabled(true);
    Chip::draw(
        &mut canvas,
        (&text, &look),
        rect,
        ("Matériaux et textures", true),
        &state,
    );
    let past = (rect.right()..200).all(|x| (0..rect.h).all(|y| canvas.pixel(x, y) == ground));
    assert!(past, "nothing past its rectangle");
    let middle = canvas.pixel(rect.x + look.radius_small, rect.h - 2);
    assert_eq!(
        middle,
        Some(look.faded(look.elevated, true)),
        "its ground faded"
    );
}

#[test]
fn a_rectangle_of_a_size_below_zero_is_empty_to_its_columns_and_its_bands() {
    // A panel squeezed past the room of its parts gives a size below zero: an empty rectangle,
    // never a fault.
    let narrow = Rect::new(528, 10, -320, 40);
    assert_eq!(narrow.span_x(200, 8), Rect::new(528, 10, 0, 40));
    assert_eq!(narrow.span_x(600, 8), Rect::new(528, 10, 0, 40));
    let low = Rect::new(0, 50, 30, -20);
    assert_eq!(
        low.split_top(10),
        (Rect::new(0, 50, 30, 0), Rect::new(0, 50, 30, 0))
    );
    assert_eq!(
        low.split_bottom(10),
        (Rect::new(0, 50, 30, 0), Rect::new(0, 50, 30, 0))
    );
    // A rectangle with room keeps its column and its bands as before.
    let room = Rect::new(10, 0, 100, 60);
    assert_eq!(room.span_x(100, 30), Rect::new(100, 0, 10, 60));
    assert_eq!(room.split_bottom(20).1, Rect::new(10, 40, 100, 20));
}

#[test]
fn the_middle_of_a_rectangle_lies_on_the_pixel_grid_half_its_size_from_its_corner() {
    assert_eq!(Rect::new(10, 20, 31, 41).middle(), (25.0, 40.0));
    assert_eq!(Rect::new(-8, 0, 4, 2).middle(), (-6.0, 1.0));
}

#[test]
fn a_field_of_an_axis_that_cannot_play_fades_beside_its_band_too() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(1.0, 0).axis(look.axes[0]);
    let rect = Rect::new(0, 0, 120, look.control);
    let mut canvas = canvas(120, look.control as u32);
    let mut field = NumberField::new(4.0);
    field.disabled = true;
    field.draw(&mut canvas, &text, &look, &spec, rect);
    let beside = canvas.pixel(look.axis_band + look.edge, rect.h / 2);
    assert_eq!(beside, Some(look.faded(look.surface, true)));
}

#[test]
fn the_controls_pressed_or_dragged_show_the_one_hand_or_not_allowed() {
    let mut slider = Slider::default();
    let mut toggle = Toggle::new();
    let mut select = Select::default();
    let mut color = ColorField::new(crate::canvas::rgb(1, 2, 3), None);
    let look = crate::widgets::test_kit::look(1.0);
    let swatch = (Rect::new(0, 0, 220, look.control), (2.0, 2.0));
    for disabled in [false, true] {
        (slider.disabled, select.disabled, color.disabled) = (disabled, disabled, disabled);
        toggle.set_disabled(disabled);
        let wanted = Cursor::hand(disabled);
        assert_eq!(
            [
                slider.cursor(),
                toggle.cursor(),
                color.cursor_at(&look, swatch.0, swatch.1)
            ],
            [wanted; 3]
        );
        // A list to choose from keeps the arrow, as the lists of the system do and the web
        // editor's do, played or not.
        assert_eq!(select.cursor(), Cursor::Default);
    }
    assert_eq!(Cursor::hand(true), Cursor::NotAllowed);
    assert_eq!(Cursor::hand(false), Cursor::Pointer);
}

#[test]
fn the_head_of_a_panel_lays_its_title_its_tools_its_rule_and_its_close_as_the_web_editor() {
    let (look, text) = look_and_text();
    let rect = Rect::new(0, 0, 300, PanelHead::height(&look));
    assert_eq!(rect.h, 40);
    let tools = [Tool::new(crate::icons::Icon::Reset)];
    // The close last, 6 from the end; a rule 4 before it; the tool 4 before the rule.
    let side = look.control;
    let close_x = rect.right() - 6 - side;
    let rule = close_x - 4 - look.edge;
    let (mut places, close) = PanelHead::buttons(&look, rect, tools.len());
    assert_eq!((close.x, close.w, close.h), (close_x, side, side));
    assert_eq!(places.next().map(|tool| tool.right()), Some(rule - 4));
    assert_eq!(places.next(), None);
    // Drawn: the close lit under the pointer, the rule, the title from 12.
    let mut canvas = canvas_at(&look);
    PanelHead::draw(
        &mut canvas,
        (&text, &look),
        rect,
        (PanelTitle::plain("Problèmes"), &tools),
        Some(tools.len()),
    );
    assert_eq!(
        canvas.pixel(close_x + side / 2, (rect.h - side) / 2 + 1),
        Some(look.elevated)
    );
    assert_eq!(canvas.pixel(rule, rect.h / 2), Some(look.border));
    let inked = |columns: std::ops::Range<i64>| {
        columns
            .into_iter()
            .any(|x| (0..rect.h).any(|y| canvas.pixel(x, y) != Some(look.panel)))
    };
    assert!(!inked(0..12), "nothing before the title");
    assert!(inked(12..16), "the title at 12");
    // The pointer away, the close is clear again.
    let mut canvas = canvas_at(&look);
    PanelHead::draw(
        &mut canvas,
        (&text, &look),
        rect,
        (PanelTitle::plain("Problèmes"), &tools),
        None,
    );
    assert_eq!(
        canvas.pixel(close_x + side / 2, (rect.h - side) / 2 + 1),
        Some(look.panel)
    );
}

/// The fault: the title of the view chosen not in the accent; the note that says what the panel
/// shows lost, or drawn over the title or the tools.
#[test]
fn the_head_of_the_panel_chosen_has_its_title_in_the_accent_and_its_note_after_it() {
    let (look, text) = look_and_text();
    // The font of dots draws no ink of a style: without the font of the system, nothing to see.
    if !text.smooth() {
        return;
    }
    let rect = Rect::new(0, 0, 300, PanelHead::height(&look));
    let tools = [Tool::new(crate::icons::Icon::Reset)];
    let (mut places, _) = PanelHead::buttons(&look, rect, tools.len());
    let tools_x = places.next().map_or(rect.right(), |tool| tool.x);
    let title = reference_title(&text);
    let mut canvas = canvas_at(&look);
    PanelHead::draw(&mut canvas, (&text, &look), rect, (title, &tools), None);
    let title_end = 12 + text.width(Style::Title, title.words);
    let inks = |columns: std::ops::Range<i64>| {
        columns
            .flat_map(|x| (0..rect.h).map(move |y| (x, y)))
            .filter_map(|(x, y)| canvas.pixel(x, y))
            .collect::<Vec<_>>()
    };
    let title_inks = inks(12..title_end);
    assert!(title_inks.contains(&look.accent), "the title in the accent");
    assert!(
        !title_inks.contains(&look.text),
        "no ink of text in the title"
    );
    let note_inks = inks(title_end..tools_x);
    assert!(
        note_inks.contains(&look.muted),
        "the note after the title, muted"
    );
    // Narrow, a long title: the title cut at half the room, the note still seen after it.
    let long = PanelTitle {
        words: "Test image of the reference backend",
        ..title
    };
    let narrow = Rect::new(0, 0, 220, rect.h);
    let (mut places, _) = PanelHead::buttons(&look, narrow, tools.len());
    let narrow_tools = places.next().map_or(narrow.right(), |tool| tool.x);
    let mut canvas = canvas_at(&look);
    PanelHead::draw(&mut canvas, (&text, &look), narrow, (long, &tools), None);
    let half = 12 + (narrow_tools - look.gap - 12) / 2;
    assert!(
        (half..narrow_tools).any(|x| (0..rect.h).any(|y| canvas.pixel(x, y) == Some(look.muted))),
        "the note seen in a narrow head"
    );
    // The least share is the look's: the whole room to the title, and the note is not seen.
    let whole = Look {
        panel_title_least: crate::numbers::PERMILLE,
        ..look
    };
    let mut canvas = canvas_at(&look);
    PanelHead::draw(&mut canvas, (&text, &whole), narrow, (long, &tools), None);
    assert!(
        !(half..narrow_tools).any(|x| (0..rect.h).any(|y| canvas.pixel(x, y) == Some(look.muted))),
        "the title takes the share the look gives it"
    );
    // Not chosen, with no note: the title in the color of text, nothing after it.
    let mut canvas = canvas_at(&look);
    PanelHead::draw(
        &mut canvas,
        (&text, &look),
        rect,
        (PanelTitle::plain(title.words), &tools),
        None,
    );
    let blank = (title_end + look.gap..tools_x)
        .all(|x| (0..rect.h).all(|y| canvas.pixel(x, y) == Some(look.panel)));
    assert!(blank, "nothing after a plain title");
    assert!((12..title_end).any(|x| (0..rect.h).any(|y| canvas.pixel(x, y) == Some(look.text))));
}

/// The fault: drawing the head of a panel allocates at each image.
#[test]
fn drawing_the_head_of_a_panel_allocates_nothing() {
    let (look, text) = look_and_text();
    let rect = Rect::new(0, 0, 300, PanelHead::height(&look));
    let tools = [Tool::new(crate::icons::Icon::Reset)];
    let title = reference_title(&text);
    let mut canvas = canvas_at(&look);
    PanelHead::draw(&mut canvas, (&text, &look), rect, (title, &tools), Some(0));
    let counted = allocation_counter::measure(|| {
        PanelHead::draw(&mut canvas, (&text, &look), rect, (title, &tools), Some(0));
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// The title of the panel « Reference », chosen, with its note.
fn reference_title(text: &Text) -> PanelTitle<'static> {
    PanelTitle {
        words: "Reference",
        chosen: true,
        note: PanelNote::new(text, "Not following the settings yet"),
    }
}

/// A canvas of a head of a panel, filled with the panel.
fn canvas_at(look: &Look) -> Canvas {
    let mut canvas = canvas(300, 40);
    canvas.fill(0, 0, 300, 40, look.panel);
    canvas
}

#[test]
fn the_keys_held_are_added_one_by_one_and_taken_away_the_same() {
    let all = Mods::NONE
        .with_shift(true)
        .with_command(true)
        .with_alt(true);
    assert!(all.shift && all.command && all.alt);
    let none = all.with_shift(false).with_command(false).with_alt(false);
    assert_eq!(none, Mods::NONE);
    assert_eq!(Mods::NONE, Mods::default());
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
    intents_of(events, |event| field.event(event, rect, spec, look, text))
}

/// The spec of a number to the hundredth whose typing is read exactly.
fn exact_spec() -> NumberSpec {
    NumberSpec {
        exact_typing: true,
        ..NumberSpec::new(1.0, 2)
    }
}

/// Option held, a drag and an arrow move a number by a tenth of its step, never less than its last
/// decimal; the zeros that end a trimmed number are not written. Fault posed: Option read as no key.
#[test]
fn a_number_goes_finely_with_option_and_writes_no_zero_at_its_end() {
    let (look, text) = (look(1.0), text(1.0));
    let fine = Mods { alt: true, ..NONE };
    let spec = exact_spec();
    let rect = Rect::new(10, 10, 120, look.control);
    let from = (40.0, 20.0);
    for (mods, by) in [(NONE, 20.0), (fine, 2.0)] {
        let mut field = NumberField::new(3.0);
        let to = (from.0 + 20.0, from.1);
        let events = [
            Event::Down(from, mods),
            Event::Move(to, mods),
            Event::Up(to, mods),
        ];
        let _ = play_number(&mut field, &events, &spec, &look, &text);
        assert_eq!(field.value(), 3.0 + by, "{mods:?}");
        field.start_typing(&spec, &look);
        let _ = field.event(Event::Key(Key::Up, mods), rect, &spec, &look, &text);
        assert_eq!(field.value(), 3.0 + by + by / 20.0, "{mods:?}");
    }
    let whole = NumberSpec::new(1.0, 0);
    let mut field = NumberField::new(3.0);
    field.start_typing(&whole, &look);
    let _ = field.event(Event::Key(Key::Up, fine), rect, &whole, &look, &text);
    assert_eq!(field.value(), 4.0, "a whole number still goes on");
    let trimmed = NumberSpec {
        trimmed: true,
        ..NumberSpec::new(0.01, 4)
    };
    for (value, wanted) in [(0.0015, "0.0015"), (1.0, "1"), (100.0, "100"), (1.5, "1.5")] {
        let written = super::number::format(value, &trimmed, &look);
        assert_eq!(written.as_str().replace(look.decimal, "."), wanted);
    }
}

/// `typed` over all the value of a field of a number at 3, clicked at (40, 20), then Enter: the
/// intents it gives.
fn type_number(typed: &str, spec: &NumberSpec, look: &Look, text: &Text) -> Vec<Intent> {
    let mut field = NumberField::new(3.0);
    let inside = (40.0, 20.0);
    let [down, up, all, typed] = typed_over(inside, typed);
    let events = [down, up, all, typed, Event::Key(Key::Enter, NONE)];
    play_number(&mut field, &events, spec, look, text)
}

/// The intents that are not `None`, of `events` each played by `play`.
fn intents_of(events: &[Event<'_>], mut play: impl FnMut(Event<'_>) -> Intent) -> Vec<Intent> {
    events
        .iter()
        .map(|event| play(*event))
        .filter(|intent| *intent != Intent::None)
        .collect()
}

#[test]
fn typing_a_number_then_enter_gives_it() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(0.1, 2);
    let mut field = NumberField::new(3.0);
    let inside = (40.0, 20.0);
    let [down, up, all, typed] = typed_over(inside, "1");
    let intents = play_number(
        &mut field,
        &[
            down,
            up,
            all,
            typed,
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
fn a_field_given_the_focus_back_selects_all_its_text_and_typing_replaces_it() {
    let (look, text) = look_and_text();
    let rect = Rect::new(10, 10, 200, look.control);
    let inside = (40.0, 20.0);
    // A field being typed in, its caret after what was typed.
    let mut field = TextField::new(FieldKind::Text, "", 64);
    for event in [
        Event::Down(inside, NONE),
        Event::Up(inside, NONE),
        Event::Text("abc"),
    ] {
        let _ = field.event(event, rect, &look, &text);
    }
    field.focus_back();
    assert!(field.is_editing(), "it keeps the keys");
    assert_eq!(
        field.event(Event::Text("x"), rect, &look, &text),
        Intent::Edited
    );
    assert_eq!(field.text(), "x", "all of it was selected");
    // A field that did not hold the keys does not take them.
    let mut idle = TextField::new(FieldKind::Text, "kept", 64);
    idle.focus_back();
    assert!(!idle.is_editing());
    assert_eq!(
        idle.event(Event::Text("x"), rect, &look, &text),
        Intent::None
    );
    assert_eq!(idle.text(), "kept");
    // The field of a number typed the same.
    let spec = NumberSpec::new(0.1, 2);
    let mut number = NumberField::new(3.0);
    let _ = play_number(
        &mut number,
        &[
            Event::Down(inside, NONE),
            Event::Up(inside, NONE),
            Event::Key(Key::End, NONE),
            Event::Text("4"),
        ],
        &spec,
        &look,
        &text,
    );
    number.focus_back();
    let intents = play_number(&mut number, &[Event::Text("7")], &spec, &look, &text);
    assert_eq!(intents, vec![Intent::Changed(7.0)]);
}

#[test]
fn a_drag_moves_the_value_by_its_step_per_point_and_shift_by_ten() {
    let (look, text) = look_and_text();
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
    let look = crate::widgets::test_kit::look(2.0);
    let scaled = super::test_kit::text(2.0);
    let mut field = NumberField::new(1.0);
    let intents = play_number(
        &mut field,
        &drag((40.0, 20.0), (80.0, 20.0), NONE),
        &spec,
        &look,
        &scaled,
    );
    assert_eq!(intents.last(), Some(&Intent::Committed(3.0)));
    // With Shift, ten steps a point; changing Shift starts again from the value reached.
    let look = crate::widgets::test_kit::look(1.0);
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
    let (look, text) = look_and_text();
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
fn a_number_validated_as_it_began_says_it_did_not_change() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(1.0, 0);
    let mut field = NumberField::new(2.0);
    let (down, up) = (
        Event::Down((40.0, 20.0), NONE),
        Event::Up((40.0, 20.0), NONE),
    );
    // Clicked in, then away: its value given back as it was.
    let intents = play_number(
        &mut field,
        &[down, up, Event::FocusLost],
        &spec,
        &look,
        &text,
    );
    assert_eq!(intents, vec![Intent::Committed(2.0)]);
    assert!(!field.changed());
    // A digit typed after it: another value.
    let end = Event::Key(Key::End, NONE);
    let intents = play_number(
        &mut field,
        &[down, up, end, Event::Text("3"), Event::FocusLost],
        &spec,
        &look,
        &text,
    );
    assert_eq!(intents.last(), Some(&Intent::Committed(23.0)));
    assert!(field.changed());
}

#[test]
fn a_number_is_read_with_the_decimal_sign_of_the_language() {
    let text = text(1.0);
    let spec = exact_spec();
    let typed = |look: &Look, typed: &str| type_number(typed, &spec, look, &text);
    let mut english = crate::widgets::test_kit::look(1.0);
    english.decimal = '.';
    // In English a comma is no number: refused as typed, the value of before stays, never 1 nor
    // 1000.
    assert_eq!(typed(&english, "1,000"), [Intent::Committed(3.0)]);
    assert_eq!(
        typed(&english, "1.5"),
        [Intent::Changed(1.5), Intent::Committed(1.5)]
    );
    // In French the comma is the decimal sign; a point still reads as one.
    let french = crate::widgets::test_kit::look(1.0);
    assert_eq!(
        typed(&french, "1,5"),
        [Intent::Changed(1.5), Intent::Committed(1.5)]
    );
    assert_eq!(
        typed(&french, "2.25"),
        [Intent::Changed(2.25), Intent::Committed(2.25)]
    );
}

#[test]
fn a_simple_expression_typed_is_worked_out_and_one_that_is_not_brings_back_the_value() {
    let (look, text) = look_and_text();
    let spec = exact_spec();
    let committed = |typed: &str| type_number(typed, &spec, &look, &text).last().copied();
    for (typed, value) in [
        ("2*3", 6.0),
        ("10/4", 2.5),
        ("1+2-3", 0.0),
        ("2+3*4", 14.0),
        ("-(1+1)*2", -4.0),
        ("1,5*2", 3.0),
        ("+=5", 8.0),
        ("-=1", 2.0),
        ("*=2", 6.0),
        ("/=2", 1.5),
    ] {
        assert_eq!(
            committed(typed),
            Some(Intent::Committed(value)),
            "{typed} from 3"
        );
    }
    // Letters are refused as typed: the value of before stays.
    assert_eq!(committed("abc"), Some(Intent::Committed(3.0)));
    for typed in ["1/0", "/=0", "2*", "3)", "(3"] {
        assert_eq!(
            committed(typed),
            Some(Intent::Cancelled(3.0)),
            "{typed}: the value of before"
        );
    }
    // Read at each key typed: nothing allocated.
    let counted = allocation_counter::measure(|| {
        assert_eq!(read_number("-(1,5+2)*2e1", ',', 3.0), Some(-70.0));
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
    // The point is always a decimal sign; nothing parts thousands, a space no more than a comma;
    // a space around a sign of an expression is still read.
    assert_eq!(read_number("1.5", ',', 0.0), Some(1.5));
    assert_eq!(read_number("1.5", '.', 0.0), Some(1.5));
    for thousands in ["1 000", "1\u{202f}000", "1,000"] {
        assert_eq!(read_number(thousands, '.', 0.0), None, "{thousands}");
    }
    assert_eq!(read_number("2 * 3", '.', 0.0), Some(6.0));
}

#[test]
fn a_press_away_from_a_field_being_typed_validates_it_as_enter_does() {
    let (look, text) = look_and_text();
    let rect = Rect::new(10, 10, 300, look.control);
    let inside = Rect::middle(rect);
    let away = Event::Down((900.0, 900.0), NONE);
    // A line of text.
    let mut line = TextField::new(FieldKind::Text, "Sol", 64);
    for event in click(inside) {
        line.event(event, rect, &look, &text);
    }
    line.event(Event::Text("eil"), rect, &look, &text);
    assert_eq!(line.event(away, rect, &look, &text), Intent::Submitted);
    assert!(line.text().ends_with("eil"));
    // An axis of a vector.
    let spec = exact_spec();
    let mut vector = VectorField::new([1.0, 2.0, 3.0], false);
    let first = (rect.x as f32 + 20.0, inside.1);
    for event in typed_over(first, "7") {
        vector.event(event, rect, &spec, &look, &text);
    }
    assert_eq!(
        vector.event(away, rect, &spec, &look, &text),
        VectorIntent::Axis(0, Intent::Committed(7.0))
    );
}

#[test]
fn a_number_emptied_then_validated_comes_back_to_its_value_of_before() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(0.1, 2);
    let mut field = NumberField::new(12.0);
    let inside = (40.0, 20.0);
    let [down, up, all, typed] = typed_over(inside, "7");
    let intents = play_number(
        &mut field,
        &[
            down,
            up,
            all,
            typed,
            Event::Key(Key::Backspace, NONE),
            Event::Key(Key::Enter, NONE),
        ],
        &spec,
        &look,
        &text,
    );
    assert_eq!(
        intents.last(),
        Some(&Intent::Cancelled(12.0)),
        "never a 7 no longer seen: {intents:?}"
    );
    assert_eq!(field.value(), 12.0);
}

#[test]
fn a_number_too_long_to_be_written_whole_is_written_with_its_exponent() {
    let look = crate::widgets::test_kit::look(1.0);
    let spec = NumberSpec::new(0.01, 2);
    let written = number::format(1e70, &spec, &look);
    assert!(!written.as_str().is_empty());
    assert!(written.as_str().contains('e'), "{written:?}");
}

#[test]
fn a_large_number_typed_then_validated_untouched_keeps_its_value() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(1.0, 0);
    // Forty-nine figures, written whole: all of them typed from.
    let mut field = NumberField::new(1e48);
    let inside = (40.0, 20.0);
    let intents = play_number(
        &mut field,
        &[
            Event::Down(inside, NONE),
            Event::Up(inside, NONE),
            Event::Key(Key::Enter, NONE),
        ],
        &spec,
        &look,
        &text,
    );
    assert_eq!(intents, vec![Intent::Committed(1e48)]);
}

#[test]
fn a_run_of_arrows_on_the_box_of_a_slider_is_given_by_the_press_or_the_typing_after_it() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(0.1, 1).within(0.0, 10.0);
    let rect = Rect::new(10, 10, 120, look.control);
    for (closing, typed) in [
        (Event::Key(Key::Enter, NONE), true),
        (Event::Key(Key::Rename, NONE), true),
        (Event::Down((40.0, 20.0), NONE), false),
    ] {
        let mut field = NumberField::new(2.5);
        let mut play = |event| field.event_box(event, rect, &spec, &look, &text);
        play(Event::Key(Key::Right, NONE));
        play(Event::Key(Key::Right, NONE));
        assert_eq!(play(closing), Intent::Committed(2.7), "{closing:?}");
        assert_eq!(field.is_editing(), typed, "{closing:?}");
    }
}

#[test]
fn the_letter_of_a_number_stands_before_its_frame_as_the_letter_of_an_axis_of_a_vector() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(1.0, 0).letter("R");
    let rect = Rect::new(0, 0, 120, look.control);
    let draw = |draw: &dyn Fn(&mut Canvas)| {
        let mut canvas = canvas(120, look.control as u32);
        canvas.fill(0, 0, 120, look.control, look.panel);
        draw(&mut canvas);
        canvas
    };
    let drawn = draw(&|canvas| NumberField::new(12.0).draw(canvas, &text, &look, &spec, rect));
    let (slot, space) = look.letter_slot;
    let middle = look.control / 2;
    assert!(
        (0..slot).any(|x| (0..look.control).any(|y| drawn.pixel(x, y) != Some(look.panel))),
        "the letter in its slot"
    );
    assert_eq!(
        drawn.pixel(slot, middle),
        Some(look.panel),
        "out of the frame"
    );
    assert_eq!(
        drawn.pixel(slot + space, middle),
        Some(look.field_edge),
        "the frame after the slot and its space"
    );
    // The first value of a vector three times as wide: the same letter, the same frame.
    let wide = Rect::new(0, 0, 3 * 120 + 2 * look.gap, look.control);
    let vector = draw(&|canvas| {
        VectorField::new([12.0; 3], false).draw(
            canvas,
            &text,
            &look,
            &NumberSpec::new(1.0, 0),
            wide,
        );
    });
    let first_axis = draw(&|canvas| {
        let spec = NumberSpec::new(1.0, 0).axis(look.axes[0]).letter("X");
        NumberField::new(12.0).draw(canvas, &text, &look, &spec, rect);
    });
    for x in 0..120 {
        for y in 0..look.control {
            assert_eq!(vector.pixel(x, y), first_axis.pixel(x, y), "{x}, {y}");
        }
    }
}

/// A field told where its steps count from moves on them at its arrows, as its slider does: from
/// a value between two steps, to the next that way; from a value that shows as a step, one step
/// further. Fault caught: the arrows of a field adding a step from where the value is (0.25, then
/// up: 0.35, a value the rail never lands on).
#[test]
fn the_arrows_of_a_field_counted_from_a_base_land_on_its_steps() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(0.1, 3).within(0.05, 1.0).steps_from(0.0);
    let mut field = NumberField::new(0.25);
    let inside = (40.0, 20.0);
    let intents = play_number(
        &mut field,
        &[
            Event::Down(inside, NONE),
            Event::Up(inside, NONE),
            Event::Key(Key::Up, NONE),
            Event::Key(Key::Up, NONE),
            Event::Key(Key::Down, NONE),
        ],
        &spec,
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![
            Intent::Changed(0.3),
            Intent::Changed(0.4),
            Intent::Changed(0.3)
        ]
    );
}

/// A slider and its field commit a value only when it moved: a click on the thumb let go where it
/// was, a click in the field then away, commit nothing; a drag elsewhere commits. Fault caught: a
/// value left as it was sent as a change, which makes « Apply » play and moves its provenance.
#[test]
fn a_slider_and_its_field_commit_only_a_value_that_moved() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(1.0, 0).within(0.0, 100.0).steps_from(0.0);
    let rect = Rect::new(0, 0, 400, look.control);
    let field = look.setting_controls.field;
    let (rail, room) = SliderField::parts(&look, rect, field);
    let mut pair = SliderField::new(0.0);
    let start = (
        rail.x as f32 + look.slider_thumb as f32 / 2.0,
        rail.centre().1 as f32,
    );
    let play = |events: &[Event<'_>], pair: &mut SliderField| {
        intents_of(events, |event| {
            pair.event(event, (rect, field), &spec, (&text, &look))
        })
    };
    let at_rest = play(
        &[Event::Down(start, NONE), Event::Up(start, NONE)],
        &mut pair,
    );
    assert!(
        !at_rest
            .iter()
            .any(|intent| matches!(intent, Intent::Committed(_))),
        "{at_rest:?}"
    );
    let inside = (room.x as f32 + 4.0, room.centre().1 as f32);
    let left = (rail.x as f32 + 1.0, rail.centre().1 as f32);
    let typed = play(
        &[
            Event::Down(inside, NONE),
            Event::Up(inside, NONE),
            Event::Key(Key::Enter, NONE),
            Event::Down(left, NONE),
        ],
        &mut pair,
    );
    assert!(
        !typed
            .iter()
            .any(|intent| matches!(intent, Intent::Committed(_))),
        "{typed:?}"
    );
    let far = (rail.right() as f32 - 1.0, rail.centre().1 as f32);
    let moved = play(&[Event::Down(far, NONE), Event::Up(far, NONE)], &mut pair);
    assert_eq!(moved.last(), Some(&Intent::Committed(100.0)));
    // A press in the field while the rail is dragged ends the drag and is the field's too: the
    // click types in it. Fault caught: the first click in the field eaten by the drag's end.
    let ended = play(
        &[
            Event::Down(left, NONE),
            Event::Down(inside, NONE),
            Event::Up(inside, NONE),
        ],
        &mut pair,
    );
    assert!(
        ended.contains(&Intent::Committed(0.0)),
        "the drag ended: {ended:?}"
    );
    assert!(pair.field.is_editing(), "the click typed in the field");
}

#[test]
fn escape_puts_back_the_value_of_before() {
    let (look, text) = look_and_text();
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
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(1.0, 0).within(0.0, 100.0);
    let mut field = NumberField::new(50.0);
    let inside = (40.0, 20.0);
    let [down, up, all, typed] = typed_over(inside, "250");
    let intents = play_number(
        &mut field,
        &[down, up, all, typed, Event::Down((500.0, 500.0), NONE)],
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
    let mut field = NumberField::new(50.0);
    let [down, up, all, typed] = typed_over(inside, "-");
    let intents = play_number(
        &mut field,
        &[down, up, all, typed, Event::FocusLost],
        &spec,
        &look,
        &text,
    );
    assert!(
        matches!(
            intents.as_slice(),
            [Intent::Committed(value) | Intent::Cancelled(value)] if *value == 50.0
        ),
        "a lone sign does not read: {intents:?}"
    );
    assert_eq!(field.value(), 50.0);
}

#[test]
fn a_disabled_field_takes_nothing() {
    let (look, text) = look_and_text();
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
    let mut look = crate::widgets::test_kit::look(1.0);
    assert_eq!(number::format(7.17, &spec, &look).as_str(), "7,17");
    assert_eq!(number::format(-0.0, &spec, &look).as_str(), "0,00");
    assert_eq!(number::format(0.0, &spec, &look).as_str(), "0,00");
    // A value that rounds to zero is no negative zero either.
    assert_eq!(number::format(-0.001, &spec, &look).as_str(), "0,00");
    assert_eq!(number::format(-0.004, &spec, &look).as_str(), "0,00");
    assert_eq!(number::format(-0.01, &spec, &look).as_str(), "-0,01");
    look.decimal = '.';
    assert_eq!(number::format(5.24, &spec, &look).as_str(), "5.24");
    // The one writing of a number, whatever holds it, with the sign it is given.
    let mut out = String::from("x = ");
    write_number(&mut out, 2.614, 2, ',').ok();
    assert_eq!(out, "x = 2,61");
    out.clear();
    write_number(&mut out, -2.614, 1, '.').ok();
    assert_eq!(out, "-2.6");
    let half = NumberSpec::new(0.5, 1).within(-1.0, 1.0);
    assert_eq!(
        (half.snap(0.74), half.constrain(0.74), half.snap(9.0)),
        (0.5, 0.7, 1.0)
    );
}

/// Plays `events` on a field of text at its rectangle; gives the intents that are not `None`.
fn play_text(field: &mut TextField, events: &[Event<'_>], look: &Look, text: &Text) -> Vec<Intent> {
    let rect = Rect::new(10, 10, 200, look.control);
    intents_of(events, |event| field.event(event, rect, look, text))
}

#[test]
fn a_field_of_text_is_edited_copied_and_validated_or_put_back() {
    let (look, text) = look_and_text();
    let mut field = TextField::new(FieldKind::Text, "Main", 64);
    let end = (200.0, 20.0);
    let intents = play_text(
        &mut field,
        &[
            Event::Down(end, NONE),
            Event::Up(end, NONE),
            Event::Text(" scène"),
            Event::Key(Key::Backspace, NONE),
            Event::Key(Key::Letter('a'), COMMAND),
            Event::Key(Key::Letter('c'), COMMAND),
            Event::Key(Key::Enter, NONE),
        ],
        &look,
        &text,
    );
    assert_eq!(
        intents,
        vec![Intent::Edited, Intent::Edited, Intent::Submitted]
    );
    assert_eq!(field.text(), "Main scèn");
    assert_eq!(
        super::clipboard::text(64, false).as_deref(),
        Some("Main scèn")
    );
    // Escape puts back the text of when the edit began.
    let intents = play_text(
        &mut field,
        &[
            Event::Down(end, NONE),
            Event::Up(end, NONE),
            Event::Text(" 2"),
            Event::Key(Key::Escape, NONE),
        ],
        &look,
        &text,
    );
    assert_eq!(intents, vec![Intent::Edited, Intent::Reverted]);
    assert_eq!(field.text(), "Main scèn");
    let intents = play_text(
        &mut field,
        &[
            Event::Down(end, NONE),
            Event::Key(Key::Letter('a'), COMMAND),
            Event::Key(Key::Letter('x'), COMMAND),
            Event::Text("Sol"),
            Event::Down((600.0, 20.0), NONE),
        ],
        &look,
        &text,
    );
    // The cut changes the text: the host sees it as it sees a typing.
    assert_eq!(
        intents,
        vec![Intent::Edited, Intent::Edited, Intent::Submitted]
    );
    assert_eq!(field.text(), "Sol");
    assert_eq!(
        super::clipboard::text(64, false).as_deref(),
        Some("Main scèn")
    );
    // Pasted back by Command-V, in place of all the text.
    let intents = play_text(
        &mut field,
        &[
            Event::Down(end, NONE),
            Event::Key(Key::Letter('a'), COMMAND),
            Event::Key(Key::Letter('v'), COMMAND),
            Event::Key(Key::Enter, NONE),
        ],
        &look,
        &text,
    );
    assert_eq!(intents, vec![Intent::Edited, Intent::Submitted]);
    assert_eq!(field.text(), "Main scèn");
}

#[test]
fn a_text_never_seen_is_clicked_and_selected_by_the_pointer_without_allocating() {
    let (look, text) = (crate::widgets::test_kit::look(2.0), text(2.0));
    let rect = Rect::new(10, 10, 400, look.control);
    let mut canvas = canvas(420, 80);
    let mut field = TextField::new(FieldKind::Text, "Une forêt de pins sous la neige", 64);
    field.draw(&mut canvas, &text, &look, rect, "");
    let y = (rect.y + rect.h / 2) as f32;
    let counted = allocation_counter::measure(|| {
        field.event(Event::Down((30.0, y), NONE), rect, &look, &text);
        for step in 0..40 {
            let x = 30.0 + step as f32 * 8.0;
            field.event(Event::Move((x, y), NONE), rect, &look, &text);
        }
        field.event(Event::Up((350.0, y), NONE), rect, &look, &text);
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
    field.event(Event::Key(Key::Letter('c'), COMMAND), rect, &look, &text);
    let copied = super::clipboard::text(64, false).unwrap_or_default();
    assert!(copied.len() > 10, "{copied:?}");
}

#[test]
fn a_sentence_is_wrapped_by_measuring_each_word_once_never_each_start_of_its_lines() {
    let text = text(2.0);
    if !text.smooth() {
        return;
    }
    let sentence = "Choisissez un dossier du projet pour voir ici les fichiers qu'il contient, \
                    ou faites-y glisser des fichiers depuis le système pour les importer.";
    let before = text.shaped();
    assert_eq!(
        empty::lines_of(&text, Style::Row, sentence, 10_000).count(),
        1
    );
    assert!(
        text.shaped() - before <= sentence.len(),
        "{} bytes laid out for a sentence of {}",
        text.shaped() - before,
        sentence.len()
    );
    let width = 300;
    let mut lines = 0;
    for (start, end) in empty::lines_of(&text, Style::Row, sentence, width) {
        let line = &sentence[start..end];
        assert!(text.width(Style::Row, line) <= width, "{line:?}");
        lines += 1;
    }
    assert!(lines > 2, "{lines} lines");
}

#[test]
fn the_host_bounds_the_cache_of_icons_of_the_text() {
    use crate::icons::Icon;
    let text = super::test_kit::text_with(
        1.0,
        &crate::settings::TextValues {
            cache_icons: 2,
            cache_icon_bytes: 1 << 16,
            ..crate::settings::TextValues::default()
        },
    );
    let mut canvas = canvas(64, 64);
    for (count, icon) in [Icon::Cube, Icon::Settings, Icon::Close]
        .into_iter()
        .enumerate()
    {
        text.icon(&mut canvas, icon, 0, 0, 16, [255; 4]);
        assert!(text.icons_kept() <= 2, "{} kept", text.icons_kept());
        assert!(text.icons_kept() >= 1, "after {count}");
    }
}

#[test]
fn a_flat_button_of_a_menu_is_clear_at_rest_and_raised_under_the_pointer() {
    let (look, text) = look_and_text();
    let rect = Rect::new(10, 4, 160, look.control);
    let mut button = MenuButton::default();
    let mut canvas = canvas(200, 40);
    let corner = (rect.x + look.radius_middle, rect.y + 2);
    let drawn = |button: &MenuButton, canvas: &mut Canvas| {
        canvas.fill(0, 0, 200, 40, look.chassis);
        button.draw_flat_with(canvas, (&text, &look), rect, (None, "Mon projet"));
        canvas.pixel(corner.0, corner.1)
    };
    assert_eq!(
        drawn(&button, &mut canvas),
        Some(look.chassis),
        "clear at rest"
    );
    let lines = [MenuEntry::Item(MenuItem::new("Ouvrir"))];
    button.event_button(
        Event::Move(Rect::middle(rect), NONE),
        rect,
        &Entries(&lines),
    );
    let raised = crate::canvas::mix(look.chassis, look.elevated, look.ghost_hover);
    assert_eq!(
        drawn(&button, &mut canvas),
        Some(raised),
        "raised under the pointer"
    );
    // With a glyph before its word: the glyph where the word was, the word after it, and the
    // width counts it.
    let glyph = Rect::new(
        rect.x + look.button_padding,
        rect.y + (rect.h - look.glyph_row) / 2,
        look.glyph_row,
        look.glyph_row,
    );
    let inked = |canvas: &Canvas| {
        (glyph.x..glyph.right())
            .flat_map(|x| (glyph.y..glyph.bottom()).map(move |y| (x, y)))
            .filter(|(x, y)| canvas.pixel(*x, *y) != Some(raised))
            .count()
    };
    let mut plain = MenuButton::default();
    plain.event_button(
        Event::Move(Rect::middle(rect), NONE),
        rect,
        &Entries(&lines),
    );
    canvas.fill(0, 0, 200, 40, look.chassis);
    plain.draw_flat_with(
        &mut canvas,
        (&text, &look),
        rect,
        (Some(crate::icons::Icon::Folder), ""),
    );
    assert!(inked(&canvas) > 0, "the glyph is drawn at the start");
    assert_eq!(
        MenuButton::flat_width(&text, &look, (true, "Mon projet")),
        MenuButton::width(&text, &look, "Mon projet") + look.glyph_row + look.gap / 2
    );
}

#[test]
fn a_sentence_of_ideographs_or_kana_wraps_between_its_characters_but_never_before_a_stop() {
    let text = text(2.0);
    let width = 240;
    for sentence in [
        "这个文件夹是空的。把文件拖到这里，或者在项目中选择另一个文件夹来查看它的内容。",
        "このフォルダーは空です。ファイルをここにドラッグするか、別のフォルダーを選んでください。",
    ] {
        let mut lines = 0;
        for (start, end) in empty::lines_of(&text, Style::Row, sentence, width) {
            let line = &sentence[start..end];
            assert!(text.width(Style::Row, line) <= width, "{line:?}");
            let first = line.chars().next().unwrap_or(' ');
            assert!(!"、。，．ー".contains(first), "{line:?} starts with a stop");
            lines += 1;
        }
        assert!(lines > 2, "{lines} lines for {sentence:?}");
    }
    // A Latin word is never cut.
    let lines: Vec<_> = empty::lines_of(&text, Style::Row, "ab cd", 1).collect();
    assert_eq!(lines, vec![(0, 2), (3, 5)]);
}

#[test]
fn a_search_clears_by_escape_and_by_its_button() {
    let (look, text) = look_and_text();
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
fn a_search_validated_then_emptied_by_escape_never_brings_an_old_search_back() {
    let (look, text) = look_and_text();
    let mut field = TextField::new(FieldKind::Search, "foo", 64);
    let inside = (60.0, 20.0);
    play_text(
        &mut field,
        &[
            Event::Down(inside, NONE),
            Event::Key(Key::Letter('a'), COMMAND),
            Event::Text("bar"),
            Event::Key(Key::Enter, NONE),
            Event::Key(Key::Escape, NONE),
            Event::Key(Key::Escape, NONE),
        ],
        &look,
        &text,
    );
    assert_eq!(field.text(), "", "neither foo nor bar comes back");
}

#[test]
fn a_search_emptied_by_its_cross_shows_the_bar_of_text_where_the_cross_was() {
    let (look, text) = look_and_text();
    let mut field = TextField::new(FieldKind::Search, "foo", 64);
    let rect = Rect::new(0, 0, 200, look.control);
    let cross = (
        (rect.right() - look.field_padding / 2 - look.glyph_row / 2) as f32,
        (look.control / 2) as f32,
    );
    assert!(field.over_clear_at(rect, &look, cross));
    field.event(Event::Move(cross, NONE), rect, &look, &text);
    assert_eq!(field.cursor(), Cursor::Pointer);
    assert_eq!(
        field.event(Event::Down(cross, NONE), rect, &look, &text),
        Intent::Edited
    );
    assert_eq!(field.text(), "");
    assert_eq!(field.cursor(), Cursor::Text, "no cross any more");
}

#[test]
fn copy_with_nothing_selected_keeps_the_clipboard() {
    let (look, text) = look_and_text();
    let mut field = TextField::new(FieldKind::Text, "Main", 64);
    let end = (200.0, 20.0);
    let intents = play_text(
        &mut field,
        &[
            Event::Down(end, NONE),
            Event::Key(Key::Letter('a'), COMMAND),
            Event::Key(Key::Letter('c'), COMMAND),
            Event::Key(Key::End, NONE),
            Event::Key(Key::Letter('c'), COMMAND),
        ],
        &look,
        &text,
    );
    // A copy changes nothing in the field; the second, with nothing selected, copies nothing.
    assert_eq!(intents, vec![]);
    assert_eq!(super::clipboard::text(64, false).as_deref(), Some("Main"));
}

#[test]
fn a_field_of_a_number_refuses_a_pasted_text_that_no_number_holds() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(0.1, 2);
    let rect = Rect::new(0, 0, 120, look.control);
    let mut number = NumberField::new(1.0);
    number.start_typing(&spec, &look);
    let paste = Event::Key(Key::Letter('v'), COMMAND);
    super::clipboard::put("forêt");
    assert_eq!(number.event(paste, rect, &spec, &look, &text), Intent::None);
    // A number copied with its line break and spaces is pasted all the same.
    super::clipboard::put(" 2.5\n");
    assert_eq!(
        number.event(paste, rect, &spec, &look, &text),
        Intent::Changed(2.5)
    );
}

#[test]
fn a_field_of_a_number_refuses_as_typed_what_no_number_holds() {
    let (look, text) = look_and_text();
    let spec = NumberSpec::new(0.1, 2);
    let mut field = NumberField::new(3.0);
    let point = (40.0, 20.0);
    play_number(
        &mut field,
        &[Event::Down(point, NONE), Event::Up(point, NONE)],
        &spec,
        &look,
        &text,
    );
    assert!(field.is_editing());
    let refused = play_number(
        &mut field,
        &[
            Event::Key(Key::Letter('a'), COMMAND),
            Event::Text("1"),
            Event::Text("a"),
            Event::Text(" "),
            Event::Text("x2"),
            Event::Text("2"),
            Event::Text(&look.decimal.to_string()),
            Event::Text("5"),
            Event::Key(Key::Enter, NONE),
        ],
        &spec,
        &look,
        &text,
    );
    assert!(refused.contains(&Intent::Committed(12.5)), "{refused:?}");
    assert_eq!(field.value(), 12.5);
}

#[test]
fn a_field_greyed_while_it_is_edited_undoes_its_edit() {
    let (look, text) = look_and_text();
    let mut field = TextField::new(FieldKind::Text, "ff8800", 64);
    play_text(
        &mut field,
        &[Event::Down((60.0, 20.0), NONE), Event::Text("12")],
        &look,
        &text,
    );
    field.disabled = true;
    let intents = play_text(&mut field, &[Event::Move((60.0, 20.0), NONE)], &look, &text);
    assert_eq!(intents, vec![Intent::Reverted]);
    assert_eq!(field.text(), "ff8800");
    assert!(!field.is_editing());
}

#[test]
fn a_press_after_a_long_text_was_edited_and_cut_lands_where_it_points_without_failing() {
    let (look, text) = look_and_text();
    let long = "Une très longue phrase écrite dans un champ étroit pour qu'elle défile";
    let mut field = TextField::new(FieldKind::Text, long, 128);
    let rect = Rect::new(10, 10, 120, look.control);
    let mut canvas = canvas(200, 60);
    let end = (125.0, 20.0);
    field.event(Event::Down(end, NONE), rect, &look, &text);
    field.event(Event::Key(Key::End, NONE), rect, &look, &text);
    // Drawn with the caret at the end: the text scrolls.
    field.draw(&mut canvas, &text, &look, rect, "");
    field.event(Event::Key(Key::Enter, NONE), rect, &look, &text);
    // A new edit begins shown from the start: a press near the start lands near the start.
    let start = ((10 + look.field_padding + 2) as f32, 20.0);
    field.event(Event::Down(start, NONE), rect, &look, &text);
    field.event(Event::Up(start, NONE), rect, &look, &text);
    field.event(Event::Text("X"), rect, &look, &text);
    assert!(
        field.text().starts_with('X') || field.text().starts_with("UX"),
        "{}",
        field.text()
    );
    // All cut, then a press before any drawing: the scroll no longer within the text.
    field.event(Event::Key(Key::End, NONE), rect, &look, &text);
    field.draw(&mut canvas, &text, &look, rect, "");
    field.event(Event::Key(Key::Letter('a'), COMMAND), rect, &look, &text);
    field.event(Event::Key(Key::Backspace, NONE), rect, &look, &text);
    field.event(Event::Down(end, NONE), rect, &look, &text);
    assert_eq!(field.text(), "");
}

#[test]
fn a_section_folds_by_its_row_and_turns_by_its_switch() {
    let look = crate::widgets::test_kit::look(1.0);
    let row = Rect::new(0, 0, 300, look.control);
    let mut head = SectionHead::new(true);
    let spec = SectionSpec {
        title: "Atmosphère",
        aside: "",
        enable: Some(true),
    };
    let middle = (100.0, 14.0);
    let mut intents = Vec::new();
    for event in click(middle) {
        intents.push(head.event(event, row, &look, &spec));
    }
    assert_eq!(intents, vec![Intent::None, Intent::Closed]);
    assert!(!head.open);
    let switch = Toggle::at_end(&look, row, look.field_padding);
    let mut intents = Vec::new();
    for event in click(Rect::middle(switch)) {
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
fn the_head_of_a_section_draws_its_chevron_in_the_ink_of_its_title_and_its_value_as_a_row() {
    let (look, text) = look_and_text();
    let row = Rect::new(0, 0, 300, look.control);
    let spec = SectionSpec {
        title: "Atmosphère",
        aside: "100 m",
        enable: None,
    };
    let mut canvas = canvas(300, 40);
    canvas.fill(0, 0, 300, 40, look.panel);
    SectionHead::new(true).draw(&mut canvas, &text, &look, row, &spec);
    // The chevron is smoothed: at a row's size no pixel of its thin strokes is covered in full, so
    // no pixel has the ink itself. Its ink is told by the chevron drawn alone at its place in each
    // ink: the head's pixels are those of the one in the text, not those of the one muted.
    let side = look.glyph_row;
    let place = (look.field_padding, row.y + (row.h - side) / 2);
    let alone = |ink: crate::canvas::Pixel| {
        let mut alone = super::test_kit::canvas(300, 40);
        alone.fill(0, 0, 300, 40, look.panel);
        let icon = crate::icons::Icon::fold(true);
        text.icon(&mut alone, icon, place.0, place.1, side, ink);
        alone
    };
    let (in_text, muted) = (alone(look.text), alone(look.muted));
    let chevron = |canvas: &Canvas| canvas.pixels_of((place.0, place.1, side, side));
    assert!(
        chevron(&in_text)
            .iter()
            .any(|pixel| *pixel != Some(look.panel)),
        "the chevron draws"
    );
    assert_eq!(
        chevron(&canvas),
        chevron(&in_text),
        "the chevron in the text"
    );
    assert_ne!(chevron(&canvas), chevron(&muted), "not muted");
    // The value at the end, in the size of a row: it starts where that width puts it.
    let start = row.right() - look.field_padding - text.width(Style::Row, spec.aside);
    let grey = |columns: std::ops::Range<i64>| {
        columns.into_iter().any(|x| {
            (0..row.h).any(|y| canvas.pixel(x, y).is_some_and(|pixel| pixel != look.panel))
        })
    };
    assert!(!grey(start - look.gap..start), "nothing before the value");
    assert!(grey(start..start + 3), "the value starts there");
}

#[test]
fn a_switch_turns_on_a_click_on_it() {
    let look = crate::widgets::test_kit::look(1.0);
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
}

/// The options of the lists of three lines of these tests.
const THREE_OPTIONS: [&str; 3] = ["Ciel physique", "Couleur", "Image"];

/// A list of `THREE_OPTIONS` at (10, 10), 200 wide, in a room of 800 by 600: the look and the text
/// it is laid with, the room, and the rectangle of its field.
fn three_options_rig() -> (Look, Text, Rect, Rect) {
    let (look, text) = look_and_text();
    let rect = Rect::new(10, 10, 200, look.control);
    (look, text, Rect::new(0, 0, 800, 600), rect)
}

#[test]
fn a_menu_a_click_opened_stays_open_when_the_pointer_leaves_its_window_for_it() {
    let (look, text, bounds, rect) = three_options_rig();
    let options = THREE_OPTIONS;
    // A list of a field: opened by a click, the pointer leaves the window for the list, enters
    // it, and a click on its third line chooses it.
    let mut list = Select::default();
    let play = |list: &mut Select, event: Event<'_>| list.event_field(event, rect, (&options, 0));
    let field = (50.0, 20.0);
    assert_eq!(play(&mut list, Event::Down(field, NONE)), Intent::Opened);
    play(&mut list, Event::Up(field, NONE));
    play(&mut list, pointer_gone(NONE));
    assert!(
        list.is_open(),
        "the pointer gone to the list leaves it open"
    );
    let menu = list
        .surface((&text, &look), (&options, 0))
        .map(|surface| surface.place(bounds))
        .unwrap_or_else(|| panic!("the list is open"));
    let third = (50.0, list_line_y(&look, 2));
    let size = (menu.w, menu.h);
    let in_list = |list: &mut Select, event| list.event_surface(event, &look, (&options, 0), size);
    in_list(&mut list, Event::Move(third, NONE));
    in_list(&mut list, Event::Down(third, NONE));
    assert_eq!(
        in_list(&mut list, Event::Up(third, NONE)),
        Intent::Chosen(2)
    );
    // The menu of a button, the same; the loss of the focus does close it.
    let lines = [
        MenuEntry::Item(MenuItem::new("Cube")),
        MenuEntry::Item(MenuItem::new("Sphère")),
    ];
    let mut button = MenuButton::default();
    let point = Rect::middle(rect);
    assert_eq!(
        button.event_button(Event::Down(point, NONE), rect, &Entries(&lines)),
        Intent::Opened
    );
    button.event_button(Event::Up(point, NONE), rect, &Entries(&lines));
    button.event_button(pointer_gone(NONE), rect, &Entries(&lines));
    assert!(
        button.is_open(),
        "the pointer gone to the menu leaves it open"
    );
    button.event_button(Event::FocusLost, rect, &Entries(&lines));
    assert!(!button.is_open(), "the loss of the focus closes it");
}

#[test]
fn a_list_opens_chooses_by_click_and_by_keys_and_closes_outside() {
    let (look, text, bounds, rect) = three_options_rig();
    let options = THREE_OPTIONS;
    let mut list = Select::default();
    let play = |list: &mut Select, event: Event<'_>| list.event_field(event, rect, (&options, 0));
    let placed = |list: &Select, rect: Rect| {
        list.surface((&text, &look), (&options, 0))
            .map(|surface| surface.place(bounds))
            .unwrap_or_else(|| panic!("the list under {rect:?} is open"))
    };
    let field = (50.0, 20.0);
    assert_eq!(play(&mut list, Event::Down(field, NONE)), Intent::Opened);
    let menu = placed(&list, rect);
    assert!(menu.y >= rect.bottom(), "under the field");
    assert!(menu.w >= rect.w, "at least as wide as the field");
    // The third line, in the pixels of its surface: past the padding, two lines and two gaps.
    let third = (50.0, list_line_y(&look, 2));
    let size = (menu.w, menu.h);
    let in_list = |list: &mut Select, event| list.event_surface(event, &look, (&options, 0), size);
    play(&mut list, Event::Up(field, NONE));
    in_list(&mut list, Event::Move(third, NONE));
    assert_eq!(in_list(&mut list, Event::Down(third, NONE)), Intent::None);
    assert_eq!(
        in_list(&mut list, Event::Up(third, NONE)),
        Intent::Chosen(2)
    );
    assert!(!list.is_open());
    // By the keys: open, down, down, up, Enter: from the choice, the second line.
    let mut intents = Vec::new();
    for key in [Key::Space, Key::Down, Key::Down, Key::Up, Key::Enter] {
        intents.push(play(&mut list, Event::Key(key, NONE)));
    }
    assert_eq!(intents.first(), Some(&Intent::Opened));
    assert_eq!(intents.last(), Some(&Intent::Chosen(1)));
    // A press in its window away from the list closes it without choosing.
    play(&mut list, Event::Key(Key::Enter, NONE));
    assert_eq!(
        play(&mut list, Event::Down((700.0, 500.0), NONE)),
        Intent::Closed
    );
    // A press on the field of the open list closes it without choosing, and its release does
    // not open it again.
    play(&mut list, Event::Key(Key::Enter, NONE));
    assert_eq!(play(&mut list, Event::Down(field, NONE)), Intent::Closed);
    assert_eq!(play(&mut list, Event::Up(field, NONE)), Intent::None);
    assert!(!list.is_open());
    // Near the bottom of the screen it opens above its field.
    let low = Rect::new(10, 580, 200, look.control);
    let mut low_list = Select::default();
    low_list.event_field(Event::Key(Key::Enter, NONE), low, (&options, 0));
    assert!(placed(&low_list, low).bottom() <= low.y);
}

#[test]
fn a_slider_drags_and_lands_on_its_step() {
    let look = crate::widgets::test_kit::look(1.0);
    let rect = Rect::new(0, 0, 114, look.control);
    let spec = SliderSpec::new(0.0, 100.0, 1.0);
    let mut slider = Slider::default();
    // The thumb runs from half a thumb to the end less half a thumb: 100 pixels.
    let start = (7.0, 10.0);
    assert_eq!(
        slider.event(Event::Down(start, NONE), rect, &look, &spec, 50.0),
        Intent::Changed(0.0)
    );
    assert_eq!(
        slider.event(Event::Move((57.4, 10.0), NONE), rect, &look, &spec, 0.0),
        Intent::Changed(50.0)
    );
    assert_eq!(
        slider.event(Event::Up((500.0, 10.0), NONE), rect, &look, &spec, 50.0),
        Intent::Committed(100.0)
    );
    assert_eq!(
        slider.event(Event::Key(Key::Left, SHIFT), rect, &look, &spec, 100.0),
        Intent::Committed(90.0)
    );
}

/// A slider alone commits only a value that moved since its drag began: a click on its thumb, or a
/// drag brought back where it began, commits nothing (no « Apply », no step of undo); a drag
/// elsewhere commits. Fault caught: every release committed, even in place.
#[test]
fn a_slider_released_where_its_drag_began_commits_nothing() {
    let look = crate::widgets::test_kit::look(1.0);
    let spec = SliderSpec::new(0.0, 100.0, 1.0);
    let rect = Rect::new(0, 0, 100 + look.slider_thumb, look.control);
    let half = look.slider_thumb as f32 / 2.0;
    let at = |value: f32| (half + value, 1.0);
    let mut slider = Slider::default();
    let _ = slider.event(Event::Down(at(40.0), NONE), rect, &look, &spec, 40.0);
    let _ = slider.event(Event::Move(at(70.0), NONE), rect, &look, &spec, 40.0);
    assert_eq!(
        slider.event(Event::Up(at(40.0), NONE), rect, &look, &spec, 70.0),
        Intent::Changed(40.0),
        "brought back where it began"
    );
    let _ = slider.event(Event::Down(at(40.0), NONE), rect, &look, &spec, 40.0);
    assert_eq!(
        slider.event(Event::Up(at(60.0), NONE), rect, &look, &spec, 40.0),
        Intent::Committed(60.0)
    );
}

/// A drag whose release was lost ends on what it dragged to, never on a value the person did not
/// drag to: a press while it lasts commits it and starts the next drag from there; a move of the
/// pointer gone from every window moves nothing; a press out of the rail ends it on its value,
/// not on the point pressed. Faults caught: the value dragged lost at the next press; the thumb
/// sent to the start by the pointer leaving; the value of a point pressed out of the rail put down.
#[test]
fn a_drag_whose_release_was_lost_ends_on_what_it_dragged_to() {
    let look = crate::widgets::test_kit::look(1.0);
    let spec = SliderSpec::new(0.0, 100.0, 1.0);
    let rect = Rect::new(0, 0, 100 + look.slider_thumb, look.control);
    let at = |value: f32| (look.slider_thumb as f32 / 2.0 + value, 1.0);
    let mut slider = Slider::default();
    assert_eq!(
        slider.event(Event::Down(at(40.0), NONE), rect, &look, &spec, 20.0),
        Intent::Changed(40.0)
    );
    // The pointer leaves every window: nothing moves.
    assert_eq!(
        slider.event(super::pointer_gone(NONE), rect, &look, &spec, 40.0),
        Intent::None
    );
    // Its release lost, pressed again: the drag ends on 40, the next starts from there.
    assert_eq!(
        slider.event(Event::Down(at(60.0), NONE), rect, &look, &spec, 40.0),
        Intent::Committed(40.0)
    );
    let _ = slider.event(Event::Move(at(70.0), NONE), rect, &look, &spec, 40.0);
    // A press out of the rail, its release lost again: ended on its value, not the point's.
    let away = (rect.right() as f32 + 300.0, 1.0);
    assert_eq!(
        slider.event(Event::Down(away, NONE), rect, &look, &spec, 70.0),
        Intent::Committed(70.0)
    );
    assert!(!slider.is_dragging());
}

/// The thumb pressed away from its center is taken with its offset: the press puts down nothing,
/// the drag follows the pointer less that offset. Fault caught: the value jumping to the point of
/// the press. And the box of a number dragged keeps its value when the pointer leaves every window.
#[test]
fn the_thumb_is_taken_where_it_is_held_and_a_pointer_gone_moves_no_box() {
    let look = crate::widgets::test_kit::look(1.0);
    let spec = SliderSpec::new(0.0, 100.0, 1.0);
    let rect = Rect::new(0, 0, 100 + look.slider_thumb, look.control);
    let center = look.slider_thumb as f32 / 2.0 + 40.0;
    let off = look.slider_thumb as f32 / 4.0;
    let mut slider = Slider::default();
    assert_eq!(
        slider.event(
            Event::Down((center + off, 1.0), NONE),
            rect,
            &look,
            &spec,
            40.0
        ),
        Intent::Changed(40.0),
        "no jump"
    );
    assert_eq!(
        slider.event(
            Event::Up((center + off + 10.0, 1.0), NONE),
            rect,
            &look,
            &spec,
            40.0
        ),
        Intent::Committed(50.0)
    );
    // A press on the thumb off its center while a drag lasts (its release lost) takes it as a
    // press of its own: the next move follows the pointer less that offset. Fault caught: the
    // offset of the drag before kept, the thumb jumping.
    let far = look.slider_thumb as f32 / 2.0 + 20.0;
    let _ = slider.event(Event::Down((far, 1.0), NONE), rect, &look, &spec, 50.0);
    assert!(slider.is_dragging());
    let thumb = look.slider_thumb as f32 / 2.0 + 20.0 + off;
    let _ = slider.event(Event::Down((thumb, 1.0), NONE), rect, &look, &spec, 20.0);
    assert_eq!(
        slider.event(
            Event::Move((thumb + 10.0, 1.0), NONE),
            rect,
            &look,
            &spec,
            20.0
        ),
        Intent::Changed(30.0),
        "taken where it is held"
    );
    let (text, numbers) = (text(1.0), NumberSpec::new(1.0, 0).within(0.0, 100.0));
    let mut field = NumberField::new(30.0);
    let intents = play_number(
        &mut field,
        &[
            Event::Down((40.0, 20.0), NONE),
            Event::Move((80.0, 20.0), NONE),
            super::pointer_gone(NONE),
        ],
        &numbers,
        &look,
        &text,
    );
    assert_ne!(intents.last(), Some(&Intent::Changed(0.0)), "{intents:?}");
    assert_ne!(field.value(), 0.0);
}

/// A slider no wider than its thumb has no way to travel: a press, a drag and a release keep
/// the value it holds. Red if the travel is bounded to one pixel one way and to none the other
/// (the value jumped to an end at the least drag).
#[test]
fn a_slider_no_wider_than_its_thumb_keeps_its_value() {
    let look = crate::widgets::test_kit::look(1.0);
    let spec = SliderSpec::new(0.0, 100.0, 0.0);
    for width in [look.slider_thumb, look.slider_thumb - 1] {
        let rect = Rect::new(0, 0, width, look.control);
        let mut slider = Slider::default();
        assert_eq!(
            slider.event(Event::Down((0.0, 1.0), NONE), rect, &look, &spec, 40.0),
            Intent::Changed(40.0),
            "{width}"
        );
        assert_eq!(
            slider.event(Event::Move((500.0, 1.0), NONE), rect, &look, &spec, 40.0),
            Intent::None,
            "{width}"
        );
        // Let go where it began: the value shown, nothing committed.
        assert_eq!(
            slider.event(Event::Up((-500.0, 1.0), NONE), rect, &look, &spec, 40.0),
            Intent::Changed(40.0),
            "{width}"
        );
    }
}

#[test]
fn a_button_is_pressed_by_a_click_on_it_and_not_when_it_cannot_be() {
    let look = crate::widgets::test_kit::look(1.0);
    let rect = ToolButton::rect(&look, ToolHost::Bar, (0, 0));
    let mut state = ButtonState::default();
    let inside = (10.0, 10.0);
    state.event(Event::Down(inside, NONE), rect);
    assert_eq!(state.event(Event::Up(inside, NONE), rect), Intent::Pressed);
    state.event(Event::Down(inside, NONE), rect);
    assert_eq!(
        state.event(Event::Up((100.0, 10.0), NONE), rect),
        Intent::None,
        "released away"
    );
    state.set_disabled(true);
    state.event(Event::Down(inside, NONE), rect);
    assert_eq!(state.event(Event::Up(inside, NONE), rect), Intent::None);
    assert_eq!(state.cursor(), Cursor::NotAllowed);
}

/// A button drawn by a layer that knows where the pointer is shows lit as one the pointer moved
/// over, and at rest as one it never touched: no event is made up for it.
#[test]
fn a_button_told_the_pointer_is_over_it_shows_as_one_the_pointer_moved_over() {
    let (look, text) = (crate::widgets::test_kit::look(2.0), text(2.0));
    let rect = Rect::new(4, 4, 120, look.control);
    let drawn = |state: &ButtonState| {
        let mut canvas = canvas(128, 80);
        canvas.fill(0, 0, 128, 80, look.panel);
        Button::draw(
            &mut canvas,
            &text,
            &look,
            rect,
            ("Tout afficher", ButtonKind::Neutral),
            state,
        );
        canvas
    };
    let mut moved = ButtonState::default();
    let _ = moved.event(Event::Move((60.0, 10.0), NONE), rect);
    assert!(moved.lit() && ButtonState::hovering(true).lit());
    assert!(!ButtonState::hovering(false).over());
    let (lit, rest) = (
        drawn(&ButtonState::hovering(true)),
        drawn(&ButtonState::hovering(false)),
    );
    assert!(lit.bytes() == drawn(&moved).bytes(), "lit as moved over");
    assert!(rest.bytes() == drawn(&ButtonState::default()).bytes());
    assert!(rest.bytes() != lit.bytes(), "the two differ");
}

#[test]
fn every_glyph_of_a_control_is_kept_by_the_text_and_drawn_again_with_no_allocation() {
    use crate::icons::Icon;
    let (look, text) = (crate::widgets::test_kit::look(2.0), text(2.0));
    let mut canvas = canvas(200, 200);
    let state = ButtonState::default();
    let more = MenuButton::default();
    let reset = ResetButton::default();
    let tile = TileSpec {
        kind: (Icon::Cloud, look.accent),
        title: "Nuage",
        sentence: "",
    };
    let draws: [&dyn Fn(&mut Canvas); 4] = [
        &|canvas| {
            ToolButton::draw_kept(
                canvas,
                (&text, &look),
                (ToolHost::Bar, Icon::Settings),
                (4, 4),
                &state,
                (true, false, None),
            );
        },
        &|canvas| reset.draw_kept(canvas, (&text, &look), Rect::new(4, 4, 40, 40), true),
        &|canvas| {
            more.draw_glyph(
                canvas,
                (&text, &look),
                (ToolHost::Header, Icon::More),
                (4, 4),
            )
        },
        &|canvas| {
            tile::draw_tile_line(
                canvas,
                (&text, &look),
                Rect::new(0, 0, 200, 60),
                &tile,
                false,
            );
        },
    ];
    for draw in draws {
        let before = text.icons_kept();
        draw(&mut canvas);
        assert_eq!(text.icons_kept(), before + 1);
        let counted = allocation_counter::measure(|| draw(&mut canvas));
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert_eq!(text.icons_kept(), before + 1);
    }
}

#[test]
fn a_share_done_is_written_as_a_percentage_never_below_zero_nor_unread() {
    let written = |done: f32| {
        let mut into = Small::new();
        progress::percent(&mut into, done);
        into
    };
    assert_eq!(written(0.374).as_str(), "37 %");
    assert_eq!(written(-0.0).as_str(), "0 %");
    assert_eq!(written(-0.2).as_str(), "0 %");
    assert_eq!(written(f32::NAN).as_str(), "0 %");
    assert_eq!(written(3.0).as_str(), "100 %");
}

#[test]
fn a_slow_move_of_a_touchpad_scrolls_by_its_fractions() {
    let look = crate::widgets::test_kit::look(1.0);
    let view = Rect::new(0, 0, 200, 100);
    let mut scroller = scroll::Scroller::default();
    // Ten moves of 0.3 pixel: three pixels, never none.
    for _ in 0..10 {
        scroller.event(Event::Wheel((50.0, 50.0), 0.3), &look, view, 400);
    }
    assert_eq!(scroller.offset, 3);
    // Moved from outside, it starts again from there.
    scroller.offset = 40;
    scroller.event(Event::Wheel((50.0, 50.0), 1.4), &look, view, 400);
    assert_eq!(scroller.offset, 41);
}

#[test]
fn a_bar_scrolls_by_the_wheel_and_by_its_thumb_within_the_content() {
    let look = crate::widgets::test_kit::look(1.0);
    let view = Rect::new(0, 0, 200, 100);
    let mut bar = ScrollBar::default();
    let content = 400.0;
    assert_eq!(
        bar.event(
            Event::Wheel((50.0, 50.0), 30.0),
            &look,
            view,
            (content, 0.0)
        ),
        Intent::Scrolled(30.0)
    );
    assert_eq!(
        bar.event(
            Event::Wheel((50.0, 50.0), -90.0),
            &look,
            view,
            (content, 30.0)
        ),
        Intent::Scrolled(0.0)
    );
    assert_eq!(
        bar.event(
            Event::Wheel((50.0, 50.0), 900.0),
            &look,
            view,
            (content, 0.0)
        ),
        Intent::Scrolled(300.0)
    );
    // The thumb is a quarter of the track at the top; dragged to the bottom, the view ends.
    let x = (200 - look.scroll_inset - look.scroll_thumb.0 / 2) as f32;
    bar.event(Event::Down((x, 5.0), NONE), &look, view, (content, 0.0));
    assert_eq!(
        bar.event(Event::Move((x, 500.0), NONE), &look, view, (content, 0.0)),
        Intent::Scrolled(300.0)
    );
    bar.event(Event::Up((x, 500.0), NONE), &look, view, (content, 300.0));
    // When all fits, nothing scrolls.
    assert_eq!(
        bar.event(Event::Wheel((50.0, 50.0), 30.0), &look, view, (80.0, 0.0)),
        Intent::None
    );
}

#[test]
fn a_bar_shows_always_or_only_while_scrolling_as_the_computer_is_set() {
    let view = Rect::new(0, 0, 200, 100);
    let content = (400.0, 0.0);
    let drawn = |bar: &ScrollBar, look: &Look| {
        let mut canvas = canvas(200, 100);
        let empty = canvas.bytes().to_vec();
        bar.draw(&mut canvas, look, view, content);
        canvas.bytes() != empty.as_slice()
    };
    let always = crate::widgets::test_kit::look(1.0);
    let mut bar = ScrollBar::default();
    assert!(drawn(&bar, &always), "always: shown at rest");
    let look = Look {
        scroll_shown: ScrollShown::WhileScrolling,
        ..always
    };
    assert!(!drawn(&bar, &look), "only while scrolling: hidden at rest");
    bar.event(Event::Tick(5_000), &look, view, content);
    bar.event(Event::Wheel((50.0, 50.0), 30.0), &look, view, content);
    assert!(drawn(&bar, &look), "shown as it scrolls");
    bar.event(
        Event::Tick(5_000 + look.scroll_linger),
        &look,
        view,
        content,
    );
    assert!(!drawn(&bar, &look), "hidden a moment after");
    // Under the pointer, it shows.
    let x = (200 - look.scroll_inset - look.scroll_thumb.0 / 2) as f32;
    bar.event(Event::Move((x, 50.0), NONE), &look, view, content);
    assert!(drawn(&bar, &look), "shown under the pointer");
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
    canvas.fill(x, y, width, at(640.0), look.panel);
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
    let spec = NumberSpec::new(1.0, 0).within(0.0, 100.0);
    state.disabled.draw(
        canvas,
        text,
        look,
        &spec,
        Rect::new(left, row(3.0), third, look.control),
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
    toggle.set_disabled(true);
    toggle.draw(
        canvas,
        look,
        Rect::new(left + at(72.0), ticks_y, look.toggle.0, look.toggle.1),
        true,
    );
    // A list, its menu open (in a window of its own, not drawn here); a slider; buttons; tools; a
    // view that scrolls.
    let options = THREE_OPTIONS;
    let closed = Rect::new(left, row(8.0), at(180.0), look.control);
    Select::default().draw(canvas, text, look, closed, options[0]);
    let list_rect = Rect::new(left, row(13.0), at(150.0), look.control);
    if !state.list.is_open() {
        for key in [Key::Enter, Key::Down] {
            let key = Event::Key(key, NONE);
            state.list.event_field(key, list_rect, (&options, 0));
        }
    }
    state.list.draw(canvas, text, look, list_rect, options[0]);
    let slider_rect = Rect::new(
        left + at(190.0),
        row(8.0),
        field_width - at(190.0),
        look.control,
    );
    let spec = SliderSpec::new(0.0, 1.0, 0.0);
    Slider::default().draw(canvas, look, slider_rect, &spec, 0.35);
    let mut button_x = left;
    for (label, kind, hover, disabled) in [
        ("Créer", ButtonKind::Primary, false, false),
        ("Annuler", ButtonKind::Neutral, false, false),
        ("Survolé", ButtonKind::Neutral, true, false),
        ("Grisé", ButtonKind::Primary, false, true),
    ] {
        let mut button = ButtonState::default();
        button.set_disabled(disabled);
        let rect = Rect::new(
            button_x,
            row(9.0),
            Button::width(text, look, label),
            look.control,
        );
        if hover {
            button.event(
                Event::Move((rect.x as f32 + 1.0, rect.y as f32 + 1.0), NONE),
                rect,
            );
        }
        Button::draw(canvas, text, look, rect, (label, kind), &button);
        button_x = rect.right() + look.gap;
    }
    let mut tool_x = left;
    for (host, icon, active, accented, hover, disabled) in [
        (
            ToolHost::Bar,
            crate::icons::Icon::Move,
            false,
            false,
            false,
            false,
        ),
        (
            ToolHost::Bar,
            crate::icons::Icon::Axes,
            false,
            false,
            true,
            false,
        ),
        (
            ToolHost::Bar,
            crate::icons::Icon::Scale,
            true,
            false,
            false,
            false,
        ),
        (
            ToolHost::Bar,
            crate::icons::Icon::Select,
            false,
            true,
            false,
            false,
        ),
        (
            ToolHost::Bar,
            crate::icons::Icon::Grid,
            false,
            false,
            false,
            true,
        ),
        (
            ToolHost::Header,
            crate::icons::Icon::Collapse,
            false,
            false,
            false,
            false,
        ),
        (
            ToolHost::Header,
            crate::icons::Icon::Close,
            false,
            false,
            true,
            false,
        ),
        (
            ToolHost::Row,
            crate::icons::Icon::Eye,
            false,
            false,
            false,
            false,
        ),
        (
            ToolHost::Row,
            crate::icons::Icon::EyeOff,
            false,
            false,
            true,
            false,
        ),
    ] {
        let mut button = ButtonState::default();
        button.set_disabled(disabled);
        let (side, _) = ToolButton::sizes(look, host);
        let top = row(10.0) + (look.control - side) / 2;
        if hover {
            let rect = ToolButton::rect(look, host, (tool_x, top));
            button.event(
                Event::Move((rect.x as f32 + 1.0, rect.y as f32 + 1.0), NONE),
                rect,
            );
        }
        ToolButton::draw_kept(
            canvas,
            (text, look),
            (host, icon),
            (tool_x, top),
            &button,
            (active, accented, None),
        );
        tool_x += side + at(4.0);
    }
    let view = Rect::new(left, row(11.0), field_width, at(56.0));
    canvas.fill(view.x, view.y, view.w, view.h, look.surface);
    for line in 0..3 {
        let line_top = view.y + line * at(18.0) + at(2.0);
        text.draw(
            canvas,
            (view.x + at(8.0), line_top),
            Style::Row,
            look.text,
            ["Floor", "Box", "DirectionalLight"][line as usize],
        );
    }
    ScrollBar::default().draw(
        canvas,
        look,
        view,
        (f64::from(at(200.0) as i32), f64::from(at(30.0) as i32)),
    );
}

/// The controls of the sheet, kept from one drawing to the next as a caller keeps them.
struct SheetState {
    search: TextField,
    typed: TextField,
    numbers: [NumberField; 3],
    specs: [NumberSpec; 3],
    disabled: NumberField,
    list: Select,
}

impl SheetState {
    fn new(look: &Look, text: &Text) -> Self {
        let spec = NumberSpec::new(0.01, 2);
        let specs = [
            spec.axis(crate::canvas::rgb_word(crate::theme::AXIS_X)),
            spec.axis(crate::canvas::rgb_word(crate::theme::AXIS_Y)),
            spec.axis(crate::canvas::rgb_word(crate::theme::AXIS_Z)),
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
        let list = Select::default();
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
            list,
        }
    }
}

#[test]
fn the_sheet_of_the_controls() {
    let mut canvas = canvas(1000, 1310);
    canvas.fill(
        0,
        0,
        1000,
        1310,
        crate::canvas::rgb_word(crate::theme::CHASSIS),
    );
    for (scale, x) in [(1.0, 10), (2.0, 330)] {
        let look = crate::widgets::test_kit::look(scale);
        let text = text(scale);
        let mut state = SheetState::new(&look, &text);
        sheet(&mut canvas, &text, &look, (x, 10), &mut state);
    }
    keep_sheet(&canvas, "T3DD_CONTROLS_WIDGET_SHEET");
}

#[test]
fn text_icons_and_controls_already_drawn_draw_again_without_allocating() {
    let look = crate::widgets::test_kit::look(2.0);
    let text = text(2.0);
    let mut state = SheetState::new(&look, &text);
    let mut canvas = canvas(700, 1300);
    let draw_all = |canvas: &mut Canvas, state: &mut SheetState| {
        sheet(canvas, &text, &look, (10, 10), state);
        text.draw(canvas, (20, 20), Style::Body, look.text, "Détails · 7,17");
        text.icon(canvas, crate::icons::Icon::Cloud, 40, 40, 32, look.muted);
    };
    draw_all(&mut canvas, &mut state);
    let counted = allocation_counter::measure(|| draw_all(&mut canvas, &mut state));
    assert_eq!(counted.count_total, 0, "{counted:?}");
    // Using the controls allocates nothing either, once the texts it shows were seen: a drag, a
    // click that edits, typing, Escape, played once to see them, then again on a second field.
    let spec = NumberSpec::new(0.1, 2);
    let rect = Rect::new(10, 10, 240, look.control);
    let mut seen = NumberField::new(1.0);
    let mut field = NumberField::new(1.0);
    let play = |field: &mut NumberField, canvas: &mut Canvas| {
        field.draw(canvas, &text, &look, &spec, rect);
        for event in [
            Event::Down((40.0, 20.0), NONE),
            Event::Move((90.0, 20.0), SHIFT),
            Event::Up((90.0, 20.0), SHIFT),
            Event::Down((40.0, 20.0), NONE),
            Event::Up((40.0, 20.0), NONE),
            Event::Text("12,5"),
            Event::Key(Key::Backspace, NONE),
            Event::Key(Key::Escape, NONE),
        ] {
            field.event(event, rect, &spec, &look, &text);
            field.draw(canvas, &text, &look, &spec, rect);
        }
    };
    play(&mut seen, &mut canvas);
    let counted = allocation_counter::measure(|| play(&mut field, &mut canvas));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn a_number_dragged_over_a_thousand_values_draws_without_allocating() {
    let look = crate::widgets::test_kit::look(2.0);
    let text = text(2.0);
    let spec = NumberSpec::new(0.01, 2);
    let rect = Rect::new(10, 10, 240, look.control);
    let mut canvas = canvas(300, 80);
    let mut field = NumberField::new(0.0);
    field.draw(&mut canvas, &text, &look, &spec, rect);
    field.event(Event::Down((40.0, 20.0), NONE), rect, &spec, &look, &text);
    // Warmed: the first steps draw the digits at their quarters of a pixel.
    for step in 0..64 {
        let x = 44.0 + step as f32;
        field.event(Event::Move((x, 20.0), NONE), rect, &spec, &look, &text);
        field.draw(&mut canvas, &text, &look, &spec, rect);
    }
    let counted = allocation_counter::measure(|| {
        for step in 64..1064 {
            let x = 44.0 + step as f32 * 0.5;
            field.event(Event::Move((x, 20.0), SHIFT), rect, &spec, &look, &text);
            field.draw(&mut canvas, &text, &look, &spec, rect);
        }
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
    assert!(field.value() > 1.0);
}

#[test]
fn every_button_shows_the_hand_over_it_and_not_allowed_when_it_cannot_play() {
    let mut button = ButtonState::default();
    assert_eq!(button.cursor(), Cursor::Pointer, "a button that plays");
    assert_eq!(Toggle::new().cursor(), Cursor::Pointer);
    button.set_disabled(true);
    assert_eq!(button.cursor(), Cursor::NotAllowed, "one that cannot");
}

#[test]
fn what_is_chosen_from_shows_the_hand_and_a_field_typed_in_the_bar_of_text() {
    for cursor in [
        TabStrip::default().cursor(),
        Crumbs::default().cursor(),
        Table::default().cursor(),
        Tiles::default().cursor(),
        AssetField::new().cursor(),
        ModelChoice::new(8).cursor(),
    ] {
        assert_eq!(cursor, Cursor::Pointer);
    }
    assert_eq!(
        TextField::new(FieldKind::Text, "", 8).cursor(),
        Cursor::Text
    );
    // A number drags across at rest, as the web field does, and is typed once edited.
    assert_eq!(NumberField::new(1.0).cursor(), Cursor::ResizeHorizontal);
    let columns = SashSpec {
        axis: SashAxis::Columns,
        span: (0, 100),
        least: (0, 0),
    };
    assert_eq!(Sash::cursor(&columns), Cursor::ColumnResize);
}
