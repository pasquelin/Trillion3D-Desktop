//! The tests of the controls added from the rest of the chart: the events of a real use give the
//! intent expected.

use super::test_kit::*;
use super::*;
use crate::canvas::{Canvas, rgb};
use crate::icons::Icon;
use crate::text::Text;

/// The entries of a context menu of a row of the scene.
const SUBMENU: [MenuEntry<'static>; 2] = [
    MenuEntry::Item(MenuItem::new("Cube")),
    MenuEntry::Item(MenuItem::new("Sphère")),
];
const ENTRIES: [MenuEntry<'static>; 6] = [
    MenuEntry::Heading("Acteur"),
    MenuEntry::Item(MenuItem {
        shortcut: "⌘D",
        ..MenuItem::new("Dupliquer")
    }),
    MenuEntry::Item(MenuItem {
        disabled: true,
        ..MenuItem::new("Coller")
    }),
    MenuEntry::Separator,
    MenuEntry::Submenu(MenuItem::new("Ajouter"), &SUBMENU),
    MenuEntry::Item(MenuItem {
        shortcut: "⌫",
        icon: Some((Icon::Trash, None)),
        ..MenuItem::new("Supprimer")
    }),
];

#[test]
fn a_context_menu_chooses_by_keys_skips_what_cannot_play_and_opens_its_submenu() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bounds = Rect::new(0, 0, 800, 600);
    let mut menu = Menu::default();
    menu.open((100, 100));
    assert!(menu.is_open());
    let key = |menu: &mut Menu, key: Key| {
        menu.event(Event::Key(key, NONE), &text, &look, &ENTRIES, bounds)
    };
    // Down lands on « Dupliquer » (the title is skipped), then skips « Coller », which cannot play.
    key(&mut menu, Key::Down);
    key(&mut menu, Key::Down);
    assert_eq!(
        key(&mut menu, Key::Right),
        Intent::None,
        "the submenu opens"
    );
    key(&mut menu, Key::Down);
    assert_eq!(key(&mut menu, Key::Enter), Intent::ChosenIn(4, 1));
    assert!(!menu.is_open());
    // Escape closes; a press outside closes.
    menu.open((100, 100));
    assert_eq!(key(&mut menu, Key::Escape), Intent::Closed);
    menu.open((100, 100));
    assert_eq!(
        menu.event(
            Event::Down((700.0, 500.0), NONE),
            &text,
            &look,
            &ENTRIES,
            bounds
        ),
        Intent::Closed
    );
}

#[test]
fn a_context_menu_chooses_by_a_click_and_a_line_that_cannot_play_does_nothing() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bounds = Rect::new(0, 0, 800, 600);
    let mut menu = Menu::default();
    menu.open((100, 100));
    let mut first = canvas(800, 600);
    menu.draw(&mut first, &text, &look, &ENTRIES, bounds);
    // The lines: padding, title, Dupliquer, Coller, rule, Ajouter, Supprimer.
    let line = |index: i64| {
        (
            150.0,
            (100 + look.menu_padding + index * (look.control + look.menu_gap) + look.control / 2)
                as f32,
        )
    };
    let mut intents = Vec::new();
    for event in click(line(2)) {
        intents.push(menu.event(event, &text, &look, &ENTRIES, bounds));
    }
    assert_eq!(
        intents,
        vec![Intent::None, Intent::None],
        "« Coller » cannot play"
    );
    assert!(menu.is_open());
    let mut intents = Vec::new();
    for event in click(line(1)) {
        intents.push(menu.event(event, &text, &look, &ENTRIES, bounds));
    }
    assert_eq!(intents.last(), Some(&Intent::Chosen(1)));
    // Near the corner of the window it opens to the other side, inside.
    menu.open((790, 590));
    let mut canvas = canvas(800, 600);
    menu.draw(&mut canvas, &text, &look, &ENTRIES, bounds);
    assert_ne!(
        canvas.pixel(700, 500),
        Some([0, 0, 0, 0]),
        "drawn up and to the left"
    );
    let Some(placed) = menu.rect(&text, &look, &ENTRIES, bounds) else {
        panic!("the menu is open");
    };
    assert!(
        placed.x >= bounds.x
            && placed.y >= bounds.y
            && placed.right() <= bounds.right()
            && placed.bottom() <= bounds.bottom(),
        "inside the window: {placed:?}"
    );
}

#[test]
fn a_line_of_property_keeps_its_columns_and_its_reset_plays_only_when_the_value_differs() {
    let look = Look::chart(1.0);
    let line = PropertyLine::at(&look, Rect::new(0, 0, 300, look.control));
    assert_eq!(line.label.w, 90, "30 % of the line");
    let wide = PropertyLine::at(&look, Rect::new(0, 0, 1000, look.control));
    assert_eq!(wide.label.w, 200, "200 points at most");
    assert_eq!(line.actions.right(), 300);
    assert_eq!(line.actions.w, 2 * look.control);
    assert!(line.control.right() < line.actions.x && line.control.x > line.label.right());
    let mut reset = ResetButton::default();
    let button = line.action(&look, 1);
    let mut intents = Vec::new();
    for event in click(center(button)) {
        intents.push(reset.event(event, button, false));
    }
    assert_eq!(
        intents,
        vec![Intent::None, Intent::None],
        "the value is its default"
    );
    for event in click(center(button)) {
        intents.push(reset.event(event, button, true));
    }
    assert_eq!(intents.last(), Some(&Intent::Pressed));
}

#[test]
fn a_vector_changes_one_value_and_with_its_padlock_keeps_the_proportions() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let spec = NumberSpec::new(0.01, 2);
    let rect = Rect::new(0, 0, 330, look.control);
    let mut vector = VectorField::new([1.0, 2.0, 4.0], true);
    // The first field, dragged 50 points right: 0.5 more.
    let intents: Vec<VectorIntent> = drag((30.0, 10.0), (80.0, 10.0), NONE)
        .iter()
        .map(|event| vector.event(*event, rect, &spec, &look, &text))
        .filter(|intent| *intent != VectorIntent::None)
        .collect();
    assert_eq!(
        intents,
        vec![
            VectorIntent::Axis(0, Intent::Changed(1.5)),
            VectorIntent::Axis(0, Intent::Committed(1.5))
        ]
    );
    assert_eq!(vector.values(), [1.5, 2.0, 4.0]);
    // The padlock at the end; locked, doubling the first doubles the others.
    let lock = (
        (330 - look.control_inline / 2) as f32,
        (look.control / 2) as f32,
    );
    let mut locked = VectorIntent::None;
    for event in click(lock) {
        let intent = vector.event(event, rect, &spec, &look, &text);
        if intent != VectorIntent::None {
            locked = intent;
        }
    }
    assert_eq!(locked, VectorIntent::Locked(true));
    for event in drag((30.0, 10.0), (180.0, 10.0), NONE) {
        vector.event(event, rect, &spec, &look, &text);
    }
    assert_eq!(vector.values(), [3.0, 4.0, 8.0]);
    let mut canvas = canvas(400, 40);
    vector.draw(&mut canvas, &text, &look, &spec, rect);
}

#[test]
fn a_locked_vector_keeps_its_proportions_step_by_step_through_zero_and_after_escape() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let spec = NumberSpec::new(0.01, 2);
    let rect = Rect::new(0, 0, 330, look.control);
    let mut vector = VectorField::new([1.0, 0.5, 2.0], true);
    vector.locked = true;
    let play = |vector: &mut VectorField, event| vector.event(event, rect, &spec, &look, &text);
    // A slow drag, a point at a time: 1 to 1.2, the second follows to 0.6, never stuck at 0.5.
    let from = (30.0, 10.0);
    play(&mut vector, Event::Down(from, NONE));
    for step in 1..=20 {
        play(&mut vector, Event::Move((from.0 + step as f32, 10.0), NONE));
    }
    play(&mut vector, Event::Up((from.0 + 20.0, 10.0), NONE));
    assert_eq!(vector.values(), [1.2, 0.6, 2.4]);
    // Typed: « 0 » then « 0.5 »: the others never stay at zero.
    let [down, up] = click(from);
    play(&mut vector, down);
    play(&mut vector, up);
    play(&mut vector, Event::Key(Key::Letter('a'), COMMAND));
    play(&mut vector, Event::Text("0"));
    assert_eq!(vector.values(), [0.0, 0.0, 0.0]);
    play(&mut vector, Event::Text(",6"));
    assert_eq!(vector.values(), [0.6, 0.3, 1.2]);
    // Escape: all three come back.
    play(&mut vector, Event::Key(Key::Escape, NONE));
    assert_eq!(vector.values(), [1.2, 0.6, 2.4]);
}

#[test]
fn a_color_typed_then_undone_or_validated_unreadable_comes_back_to_the_color_of_before() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let rect = Rect::new(10, 10, 220, look.control);
    let before = rgb(0x33, 0x36, 0x3b);
    let hex_point = ((10 + look.swatch.0 + look.gap + 10) as f32, 20.0);
    for ending in [Event::Key(Key::Escape, NONE), Event::Text("1")] {
        let mut field = ColorField::new(before, None);
        let mut play = |event| field.event_field(event, rect, &look, &text);
        play(Event::Down(hex_point, NONE));
        play(Event::Up(hex_point, NONE));
        play(Event::Key(Key::Letter('a'), COMMAND));
        assert_eq!(
            play(Event::Text("#ff0000")),
            ColorIntent::Changed(rgb(255, 0, 0))
        );
        let last = match ending {
            Event::Key(..) => play(ending),
            _ => {
                play(ending);
                play(Event::Key(Key::Enter, NONE))
            }
        };
        assert_eq!(last, ColorIntent::Cancelled(before), "after {ending:?}");
        assert_eq!(field.color(), before, "after {ending:?}");
    }
}

#[test]
fn a_drag_in_the_picker_cut_by_the_loss_of_the_focus_ends_with_its_color() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let rect = Rect::new(20, 20, 200, look.control);
    let mut field = ColorField::new(rgb(40, 80, 160), None);
    let swatch = Rect::new(rect.x, rect.y, look.swatch.0, rect.h);
    let [down, up] = click(center(swatch));
    field.event_field(down, rect, &look, &text);
    field.event_field(up, rect, &look, &text);
    let Some(surface) = field.surface(&look, rect) else {
        panic!("open");
    };
    let size = surface.size;
    let middle = ((size.0 / 2) as f32, (look.gap + 40) as f32);
    let corner = ((size.0 - look.gap - 1) as f32, look.gap as f32);
    field.event_surface(Event::Down(middle, NONE), (&text, &look), size);
    let ColorIntent::Changed(dragged) =
        field.event_surface(Event::Move(corner, NONE), (&text, &look), size)
    else {
        panic!("the drag changes the color");
    };
    assert_eq!(
        field.event_surface(Event::FocusLost, (&text, &look), size),
        ColorIntent::Committed(dragged),
        "the color dragged is kept, as the setting will be"
    );
    assert!(
        field.surface(&look, rect).is_none(),
        "and the picker closes"
    );
}

#[test]
fn a_color_is_typed_picked_dragged_and_put_back_to_its_default() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bounds = Rect::new(0, 0, 800, 600);
    let rect = Rect::new(10, 10, 220, look.control);
    let default = rgb(0x33, 0x36, 0x3b);
    let mut field = ColorField::new(default, Some(default));
    let play = |field: &mut ColorField, events: &[Event<'_>]| -> Vec<ColorIntent> {
        events
            .iter()
            .map(|event| field.event(*event, rect, &look, &text, bounds))
            .filter(|intent| *intent != ColorIntent::None)
            .collect()
    };
    // The value in hexadecimal, clicked, typed and validated.
    let hex_point = ((10 + look.swatch.0 + look.gap + 10) as f32, 20.0);
    let intents = play(
        &mut field,
        &[
            Event::Down(hex_point, NONE),
            Event::Up(hex_point, NONE),
            Event::Key(Key::Letter('a'), COMMAND),
            Event::Text("#ff8000"),
            Event::Key(Key::Enter, NONE),
        ],
    );
    assert_eq!(
        intents,
        vec![
            ColorIntent::Changed(rgb(255, 128, 0)),
            ColorIntent::Committed(rgb(255, 128, 0))
        ]
    );
    assert_eq!(field.color(), rgb(255, 128, 0));
    // The reset at the end puts the default back, and then cannot play.
    let reset = (
        (230 - look.control_inline / 2) as f32,
        (10 + look.control / 2) as f32,
    );
    assert_eq!(
        play(&mut field, &click(reset)),
        vec![ColorIntent::Committed(default)]
    );
    assert_eq!(play(&mut field, &click(reset)), vec![]);
    // The swatch opens the picker; a drag to the top right of its square gives a full color of
    // its hue, one step of undo at the release; Escape closes it.
    let swatch = (20.0, 20.0);
    assert_eq!(play(&mut field, &click(swatch)), vec![ColorIntent::Opened]);
    assert!(field.is_open());
    let picker_top = 10 + look.control + look.menu_gap + look.gap;
    let middle = ((10 + look.gap + 100) as f32, (picker_top + 70) as f32);
    let corner = ((10 + look.gap + 200) as f32, (picker_top + 1) as f32);
    let intents = play(&mut field, &drag(middle, corner, NONE));
    assert_eq!(intents.len(), 3, "{intents:?}");
    assert!(matches!(intents[1], ColorIntent::Changed(_)), "{intents:?}");
    let ColorIntent::Committed(picked) = intents[2] else {
        panic!("{intents:?}");
    };
    // Near the top right of the square: about the most value and the most saturation.
    let most = picked[0].max(picked[1]).max(picked[2]);
    let least = picked[0].min(picked[1]).min(picked[2]);
    assert!(most >= 240 && least <= 32, "a full color: {picked:?}");
    assert_eq!(
        play(&mut field, &[Event::Key(Key::Escape, NONE)]),
        vec![ColorIntent::Closed]
    );
    // Opened again, a press outside closes it.
    play(&mut field, &click(swatch));
    assert_eq!(
        play(&mut field, &[Event::Down((700.0, 500.0), NONE)]),
        vec![ColorIntent::Closed]
    );
    let mut canvas = canvas(800, 600);
    field.draw(&mut canvas, &text, &look, rect);
    field.draw_picker(&mut canvas, &text, &look, rect, bounds);
    assert!(!field.is_open());
}

#[test]
fn a_channel_typed_in_the_picker_changes_the_color() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bounds = Rect::new(0, 0, 800, 600);
    let rect = Rect::new(10, 10, 220, look.control);
    let mut field = ColorField::new(rgb(0, 0, 0), None);
    field.event(Event::Down((20.0, 20.0), NONE), rect, &look, &text, bounds);
    field.event(Event::Up((20.0, 20.0), NONE), rect, &look, &text, bounds);
    // The field of red, first of the row under the band of hues.
    let row = 10 + look.control + look.menu_gap + look.gap * 3 + 140 + 12;
    let red = ((10 + look.gap + 30) as f32, (row + look.control / 2) as f32);
    let mut last = ColorIntent::None;
    for event in [
        Event::Down(red, NONE),
        Event::Up(red, NONE),
        Event::Key(Key::Letter('a'), COMMAND),
        Event::Text("200"),
        Event::Key(Key::Enter, NONE),
    ] {
        let intent = field.event(event, rect, &look, &text, bounds);
        if intent != ColorIntent::None {
            last = intent;
        }
    }
    assert_eq!(last, ColorIntent::Committed(rgb(200, 0, 0)));
    assert!(field.is_open(), "the picker stays open");
}

/// Draws the controls of the chart in their states at `scale` on `canvas` from `x`.
fn chart_sheet(canvas: &mut Canvas, x: i64, scale: f64) {
    let look = Look::chart(scale);
    let text = text(scale);
    let at = |points: f64| crate::theme::px(points, scale);
    let width = at(440.0);
    let bounds = Rect::new(x, 0, width, at(560.0));
    canvas.fill(bounds.x, bounds.y, bounds.w, bounds.h, look.panel);
    let row = |n: f64| {
        Rect::new(
            x + at(8.0),
            at(8.0 + 32.0 * n),
            width - at(16.0),
            look.control,
        )
    };
    // Lines of property: a vector with its padlock, a color with its reset, a name.
    let line = PropertyLine::at(&look, row(0.0));
    line.draw_label(canvas, &text, &look, "Position (m)", None);
    let mut vector = VectorField::new([0.0, 2.61, 8.43], true);
    vector.draw(
        canvas,
        &text,
        &look,
        &NumberSpec::new(0.01, 2),
        line.control,
    );
    let line = PropertyLine::at(&look, row(1.0));
    line.draw_label(canvas, &text, &look, "Couleur du fond", None);
    let mut color = ColorField::new(rgb(0x33, 0x36, 0x3b), Some(rgb(0, 0, 0)));
    color.draw(canvas, &text, &look, line.control);
    let line = PropertyLine::at(&look, row(2.0));
    line.draw_label(canvas, &text, &look, "Intensité", None);
    draw_readout(
        canvas,
        &text,
        &look,
        line.control,
        line.control.right(),
        "1,25 lx",
    );
    draw_help(
        canvas,
        &text,
        &look,
        (line.control.x, row(2.0).bottom()),
        line.control.w,
        "Une aide sous la ligne",
    );
    // The picker of a color, open.
    let picked = row(4.0);
    let mut open = ColorField::new(rgb(0x34, 0x6e, 0xf2), None);
    open.event(
        Event::Down((picked.x as f32 + 4.0, picked.y as f32 + 4.0), NONE),
        picked,
        &look,
        &text,
        bounds,
    );
    open.event(
        Event::Up((picked.x as f32 + 4.0, picked.y as f32 + 4.0), NONE),
        picked,
        &look,
        &text,
        bounds,
    );
    open.draw(canvas, &text, &look, picked);
    open.draw_picker(canvas, &text, &look, picked, bounds);
    // A context menu, its submenu open.
    let mut menu = Menu::default();
    menu.open((x + at(250.0), at(380.0)));
    for key in [Key::Down, Key::Down, Key::Down, Key::Right] {
        menu.event(Event::Key(key, NONE), &text, &look, &ENTRIES, bounds);
    }
    menu.draw(canvas, &text, &look, &ENTRIES, bounds);
}

#[test]
fn the_sheet_of_the_controls_of_the_chart() {
    let mut canvas = canvas(1340, 1130);
    canvas.fill(0, 0, 1340, 1130, crate::theme::CHASSIS);
    chart_sheet(&mut canvas, 0, 1.0);
    chart_sheet(&mut canvas, 450, 2.0);
    keep_sheet(&canvas, "P2_APERCU_CHART_SHEET");
}

const TABS: [Tab<'static>; 3] = [
    Tab {
        label: "Scène",
        icon: Some(Icon::Cube),
        unsaved: true,
        closable: true,
    },
    Tab {
        label: "Matière du sol",
        icon: None,
        unsaved: false,
        closable: true,
    },
    Tab {
        label: "Accueil",
        icon: None,
        unsaved: false,
        closable: false,
    },
];

#[test]
fn the_cross_of_a_tab_shows_without_the_pointer_and_its_mark_not_saved_follows_its_name() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let band = Rect::new(0, 0, 600, look.tab_band);
    let mut canvas = canvas(600, look.tab_band as u32);
    // The second tab chosen: the first, not saved, is neither chosen nor under the pointer.
    TabStrip::default().draw(
        &mut canvas,
        &text,
        &look,
        (band, TabKind::Documents { focused: true }),
        (&TABS, 1),
    );
    let (down, across) = look.tab_margin;
    let width = 2 * look.tab_padding
        + look.glyph_row
        + look.gap / 2
        + text.width(Style::Row, TABS[0].label)
        + look.modified_mark
        + look.gap / 2
        + look.gap / 2
        + look.tab_close;
    let right = band.x + look.gutter + across + width;
    let cross = (
        right - look.tab_padding - look.tab_close / 2,
        band.y + down + (band.h - 2 * down) / 2,
    );
    let at = canvas.pixel(cross.0, cross.1);
    assert_ne!(at, Some(look.panel), "the cross is drawn at rest");
    assert_ne!(
        at,
        Some(look.warning),
        "the mark not saved is no longer in its place"
    );
    let marked = (band.x..right - look.tab_padding - look.tab_close)
        .flat_map(|x| (band.y..band.bottom()).map(move |y| (x, y)))
        .any(|(x, y)| canvas.pixel(x, y) == Some(look.warning));
    assert!(marked, "the mark follows the name");
}

#[test]
fn tabs_that_do_not_fit_stay_in_their_band_the_chosen_shown_the_rest_in_the_menu_of_the_overflow() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    // Room for about one tab and the button of the overflow.
    let band = Rect::new(0, 0, 150, look.tab_band);
    let mut wide = canvas(600, look.tab_band as u32);
    wide.fill(0, 0, 600, look.tab_band, crate::theme::CHASSIS);
    let mut strip = TabStrip::default();
    // The last tab chosen: it is shown, nothing is drawn past the band.
    strip.draw(
        &mut wide,
        &text,
        &look,
        (band, TabKind::Documents { focused: true }),
        (&TABS, 2),
    );
    let past = (band.right()..600)
        .any(|x| (0..look.tab_band).any(|y| wide.pixel(x, y) != Some(crate::theme::CHASSIS)));
    assert!(!past, "nothing past the band");
    let middle = look.tab_band / 2;
    assert!(
        (band.x..band.right()).any(|x| wide.pixel(x, middle) == Some(look.elevated)),
        "the tab chosen, the last, is shown with its ground"
    );
    let play = |strip: &mut TabStrip, event| strip.event(event, (&text, &look), band, (&TABS, 2));
    // Nothing chosen past the band either.
    assert_eq!(
        play(&mut strip, Event::Down((300.0, 20.0), NONE)),
        TabIntent::None
    );
    // The button of the overflow at the end of the band opens the menu of every tab.
    let side = look.control_inline;
    let button = (
        (band.right() - look.tab_margin.1 - side / 2) as f32,
        (band.h / 2) as f32,
    );
    for event in click(button) {
        play(&mut strip, event);
    }
    let Some(surface) = strip.surface((&text, &look), (&TABS, 2)) else {
        panic!("the menu of the overflow is open");
    };
    let lines = 3 * look.control + 2 * look.menu_gap + 2 * look.menu_padding;
    assert_eq!(surface.size.1, lines, "every tab");
    let size = surface.size;
    let first = (
        (size.0 / 2) as f32,
        (look.menu_padding + look.control / 2) as f32,
    );
    strip.event_surface(Event::Down(first, NONE), &look, (&TABS, 2), size);
    assert_eq!(
        strip.event_surface(Event::Up(first, NONE), &look, (&TABS, 2), size),
        TabIntent::Choose(0)
    );
    // Wide enough again: no overflow, every tab where it was.
    let roomy = Rect::new(0, 0, 600, look.tab_band);
    let second = (look.gutter as f32 + 140.0, 20.0);
    assert_eq!(
        strip.event(Event::Down(second, NONE), (&text, &look), roomy, (&TABS, 2)),
        TabIntent::Choose(1)
    );
}

#[test]
fn a_tab_is_chosen_closed_on_its_button_and_asks_its_menu() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let band = Rect::new(0, 0, 600, look.title_bar);
    let mut strip = TabStrip::default();
    let play = |strip: &mut TabStrip, event| strip.event(event, (&text, &look), band, (&TABS, 0));
    // The second tab: past the gutter and the first tab; its button at its end.
    let second = (look.gutter as f32 + 140.0, 20.0);
    assert_eq!(
        play(&mut strip, Event::Down(second, NONE)),
        TabIntent::Choose(1)
    );
    assert_eq!(play(&mut strip, Event::Up(second, NONE)), TabIntent::None);
    let mut close = None;
    for x in 0..600 {
        let point = (x as f32, 20.0);
        play(&mut strip, Event::Move(point, NONE));
        if strip == TabStrip::default() {
            continue;
        }
        if play(&mut strip, Event::Down(point, NONE)) == TabIntent::None
            && play(&mut strip, Event::Up(point, NONE)) != TabIntent::None
        {
            close = Some(x);
            break;
        }
    }
    let Some(x) = close else {
        panic!("no button closes a tab");
    };
    let point = (x as f32, 20.0);
    play(&mut strip, Event::Down(point, NONE));
    assert_eq!(
        play(&mut strip, Event::Up(point, NONE)),
        TabIntent::Close(0)
    );
    // A press on the button let go away from it closes nothing.
    play(&mut strip, Event::Down(point, NONE));
    assert_eq!(
        play(&mut strip, Event::Up((590.0, 20.0), NONE)),
        TabIntent::None
    );
    assert_eq!(
        play(&mut strip, Event::Secondary(second, NONE)),
        TabIntent::Menu(1, (second.0 as i64, 20))
    );
    // The third tab cannot be closed: a press on it chooses it, and no release anywhere closes it.
    let mut chosen_third = false;
    for x in 0..600 {
        if play(&mut strip, Event::Down((x as f32, 20.0), NONE)) == TabIntent::Choose(2) {
            chosen_third = true;
        }
        assert_ne!(
            play(&mut strip, Event::Up((x as f32, 20.0), NONE)),
            TabIntent::Close(2),
            "at {x}"
        );
    }
    assert!(chosen_third);
}

#[test]
fn a_category_is_chosen_by_click_and_by_arrows() {
    let look = Look::chart(1.0);
    let rect = Rect::new(0, 0, look.nav.0, 400);
    let items: [(Option<Icon>, &str); 3] = [
        (Some(Icon::Settings), "Apparence"),
        (None, "Clavier"),
        (None, "Modules"),
    ];
    let mut nav = NavList::default();
    let third = (
        40.0,
        (look.nav.1 + 2 * (look.control + look.menu_gap) + look.control / 2) as f32,
    );
    nav.event(Event::Down(third, NONE), &look, rect, (&items, 0));
    assert_eq!(
        nav.event(Event::Up(third, NONE), &look, rect, (&items, 0)),
        Intent::Chosen(2)
    );
    let down = Event::Key(Key::Down, NONE);
    assert_eq!(nav.event(down, &look, rect, (&items, 1)), Intent::Chosen(2));
    assert_eq!(
        nav.event(down, &look, rect, (&items, 2)),
        Intent::None,
        "the last stays"
    );
    let up = Event::Key(Key::Up, NONE);
    assert_eq!(
        nav.event(up, &look, rect, (&items, 0)),
        Intent::None,
        "the first stays"
    );
}

#[test]
fn a_line_of_setting_holds_its_name_its_control_and_its_reset_in_order() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let plain = SettingLine::height(&text, &look, false);
    let explained = SettingLine::height(&text, &look, true);
    assert!(explained >= plain);
    assert!(plain >= look.control + 2 * look.setting_padding);
    let row = Rect::new(0, 0, 600, explained);
    let line = SettingLine::at(&text, &look, row);
    assert!(line.label.right() <= line.control.x);
    assert!(line.control.right() <= line.reset.x);
    assert_eq!(line.reset.right(), row.right());
    assert!(line.help.y >= line.label.bottom());
}

/// The cells of a table of files.
struct Files;

const FILES: [[&str; 3]; 3] = [
    ["sol.png", "2,4 Mo", "Image"],
    ["ciel.hdr", "16 Mo", "Ciel"],
    ["arbre.glb", "880 ko", "Modèle"],
];

impl Cells for Files {
    fn rows(&self) -> usize {
        FILES.len()
    }

    fn cell(&self, row: usize, column: usize) -> &str {
        FILES[row][column]
    }
}

const COLUMNS: [Column<'static>; 3] = [
    Column {
        title: "Nom",
        width: 100,
        drops: 0,
        numeric: false,
    },
    Column {
        title: "Taille",
        width: 80,
        drops: 2,
        numeric: true,
    },
    Column {
        title: "Genre",
        width: 80,
        drops: 1,
        numeric: false,
    },
];

#[test]
fn a_table_sorts_by_its_heads_chooses_opens_and_lets_go_of_columns_when_narrow() {
    let look = Look::chart(1.0);
    let mut table = Table::default();
    table.head.back_to_data = true;
    let wide = Rect::new(0, 0, 400, 200);
    let play = |table: &mut Table, rect: Rect, event| {
        table.event(event, &look, (rect, 0), (&COLUMNS, &Files))
    };
    let size_head = (280.0, 10.0);
    let mut sorts = Vec::new();
    for _ in 0..3 {
        play(&mut table, wide, Event::Down(size_head, NONE));
        sorts.push(play(&mut table, wide, Event::Up(size_head, NONE)));
    }
    assert_eq!(
        sorts,
        [
            TableIntent::Sort(Some((1, Order::Up))),
            TableIntent::Sort(Some((1, Order::Down))),
            TableIntent::Sort(None),
        ]
    );
    // The second row, then a second press on it opens it; the arrows move the choice.
    let second = (
        50.0,
        (look.control + look.control + look.control / 2) as f32,
    );
    assert_eq!(
        play(&mut table, wide, Event::Down(second, NONE)),
        TableIntent::Choose(1)
    );
    assert_eq!(
        play(&mut table, wide, Event::Down(second, NONE)),
        TableIntent::Open(1)
    );
    assert_eq!(
        play(&mut table, wide, Event::Key(Key::Down, NONE)),
        TableIntent::Choose(2)
    );
    assert_eq!(
        play(&mut table, wide, Event::Key(Key::Down, NONE)),
        TableIntent::Choose(2)
    );
    assert_eq!(
        play(&mut table, wide, Event::Key(Key::Enter, NONE)),
        TableIntent::Open(2)
    );
    // Narrow: the kind goes first; the size then lies at the end.
    let narrow = Rect::new(0, 0, 230, 200);
    let end = (200.0, 10.0);
    play(&mut table, narrow, Event::Down(end, NONE));
    assert_eq!(
        play(&mut table, narrow, Event::Up(end, NONE)),
        TableIntent::Sort(Some((1, Order::Up)))
    );
}

/// The first of [`FILES`] alone: the source of a table that shrank.
struct OneFile;

impl Cells for OneFile {
    fn rows(&self) -> usize {
        1
    }

    fn cell(&self, row: usize, column: usize) -> &str {
        FILES[row][column]
    }
}

#[test]
fn a_table_that_shrank_never_gives_a_row_past_its_end_and_brings_the_choice_into_view() {
    let look = Look::chart(1.0);
    let mut table = Table::default();
    // A view of the head and one row: the third row chosen lies below it.
    let short = Rect::new(0, 0, 400, 2 * look.control);
    table.chosen = Some(2);
    assert_eq!(table.revealed(&look, (short, 0), 3), 2 * look.control);
    assert_eq!(
        table.event(
            Event::Key(Key::Enter, NONE),
            &look,
            (short, 0),
            (&COLUMNS, &OneFile)
        ),
        TableIntent::None,
        "the row chosen is gone"
    );
    table.chosen = Some(2);
    assert_eq!(
        table.event(
            Event::Key(Key::Up, NONE),
            &look,
            (short, 0),
            (&COLUMNS, &OneFile)
        ),
        TableIntent::Choose(0)
    );
    // A first column given a rank by mistake is kept all the same.
    let mut ranked = COLUMNS;
    ranked[0].drops = 3;
    let spans = ColumnHead::spans(&ranked, Rect::new(0, 0, 60, 200));
    assert!(spans[0].is_some(), "the column of the names stays");
}

#[test]
fn a_window_moves_by_its_bar_resizes_by_its_corner_within_the_editor_and_closes() {
    let look = Look::chart(1.0);
    let bounds = Rect::new(0, 0, 1200, 800);
    let mut window = FloatingWindow::new(Rect::new(100, 100, 600, 400));
    window.event(Event::Down((300.0, 120.0), NONE), &look, bounds);
    assert_eq!(
        window.event(Event::Move((350.0, 170.0), NONE), &look, bounds),
        WindowIntent::Moved
    );
    assert_eq!(window.rect(), Rect::new(150, 150, 600, 400));
    window.event(Event::Move((5000.0, 5000.0), NONE), &look, bounds);
    assert_eq!(
        window.rect(),
        Rect::new(600, 400, 600, 400),
        "kept in the editor"
    );
    window.event(Event::Up((5000.0, 5000.0), NONE), &look, bounds);
    // The corner: never under the least size.
    let corner = (1198.0, 798.0);
    window.event(Event::Down(corner, NONE), &look, bounds);
    window.event(Event::Move((0.0, 0.0), NONE), &look, bounds);
    assert_eq!((window.rect().w, window.rect().h), look.window_min);
    window.event(Event::Up((0.0, 0.0), NONE), &look, bounds);
    // The button that closes, and Escape.
    let bar = window.rect();
    let close = (
        (bar.right() - look.gap / 2 - look.control / 2) as f32,
        (bar.y + look.title_bar / 2) as f32,
    );
    window.event(Event::Down(close, NONE), &look, bounds);
    assert_eq!(
        window.event(Event::Up(close, NONE), &look, bounds),
        WindowIntent::Close
    );
    assert_eq!(window.rect(), bar, "a press on the button does not move it");
    assert_eq!(
        window.event(Event::Key(Key::Escape, NONE), &look, bounds),
        WindowIntent::Close
    );
}

#[test]
fn a_sash_moves_within_the_least_sizes_and_steps_by_the_keys_when_focused() {
    let look = Look::chart(1.0);
    let spec = SashSpec {
        axis: SashAxis::Columns,
        span: (0, 1000),
        least: (200, 300),
    };
    let rect = Rect::new(397, 0, 6, 600);
    let mut sash = Sash::default();
    sash.event(
        Event::Down((400.0, 50.0), NONE),
        &look,
        (rect, &spec),
        400.0,
    );
    assert_eq!(
        sash.event(
            Event::Move((450.0, 50.0), NONE),
            &look,
            (rect, &spec),
            400.0
        ),
        Intent::Changed(450.0)
    );
    assert_eq!(
        sash.event(Event::Move((10.0, 50.0), NONE), &look, (rect, &spec), 450.0),
        Intent::Changed(200.0)
    );
    assert_eq!(
        sash.event(
            Event::Move((990.0, 50.0), NONE),
            &look,
            (rect, &spec),
            200.0
        ),
        Intent::Changed(700.0)
    );
    assert_eq!(
        sash.event(Event::Up((990.0, 50.0), NONE), &look, (rect, &spec), 700.0),
        Intent::Committed(700.0)
    );
    let right = Event::Key(Key::Right, NONE);
    assert_eq!(
        sash.event(right, &look, (rect, &spec), 400.0),
        Intent::None,
        "no focus"
    );
    sash.focused = true;
    assert_eq!(
        sash.event(right, &look, (rect, &spec), 400.0),
        Intent::Committed(400.0 + look.sash_step as f64)
    );
    assert_eq!(
        sash.event(Event::Key(Key::Left, SHIFT), &look, (rect, &spec), 400.0),
        Intent::Committed(400.0 - look.shift_factor * look.sash_step as f64)
    );
}

const ROW: TreeSpec<'static> = TreeSpec {
    depth: 1,
    branch: Some(false),
    icon: Some((Icon::Cube, None)),
    name: "Arbre",
    suffix: ".glb",
    chosen: true,
    shown: Some(true),
};

#[test]
fn a_tree_row_with_a_button_at_its_end_presses_it_without_choosing_the_row() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let rect = Rect::new(0, 0, 300, look.control);
    let mut row = TreeRow::default();
    let plus = Some(Icon::Plus);
    let side = look.control_inline;
    let button = Rect::new(
        rect.right() - look.tab_padding - side,
        (rect.h - side) / 2,
        side,
        side,
    );
    assert_eq!(
        row.event_with(Event::Down(center(button), NONE), &look, rect, (&ROW, plus)),
        RowIntent::None,
        "a press on the button does not choose the row"
    );
    assert_eq!(
        row.event_with(Event::Up(center(button), NONE), &look, rect, (&ROW, plus)),
        RowIntent::Action
    );
    // The eye moves before the button; the name gives way to both.
    let eye = (
        (button.x - look.gap / 2 - side / 2) as f32,
        (look.control / 2) as f32,
    );
    row.event_with(Event::Down(eye, NONE), &look, rect, (&ROW, plus));
    assert_eq!(
        row.event_with(Event::Up(eye, NONE), &look, rect, (&ROW, plus)),
        RowIntent::Show(false)
    );
    let name = TreeRow::name_rect_with(&look, rect, (&ROW, plus));
    assert!(name.right() < TreeRow::name_rect(&look, rect, &ROW).right());
    assert!(name.right() <= eye.0 as i64 - side / 2);
    // Drawn at rest, its glyph shows.
    let mut canvas = canvas(300, look.control as u32);
    canvas.fill(0, 0, 300, look.control, look.panel);
    let plain = TreeSpec {
        chosen: false,
        ..ROW
    };
    TreeRow::default().draw_with(&mut canvas, (&text, &look), rect, (&plain, plus), None);
    let inked = (button.x..button.right())
        .flat_map(|x| (button.y..button.bottom()).map(move |y| (x, y)))
        .any(|(x, y)| canvas.pixel(x, y) != Some(look.panel));
    assert!(inked, "the « + » is drawn at rest");
}

#[test]
fn a_tree_row_folds_shows_chooses_and_asks_to_be_renamed() {
    let look = Look::chart(1.0);
    let rect = Rect::new(0, 0, 300, look.control);
    let mut row = TreeRow::default();
    let chevron = (
        (look.tab_padding + look.indent + look.glyph_small / 2) as f32,
        (look.control / 2) as f32,
    );
    row.event(Event::Down(chevron, NONE), &look, rect, &ROW);
    assert_eq!(
        row.event(Event::Up(chevron, NONE), &look, rect, &ROW),
        RowIntent::Fold(true)
    );
    let eye = (
        (rect.right() - look.tab_padding - look.control_inline / 2) as f32,
        (look.control / 2) as f32,
    );
    row.event(Event::Down(eye, NONE), &look, rect, &ROW);
    assert_eq!(
        row.event(Event::Up(eye, NONE), &look, rect, &ROW),
        RowIntent::Show(false)
    );
    let name = center(TreeRow::name_rect(&look, rect, &ROW));
    assert_eq!(
        row.event(Event::Down(name, SHIFT), &look, rect, &ROW),
        RowIntent::Choose {
            extend: true,
            add: false
        }
    );
    assert_eq!(
        row.event(Event::Key(Key::Rename, NONE), &look, rect, &ROW),
        RowIntent::Rename
    );
    assert_eq!(
        row.event(Event::Key(Key::Right, NONE), &look, rect, &ROW),
        RowIntent::Fold(true)
    );
    assert_eq!(
        row.event(Event::Key(Key::Enter, NONE), &look, rect, &ROW),
        RowIntent::Open
    );
}

#[test]
fn a_tree_row_is_renamed_in_place_by_the_one_field_of_text() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let rect = Rect::new(0, 0, 300, look.control);
    let room = TreeRow::name_rect(&look, rect, &ROW);
    let mut name = TextField::new(FieldKind::Bare, ROW.name, 64);
    name.start(room, &look, &text, room.right() as f32);
    name.event(Event::Key(Key::Backspace, NONE), room, &look, &text);
    name.event(Event::Text("e grand"), room, &look, &text);
    assert_eq!(
        name.event(Event::Key(Key::Enter, NONE), room, &look, &text),
        Intent::Submitted
    );
    assert_eq!(name.text(), "Arbre grand");
    let mut canvas = canvas(300, 40);
    TreeRow::default().draw(&mut canvas, (&text, &look), rect, &ROW, Some(&mut name));
}

const ASSET: AssetSpec<'static> = AssetSpec {
    kind: (Icon::File, [0, 160, 255, 255]),
    name: Some("ciel.hdr"),
    missing: false,
    empty: "Aucun",
    missing_word: "(introuvable)",
    playable: [false, true, true],
};

const ASSETS: [&str; 4] = ["sol.png", "ciel.hdr", "Ciel du soir.hdr", "arbre.glb"];

#[test]
fn a_field_of_a_file_opens_its_list_searches_chooses_and_plays_its_buttons() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bounds = Rect::new(0, 0, 800, 600);
    let rect = Rect::new(10, 10, 300, look.control);
    let mut field = AssetField::new();
    let play = |field: &mut AssetField, event| {
        field.event(event, (&text, &look), (rect, &ASSET), &ASSETS, bounds)
    };
    // The three buttons at the end: the first cannot play, the second shows the file.
    let side = look.control_inline;
    let button = |index: i64| {
        (
            (rect.right() - (3 - index) * (side + look.gap / 2) + look.gap / 2 + side / 2) as f32,
            (rect.y + rect.h / 2) as f32,
        )
    };
    let [down, up] = click(button(0));
    play(&mut field, down);
    assert_eq!(
        play(&mut field, up),
        AssetIntent::None,
        "it cannot take now"
    );
    let [down, up] = click(button(1));
    play(&mut field, down);
    assert_eq!(play(&mut field, up), AssetIntent::Show);
    // A click on the field opens the list; typing searches; the arrows and Enter choose among
    // what is found, given as its index among all the files.
    let [down, up] = click((40.0, 20.0));
    play(&mut field, down);
    assert_eq!(play(&mut field, up), AssetIntent::Opened);
    assert!(field.is_open());
    play(&mut field, Event::Text("CIEL"));
    play(&mut field, Event::Key(Key::Down, NONE));
    play(&mut field, Event::Key(Key::Down, NONE));
    assert_eq!(
        play(&mut field, Event::Key(Key::Enter, NONE)),
        AssetIntent::Chosen(2)
    );
    assert!(!field.is_open());
    // Escape closes the list without choosing.
    let [down, up] = click((40.0, 20.0));
    play(&mut field, down);
    play(&mut field, up);
    assert_eq!(
        play(&mut field, Event::Key(Key::Escape, NONE)),
        AssetIntent::Closed
    );
}

#[test]
fn an_empty_panel_wraps_its_sentence_within_its_width() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let sentence = "Aucun objet dans la scène : glissez un fichier ici ou choisissez Ajouter.";
    let lines: Vec<_> =
        super::empty::lines_of(&text, crate::text::Style::Row, sentence, look.empty_width)
            .collect();
    assert!(lines.len() > 1);
    // Each line holds within the width, and the lines together give back every word, in order.
    let mut from = 0;
    for (start, end) in &lines {
        assert!(text.width(crate::text::Style::Row, &sentence[*start..*end]) <= look.empty_width);
        assert!(
            sentence[from..*start].trim().is_empty(),
            "nothing lost before {start}"
        );
        from = *end;
    }
    assert_eq!(from, sentence.len());
    let mut canvas = canvas(400, 400);
    let room = Rect::new(0, 0, 400, 400);
    let under = EmptyState::draw(
        &mut canvas,
        &text,
        &look,
        room,
        (Icon::Cube, sentence, Some(0.42)),
    );
    assert!(under > 200 && under < 400, "under the middle");
}

/// The columns of `COLUMNS` measured for `look`.
fn columns_for(look: &Look) -> [Column<'static>; 3] {
    COLUMNS.map(|column| Column {
        width: column.width * look.control / 28,
        ..column
    })
}

/// The panels drawn with the components of the windows: once seen, drawn again with no
/// allocation. The measures follow the height of a control, so the sheet holds at any density.
fn draw_panels(canvas: &mut Canvas, text: &Text, look: &Look, state: &mut PanelState) {
    let unit = look.control;
    let band = Rect::new(0, 0, 24 * unit, look.title_bar);
    let documents = TabKind::Documents { focused: true };
    state
        .tabs
        .draw(canvas, text, look, (band, documents), (&TABS, 0));
    let window_tabs = Rect::new(0, band.bottom() + unit / 2, 24 * unit, look.title_bar);
    state.tabs.draw(
        canvas,
        text,
        look,
        (window_tabs, TabKind::Window),
        (&TABS, 1),
    );
    let nav = Rect::new(0, window_tabs.bottom() + unit / 2, look.nav.0, 10 * unit);
    let items: [(Option<Icon>, &str); 3] = [
        (Some(Icon::Settings), "Apparence"),
        (Some(Icon::Controls), "Clavier"),
        (Some(Icon::Cube), "Modules"),
    ];
    state.nav.draw(canvas, text, look, nav, (&items, 0));
    state.sash.draw(
        canvas,
        look,
        Rect::new(nav.right(), nav.y, look.gutter, nav.h),
    );
    let left = nav.right() + look.gutter + unit / 2;
    let height = SettingLine::height(text, look, true);
    let row = Rect::new(left, nav.y, 16 * unit, height);
    let line = SettingLine::at(text, look, row);
    line.draw(
        canvas,
        text,
        look,
        ("Densité", "L'espace entre les lignes"),
        true,
    );
    state.reset.draw(canvas, look, line.reset, true);
    let table = Rect::new(left, row.bottom() + unit / 2, 14 * unit, 4 * unit);
    let columns = columns_for(look);
    state
        .table
        .draw(canvas, text, look, (table, 0), (&columns, &Files));
    let tree = Rect::new(left, table.bottom() + unit / 2, 10 * unit, unit);
    state.row.draw(canvas, (text, look), tree, &ROW, None);
    let asset = Rect::new(left, tree.bottom() + unit / 2, 14 * unit, unit);
    state.asset.draw(canvas, text, look, asset, &ASSET);
    state.window.draw(canvas, text, look, "Réglages");
    let empty = state.window.content(look);
    let waiting = (Icon::Cube, "Aucun module dans ce projet.", Some(0.42));
    EmptyState::draw(canvas, text, look, empty, waiting);
}

/// The state of the panels drawn.
struct PanelState {
    tabs: TabStrip,
    nav: NavList,
    reset: ResetButton,
    table: Table,
    row: TreeRow,
    asset: AssetField,
    window: FloatingWindow,
    sash: Sash,
}

impl PanelState {
    fn new() -> Self {
        let mut table = Table::default();
        table.head.sort = Some((1, Order::Down));
        table.chosen = Some(1);
        let mut sash = Sash::default();
        sash.focused = true;
        Self {
            tabs: TabStrip::default(),
            nav: NavList::default(),
            reset: ResetButton::default(),
            table,
            row: TreeRow::default(),
            asset: AssetField::new(),
            window: FloatingWindow::new(Rect::new(1500, 120, 560, 440)),
            sash,
        }
    }
}

#[test]
fn the_components_of_the_windows_draw_again_without_allocating() {
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut canvas = canvas(2100, 860);
    let mut state = PanelState::new();
    draw_panels(&mut canvas, &text, &look, &mut state);
    let counted =
        allocation_counter::measure(|| draw_panels(&mut canvas, &text, &look, &mut state));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn the_sheet_of_the_components_of_the_windows() {
    let mut canvas = canvas(2100, 860);
    canvas.fill(0, 0, 2100, 860, crate::theme::CHASSIS);
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut state = PanelState::new();
    // The tab under the pointer shows its button.
    let first = (look.gutter as f32 + 40.0, 20.0);
    state.tabs.event(
        Event::Move(first, NONE),
        (&text, &look),
        Rect::new(0, 0, 800, look.title_bar),
        (&TABS, 0),
    );
    draw_panels(&mut canvas, &text, &look, &mut state);
    keep_sheet(&canvas, "P2_APERCU_PANELS_SHEET");
}

#[test]
fn a_switch_chooses_by_click_and_by_arrows_and_a_click_on_the_chosen_changes_nothing() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let options: [Answer<'_>; 2] = [(Some(Icon::GridView), ""), (Some(Icon::ListView), "")];
    let rect = Rect::new(0, 0, Segmented::total(&text, &look, &options), look.control);
    let mut switch = Segmented::default();
    let play = |switch: &mut Segmented, event, chosen| {
        switch.event(event, (&text, &look), rect, (&options, chosen))
    };
    let second = ((rect.right() - look.control / 2) as f32, 10.0);
    play(&mut switch, Event::Down(second, NONE), 0);
    assert_eq!(
        play(&mut switch, Event::Up(second, NONE), 0),
        Intent::Chosen(1)
    );
    play(&mut switch, Event::Down(second, NONE), 1);
    assert_eq!(play(&mut switch, Event::Up(second, NONE), 1), Intent::None);
    let left = Event::Key(Key::Left, NONE);
    assert_eq!(play(&mut switch, left, 1), Intent::Chosen(0));
    assert_eq!(play(&mut switch, left, 0), Intent::None);
}

#[test]
fn a_list_of_rounds_chooses_one_answer() {
    let look = Look::chart(1.0);
    let options = ["Tout le projet", "Cette scène seulement"];
    let rect = Rect::new(0, 0, 300, 2 * look.control);
    let mut radio = RadioList::default();
    let second = (40.0, (look.control + look.control / 2) as f32);
    radio.event(Event::Down(second, NONE), &look, rect, (&options, 0));
    assert_eq!(
        radio.event(Event::Up(second, NONE), &look, rect, (&options, 0)),
        Intent::Chosen(1)
    );
    let up = Event::Key(Key::Up, NONE);
    assert_eq!(
        radio.event(up, &look, rect, (&options, 1)),
        Intent::Chosen(0)
    );
}

#[test]
fn a_chip_and_a_link_play_through_the_one_button() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let chip = Rect::new(0, 0, Chip::width(&text, &look, "Images"), look.control);
    let mut state = ButtonState::default();
    let [down, up] = click(center(chip));
    state.event(down, chip);
    assert_eq!(state.event(up, chip), Intent::Pressed);
    let link = Link::rect(&text, (10, 10), crate::text::Style::Row, "Licences");
    let mut state = ButtonState::default();
    let [down, up] = click(center(link));
    state.event(down, link);
    assert_eq!(state.event(up, link), Intent::Pressed);
}

#[test]
fn a_trail_opens_a_folder_before_the_last_and_gives_way_at_its_start() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let items = ["Projet", "Contenu", "Matières", "Bois"];
    let wide = Rect::new(0, 0, 600, look.control);
    let mut crumbs = Crumbs::default();
    let play = |crumbs: &mut Crumbs, rect, event| crumbs.event(event, (&text, &look), rect, &items);
    let first = (5.0, 10.0);
    play(&mut crumbs, wide, Event::Down(first, NONE));
    assert_eq!(
        play(&mut crumbs, wide, Event::Up(first, NONE)),
        Intent::Chosen(0)
    );
    // The last (where one is) opens nothing.
    let mut canvas = canvas(600, 40);
    crumbs.draw(&mut canvas, &text, &look, wide, &items);
    let last_x = (0..600)
        .rev()
        .find(|x| canvas.pixel(*x, 10) != canvas.pixel(599, 39))
        .unwrap_or(0);
    assert!(last_x > 0, "the trail is drawn on the row read");
    let last = ((last_x - 2) as f32, 10.0);
    play(&mut crumbs, wide, Event::Down(last, NONE));
    assert_eq!(play(&mut crumbs, wide, Event::Up(last, NONE)), Intent::None);
    // Narrow: the start gives way; a press at the start opens nothing (an ellipsis).
    let narrow = Rect::new(0, 0, 120, look.control);
    play(&mut crumbs, narrow, Event::Down(first, NONE));
    assert_eq!(
        play(&mut crumbs, narrow, Event::Up(first, NONE)),
        Intent::None
    );
}

const TOOLS: [ToolItem<'static>; 5] = [
    ToolItem::button(Icon::Select, true, false),
    ToolItem::button(Icon::Move, false, false),
    ToolItem::Separator,
    ToolItem::button(Icon::Magnet, false, true),
    ToolItem::button(Icon::Grid, false, false),
];

/// The modes of a tool, and the steps of a list of a bar.
const MODES: [MenuEntry<'static>; 2] = [
    MenuEntry::Item(MenuItem::new("Glisser")),
    MenuEntry::Item(MenuItem::new("Tourner")),
];
const STEPS: [MenuEntry<'static>; 3] = [
    MenuEntry::Item(MenuItem::new("5°")),
    MenuEntry::Item(MenuItem::new("15°")),
    MenuEntry::Item(MenuItem::new("45°")),
];

/// A bar with a tool of modes (none armed unless `armed`) and a list of steps.
fn bar_with_lists(armed: bool) -> [ToolItem<'static>; 3] {
    [
        ToolItem::button(Icon::Select, false, false),
        ToolItem::Tool(Tool {
            modes: &MODES,
            mode_armed: armed,
            ..Tool::new(Icon::Move)
        }),
        ToolItem::List(ToolList {
            icon: Some(Icon::Rotate),
            value: "15°",
            lines: &STEPS,
            disabled: false,
        }),
    ]
}

/// The center of the item `index` of a bar in a column from `at`, each item `side` long, a rule
/// before the item `rule_before` if any.
fn item_center(look: &Look, at: (i64, i64), index: i64, rule_before: Option<i64>) -> (f32, f32) {
    let (side, _) = ToolButton::sizes(look, ToolHost::Bar);
    let inset = look.edge + look.menu_padding;
    let rules = rule_before.map_or(0, |rule| {
        if index >= rule {
            look.gap + look.edge + look.menu_gap
        } else {
            0
        }
    });
    let along = inset + index * (side + look.menu_gap) + rules;
    (
        (at.0 + inset + side / 2) as f32,
        (at.1 + along + side / 2) as f32,
    )
}

#[test]
fn a_bar_of_tools_gives_the_button_pressed_and_never_one_that_cannot_play() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let mut bar = Toolbar::new(TOOLS.len(), ToolHost::Bar, Lay::Column);
    let (side, _) = ToolButton::sizes(&look, ToolHost::Bar);
    let at = (10, 0);
    let mut play = |event| bar.event(event, (&text, &look), at, &TOOLS);
    let [down, up] = click(item_center(&look, at, 1, Some(2)));
    play(down);
    assert_eq!(play(up), ToolIntent::Pressed(1));
    let [down, up] = click(item_center(&look, at, 2, Some(2)));
    play(down);
    assert_eq!(play(up), ToolIntent::None, "the magnet cannot play");
    let [down, up] = click(item_center(&look, at, 3, Some(2)));
    play(down);
    assert_eq!(play(up), ToolIntent::Pressed(4));
    let inset = look.edge + look.menu_padding;
    let rule = look.gap + look.edge;
    assert_eq!(
        bar.size((&text, &look), &TOOLS),
        (
            2 * inset + side,
            2 * inset + 4 * side + rule + 4 * look.menu_gap
        )
    );
}

#[test]
fn a_bar_of_tools_wears_its_frame_and_its_tool_on_in_the_accent() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bar = Toolbar::new(TOOLS.len(), ToolHost::Bar, Lay::Row);
    let mut canvas = canvas(400, 100);
    canvas.fill(0, 0, 400, 100, look.panel);
    let at = (20, 20);
    bar.draw(&mut canvas, (&text, &look), at, &TOOLS);
    let (w, h) = bar.size((&text, &look), &TOOLS);
    let middle = at.1 + h / 2;
    assert_eq!(
        canvas.pixel(at.0 + w / 2, at.1),
        Some(look.border),
        "its edge"
    );
    let inset = look.edge + look.menu_padding;
    assert_eq!(
        canvas.pixel(at.0 + look.edge + 1, middle),
        Some(look.surface),
        "the room inside its edge, on the surface"
    );
    // The first tool is on: the corner of its button, away from its glyph, is in the accent.
    assert_eq!(
        canvas.pixel(at.0 + inset + look.radius_middle, at.1 + inset + 1),
        Some(look.accent),
        "the tool armed is in the accent"
    );
    assert_eq!(
        canvas
            .pixel(at.0 + w / 2, at.1 + h + 1)
            .map(|pixel| pixel == look.panel),
        Some(false),
        "its shadow under it"
    );
}

#[test]
fn a_list_of_a_bar_shows_its_value_and_opens_its_lines_in_a_surface_of_its_own() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let items = bar_with_lists(false);
    let mut bar = Toolbar::new(items.len(), ToolHost::Bar, Lay::Row);
    let at = (0, 0);
    let (w, h) = bar.size((&text, &look), &items);
    let (side, _) = ToolButton::sizes(&look, ToolHost::Bar);
    let inset = look.edge + look.menu_padding;
    let list_x = inset + 2 * (side + look.menu_gap);
    let list = Rect::new(list_x, inset, w - inset - list_x, side);
    assert!(list.w > side, "a list is wider than a tool: {list:?}");
    assert_eq!(h, 2 * inset + side);
    let [down, up] = click(center(list));
    assert_eq!(
        bar.event(down, (&text, &look), at, &items),
        ToolIntent::None
    );
    assert_eq!(
        bar.event(up, (&text, &look), at, &items),
        ToolIntent::Opened(2)
    );
    let Some(surface) = bar.surface((Level::List, Rect::default()), (&text, &look), &items) else {
        panic!("its lines open over the content");
    };
    assert_eq!(surface.anchor, list, "they hang from the list");
    assert_eq!(surface.side, Side::Below);
    // Its third line, in the pixels of its surface.
    let size = surface.size;
    let line = (
        (size.0 / 2) as f32,
        (look.menu_padding + 2 * (look.control + look.menu_gap) + look.control / 2) as f32,
    );
    let [down, up] = click(line);
    bar.event_surface((Level::List, down), &look, &items, size);
    assert_eq!(
        bar.event_surface((Level::List, up), &look, &items, size),
        ToolIntent::Chosen(2, 2)
    );
    assert!(
        bar.surface((Level::List, Rect::default()), (&text, &look), &items)
            .is_none(),
        "a choice closes it"
    );
    // Drawn, the list shows its value: something of the color of text between its glyph and its
    // chevron.
    let mut canvas = canvas(400, 60);
    canvas.fill(0, 0, 400, 60, look.panel);
    bar.draw(&mut canvas, (&text, &look), at, &items);
    let written = (list.x + look.field_padding + look.glyph_bar..list.right())
        .flat_map(|x| (list.y..list.bottom()).map(move |y| (x, y)))
        .any(|(x, y)| canvas.pixel(x, y) == Some(look.text));
    assert!(written, "its value is written");
}

#[test]
fn a_tool_with_modes_opens_them_at_its_right_in_a_column_at_a_click_or_at_a_right_click_once_armed()
{
    let (look, text) = (Look::chart(1.0), text(1.0));
    let at = (0, 0);
    let free = bar_with_lists(false);
    let mut bar = Toolbar::new(free.len(), ToolHost::Bar, Lay::Column);
    let tool = item_center(&look, at, 1, None);
    let [down, up] = click(tool);
    bar.event(down, (&text, &look), at, &free);
    assert_eq!(
        bar.event(up, (&text, &look), at, &free),
        ToolIntent::Opened(1),
        "no mode armed: a click opens its modes"
    );
    let Some(surface) = bar.surface((Level::List, Rect::default()), (&text, &look), &free) else {
        panic!("its modes open");
    };
    assert_eq!(surface.side, Side::Right, "at the right of a column");
    assert_eq!(
        bar.event(Event::Key(Key::Escape, NONE), (&text, &look), at, &free),
        ToolIntent::Closed
    );
    let armed = bar_with_lists(true);
    let [down, up] = click(tool);
    bar.event(down, (&text, &look), at, &armed);
    assert_eq!(
        bar.event(up, (&text, &look), at, &armed),
        ToolIntent::Pressed(1),
        "a mode armed: a click acts"
    );
    assert_eq!(
        bar.event(Event::Secondary(tool, NONE), (&text, &look), at, &armed),
        ToolIntent::Opened(1),
        "and a right click opens its modes"
    );
    assert_eq!(
        bar.event(Event::Key(Key::Down, NONE), (&text, &look), at, &armed),
        ToolIntent::None
    );
    assert_eq!(
        bar.event(Event::Key(Key::Enter, NONE), (&text, &look), at, &armed),
        ToolIntent::Chosen(1, 0),
        "the keys of its window choose a mode"
    );
}

#[test]
fn the_tool_under_the_pointer_is_named_for_its_tooltip_even_greyed() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let mut bar = Toolbar::new(TOOLS.len(), ToolHost::Bar, Lay::Column);
    let at = (0, 0);
    assert_eq!(bar.tip((&text, &look), at, &TOOLS), None);
    let magnet = item_center(&look, at, 2, Some(2));
    bar.event(Event::Move(magnet, NONE), (&text, &look), at, &TOOLS);
    let Some((index, rect, placement)) = bar.tip((&text, &look), at, &TOOLS) else {
        panic!("the magnet is under the pointer");
    };
    assert_eq!(index, 3, "the magnet, greyed, still says why");
    assert!(rect.contains(magnet));
    assert_eq!(placement, Placement::Right, "a column tips at its right");
    bar.event(
        Event::Move((500.0, 500.0), NONE),
        (&text, &look),
        at,
        &TOOLS,
    );
    assert_eq!(bar.tip((&text, &look), at, &TOOLS), None);
}

/// The small components drawn: once seen, drawn again with no allocation.
fn draw_small(canvas: &mut Canvas, text: &Text, look: &Look, state: &mut SmallState, now: u64) {
    let unit = look.control;
    let mut y = unit / 2;
    let mut x = unit / 2;
    for (label, on) in [("Tout", true), ("Images", false), ("Modèles", false)] {
        let width = Chip::width(text, look, label);
        Chip::draw(
            canvas,
            (text, look),
            Rect::new(x, y, width, unit),
            (label, on),
            &state.button,
        );
        x += width + look.gap / 2;
    }
    x += look.gap;
    x += draw_tag(canvas, (text, look), (x, y + look.gap / 2), "Matière", None) + look.gap;
    draw_tag(
        canvas,
        (text, look),
        (x, y + look.gap / 2),
        "Requis",
        Some(look.warning),
    );
    y += unit + look.gap;
    let views: [Answer<'_>; 2] = [(Some(Icon::GridView), ""), (Some(Icon::ListView), "")];
    let width = Segmented::total(text, look, &views);
    state.switch.draw(
        canvas,
        text,
        look,
        Rect::new(unit / 2, y, width, unit),
        (&views, 1),
    );
    let scopes: [Answer<'_>; 2] = [(None, "Tout le projet"), (None, "Cette scène")];
    let left = unit + width;
    let width = Segmented::total(text, look, &scopes);
    state.switch.draw(
        canvas,
        text,
        look,
        Rect::new(left, y, width, unit),
        (&scopes, 0),
    );
    y += unit + look.gap;
    let radios = ["Tout le projet", "Cette scène seulement"];
    state.radio.draw(
        canvas,
        text,
        look,
        Rect::new(unit / 2, y, 8 * unit, 2 * unit),
        (&radios, 1),
    );
    y += 2 * unit + look.gap;
    let trail = ["Projet", "Contenu", "Matières", "Bois"];
    state.crumbs.draw(
        canvas,
        text,
        look,
        Rect::new(unit / 2, y, 10 * unit, unit),
        &trail,
    );
    y += unit + look.gap;
    Link::draw(
        canvas,
        (text, look),
        ((unit / 2, y), crate::text::Style::Row),
        "Voir les licences",
        &state.button,
    );
    let keys = Rect::new(6 * unit, y, 6 * unit, unit);
    draw_keys(canvas, (text, look), (keys.x, keys), &["⌘", "⇧", "Z"]);
    y += unit + look.gap;
    draw_task(
        canvas,
        (text, look),
        Rect::new(unit / 2, y, 12 * unit, unit),
        ("Import de sol.png", 0.37),
    );
    draw_spinner(canvas, look, Rect::new(13 * unit, y, unit, unit), now);
    y += unit + look.gap;
    state
        .toolbar
        .draw(canvas, (text, look), (unit / 2, y), &TOOLS);
    let lists = bar_with_lists(true);
    state
        .lists
        .draw(canvas, (text, look), (8 * unit, y), &lists);
}

/// The state of the small components drawn.
struct SmallState {
    button: ButtonState,
    switch: Segmented,
    radio: RadioList,
    crumbs: Crumbs,
    toolbar: Toolbar,
    lists: Toolbar,
}

impl SmallState {
    fn new() -> Self {
        Self {
            button: ButtonState::default(),
            switch: Segmented::default(),
            radio: RadioList::default(),
            crumbs: Crumbs::default(),
            toolbar: Toolbar::new(TOOLS.len(), ToolHost::Bar, Lay::Row),
            lists: Toolbar::new(3, ToolHost::Bar, Lay::Row),
        }
    }
}

#[test]
fn the_small_components_draw_again_without_allocating() {
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut canvas = canvas(1000, 900);
    let mut state = SmallState::new();
    draw_small(&mut canvas, &text, &look, &mut state, 0);
    let counted = allocation_counter::measure(|| {
        for now in 0..64 {
            draw_small(&mut canvas, &text, &look, &mut state, now * 37);
        }
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn the_sheet_of_the_small_components() {
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut canvas = canvas(1000, 900);
    canvas.fill(0, 0, 1000, 900, crate::theme::PANEL);
    let mut state = SmallState::new();
    draw_small(&mut canvas, &text, &look, &mut state, 300);
    keep_sheet(&canvas, "P2_APERCU_SMALL_SHEET");
}

const WORDS: DialogWords<'static> = DialogWords {
    title: "Éteindre le module ?",
    message: "Le module Physique sert à trois acteurs de cette scène : ils ne tomberont plus.",
    confirm: "Éteindre",
    cancel: "Annuler",
};

#[test]
fn a_dialog_confirms_by_enter_or_its_button_and_cancels_by_escape_or_its_other() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bounds = Rect::new(0, 0, 1200, 800);
    let kind = DialogKind::Confirm { danger: true };
    let mut dialog = Dialog::new(kind, (&text, &look), bounds, (&WORDS, 64));
    let play = |dialog: &mut Dialog, event| dialog.event(event, (&text, &look), bounds, &WORDS);
    assert_eq!(
        play(&mut dialog, Event::Key(Key::Enter, NONE)),
        DialogIntent::Confirmed
    );
    assert_eq!(
        play(&mut dialog, Event::Key(Key::Escape, NONE)),
        DialogIntent::Cancelled
    );
    // Its buttons sit at its bottom right: the default at the end, the one that cancels before.
    let mut canvas = canvas(1200, 800);
    dialog.draw(&mut canvas, (&text, &look), bounds, &WORDS);
    let default = (
        (600 + look.dialog_width / 2 - look.dialog_padding - 4) as f32,
        0.0,
    );
    let mut found = None;
    for y in (0..800).rev() {
        if canvas.pixel(default.0 as i64, y) == Some(look.danger) {
            found = Some(y as f32);
            break;
        }
    }
    let Some(y) = found else {
        panic!("the default button is not drawn in danger");
    };
    let [down, up] = click((default.0, y - 2.0));
    play(&mut dialog, down);
    assert_eq!(play(&mut dialog, up), DialogIntent::Confirmed);
}

#[test]
fn a_prompt_takes_what_is_typed() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bounds = Rect::new(0, 0, 1200, 800);
    let mut dialog = Dialog::new(DialogKind::Prompt, (&text, &look), bounds, (&WORDS, 64));
    dialog.event(Event::Text("Sol"), (&text, &look), bounds, &WORDS);
    assert_eq!(dialog.typed(), "Sol");
    assert_eq!(
        dialog.event(Event::Key(Key::Enter, NONE), (&text, &look), bounds, &WORDS),
        DialogIntent::Confirmed
    );
}

const NAMES: [&str; 4] = ["Bois clair", "Bois sombre", "Métal", "Boîte"];

#[test]
fn a_field_that_proposes_filters_chooses_by_keys_and_keeps_what_is_typed() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bounds = Rect::new(0, 0, 800, 600);
    let rect = Rect::new(10, 10, 240, look.control);
    let mut combo = Combo::new(FieldKind::Text, "", 64);
    let play = |combo: &mut Combo, event| combo.event(event, (&text, &look), rect, &NAMES, bounds);
    let [down, up] = click(center(rect));
    play(&mut combo, down);
    play(&mut combo, up);
    assert_eq!(play(&mut combo, Event::Text("bois")), ComboIntent::Edited);
    assert!(combo.is_open());
    play(&mut combo, Event::Key(Key::Down, NONE));
    play(&mut combo, Event::Key(Key::Down, NONE));
    assert_eq!(
        play(&mut combo, Event::Key(Key::Enter, NONE)),
        ComboIntent::Chosen(1)
    );
    assert_eq!(combo.text(), "Bois sombre");
    // Typed freely: Enter with no line lit keeps the text.
    play(&mut combo, down);
    play(&mut combo, up);
    play(&mut combo, Event::Text(" 2"));
    assert_eq!(
        play(&mut combo, Event::Key(Key::Enter, NONE)),
        ComboIntent::Submitted
    );
    assert_eq!(combo.text(), "Bois sombre 2");
    assert!(!combo.is_open());
    // Escape closes the list first, then puts the text back.
    play(&mut combo, down);
    play(&mut combo, up);
    play(&mut combo, Event::Text("x"));
    assert_eq!(
        play(&mut combo, Event::Key(Key::Escape, NONE)),
        ComboIntent::None
    );
    assert!(!combo.is_open());
    assert_eq!(
        play(&mut combo, Event::Key(Key::Escape, NONE)),
        ComboIntent::Reverted
    );
    assert_eq!(combo.text(), "Bois sombre 2");
    // A line found holds the words anywhere in it, and is given by its place among all.
    let mut combo = Combo::new(FieldKind::Text, "", 64);
    play(&mut combo, down);
    play(&mut combo, up);
    play(&mut combo, Event::Text("sombre"));
    play(&mut combo, Event::Key(Key::Down, NONE));
    assert_eq!(
        play(&mut combo, Event::Key(Key::Enter, NONE)),
        ComboIntent::Chosen(1)
    );
}

#[test]
fn a_palette_chooses_a_swatch() {
    let look = Look::chart(1.0);
    let colors = [look.accent, look.success, look.warning, look.danger];
    let mut palette = Palette::default();
    let third = ((2 * (look.palette_swatch + look.gap / 2) + 4) as f32, 4.0);
    palette.event(Event::Down(third, NONE), &look, (0, 0), (&colors, 0));
    assert_eq!(
        palette.event(Event::Up(third, NONE), &look, (0, 0), (&colors, 0)),
        Intent::Chosen(2)
    );
}

#[test]
fn a_button_with_a_menu_opens_it_and_chooses_a_line() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let bounds = Rect::new(0, 0, 800, 600);
    let rect = Rect::new(
        10,
        10,
        MenuButton::width(&text, &look, "Affichage"),
        look.control,
    );
    let mut button = MenuButton::default();
    let [down, up] = click(center(rect));
    button.event(down, (&text, &look), rect, &ENTRIES, bounds);
    assert_eq!(
        button.event(up, (&text, &look), rect, &ENTRIES, bounds),
        Intent::Opened
    );
    let down = Event::Key(Key::Down, NONE);
    button.event(down, (&text, &look), rect, &ENTRIES, bounds);
    let chosen = button.event(
        Event::Key(Key::Enter, NONE),
        (&text, &look),
        rect,
        &ENTRIES,
        bounds,
    );
    assert_eq!(
        chosen,
        Intent::Chosen(1),
        "the first line that plays, under the title"
    );
    assert!(!button.is_open());
    // A press on the button while its menu is open closes it.
    let [press, release] = click(center(rect));
    button.event(press, (&text, &look), rect, &ENTRIES, bounds);
    button.event(release, (&text, &look), rect, &ENTRIES, bounds);
    assert!(button.is_open());
    assert_eq!(
        button.event(press, (&text, &look), rect, &ENTRIES, bounds),
        Intent::Closed
    );
    assert!(!button.is_open());
}

const TILES: [TileSpec<'static>; 5] = [
    TileSpec {
        kind: (Icon::Cube, [80, 200, 240, 255]),
        title: "Cube",
        sentence: "Six faces égales",
    },
    TileSpec {
        kind: (Icon::Sphere, [80, 200, 240, 255]),
        title: "Sphère",
        sentence: "Une boule lisse",
    },
    TileSpec {
        kind: (Icon::Light, [80, 200, 240, 255]),
        title: "Ponctuelle",
        sentence: "Rayonne partout",
    },
    TileSpec {
        kind: (Icon::Camera, [80, 80, 240, 255]),
        title: "Caméra",
        sentence: "Un point de vue",
    },
    TileSpec {
        kind: (Icon::Folder, [80, 160, 220, 255]),
        title: "Matières",
        sentence: "",
    },
];

#[test]
fn a_grid_of_tiles_chooses_opens_and_moves_by_rows() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let side = look.tile.1;
    let rect = Rect::new(0, 0, 3 * side + 2 * look.gap, 400);
    let lay = TileLay::Grid(side);
    let mut tiles = Tiles::default();
    let play = |tiles: &mut Tiles, event| {
        tiles.event(event, (&text, &look), (rect, 0), (lay, TILES.len()))
    };
    let second = center(Tiles::place(&text, &look, (rect, 0), lay, 1));
    assert_eq!(
        play(&mut tiles, Event::Down(second, NONE)),
        TileIntent::Choose(1, false)
    );
    assert_eq!(
        play(&mut tiles, Event::Down(second, NONE)),
        TileIntent::Open(1)
    );
    assert_eq!(
        play(&mut tiles, Event::Key(Key::Down, NONE)),
        TileIntent::Choose(4, false)
    );
    assert_eq!(
        play(&mut tiles, Event::Key(Key::Right, NONE)),
        TileIntent::Choose(4, false),
        "the last stays"
    );
    assert_eq!(
        play(&mut tiles, Event::Key(Key::Enter, NONE)),
        TileIntent::Open(4)
    );
    // In lines, the fourth line lies four heights down.
    let line = Tiles::place(&text, &look, (rect, 0), TileLay::Lines, 3);
    assert_eq!(line.y, 3 * look.tile_row);
}

#[test]
fn the_keys_of_tiles_start_from_the_first_stay_in_the_source_and_bring_the_choice_into_view() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let side = look.tile.1;
    // Three to a row: rows 0 1 2, 3 4; a view one row high.
    let lay = TileLay::Grid(side);
    let wide = Rect::new(0, 0, 3 * side + 2 * look.gap, 0);
    let pitch = Tiles::place(&text, &look, (wide, 0), lay, 3).y;
    let rect = Rect { h: pitch, ..wide };
    let play = |tiles: &mut Tiles, event, count| {
        tiles.event(event, (&text, &look), (rect, 0), (lay, count))
    };
    let key = |key| Event::Key(key, NONE);
    let mut tiles = Tiles::default();
    assert_eq!(
        play(&mut tiles, key(Key::Right), 5),
        TileIntent::Choose(0, false),
        "the first key takes the first tile, never the second"
    );
    assert_eq!(
        play(&mut tiles, key(Key::Up), 5),
        TileIntent::Choose(0, false),
        "up on the first row stays"
    );
    play(&mut tiles, key(Key::Right), 5);
    play(&mut tiles, key(Key::Right), 5);
    assert_eq!(
        play(&mut tiles, key(Key::Down), 5),
        TileIntent::Choose(4, false),
        "down over a shorter last row takes its last tile"
    );
    // The tile chosen is on the second row, below a view one row high: brought into view.
    let revealed = tiles.revealed((&text, &look), (rect, 0), (lay, 5));
    assert_eq!(revealed, pitch, "the second row brought to the top");
    // The source shrank to two: Enter never opens a tile past its end.
    assert_eq!(play(&mut tiles, key(Key::Enter), 2), TileIntent::None);
    let mut none = Tiles::default();
    assert_eq!(
        play(&mut none, key(Key::Left), 5),
        TileIntent::Choose(4, false),
        "back from none takes the last"
    );
}

/// The second group drawn: once seen, drawn again with no allocation.
fn draw_second(canvas: &mut Canvas, text: &Text, look: &Look, state: &mut SecondState) {
    let unit = look.control;
    let bounds = Rect::new(0, 0, 1400, 1000);
    let field = Rect::new(unit / 2, unit / 2, 8 * unit, unit);
    state
        .combo
        .draw(canvas, text, look, field, "Nom de la matière");
    let colors = [
        look.accent,
        look.success,
        look.warning,
        look.danger,
        look.axes[1],
        look.muted,
    ];
    state.palette.draw(
        canvas,
        look,
        (field.right() + unit, field.y + look.gap / 2),
        (&colors, 0),
    );
    let width = MenuButton::width(text, look, "Affichage");
    let swatches = 6 * (look.palette_swatch + look.gap / 2);
    let button = Rect::new(field.right() + 2 * unit + swatches, field.y, width, unit);
    state
        .menu_button
        .draw(canvas, text, look, button, "Affichage");
    let lines = Rect::new(unit / 2, 2 * unit, 9 * unit, 4 * look.tile_row);
    state.lines.draw(
        canvas,
        (text, look),
        (lines, 0),
        (TileLay::Lines, &TILES[..4]),
        None,
    );
    let grid = Rect::new(10 * unit, 2 * unit, 3 * look.tile.0 + 2 * look.gap, 400);
    state.grid.draw(
        canvas,
        (text, look),
        (grid, 0),
        (TileLay::Grid(look.tile.0), &TILES),
        Some((4, &mut state.rename)),
    );
    state.combo.draw_list(canvas, text, look, &NAMES, bounds);
    state
        .dialog
        .draw(canvas, (text, look), Rect::new(0, 600, 1400, 400), &WORDS);
}

/// The state of the second group drawn.
struct SecondState {
    combo: Combo,
    palette: Palette,
    menu_button: MenuButton,
    lines: Tiles,
    grid: Tiles,
    rename: TextField,
    dialog: Dialog,
}

impl SecondState {
    fn new(text: &Text, look: &Look) -> Self {
        let mut combo = Combo::new(FieldKind::Text, "", 64);
        let field = Rect::new(
            look.control / 2,
            look.control / 2,
            8 * look.control,
            look.control,
        );
        let bounds = Rect::new(0, 0, 1400, 1000);
        let [down, up] = click(center(field));
        combo.event(down, (text, look), field, &NAMES, bounds);
        combo.event(up, (text, look), field, &NAMES, bounds);
        combo.event(Event::Text("Bo"), (text, look), field, &NAMES, bounds);
        let mut lines = Tiles::default();
        lines.chosen = Some(1);
        let mut grid = Tiles::default();
        grid.chosen = Some(0);
        let mut rename = TextField::new(FieldKind::Bare, "Matières", 64);
        let room = Rect::new(0, 0, 100, look.control);
        rename.start(room, look, text, 100.0);
        Self {
            combo,
            palette: Palette::default(),
            menu_button: MenuButton::default(),
            lines,
            grid,
            rename,
            dialog: Dialog::new(
                DialogKind::Confirm { danger: true },
                (text, look),
                Rect::new(0, 600, 1400, 400),
                (&WORDS, 64),
            ),
        }
    }
}

#[test]
fn the_second_group_draws_again_without_allocating() {
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut canvas = canvas(1400, 1000);
    let mut state = SecondState::new(&text, &look);
    draw_second(&mut canvas, &text, &look, &mut state);
    let counted =
        allocation_counter::measure(|| draw_second(&mut canvas, &text, &look, &mut state));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn the_sheet_of_the_second_group() {
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut canvas = canvas(1400, 1000);
    canvas.fill(0, 0, 1400, 1000, crate::theme::PANEL);
    let mut state = SecondState::new(&text, &look);
    draw_second(&mut canvas, &text, &look, &mut state);
    keep_sheet(&canvas, "P2_APERCU_SECOND_SHEET");
}
