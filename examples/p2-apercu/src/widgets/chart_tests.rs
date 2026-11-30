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
fn a_color_opens_its_picker_by_its_swatch_and_writes_its_value_in_hexadecimal() {
    let look = Look::chart(1.0);
    let rect = Rect::new(0, 0, 200, look.control);
    let mut field = ColorField::default();
    let mut intents = Vec::new();
    for event in click((10.0, 10.0)) {
        intents.push(field.event(event, rect, &look));
    }
    assert_eq!(intents.last(), Some(&Intent::Opened));
    for event in click((150.0, 10.0)) {
        assert_eq!(
            field.event(event, rect, &look),
            Intent::None,
            "not on the swatch"
        );
    }
    assert_eq!(color::hex(rgb(0x33, 0x36, 0x3b)).as_str(), "#33363B");
    field.disabled = true;
    for event in click((10.0, 10.0)) {
        assert_eq!(field.event(event, rect, &look), Intent::None);
    }
}
