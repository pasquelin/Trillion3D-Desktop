//! The tests of the controls added from the rest of the chart: the events of a real use give the
//! intent expected.

use std::path::Path;

use super::*;
use crate::canvas::{Canvas, rgb};
use crate::icons::Icon;
use crate::text::Text;

/// The font of the system the preview reads by default.
const SYSTEM_FONT: &str = "/System/Library/Fonts/SFNS.ttf";

const NONE: Mods = Mods {
    shift: false,
    command: false,
    alt: false,
};

/// The text at `scale`: the fonts of the system, or the font of dots where they are missing.
fn text(scale: f64) -> Text {
    let mut text = Text::load(Path::new(SYSTEM_FONT));
    text.prepare(scale);
    text
}

fn canvas(width: u32, height: u32) -> Canvas {
    let mut canvas = Canvas::with_capacity(width as usize * height as usize);
    canvas.resize(width, height);
    canvas
}

/// The center of `rect`.
fn center(rect: Rect) -> (f32, f32) {
    ((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32)
}

/// A press and a release at `point`.
fn click(point: (f32, f32)) -> [Event<'static>; 2] {
    [Event::Down(point, NONE), Event::Up(point, NONE)]
}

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
    let drag = [
        Event::Down((30.0, 10.0), NONE),
        Event::Move((80.0, 10.0), NONE),
        Event::Up((80.0, 10.0), NONE),
    ];
    let intents: Vec<VectorIntent> = drag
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
    for event in [
        Event::Down((30.0, 10.0), NONE),
        Event::Move((180.0, 10.0), NONE),
        Event::Up((180.0, 10.0), NONE),
    ] {
        vector.event(event, rect, &spec, &look, &text);
    }
    assert_eq!(vector.values(), [3.0, 4.0, 8.0]);
    let mut canvas = canvas(400, 40);
    vector.draw(&mut canvas, &text, &look, &spec, rect);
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
    let command = Mods {
        command: true,
        ..NONE
    };
    let intents = play(
        &mut field,
        &[
            Event::Down(hex_point, NONE),
            Event::Up(hex_point, NONE),
            Event::Key(Key::Letter('a'), command),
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
    // The swatch opens the picker; a drag at the top right of its square gives a full color of
    // its hue, one step of undo at the release; Escape closes it.
    let swatch = (20.0, 20.0);
    assert_eq!(play(&mut field, &click(swatch)), vec![ColorIntent::Opened]);
    assert!(field.is_open());
    let picker_top = 10 + look.control + look.menu_gap + look.gap;
    let corner = ((10 + look.gap + 200) as f32, (picker_top + 1) as f32);
    let intents = play(
        &mut field,
        &[Event::Down(corner, NONE), Event::Up(corner, NONE)],
    );
    assert_eq!(intents.len(), 2);
    assert!(matches!(intents[1], ColorIntent::Committed(_)));
    let ColorIntent::Committed(picked) = intents[1] else {
        panic!("{intents:?}");
    };
    assert!(
        picked[0] != picked[2] || picked[1] != picked[2],
        "a saturated color: {picked:?}"
    );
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
        Event::Key(
            Key::Letter('a'),
            Mods {
                command: true,
                ..NONE
            },
        ),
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
    if let Some(path) = std::env::var_os("P2_APERCU_CHART_SHEET")
        && let Err(error) = crate::snapshot::write(&canvas, Path::new(&path))
    {
        panic!("{error}");
    }
}
