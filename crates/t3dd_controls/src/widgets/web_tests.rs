//! The tests of the controls brought to what the web editor shows: each measure, each state and
//! each gesture read in it gives the same here.

use super::property::draw_help;
use super::test_kit::*;
use super::*;
use crate::canvas::Canvas;

/// The pixels of `rect` on `canvas`.
fn seen(canvas: &Canvas, rect: Rect) -> Vec<Option<crate::canvas::Pixel>> {
    (rect.x..rect.right())
        .flat_map(|x| (rect.y..rect.bottom()).map(move |y| (x, y)))
        .map(|(x, y)| canvas.pixel(x, y))
        .collect()
}

/// Whether something else than `ground` is drawn in `rect` of `canvas`.
fn drawn(canvas: &Canvas, rect: Rect, ground: crate::canvas::Pixel) -> bool {
    seen(canvas, rect)
        .into_iter()
        .any(|pixel| pixel.is_some_and(|pixel| pixel != ground))
}

/// The closed box of a list, as the web editor's (`select select-sm`): its words start 12 from its
/// start edge and are cut 28 from its end edge, before its chevron; its natural width is its
/// widest choice and those two.
#[test]
fn the_words_of_the_closed_box_of_a_list_end_28_from_its_end_as_the_web_s() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(10, 0, 200, look.control);
    let mut canvas = canvas(220, look.control as u32);
    let (start, end) = select::Select::draw_closed(&mut canvas, (&text, &look), rect, false);
    assert_eq!((start - rect.x, rect.right() - end), (12, 28));
    let words = text.width(look.field_style, "Moyenne");
    assert_eq!(Select::width(&text, &look, &["Moyenne"]), words + 12 + 28);
}

/// The warning is the web editor's token (`--color-warning`): the document not saved wears it.
/// The tints of the player and of the light of the tree are the editor's, tested with it.
#[test]
fn the_warning_is_the_web_s_token() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    assert_eq!(look.warning, crate::canvas::rgb(0xe0, 0xa3, 0x50));
}

/// The measures of the controls, the lists, the tabs and the windows the chart reads from the
/// theme, at one pixel a point: each its value of the chart.
#[test]
fn the_chart_reads_the_measures_of_the_controls_and_the_windows_from_the_theme() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    assert_eq!((look.field_padding, look.menu_gap), (8, 2));
    assert_eq!(
        (look.slider_rail, look.slider_thumb, look.scroll_room),
        (4, 14, 8)
    );
    assert_eq!((look.furniture_shadow.1, look.furniture_shadow.2), (2, 1));
    assert_eq!((look.tab_margin, look.tab_padding), ((6, 2), 4));
    assert_eq!((look.row_padding, look.readout_width), (4, 56));
    assert_eq!((look.swatch, look.picker), ((32, 2), (224, 140, 12)));
    assert_eq!((look.progress, look.status_progress), ((4, 160), 48));
    assert_eq!((look.empty_width, look.setting_padding), (224, 12));
    assert_eq!((look.modified_mark, look.chip_padding), (6, 8));
    assert_eq!((look.legend_width, look.dialog_padding), (512, 16));
    // The box to check of `checkbox-sm`: 16, its mark in the middle 8 (`p-1`).
    assert_eq!((look.tick, look.tick_mark), (16, 8));
    assert_eq!(
        (look.tile, look.tile_step, look.header_search),
        ((96, 64, 208), 24, (280, 140))
    );
}

#[test]
fn the_chart_reads_the_measures_of_the_lines_and_the_share_of_a_tile_from_the_theme() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        2.0,
    );
    assert_eq!(look.tile_row, 96, "a line with a tile: 48 points");
    assert_eq!(look.tile_mark, (64, 36), "its tile of 32, its glyph of 18");
    assert_eq!((look.row_gap, look.row_clear), (8, 2));
    assert_eq!((look.list_inset, look.section_foot), ((24, 8), 16));
    assert_eq!(
        look.rail_button,
        (72, 44),
        "a button of the rail: 36, its glyph 22"
    );
    // The component of a button lays it so (the rails, the full screen over the right rail).
    assert_eq!(ToolButton::sizes(&look, ToolHost::Rail), (72, 44));
    assert_eq!(
        ToolButton::rect(&look, ToolHost::Rail, (6, 8)),
        Rect::new(6, 8, 72, 72)
    );
    assert_eq!((look.panel_head_inset, look.panel_head_gap), ((24, 12), 4));
    assert_eq!(look.panel_head_rule, (32, 8));
    assert_eq!(look.card, (64, 12, 16));
    assert_eq!(look.label_glyph_gap, 12);
    // The tile under a glyph takes 15 % of its color, as the web's `color-mix(… 15 %)`.
    assert_eq!(look.tile_tint, (255.0_f64 * 0.15).round() as u8);
    // Every edge and rule is one point, as the web's 1 px: two pixels here, one at one pixel to
    // the point.
    assert_eq!(look.edge, 2);
    assert_eq!(
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0
        )
        .edge,
        1
    );
}

#[test]
fn the_accent_is_the_web_editor_s() {
    // `--pnl-accent`, #346ef2: the button « Créer », the line chosen, the rail of a zone focused.
    assert_eq!(
        crate::canvas::rgb_word(crate::theme::ACCENT),
        crate::canvas::rgb(52, 110, 242)
    );
    assert_eq!(
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0
        )
        .accent,
        crate::canvas::rgb_word(crate::theme::ACCENT)
    );
}

#[test]
fn a_button_at_the_end_of_a_line_is_as_large_as_a_control() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let line = PropertyLine::at(&look, Rect::new(0, 0, 436, look.control));
    let reset = line.action(&look, 1);
    assert_eq!((reset.w, reset.h), (look.control, look.control), "28 × 28");
    assert_eq!(
        line.action(&look, 0).right(),
        reset.x,
        "two places side by side"
    );
}

/// A line of a chooser falls on the web editor's flex row, computed here from its own gauges
/// (`FIELD_ROW` gap-2, `FIELD_LABEL` 30 % up to 200, `FIELD_COLUMNS`: the glyph's box of
/// `--sc-control`, the control that takes the rest, the tools' room of `--sc-field-tools`, a gap of
/// `--sc-field-gap` between; `ROW_ACTIONS` of two controls leaning by `--sc-row-action-bleed`):
/// the list fills what the glyph and the tools leave, the tools end just before the end column, and
/// a field of another kind fills from the glyph's box to the end of the tools' room.
#[test]
fn a_line_of_a_chooser_falls_on_the_web_editor_s_columns() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    // The rows of the panel of properties of the maintainer's window (410), a wide one, a narrow
    // one.
    for width in [410, 560, 330] {
        let row = Rect::new(8, 0, width, look.control);
        // The web's flex row, from its gauges.
        let label = (width * 3 / 10).min(200);
        let bleed = (28 - 14) / 2;
        let actions_x = row.right() + bleed - 2 * 28;
        let glyph_x = row.x + label + 8;
        let tools_w = 3 * 28 + 2 * 4;
        let tools_x = actions_x - 8 - tools_w;
        let list = (glyph_x + 28 + 4, tools_x - 4);
        let line = PropertyLine::at(&look, row);
        let columns = ChooserColumns::of(&look, line.control);
        assert_eq!(line.actions.x, actions_x, "{width}: the end column");
        assert_eq!(columns.glyph.x, glyph_x, "{width}: the glyph's box");
        assert_eq!(
            (columns.control.x, columns.control.right()),
            list,
            "{width}: the list takes the rest"
        );
        assert_eq!(
            (columns.tools.x, columns.tools.right()),
            (tools_x, tools_x + tools_w),
            "{width}: the tools' room at its place"
        );
        assert_eq!(
            (line.control.x, line.control.right()),
            (glyph_x, tools_x + tools_w),
            "{width}: a number fills the glyph, the list and the tools"
        );
        // The last tool ends where the room ends, a gap before the end column.
        assert_eq!(columns.tool(&look, 2).right(), columns.tools.right());
    }
}

#[test]
fn the_reset_of_a_vector_is_always_drawn_and_faded_while_nothing_differs() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let spec = NumberSpec::new(0.01, 2);
    let line = PropertyLine::at(&look, Rect::new(0, 0, 436, look.control));
    let reset = line.action(&look, 1);
    let draw = |vector: &mut VectorField| {
        let mut canvas = canvas(460, look.control as u32);
        canvas.fill(0, 0, 460, look.control, look.panel);
        vector.draw_line(&mut canvas, (&text, &look), ("Position", &spec), &line);
        canvas
    };
    // At its default, and without defaults at all: drawn, faded.
    for mut vector in [
        VectorField::new([0.0; 3], false).with_defaults([0.0; 3]),
        VectorField::new([1.0; 3], false),
    ] {
        let canvas = draw(&mut vector);
        assert!(drawn(&canvas, reset, look.panel), "always drawn");
        assert!(
            seen(&canvas, reset)
                .into_iter()
                .flatten()
                .all(|pixel| pixel == look.panel || pixel != look.muted),
            "never at its full color while it cannot play"
        );
        assert_eq!(
            vector.cursor_line(&look, (&line, &spec), Rect::middle(reset)),
            Cursor::NotAllowed
        );
    }
}

#[test]
fn the_letter_of_an_axis_stands_before_its_field_whose_start_edge_takes_the_color_of_its_axis() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let spec = NumberSpec::new(0.01, 2);
    let line = PropertyLine::at(&look, Rect::new(0, 0, 436, look.control));
    let mut vector = VectorField::new([1.0, 2.0, 3.0], false);
    let mut canvas = canvas(460, look.control as u32);
    canvas.fill(0, 0, 460, look.control, look.panel);
    vector.draw_line(&mut canvas, (&text, &look), ("Position", &spec), &line);
    let width = (line.control.w - 2 * look.gap) / 3;
    for axis in 0..3 {
        let column = line.control.x + axis as i64 * (width + look.gap);
        let letter = Rect::new(column, 0, look.letter_slot.0, look.control);
        assert!(
            drawn(&canvas, letter, look.panel),
            "the letter, out of the field"
        );
        let field = column + look.letter_slot.0 + look.gap;
        assert_eq!(
            canvas.pixel(field, look.control / 2),
            Some(look.axes[axis]),
            "the start edge of the field in the color of its axis"
        );
        // The pointer: the arrow over the letter, what the field says over the field, framed as
        // the field frames itself.
        let over = |point| vector.cursor_line(&look, (&line, &spec), point);
        assert_eq!(
            over(Rect::middle(letter)),
            Cursor::Default,
            "over the letter"
        );
        let middle = (look.control / 2) as f32;
        assert_eq!(over((field as f32, middle)), Cursor::ResizeHorizontal);
        assert_eq!(over(((field - 1) as f32, middle)), Cursor::Default);
    }
}

/// A click at `point` on the vector in `line`: the first intent other than none.
fn press(
    vector: &mut VectorField,
    line: &PropertyLine,
    (look, text): (&Look, &crate::text::Text),
    point: (f32, f32),
) -> VectorIntent {
    let spec = NumberSpec::new(0.01, 2);
    click(point)
        .into_iter()
        .map(|event| vector.event_line(event, line, &spec, (look, text)))
        .find(|intent| *intent != VectorIntent::None)
        .unwrap_or(VectorIntent::None)
}

#[test]
fn a_press_on_the_name_unfolds_a_line_per_axis_each_with_its_padlock_and_its_reset() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let line = PropertyLine::at(&look, Rect::new(0, 0, 436, look.control));
    let mut vector = VectorField::new([0.0, 0.5, 0.0], false)
        .with_defaults([0.0; 3])
        .with_holds();
    let spec = NumberSpec::new(0.01, 2);
    let name = Rect::middle(line.label);
    assert_eq!(
        vector.cursor_line(&look, (&line, &spec), name),
        Cursor::Pointer
    );
    assert_eq!(
        press(&mut vector, &line, (&look, &text), name),
        VectorIntent::Unfolded(true)
    );
    assert_eq!(
        vector.height(&look, look.control),
        4 * look.control + 3 * look.gap
    );
    let [x, y, _] = [1, 2, 3].map(|rows| line.below(&look, rows));
    // The reset of X is inert (X is at its default); that of Y plays and puts Y back alone.
    assert_eq!(
        vector.cursor_line(&look, (&line, &spec), Rect::middle(x.action(&look, 1))),
        Cursor::NotAllowed
    );
    assert_eq!(
        press(
            &mut vector,
            &line,
            (&look, &text),
            Rect::middle(y.action(&look, 1))
        ),
        VectorIntent::Reset
    );
    assert_eq!(vector.values(), [0.0, 0.0, 0.0]);
    // The padlock of X holds X: its field is faded, nothing moves it.
    assert_eq!(
        vector.cursor_line(&look, (&line, &spec), Rect::middle(x.action(&look, 0))),
        Cursor::Pointer
    );
    assert_eq!(
        press(
            &mut vector,
            &line,
            (&look, &text),
            Rect::middle(x.action(&look, 0))
        ),
        VectorIntent::Held(0, true)
    );
    assert_eq!(vector.held(), [true, false, false]);
    let field = Rect::middle(x.control);
    assert_eq!(
        vector.cursor_line(&look, (&line, &spec), field),
        Cursor::NotAllowed
    );
    for event in drag(field, (field.0 + 80.0, field.1), NONE) {
        assert_eq!(
            vector.event_line(event, &line, &spec, (&look, &text)),
            VectorIntent::None
        );
    }
    assert_eq!(
        vector.values(),
        [0.0, 0.0, 0.0],
        "a held axis does not move"
    );
    let mut canvas = canvas(460, vector.height(&look, look.control) as u32);
    canvas.fill(0, 0, 460, canvas.height() as i64, look.panel);
    vector.draw_line(&mut canvas, (&text, &look), ("Position", &spec), &line);
    assert_eq!(
        canvas.pixel(x.control.x + look.axis_band + look.edge, x.control.y + 2),
        Some(look.faded(look.surface, true)),
        "the field of a held axis is faded"
    );
    // A second press lets it go; a press on the name folds the line back.
    assert_eq!(
        press(
            &mut vector,
            &line,
            (&look, &text),
            Rect::middle(x.action(&look, 0))
        ),
        VectorIntent::Held(0, false)
    );
    assert_eq!(
        press(&mut vector, &line, (&look, &text), name),
        VectorIntent::Unfolded(false)
    );
    assert_eq!(vector.height(&look, look.control), look.control);
}

/// A press on the padlock of an axis being typed is a press elsewhere: the value typed is
/// validated first, then the axis held; none is left shown and never given.
#[test]
fn a_press_on_the_padlock_of_an_axis_typed_validates_it_before_it_holds_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let line = PropertyLine::at(&look, Rect::new(0, 0, 436, look.control));
    let mut vector = VectorField::new([0.0, 0.5, 0.0], false)
        .with_defaults([0.0; 3])
        .with_holds();
    let spec = NumberSpec::new(0.01, 2);
    press(&mut vector, &line, (&look, &text), Rect::middle(line.label));
    let x = line.below(&look, 1);
    let play =
        |vector: &mut VectorField, event| vector.event_line(event, &line, &spec, (&look, &text));
    for event in click(Rect::middle(x.control)) {
        play(&mut vector, event);
    }
    assert_eq!(vector.editing(), Some(0), "X typed");
    play(&mut vector, Event::Key(Key::Letter('a'), COMMAND));
    play(&mut vector, Event::Text("5"));
    let intents: Vec<_> = click(Rect::middle(x.action(&look, 0)))
        .into_iter()
        .map(|event| play(&mut vector, event))
        .filter(|intent| *intent != VectorIntent::None)
        .collect();
    assert_eq!(
        intents,
        [
            VectorIntent::Axis(0, Intent::Committed(5.0)),
            VectorIntent::Held(0, true)
        ]
    );
    assert_eq!(vector.editing(), None);
    assert_eq!(vector.values(), [5.0, 0.5, 0.0]);
}

/// An axis held from elsewhere while it is typed (the position of another entity chosen, whose
/// axis is held): its typing is undone, the value of before given back to be put back, never
/// left shown and never given.
#[test]
fn an_axis_held_while_it_is_typed_gives_back_its_value_of_before() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let line = PropertyLine::at(&look, Rect::new(0, 0, 436, look.control));
    let mut vector = VectorField::new([0.0, 0.5, 0.0], false)
        .with_defaults([0.0; 3])
        .with_holds();
    let spec = NumberSpec::new(0.01, 2);
    let play =
        |vector: &mut VectorField, event| vector.event_line(event, &line, &spec, (&look, &text));
    vector.start_typing(false, &spec, &look);
    assert_eq!(
        play(&mut vector, Event::Text("5")),
        VectorIntent::Axis(0, Intent::Changed(5.0))
    );
    vector.set_held(0, true);
    assert_eq!(
        play(&mut vector, Event::Move((0.0, 0.0), NONE)),
        VectorIntent::Axis(0, Intent::Cancelled(0.0))
    );
    assert_eq!(vector.editing(), None);
    assert_eq!(vector.values(), [0.0, 0.5, 0.0]);
}

#[test]
fn a_held_axis_does_not_follow_the_proportions_nor_the_reset_of_its_line() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let line = PropertyLine::at(&look, Rect::new(0, 0, 436, look.control));
    let mut vector = VectorField::new([1.0, 2.0, 4.0], true)
        .with_defaults([1.0; 3])
        .with_holds();
    vector.locked = true;
    vector.set_held(2, true);
    let spec = NumberSpec::new(0.01, 2);
    let width = (line.control.w - 2 * look.gap) / 3;
    let first = (
        (line.control.x + look.letter_slot.0 + look.gap + width / 4) as f32,
        (look.control / 2) as f32,
    );
    for event in drag(first, (first.0 + 100.0, first.1), NONE) {
        vector.event_line(event, &line, &spec, (&look, &text));
    }
    assert_eq!(vector.values(), [2.0, 4.0, 4.0], "Z held keeps its value");
    assert_eq!(
        press(
            &mut vector,
            &line,
            (&look, &text),
            Rect::middle(line.action(&look, 1))
        ),
        VectorIntent::Reset
    );
    assert_eq!(vector.values(), [1.0, 1.0, 4.0], "the reset leaves Z held");
    // As the web's: the reset of the line plays while an axis differs, held or not; the held
    // axis stays where it is. That of the held axis itself does not play.
    assert_eq!(
        vector.cursor_line(&look, (&line, &spec), Rect::middle(line.action(&look, 1))),
        Cursor::Pointer,
    );
    assert_eq!(
        press(
            &mut vector,
            &line,
            (&look, &text),
            Rect::middle(line.action(&look, 1))
        ),
        VectorIntent::Reset
    );
    assert_eq!(vector.values(), [1.0, 1.0, 4.0], "Z held is not put back");
}

#[test]
fn a_line_of_setting_puts_its_words_under_its_head_its_name_in_place_and_its_reset_hidden_at_rest()
{
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let height = SettingLine::height(&text, &look, true);
    assert_eq!(
        height,
        2 * look.setting_padding + look.control + look.gap + text.line_height(look.caption.1),
        "12 above and under, the head of a control, a gap, the words"
    );
    let row = Rect::new(0, 0, 700, height);
    let line = SettingLine::at(&text, &look, row);
    assert_eq!(line.help.y, look.setting_padding + look.control + look.gap);
    assert_eq!(
        line.help.w, look.legend_width,
        "across the line, no wider than a legend"
    );
    assert_eq!(
        (line.reset.w, line.reset.h),
        (look.window_button, look.window_button)
    );
    assert_eq!(line.reset.right(), row.right());
    // The name stays in its place, its mark drawn or not; the rule is the raised surface.
    let draw = |modified: bool| {
        let mut canvas = canvas(700, height as u32);
        canvas.fill(0, 0, 700, height, look.chassis);
        line.draw(&mut canvas, &text, &look, ("Densité", "L'espace"), modified);
        canvas
    };
    let (plain, marked) = (draw(false), draw(true));
    let mark = Rect::new(line.label.x, line.label.y, look.modified_mark, line.label.h);
    assert!(!drawn(&plain, mark, look.chassis) && drawn(&marked, mark, look.chassis));
    let name = Rect::new(mark.right(), line.label.y, 200, line.label.h);
    assert_eq!(
        seen(&plain, name),
        seen(&marked, name),
        "the name does not move"
    );
    assert_eq!(plain.pixel(10, height - 1), Some(look.elevated));
    // At its default the reset of a window shows nothing.
    let mut canvas = canvas(700, height as u32);
    canvas.fill(0, 0, 700, height, look.chassis);
    let reset = ResetButton::default();
    reset.draw_in_window(&mut canvas, (&text, &look), line.reset, false);
    assert!(!drawn(&canvas, line.reset, look.chassis));
    reset.draw_in_window(&mut canvas, (&text, &look), line.reset, true);
    assert!(drawn(&canvas, line.reset, look.chassis));
}

/// One model to choose from.
struct One;

impl Models for One {
    fn count(&self) -> usize {
        1
    }

    fn model(&self, _: usize) -> TileSpec<'_> {
        TileSpec {
            kind: (crate::icons::Icon::Sparkle, [180, 120, 240, 255]),
            title: "Aube",
            sentence: "Sur cet ordinateur",
        }
    }

    fn refusal(&self, _: usize) -> Option<&str> {
        None
    }
}

#[test]
fn a_model_shows_its_picture_filling_the_box_of_its_line_and_its_control_no_chevron() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let line = Rect::new(0, 0, 300, look.tile_row);
    let mut sheet = canvas(300, line.h as u32);
    sheet.fill(0, 0, 300, line.h, look.panel);
    let spec = One.model(0);
    super::tile::draw_picture_line(&mut sheet, (&text, &look), line, &spec, false);
    // The frame of the picture: 40 square at 4 from the start of the line, its edge drawn.
    let inset = look.row_padding;
    assert_eq!(sheet.pixel(inset, line.h / 2), Some(look.border));
    let side = line.h - 2 * inset;
    assert_eq!(sheet.pixel(inset + side - 1, line.h / 2), Some(look.border));
    assert_eq!(sheet.pixel(inset + 2, inset + 2), Some(look.surface));
    // The control: as high as a control and the space of a line around it; nothing at its end.
    assert_eq!(
        ModelChoice::height(&look),
        look.control + 2 * look.row_padding
    );
    let rect = Rect::new(0, 0, 300, ModelChoice::height(&look));
    let mut canvas = canvas(300, rect.h as u32);
    canvas.fill(0, 0, 300, rect.h, look.panel);
    ModelChoice::new(8).draw(&mut canvas, (&text, &look), rect, (&One, Some(0)), "Aucun");
    let end = Rect::new(
        rect.right() - 40,
        look.edge + 1,
        30,
        rect.h - 2 * look.edge - 2,
    );
    assert!(!drawn(&canvas, end, look.surface), "no chevron");
    assert_eq!(canvas.pixel(inset + 2, inset + 2), Some(look.surface));
}

#[test]
fn the_name_of_a_new_document_has_its_name_above_and_its_extension_after_the_field() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let height = FileNameField::height(&text, &look);
    assert_eq!(
        height,
        text.line_height(look.form_style) + look.field_label_gap + look.control
    );
    let rect = Rect::new(0, 0, 400, height);
    let parts = FileNameField::parts(&text, &look, rect, ".mtlx");
    assert_eq!(parts.field.y, parts.label.bottom() + look.field_label_gap);
    assert_eq!(parts.field.x, 0);
    assert_eq!(parts.extension.x, parts.field.right() + look.gap);
    assert_eq!(parts.extension.right(), 400, "the extension ends the line");
    let mut name = FileNameField::new("Matière 1", 64);
    let mut canvas = canvas(400, height as u32);
    canvas.fill(0, 0, 400, height, look.chassis);
    name.draw(&mut canvas, (&text, &look), rect, ("Nom", ".mtlx"));
    assert!(drawn(&canvas, parts.label, look.chassis), "its name above");
    assert!(
        drawn(&canvas, parts.extension, look.chassis),
        "its extension after"
    );
    // What is typed goes to the name; the extension is never part of it.
    for event in click(Rect::middle(parts.field)) {
        name.event(event, (&text, &look), rect, ".mtlx");
    }
    name.event(
        Event::Key(Key::Letter('a'), COMMAND),
        (&text, &look),
        rect,
        ".mtlx",
    );
    assert_eq!(
        name.event(Event::Text("Or"), (&text, &look), rect, ".mtlx"),
        Intent::Edited
    );
    assert_eq!(name.field.text(), "Or");
    assert_eq!(
        name.cursor(
            (&text, &look),
            rect,
            (".mtlx", Rect::middle(parts.extension))
        ),
        Cursor::Default
    );
    // Without an extension the field takes the whole line.
    let bare = FileNameField::parts(&text, &look, rect, "");
    assert_eq!(bare.field.w, 400);
}

/// Folders in two columns: the first level, « Materials » chosen; its content, none chosen.
struct Project;

impl FolderTree for Project {
    fn columns(&self) -> usize {
        2
    }

    fn count(&self, column: usize) -> usize {
        [3, 2][column]
    }

    fn folder(
        &self,
        column: usize,
        index: usize,
    ) -> (crate::icons::Icon, Option<crate::canvas::Pixel>, &str) {
        let names = [["Assets", "Materials", "Scenes"], ["Metals", "Glass", ""]];
        (crate::icons::Icon::Folder, None, names[column][index])
    }

    fn chosen(&self, column: usize) -> Option<usize> {
        (column == 0).then_some(1)
    }
}

#[test]
fn the_folders_stand_in_columns_each_the_content_of_the_one_chosen_before() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 586, 288);
    let mut folders = FolderColumns::default();
    let top = text.line_height(look.form_style) + look.gap + look.edge;
    let (width, pitch) = (look.folder_columns.0, look.control + 2 * look.row_clear);
    let row = |column: i64, index: i64| {
        (
            (look.edge + column * (width + look.edge) + width / 2) as f32,
            (top + look.row_padding + index * pitch + look.control / 2) as f32,
        )
    };
    // A click on « Glass », in the second column.
    let mut chosen = Intent::None;
    for event in click(row(1, 1)) {
        let intent = folders.event(event, (&text, &look), rect, &Project);
        if intent != Intent::None {
            chosen = intent;
        }
    }
    assert_eq!(chosen, Intent::ChosenIn(1, 1));
    assert_eq!(
        folders.cursor((&text, &look), rect, (&Project, row(0, 0))),
        Cursor::Pointer
    );
    // The arrows from « Materials »: down, into the next column, back.
    let key =
        |key| FolderColumns::default().event(Event::Key(key, NONE), (&text, &look), rect, &Project);
    assert_eq!(key(Key::Down), Intent::ChosenIn(0, 2));
    assert_eq!(key(Key::Right), Intent::ChosenIn(1, 0));
    assert_eq!(key(Key::Up), Intent::ChosenIn(0, 0));
    // Drawn: the frame on the panel, « Materials » on the soft accent, a rule after each column.
    let mut canvas = canvas(586, 288);
    canvas.fill(0, 0, 586, 288, look.chassis);
    folders.draw(
        &mut canvas,
        (&text, &look),
        rect,
        (&Project, "sample-project / Materials", ("Vide", "Lecture…")),
    );
    let (x, y) = row(0, 1);
    assert_eq!(
        canvas.pixel(x as i64 + 30, y as i64),
        Some(look.accent_soft)
    );
    assert_eq!(
        canvas.pixel(look.edge + width, top + 100),
        Some(look.border)
    );
    assert_eq!(canvas.pixel(500, 250), Some(look.panel));
    // Columns wider than the frame give way at the start: the last is seen whole.
    struct Deep;
    impl FolderTree for Deep {
        fn columns(&self) -> usize {
            6
        }
        fn count(&self, _: usize) -> usize {
            1
        }
        fn folder(
            &self,
            _: usize,
            _: usize,
        ) -> (crate::icons::Icon, Option<crate::canvas::Pixel>, &str) {
            (crate::icons::Icon::Folder, None, "Dossier")
        }
        fn chosen(&self, _: usize) -> Option<usize> {
            Some(0)
        }
    }
    let mut chosen = Intent::None;
    let last = ((586 - look.edge - width / 2) as f32, row(0, 0).1);
    for event in click(last) {
        let intent = folders.event(event, (&text, &look), rect, &Deep);
        if intent != Intent::None {
            chosen = intent;
        }
    }
    assert_eq!(chosen, Intent::ChosenIn(5, 0));
}

#[test]
fn a_column_whose_folders_are_still_read_says_so_and_an_empty_one_says_it_is_empty() {
    /// A first level of one folder, chosen; its content, empty, read or not yet.
    struct Read(bool);
    impl FolderTree for Read {
        fn columns(&self) -> usize {
            2
        }
        fn count(&self, column: usize) -> usize {
            usize::from(column == 0)
        }
        fn folder(
            &self,
            _: usize,
            _: usize,
        ) -> (crate::icons::Icon, Option<crate::canvas::Pixel>, &str) {
            (crate::icons::Icon::Folder, None, "Materials")
        }
        fn chosen(&self, column: usize) -> Option<usize> {
            (column == 0).then_some(0)
        }
        fn reading(&self, column: usize) -> bool {
            self.0 && column == 1
        }
    }
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 586, 288);
    let second = {
        let top = text.line_height(look.form_style) + look.gap + look.edge;
        let width = look.folder_columns.0;
        let height = look.control + look.row_padding * 2;
        Rect::new(look.edge + width + look.edge, top, width, height)
    };
    // What the second column writes, with words only where it is read or only where it is empty.
    let inked = |tree: &Read, words: (&str, &str)| {
        let mut canvas = canvas(586, 288);
        canvas.fill(0, 0, 586, 288, look.chassis);
        FolderColumns::default().draw(&mut canvas, (&text, &look), rect, (tree, "", words));
        (second.x..second.right())
            .flat_map(|x| (second.y..second.bottom()).map(move |y| (x, y)))
            .any(|(x, y)| canvas.pixel(x, y) != Some(look.panel))
    };
    assert!(inked(&Read(true), ("", "Lecture…")), "read: it says so");
    assert!(!inked(&Read(true), ("Vide", "")), "read: not « empty »");
    assert!(inked(&Read(false), ("Vide", "")), "read: it is empty");
    assert!(!inked(&Read(false), ("", "Lecture…")));
}

#[test]
fn an_empty_place_of_a_shortcut_says_so_at_rest() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let words = KeyWords {
        mods: ["⇧", "⌘", "⌥"],
        keys: &[],
    };
    let rect = Rect::new(0, 0, 160, look.control);
    let middle = Rect::new(50, 4, 60, look.control - 8);
    let draw = |capture: &KeyCapture, shortcut: Option<(Key, Mods)>, help: &str| {
        let mut canvas = canvas(160, look.control as u32);
        canvas.fill(0, 0, 160, look.control, look.chassis);
        capture.draw_with_help(
            &mut canvas,
            (&text, &look),
            (rect, false),
            (shortcut, &words),
            ("Appuyez…", help),
        );
        canvas
    };
    // A quiet button (the panel's ground, no edge), its words in the middle.
    let rest = KeyCapture::default();
    let empty = draw(&rest, None, "");
    assert_eq!(empty.pixel(80, look.control / 2), Some(look.panel));
    assert_eq!(empty.pixel(80, 0), Some(look.panel), "no edge");
    assert!(!drawn(&empty, middle, look.panel));
    let none = draw(&rest, None, "Aucune");
    assert!(
        drawn(&none, middle, look.panel),
        "« Aucune », in its middle"
    );
    assert!(
        !drawn(&none, Rect::new(4, 4, 30, look.control - 8), look.panel),
        "nothing at its start"
    );
    // Its keys in the order of the system: Option, Shift, Command, then the key.
    let mut label = Small::new();
    super::capture::shortcut_words(
        &mut label,
        (Key::Letter('k'), COMMAND.with_shift(true).with_alt(true)),
        &words,
    );
    assert_eq!(label.as_str(), "⌥⇧⌘K");
    assert_eq!(look.shortcut_style, crate::text::Style::Shortcut);
    // Waiting for a combination: the accent.
    let mut waiting = KeyCapture::default();
    let at = (80.0, 10.0);
    waiting.event(Event::Down(at, NONE), rect);
    waiting.event(Event::Up(at, NONE), rect);
    assert!(waiting.is_waiting());
    let lit = draw(&waiting, None, "Aucune");
    assert_eq!(lit.pixel(80, 0), Some(look.accent));
}

#[test]
fn the_pointer_is_told_point_by_point_over_tiles_a_rail_a_bar_and_a_form() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    // Tiles: the hand over a tile, the arrow in the space after the last.
    let tiles = Tiles::default();
    let rect = Rect::new(0, 0, 400, 400);
    let lay = (TileLay::Grid(96), 2);
    assert_eq!(
        tiles.cursor_at((&text, &look), (rect, 0), lay, (40.0, 40.0)),
        Cursor::Pointer
    );
    assert_eq!(
        tiles.cursor_at((&text, &look), (rect, 0), lay, (390.0, 390.0)),
        Cursor::Default
    );
    // The bar of a collection: the bar of text over its search, not allowed over larger at its
    // greatest.
    let (_, _, greatest) = look.tile;
    let orders = ["Nom"];
    let view = BarView {
        display: true,
        grid: true,
        tile: greatest,
        orders: &orders,
        order: 0,
        tools: &[],
    };
    let bar = BrowserBar::new(32);
    let at = (Rect::new(0, 0, 600, look.control), BarLay::Header);
    let search = BrowserBar::part_rect((&text, &look), at, &view, BarPart::Search)
        .map_or((0.0, 0.0), Rect::middle);
    assert_eq!(
        bar.cursor_at((&text, &look), at, (&view, search)),
        Cursor::Text
    );
    let larger = BrowserBar::part_rect((&text, &look), at, &view, BarPart::Larger)
        .map_or((0.0, 0.0), Rect::middle);
    assert_eq!(
        bar.cursor_at((&text, &look), at, (&view, larger)),
        Cursor::NotAllowed
    );
    // A form: the double arrow over a number, not allowed over its reset at the default.
    let fields = [FormField {
        name: "Intensité",
        kind: FormKind::Number(NumberSpec::new(0.1, 1)),
        required: false,
        default: FormValue::Number(1.0),
        unbuilt: false,
        tool: None,
    }];
    let form = Form::new(&fields, &[], &look);
    let area = Rect::new(0, 0, 400, 200);
    let line = PropertyLine::at(&look, Rect::new(0, 0, 400, look.control));
    let cursor = |point| form.cursor_at((&text, &look), (area, 0), (&fields, point));
    assert_eq!(cursor(Rect::middle(line.control)), Cursor::ResizeHorizontal);
    assert_eq!(
        cursor(Rect::middle(line.action(&look, 1))),
        Cursor::NotAllowed
    );
    assert_eq!(cursor((200.0, 150.0)), Cursor::Default);
}

#[test]
fn the_status_bar_shows_the_arrow() {
    assert_eq!(StatusFlyout::cursor(), Cursor::Default);
}

#[test]
fn a_field_of_text_or_of_a_number_starts_its_words_12_in_and_a_number_reads_in_11() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    assert_eq!(look.input_padding, 12);
    assert_eq!(
        look.value_style,
        crate::text::Style::Figures,
        "11 points, not monospace"
    );
    let rect = Rect::new(0, 0, 200, look.control);
    let mut field = TextField::new(FieldKind::Text, "MMMM", 16);
    let mut sheet = canvas(200, look.control as u32);
    sheet.fill(0, 0, 200, look.control, look.panel);
    field.draw(&mut sheet, &text, &look, rect, "");
    let inside = |from: i64, to: i64| Rect::new(from, 4, to - from, look.control - 8);
    assert!(
        !drawn(&sheet, inside(2, 12), look.surface),
        "nothing before 12"
    );
    assert!(
        drawn(&sheet, inside(12, 40), look.surface),
        "the words from 12"
    );
    // Its edge: the light ink at 20 % over the surface at rest, the color of text while edited.
    assert_eq!(look.field_edge, crate::canvas::rgb(71, 71, 75));
    assert_eq!(sheet.pixel(100, 0), Some(look.field_edge));
    for event in click(Rect::middle(rect)) {
        field.event(event, rect, &look, &text);
    }
    field.draw(&mut sheet, &text, &look, rect, "");
    assert_eq!(sheet.pixel(100, 0), Some(look.text));
}

#[test]
fn a_search_writes_from_28_after_its_lens_and_the_search_of_a_window_from_12_without_one() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 200, look.control);
    let inside = |from: i64, to: i64| Rect::new(from, 4, to - from, look.control - 8);
    let sheet_of = |kind: FieldKind| {
        let mut field = TextField::new(kind, "MMMM", 16);
        let mut sheet = canvas(200, look.control as u32);
        sheet.fill(0, 0, 200, look.control, look.panel);
        field.draw(&mut sheet, &text, &look, rect, "");
        sheet
    };
    // A search of a panel: its lens from 8 (14 wide), nothing after it before 28, the words from
    // there.
    let search = sheet_of(FieldKind::Search);
    assert!(drawn(&search, inside(8, 22), look.surface), "the lens");
    assert!(
        !drawn(&search, inside(23, 28), look.surface),
        "nothing between the lens and 28"
    );
    assert!(drawn(&search, inside(28, 50), look.surface), "the words");
    // The search of the settings: no lens, the words from 12 as a field's.
    let window = sheet_of(FieldKind::WindowSearch);
    assert!(!drawn(&window, inside(2, 12), look.surface), "no lens");
    assert!(drawn(&window, inside(12, 40), look.surface), "the words");
    // Every field writes in 11 points, the form of a new document in 12.
    assert_eq!(look.field_style, crate::text::Style::Label);
    assert_eq!(look.form_style, crate::text::Style::Row);
}

#[test]
fn a_shortcut_another_command_holds_too_is_outlined_in_the_danger_and_filled_with_it_under_the_pointer()
 {
    let text = text(1.0);
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = Rect::new(4, 4, look.setting_controls.shortcut, look.control);
    let words = KeyWords {
        mods: ["⇧", "⌘", "⌥"],
        keys: &[],
    };
    let draw = |capture: &KeyCapture, clashing: bool| {
        let mut canvas = canvas(200, 40);
        capture.draw_with_help(
            &mut canvas,
            (&text, &look),
            (rect, clashing),
            (Some((Key::Letter('z'), NONE)), &words),
            ("", ""),
        );
        canvas
    };
    let edge = (rect.x + rect.w / 2, rect.y);
    let inside = (rect.x + look.edge + 2, rect.y + rect.h / 2);
    let at_rest = KeyCapture::default();
    assert_eq!(
        draw(&at_rest, false).pixel(edge.0, edge.1),
        Some(look.panel)
    );
    let outlined = draw(&at_rest, true);
    assert_eq!(outlined.pixel(edge.0, edge.1), Some(look.danger));
    assert_eq!(outlined.pixel(inside.0, inside.1), Some(look.panel));
    let mut over = KeyCapture::default();
    let _ = over.event(Event::Move(Rect::middle(rect), NONE), rect);
    let filled = draw(&over, true);
    assert_eq!(filled.pixel(inside.0, inside.1), Some(look.danger));
}

#[test]
fn the_colour_of_a_setting_is_its_swatch_alone_as_wide_as_its_room() {
    let text = text(1.0);
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let red = crate::canvas::rgb(0xe0, 0x31, 0x31);
    let rect = Rect::new(4, 4, look.setting_controls.swatch, look.control);
    let mut canvas = canvas(80, 40);
    let mut field = ColorField::new(red, None);
    field.swatch_only = true;
    field.draw(&mut canvas, &text, &look, rect);
    // The colour runs to the end of the room, inside its edge: no value written after it.
    let inside = look.edge + look.swatch.1;
    let middle = rect.y + rect.h / 2;
    assert_eq!(canvas.pixel(rect.right() - inside - 2, middle), Some(red));
    assert_eq!(canvas.pixel(rect.x + inside + 2, middle), Some(red));
}

#[test]
fn the_arrow_of_a_line_that_opens_a_submenu_is_in_the_muted_ink_of_a_shortcut() {
    // The « › » of a line of a submenu is muted, as its shortcut, at rest; in the ink on the
    // accent when the line is lit.
    const INNER: [MenuEntry<'static>; 1] = [MenuEntry::Item(MenuItem::new("Cube"))];
    let lines = [MenuEntry::Submenu(MenuItem::new("Ajouter"), &INNER)];
    let (text, look) = (
        text(2.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
    );
    let size = (320, look.control + 2 * look.menu_padding);
    let mut menu = super::menu::Menu::default();
    menu.open_beside(Rect::new(0, 0, 40, 40));
    let mut canvas = canvas(size.0 as u32, size.1 as u32);
    menu.draw_surface(
        (Level::List, &mut canvas),
        (&text, &look),
        &Entries(&lines),
        size,
    );
    let end = size.0 - look.menu_padding - look.field_padding;
    let arrow = Rect::new(
        end - look.glyph_row,
        look.menu_padding,
        look.glyph_row,
        look.control,
    );
    let light = |pixel: crate::canvas::Pixel| pixel[0].max(pixel[1]).max(pixel[2]);
    let brightest = seen(&canvas, arrow)
        .into_iter()
        .flatten()
        .map(light)
        .max()
        .unwrap_or_default();
    assert!(brightest > light(look.surface), "the arrow is drawn");
    assert!(
        brightest <= light(look.muted),
        "{brightest} brighter than the muted ink"
    );
}

#[test]
fn the_title_of_the_column_a_list_is_ordered_by_is_in_medium_in_the_ink_of_the_text() {
    // `05-lignes-des-listes.md`: « Nom ⌃ », trié, 11/16.5 en 500, clair; the others muted.
    use crate::text::Style;
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    assert_eq!(
        super::table::title_look(&look, true),
        (Style::LabelStrong, look.text)
    );
    assert_eq!(
        super::table::title_look(&look, false),
        (look.menu_style, look.muted)
    );
    // The same size as the others.
    let text = text(1.0);
    assert_eq!(
        text.centred(Style::LabelStrong, 0, 28),
        text.centred(look.menu_style, 0, 28)
    );
}

#[test]
fn a_menu_of_a_right_click_hangs_from_the_pointer_and_names_the_line_under_it_greyed_or_not() {
    use super::menu::Menu;
    use super::surface::Side;
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    const LINES: [MenuEntry<'static>; 3] = [
        MenuEntry::Item(MenuItem::new("Renommer l’objet")),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem {
            disabled: true,
            tip: "pas encore dans le moteur",
            ..MenuItem::new("Couper")
        }),
    ];
    let mut menu = Menu::default();
    menu.open_at((300, 120));
    let Some(surface) = menu.surface((&text, &look), &Entries(&LINES)) else {
        panic!("the menu is open");
    };
    // The point itself, at the top left of the menu, nothing between.
    assert_eq!(surface.anchor, Rect::new(300, 120, 0, 0));
    assert_eq!((surface.side, surface.gap), (Side::Below, 0));
    let size = surface.size;
    let pad = look.menu_padding;
    let middle = |top: i64| ((size.0 / 2) as f32, (top + look.control / 2) as f32);
    let first = menu.line_at(&look, &Entries(&LINES), (size, middle(pad)));
    assert_eq!(first.map(|(index, _)| index), Some(0));
    let rule = pad + look.control + look.menu_gap;
    assert_eq!(
        menu.line_at(
            &look,
            &Entries(&LINES),
            (size, ((size.0 / 2) as f32, rule as f32))
        ),
        None,
        "a rule names no line"
    );
    let greyed_top = rule + 2 * pad + look.edge + look.menu_gap;
    let Some((index, row)) = menu.line_at(&look, &Entries(&LINES), (size, middle(greyed_top)))
    else {
        panic!("the greyed line is named too");
    };
    assert_eq!(index, 2);
    assert_eq!(row.y, greyed_top);
    assert_eq!(
        menu.line_at(&look, &Entries(&LINES), (size, (-1.0, 1.0))),
        None
    );
}

#[test]
fn a_menu_shows_the_hand_over_a_line_not_allowed_over_a_greyed_one_and_the_status_bar_the_arrow() {
    use super::menu::Menu;
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    const INNER: [MenuEntry<'static>; 2] = [
        MenuEntry::Item(MenuItem::new("Cube")),
        MenuEntry::Item(MenuItem {
            disabled: true,
            ..MenuItem::new("Sphère")
        }),
    ];
    const LINES: [MenuEntry<'static>; 3] = [
        MenuEntry::Item(MenuItem::new("Dupliquer")),
        MenuEntry::Item(MenuItem {
            disabled: true,
            ..MenuItem::new("Coller")
        }),
        MenuEntry::Submenu(MenuItem::new("Ajouter"), &INNER),
    ];
    let mut menu = Menu::default();
    menu.open_beside(Rect::new(0, 0, 40, 40));
    let size = (200, 200);
    let column = |menu: &Menu, level: Level| -> Vec<Cursor> {
        (0..size.1)
            .map(|y| {
                menu.cursor_at(
                    (level, &look),
                    &Entries(&LINES[..]),
                    (size, (100.0, y as f32)),
                )
            })
            .collect()
    };
    let seen = column(&menu, Level::List);
    let first = |seen: &[Cursor], cursor: Cursor| seen.iter().position(|seen| *seen == cursor);
    let (hand, greyed, arrow) = (
        first(&seen, Cursor::Pointer),
        first(&seen, Cursor::NotAllowed),
        first(&seen, Cursor::Default),
    );
    assert!(arrow < hand, "the arrow over the room above the lines");
    assert!(
        hand < greyed,
        "the hand over « Dupliquer », not allowed over « Coller » under it"
    );
    assert!(greyed.is_some());
    // The line that opens a submenu shows the hand; its submenu, open, the same rule.
    let row = |index: i64| {
        let top = look.menu_padding + index * (look.control + look.menu_gap);
        (100.0, (top + look.control / 2) as f32)
    };
    assert_eq!(seen[row(2).1 as usize], Cursor::Pointer);
    // Pressed, it opens at once.
    menu.event_surface(
        (Level::List, Event::Down(row(2), NONE)),
        &look,
        &Entries(&LINES),
        size,
    );
    let sub = column(&menu, Level::Sub);
    assert_eq!(sub[row(0).1 as usize], Cursor::Pointer);
    assert_eq!(sub[row(1).1 as usize], Cursor::NotAllowed);
    assert_eq!(StatusFlyout::cursor(), Cursor::Default);
}

#[test]
fn a_button_may_wear_a_glyph_before_its_words_6_from_them_the_two_centred() {
    // « Créer un projet » and « Nouveau dossier » of the web editor: a new folder before the
    // words.
    use crate::icons::Icon;
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let words = "Nouveau dossier";
    let plain = Button::width(&text, &look, words);
    let with = Button::width_with(&text, &look, (words, Some(Icon::FolderPlus)));
    assert_eq!(with - plain, 14 + 6);
    let rect = Rect::new(0, 0, with, look.control);
    let mut canvas = canvas(with as u32, look.control as u32);
    Button::draw_with(
        &mut canvas,
        (&text, &look),
        rect,
        (words, ButtonKind::Primary, Some(Icon::FolderPlus)),
        &ButtonState::AT_REST,
    );
    let glyph = Rect::new(look.button_padding, (look.control - 14) / 2, 14, 14);
    assert!(drawn(&canvas, glyph, look.accent), "the glyph at the start");
}

#[test]
fn a_menu_keeps_8_at_its_end_for_its_bar_writes_its_shortcuts_in_10_and_grows_to_512() {
    // As the web editor's menus: their room 4 8 4 4, a shortcut in 10 points, 512 high at most.
    use super::menu::Menu;
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    assert_eq!(look.menu_most, 512);
    assert_eq!(look.menu_shortcut_style, crate::text::Style::Caption);
    const LINES: [MenuEntry<'static>; 1] = [MenuEntry::Item(MenuItem {
        shortcut: "F",
        ..MenuItem::new("Cadrer")
    })];
    let mut menu = Menu::default();
    menu.open_beside(Rect::new(0, 0, 40, 40));
    let size = (200, 40);
    let middle = (100.0, (look.menu_padding + look.control / 2) as f32);
    menu.event_surface(
        (Level::List, Event::Move(middle, NONE)),
        &look,
        &Entries(&LINES),
        size,
    );
    let mut canvas = canvas(200, 40);
    menu.draw_surface(
        (Level::List, &mut canvas),
        (&text, &look),
        &Entries(&LINES),
        size,
    );
    let y = middle.1 as i64;
    assert_eq!(canvas.pixel(look.menu_padding + 1, y), Some(look.accent));
    assert_eq!(canvas.pixel(200 - 8 - 1, y), Some(look.accent));
    assert_ne!(
        canvas.pixel(200 - 8, y),
        Some(look.accent),
        "8 kept at its end"
    );
}

#[test]
fn the_shortcut_of_a_line_of_a_menu_stands_20_after_its_words() {
    // `MenuRow` of the web editor: 8 between the parts of the line, 12 before the shortcut.
    use super::menu::Menu;
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let label = "Rechercher dans le navigateur de contenu";
    let bare = [MenuEntry::Item(MenuItem::new(label))];
    let keyed = [MenuEntry::Item(MenuItem {
        shortcut: "⌘B",
        ..MenuItem::new(label)
    })];
    let mut menu = Menu::default();
    menu.open_beside(Rect::new(0, 0, 40, 40));
    let width = |lines: &[MenuEntry<'_>]| {
        menu.surface((&text, &look), &Entries(lines))
            .map(|surface| surface.size.0)
    };
    let (Some(bare), Some(keyed)) = (width(&bare), width(&keyed)) else {
        panic!("the menu open");
    };
    assert!(bare > look.menu_min_width, "wider than the least");
    let shortcut = text.width(look.menu_shortcut_style, "⌘B");
    assert_eq!(keyed - bare, 20 + shortcut);
}

/// The tools of a file (← 🔍 ↗) are boxes of the side of a control in the frame of the list beside
/// them, as the web editor's (`SELECT_BOX`, 31c50f5f): the edge of a field round each, its
/// surface inside, the glyph in its middle; never a bare glyph.
#[test]
fn the_tools_of_a_file_are_boxes_in_the_frame_of_a_list() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 400, look.control);
    let spec = AssetSpec {
        kind: (crate::icons::Icon::File, [0, 160, 255, 255]),
        name: Some("ciel.hdr"),
        missing: false,
        empty: "Aucun",
        empty_glyph: None,
        missing_word: "",
        playable: [true; 3],
    };
    let mut drawn = canvas(400, look.control as u32);
    AssetField::new().draw(&mut drawn, &text, &look, rect, &spec);
    let columns = ChooserColumns::of(&look, rect);
    for index in 0..3 {
        let slot = columns.tool(&look, index);
        assert_eq!((slot.w, slot.h), (look.control, look.control));
        let middle = slot.x + slot.w / 2;
        assert_eq!(
            drawn.pixel(middle, slot.y),
            Some(look.field_edge),
            "tool {index}: top"
        );
        assert_eq!(
            drawn.pixel(middle, slot.bottom() - 1),
            Some(look.field_edge),
            "tool {index}: bottom"
        );
        assert_eq!(
            drawn.pixel(slot.x + 2, slot.y + slot.h / 2),
            Some(look.surface)
        );
    }
}

#[test]
fn a_list_framed_under_a_search_shows_the_hand_over_its_lines_and_the_bar_of_text_over_its_search()
{
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let field = AssetField::new();
    let files = ["sol.png", "ciel.hdr"];
    let size = (240, 200);
    let at = |point| field.surface_cursor(&look, &files, (size, point));
    // The search the height of a control at the top, the list under it.
    let middle_x = (size.0 / 2) as f32;
    assert_eq!(at((middle_x, (look.control / 2) as f32)), Cursor::Text);
    let list_top = look.control + look.menu_gap;
    let first = (
        middle_x,
        (list_top + look.menu_padding + look.control / 2) as f32,
    );
    assert_eq!(at(first), Cursor::Pointer);
}

#[test]
fn the_name_over_a_field_of_a_form_is_written_in_the_words_of_the_form_as_the_web_editor_s() {
    // The captions of a new document (its name, its template, its place): 12 points, muted.
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let words = "Emplacement";
    let mut named = canvas(200, 40);
    draw_field_name(&mut named, (&text, &look), ((0, 0), 200), words);
    let mut row = canvas(200, 40);
    let style = crate::text::Style::Row;
    let cut = crate::text::Cut::End;
    text.draw_within(&mut row, (0, 0), style, look.muted, words, 200, cut);
    assert!(named.bytes() == row.bytes(), "in the words of the form");
    let mut help = canvas(200, 40);
    draw_help(&mut help, &text, &look, (0, 0), 200, words);
    assert!(named.bytes() != help.bytes(), "not in the words of a help");
}

#[test]
fn the_button_that_makes_a_project_is_semibold_its_corners_4_edged_in_the_accent_and_darker_lit() {
    // `09-nouveau-document.md`: 12/18 600, radius 4, an edge of 1 in the accent, the accent
    // filled, rgb(46,99,220) under the pointer.
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    assert_eq!(
        Button::shape(&look, ButtonKind::Project),
        (crate::text::Style::Strong, 4)
    );
    assert_eq!(
        Button::shape(&look, ButtonKind::Primary),
        (look.button_style, 6),
        "the other buttons keep theirs"
    );
    let rect = Rect::new(0, 0, 191, 28);
    let mut state = ButtonState::default();
    state.event(Event::Move(Rect::middle(rect), NONE), rect);
    let mut lit = canvas(191, 28);
    let kind = (
        "Créer un projet",
        ButtonKind::Project,
        Some(crate::icons::Icon::FolderPlus),
    );
    Button::draw_with(&mut lit, (&text, &look), rect, kind, &state);
    assert_eq!(lit.pixel(20, 3), Some(crate::canvas::rgb(46, 99, 220)));
    assert_eq!(
        lit.pixel(20, 0),
        Some(look.accent),
        "its edge in the accent"
    );
}

#[test]
fn a_list_of_pages_of_the_settings_writes_12_in_a_new_document_8_and_its_rule_is_the_raised_grey() {
    // `10-reglages-et-clic-droit.md`: a page 0 12; `09-nouveau-document.md`: a kind 0 8, the
    // column ruled at its right in rgb(60,63,68).
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 224, 100);
    let items: [Answer<'_>; 1] = [(None, "Général")];
    let first_ink = |nav: NavList| {
        let mut drawn = canvas(224, 100);
        nav.draw_tinted(&mut drawn, (&text, &look), rect, (&items, 1), (&[], &[]));
        let x = (0..rect.w).find(|&x| (0..rect.h).any(|y| drawn.pixel(x, y) == Some(look.text)));
        (x, drawn.pixel(rect.right() - 1, 50))
    };
    let (plain, rule) = first_ink(NavList::default());
    let (wide, _) = first_ink(NavList::default().with_wide_lines());
    let (Some(plain), Some(wide)) = (plain, wide) else {
        panic!("the words of the line");
    };
    assert_eq!(wide - plain, 4, "12 in, not 8");
    assert_eq!(rule, Some(crate::canvas::rgb(60, 63, 68)));
}

#[test]
fn a_page_under_the_pointer_takes_the_ground_of_a_panel_and_a_page_under_another_steps_in_12() {
    // `09-nouveau-document.md`: a kind under the pointer on rgb(25,26,28);
    // `10-reglages-et-clic-droit.md`: the pages under « Rendu » stepped in, about 12.
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 224, 120);
    let page = |depth| NavPage {
        answer: (None, "Ombres"),
        depth,
        fold: None,
    };
    let pages = [page(0), page(1)];
    let mut nav = NavList::default().with_wide_lines();
    let first_line = (40.0, (look.nav.1 + look.control / 2) as f32);
    nav.event_pages(Event::Move(first_line, NONE), &look, rect, (&pages, 1));
    let mut drawn = canvas(224, 120);
    nav.draw_pages(&mut drawn, &text, &look, rect, (&pages, 1));
    let x = look.nav.1 + 2;
    assert_eq!(drawn.pixel(x, first_line.1 as i64), Some(look.panel));
    let ink_from = |top: i64| {
        (0..rect.w)
            .find(|&x| (top..top + look.control).any(|y| drawn.pixel(x, y) == Some(look.text)))
    };
    let pitch = look.control + look.menu_gap;
    let (Some(first), Some(second)) = (ink_from(look.nav.1), ink_from(look.nav.1 + pitch)) else {
        panic!("the words of the two pages");
    };
    assert_eq!(second - first, 12);
}

#[test]
fn a_row_hidden_keeps_its_glyph_and_a_row_greyed_is_drawn_whole_at_40_percent() {
    // `05-lignes-des-listes.md` §3: a row hidden has its title alone quiet and struck through, in
    // the color of text when chosen; a row greyed (« Collections », « Favoris » empty) stands at
    // 40 % of opacity, every part of it.
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let tint = crate::canvas::rgb(80, 200, 120);
    let rect = Rect::new(0, 0, 300, look.control);
    let spec = TreeSpec {
        depth: 0,
        branch: Some(true),
        icon: Some((crate::icons::Icon::Cube, Some(tint))),
        name: "Arbre",
        suffix: "",
        chosen: false,
        shown: None,
        greyed: false,
    };
    let inks = |spec: &TreeSpec<'_>| {
        let mut drawn = canvas(300, look.control as u32);
        drawn.fill(0, 0, 300, look.control, look.panel);
        TreeRow::default().draw(&mut drawn, (&text, &look), rect, spec, None);
        let parts = TreeRow::parts(&look, rect, (spec, None));
        let of = |part: Rect| -> Vec<_> { seen(&drawn, part).into_iter().flatten().collect() };
        let name = Rect::new(parts.name.x, rect.y, 40, rect.h);
        (of(parts.chevron), of(parts.glyph), of(name))
    };
    let hidden = TreeSpec {
        shown: Some(false),
        ..spec
    };
    let (_, glyph, name) = inks(&hidden);
    assert!(glyph.contains(&tint), "its glyph keeps its tint");
    assert!(name.contains(&look.muted) && !name.contains(&look.text));
    let (_, _, name) = inks(&TreeSpec {
        chosen: true,
        ..hidden
    });
    assert!(
        name.contains(&look.text),
        "chosen: its name in the color of text"
    );
    let greyed = TreeSpec {
        greyed: true,
        ..spec
    };
    // The chevron's thin strokes cover no whole pixel: its brightest is read.
    let brightest = |pixels: &[crate::canvas::Pixel]| pixels.iter().map(|pixel| pixel[1]).max();
    let (chevron, glyph, name) = inks(&greyed);
    let faded_text = look.faded(look.text, true)[1];
    assert!(brightest(&chevron) <= Some(faded_text), "its chevron");
    assert!(
        brightest(&inks(&spec).0) > Some(faded_text),
        "against one not greyed"
    );
    assert!(glyph.contains(&look.faded(tint, true)), "its glyph");
    assert!(name.contains(&look.faded(look.text, true)), "its name");
    assert!(!name.contains(&look.muted), "not merely muted");
}

#[test]
fn the_page_chosen_is_on_the_soft_accent_across_its_whole_line_of_28() {
    // `10-reglages-et-clic-droit.md`: a line of a page 28 high, corners of 4; chosen, its ground
    // the accent at 55 %, from its top to its bottom.
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 224, 120);
    let pages = [NavPage {
        answer: (None, "Apparence"),
        depth: 0,
        fold: None,
    }];
    let nav = NavList::default().with_wide_lines();
    let mut drawn = canvas(224, 120);
    nav.draw_pages(&mut drawn, &text, &look, rect, (&pages, 0));
    let line = nav.line_rect(&look, rect, (1, 0));
    assert_eq!(line.h, 28);
    let x = line.x + look.radius_small + 1;
    for y in [line.y, line.bottom() - 1] {
        assert_eq!(drawn.pixel(x, y), Some(look.accent_soft), "at {y}");
    }
}

#[test]
fn the_cross_of_a_tab_is_16_and_8_from_its_end_and_the_glyph_of_its_kind_stays_muted() {
    // `07-panneaux.md`: the tab « Main » ends at 459.1, its cross of 16 at 435.1 (its margin of
    // 4, then the padding of 4 of the tab); the glyph of the kind muted on the tab chosen too.
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let tabs = [Tab {
        label: "Main",
        icon: Some(crate::icons::Icon::Cube),
        unsaved: false,
        closable: true,
    }];
    let tall = super::test_kit::TAB_BAND;
    let band = Rect::new(0, 0, 400, tall);
    let Some((tab, Some(cross))) = TabStrip::tab_rect((&text, &look), band, (&tabs, 0), 0) else {
        panic!("the tab and its cross");
    };
    assert_eq!((cross.w, cross.h), (16, 16));
    assert_eq!(tab.right() - cross.right(), 8);
    let mut drawn_tab = canvas(400, tall as u32);
    let focused = true;
    TabStrip::default().draw(&mut drawn_tab, &text, &look, (band, focused), (&tabs, 0));
    let glyph = Rect::new(tab.x + look.tab_padding, tab.y, look.glyph_row, tab.h);
    let inks: Vec<_> = seen(&drawn_tab, glyph).into_iter().flatten().collect();
    assert!(inks.contains(&look.muted), "the glyph in the muted ink");
    assert!(!inks.contains(&look.text), "never in the ink of the name");
    // Under the pointer, the cross takes the raised ground in a square of its radius, its
    // corners left as they were.
    let mut strip = TabStrip::default();
    strip.event(
        Event::Move(Rect::middle(cross), NONE),
        (&text, &look),
        band,
        (&tabs, 0),
    );
    let mut lit = canvas(400, tall as u32);
    strip.draw(&mut lit, &text, &look, (band, focused), (&tabs, 0));
    let near_corner = (cross.x + 2, cross.y + 3);
    assert_eq!(lit.pixel(near_corner.0, near_corner.1), Some(look.elevated));
    // The one button of a glyph, at the size of a tab: drawn alone on the ground of the tab, it
    // gives the same pixels, lit and at rest.
    let tab_ground = look.elevated;
    for (strip_drawn, over) in [(&lit, true), (&drawn_tab, false)] {
        let mut alone = canvas(400, tall as u32);
        alone.fill(cross.x, cross.y, cross.w, cross.h, tab_ground);
        ToolButton::draw_kept(
            &mut alone,
            (&text, &look),
            (ToolHost::Tab, crate::icons::Icon::Close),
            (cross.x, cross.y),
            &ButtonState::hovering(over),
            (false, false, None),
        );
        assert_eq!(seen(strip_drawn, cross), seen(&alone, cross), "lit: {over}");
    }
}

#[test]
fn a_tab_and_its_cross_go_dark_when_the_pointer_leaves_the_window() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let tab = |label| Tab {
        label,
        icon: None,
        unsaved: false,
        closable: true,
    };
    let tabs = [tab("Main"), tab("Second")];
    let tall = super::test_kit::TAB_BAND;
    let band = Rect::new(0, 0, 400, tall);
    let focused = true;
    let Some((_, Some(cross))) = TabStrip::tab_rect((&text, &look), band, (&tabs, 0), 1) else {
        panic!("the second tab and its cross");
    };
    let drawn = |strip: &TabStrip| {
        let mut drawn = canvas(400, tall as u32);
        strip.draw(&mut drawn, &text, &look, (band, focused), (&tabs, 0));
        drawn.bytes().to_vec()
    };
    let at_rest = drawn(&TabStrip::default());
    let mut strip = TabStrip::default();
    let to_strip =
        |strip: &mut TabStrip, event| strip.event(event, (&text, &look), band, (&tabs, 0));
    to_strip(&mut strip, Event::Move(Rect::middle(cross), NONE));
    assert_ne!(
        drawn(&strip),
        at_rest,
        "the tab and its cross lit under the pointer"
    );
    to_strip(&mut strip, Event::FocusLost);
    assert_eq!(
        drawn(&strip),
        at_rest,
        "nothing stays lit once the pointer is gone"
    );
}
