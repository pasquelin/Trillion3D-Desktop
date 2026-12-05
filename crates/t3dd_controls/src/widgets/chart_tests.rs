//! The tests of the controls added from the rest of the chart: the events of a real use give the
//! intent expected.

use super::menu::Menu;
use super::property::draw_help;
use super::surface::Side;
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
    MenuEntry::Item(MenuItem {
        disabled: true,
        ..MenuItem::new("Acteur")
    }),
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

/// Where a menu of a button opens in these tests.
const OPENER: Rect = Rect::new(100, 100, 40, 20);

#[test]
fn a_menu_chooses_by_keys_skips_what_cannot_play_and_opens_its_submenu() {
    let mut menu = Menu::default();
    menu.open_under(OPENER, None);
    assert!(menu.is_open());
    let key =
        |menu: &mut Menu, key: Key| menu.event_opener(Event::Key(key, NONE), &Entries(&ENTRIES));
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
    // Escape closes; a press in the window that opened it closes.
    menu.open_under(OPENER, None);
    assert_eq!(key(&mut menu, Key::Escape), Intent::Closed);
    menu.open_under(OPENER, None);
    assert_eq!(
        menu.event_opener(Event::Down((700.0, 500.0), NONE), &Entries(&ENTRIES)),
        Intent::Closed
    );
}

#[test]
fn a_long_list_moves_by_a_page_and_to_its_ends() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let options: Vec<String> = (0..100).map(|at| format!("Option {at}")).collect();
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    let lines = menu::Choices {
        options: &options,
        chosen: 0,
    };
    let mut menu = Menu::default();
    let chosen_after = |menu: &mut Menu, keys: &[Key]| {
        menu.open_under(OPENER, None);
        for key in keys {
            menu.event_opener(Event::Key(*key, NONE), &lines);
        }
        menu.event_opener(Event::Key(Key::Enter, NONE), &lines)
    };
    // Before its surface took an event, a page is the whole list.
    assert_eq!(
        chosen_after(&mut menu, &[Key::PageDown]),
        Intent::Chosen(99)
    );
    // Its surface shows some lines: a page is as many.
    let size = (200, look.flyout_height);
    let page = (size.1 - 2 * look.menu_padding + look.menu_gap) / (look.control + look.menu_gap);
    let page = usize::try_from(page).unwrap_or(0);
    let seen = |menu: &mut Menu, keys: &[Key]| {
        menu.open_under(OPENER, None);
        menu.event_surface(
            (Level::List, Event::Move((-1.0, -1.0), NONE)),
            &look,
            &lines,
            size,
        );
        for key in keys {
            menu.event_opener(Event::Key(*key, NONE), &lines);
        }
        menu.event_opener(Event::Key(Key::Enter, NONE), &lines)
    };
    assert!(page > 1);
    assert_eq!(seen(&mut menu, &[Key::PageDown]), Intent::Chosen(page));
    assert_eq!(
        seen(&mut menu, &[Key::PageDown, Key::PageDown]),
        Intent::Chosen(2 * page)
    );
    assert_eq!(
        seen(&mut menu, &[Key::PageDown, Key::PageUp]),
        Intent::Chosen(0)
    );
    assert_eq!(seen(&mut menu, &[Key::End]), Intent::Chosen(99));
    assert_eq!(seen(&mut menu, &[Key::End, Key::Home]), Intent::Chosen(0));
}

#[test]
fn a_menu_chooses_by_a_click_and_a_line_that_cannot_play_does_nothing() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let mut menu = Menu::default();
    menu.open_under(OPENER, None);
    let Some(surface) = menu.surface((&text, &look), &Entries(&ENTRIES)) else {
        panic!("the menu is open");
    };
    let size = surface.size;
    // The lines, in the pixels of its surface: padding, title, Dupliquer, Coller.
    let line = |index: i64| {
        (
            (size.0 / 2) as f32,
            (look.menu_padding + index * (look.control + look.menu_gap) + look.control / 2) as f32,
        )
    };
    let play = |menu: &mut Menu, point| {
        click(point)
            .map(|event| menu.event_surface((Level::List, event), &look, &Entries(&ENTRIES), size))
    };
    assert_eq!(
        play(&mut menu, line(2)),
        [Intent::None, Intent::None],
        "« Coller » cannot play"
    );
    assert!(menu.is_open());
    assert_eq!(play(&mut menu, line(1))[1], Intent::Chosen(1));
    assert!(!menu.is_open());
}

#[test]
fn a_line_of_property_keeps_its_columns_and_its_reset_plays_only_when_the_value_differs() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let line = PropertyLine::at(&look, Rect::new(0, 0, 300, look.control));
    assert_eq!(line.label.w, 90, "30 % of the line");
    let wide = PropertyLine::at(&look, Rect::new(0, 0, 1000, look.control));
    assert_eq!(wide.label.w, 200, "200 points at most");
    // The actions reach into the margin of the end: their glyphs end where the fields end.
    let bleed = (look.control - look.glyph_row) / 2;
    assert_eq!(line.actions.right(), 300 + bleed);
    let glyph_end = line.action(&look, 1).right() - (look.control - look.glyph_row) / 2;
    assert_eq!(
        glyph_end, 300,
        "the glyph of the last action ends with the row"
    );
    assert_eq!(line.actions.w, 2 * look.control);
    assert!(line.control.right() < line.actions.x && line.control.x > line.label.right());
    // Too narrow for its actions: they shrink, never over the column of the name.
    let narrow = PropertyLine::at(&look, Rect::new(0, 0, 60, look.control));
    assert!(narrow.actions.x > narrow.label.right());
    // A name cut in its column is for a tooltip; one read in full is not.
    let text = text(1.0);
    assert!(line.label_cut(&text, &look, "Un nom de propriété bien trop long", false));
    assert!(!wide.label_cut(&text, &look, "Nom", true));
    assert!(!line.label_cut(&text, &look, "Nom", false));
    let mut reset = ResetButton::default();
    let button = line.action(&look, 1);
    let mut intents = Vec::new();
    for event in click(Rect::middle(button)) {
        intents.push(reset.event(event, button, false));
    }
    assert_eq!(
        intents,
        vec![Intent::None, Intent::None],
        "the value is its default"
    );
    for event in click(Rect::middle(button)) {
        intents.push(reset.event(event, button, true));
    }
    assert_eq!(intents.last(), Some(&Intent::Pressed));
}

#[test]
fn a_vector_changes_one_value_and_with_its_padlock_keeps_the_proportions() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
fn tab_out_of_an_emptied_axis_of_a_locked_vector_puts_back_every_axis_then_types_the_next() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let spec = NumberSpec::new(0.01, 2);
    let rect = Rect::new(0, 0, 330, look.control);
    let mut vector = VectorField::new([1.0, 0.5, 2.0], true);
    vector.locked = true;
    let play = |vector: &mut VectorField, event| vector.event(event, rect, &spec, &look, &text);
    for event in click((30.0, 10.0)) {
        play(&mut vector, event);
    }
    play(&mut vector, Event::Key(Key::Letter('a'), COMMAND));
    play(&mut vector, Event::Text("2"));
    assert_eq!(vector.values(), [2.0, 1.0, 4.0]);
    // Emptied, then Tab: the first comes back, and the next follows it before it is typed.
    play(&mut vector, Event::Key(Key::Letter('a'), COMMAND));
    play(&mut vector, Event::Key(Key::Backspace, NONE));
    assert_eq!(
        play(&mut vector, Event::Key(Key::Tab, NONE)),
        VectorIntent::Axis(0, Intent::Cancelled(1.0))
    );
    assert_eq!(vector.values(), [1.0, 0.5, 2.0]);
    assert_eq!(vector.editing(), Some(1), "Tab types the next axis");
}

#[test]
fn tab_validates_an_axis_and_types_the_next_and_a_press_on_the_padlock_validates_first() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let spec = NumberSpec::new(0.01, 2);
    let rect = Rect::new(0, 0, 330, look.control);
    let mut vector = VectorField::new([1.0, 2.0, 4.0], true);
    let play = |vector: &mut VectorField, event| vector.event(event, rect, &spec, &look, &text);
    for event in click((30.0, 10.0)) {
        play(&mut vector, event);
    }
    assert_eq!(vector.editing(), Some(0));
    play(&mut vector, Event::Key(Key::Letter('a'), COMMAND));
    play(&mut vector, Event::Text("3"));
    assert_eq!(
        play(&mut vector, Event::Key(Key::Tab, NONE)),
        VectorIntent::Axis(0, Intent::Committed(3.0))
    );
    assert_eq!(vector.editing(), Some(1), "Tab types the next axis");
    // Its value is all selected: what is typed replaces it.
    assert_eq!(
        play(&mut vector, Event::Text("5")),
        VectorIntent::Axis(1, Intent::Changed(5.0))
    );
    play(&mut vector, Event::Key(Key::Tab, NONE.with_shift(true)));
    assert_eq!(vector.editing(), Some(0), "Shift and Tab, the one before");
    play(&mut vector, Event::Key(Key::Tab, NONE.with_shift(true)));
    assert_eq!(vector.editing(), None, "before the first, the focus leaves");
    assert_eq!(vector.values(), [3.0, 5.0, 4.0]);
    // A press on the padlock while an axis is typed validates it before it turns.
    for event in click((30.0, 10.0)) {
        play(&mut vector, event);
    }
    let lock = (
        (330 - look.control_inline / 2) as f32,
        (look.control / 2) as f32,
    );
    let [down, up] = click(lock);
    assert_eq!(
        play(&mut vector, down),
        VectorIntent::Axis(0, Intent::Committed(3.0))
    );
    assert_eq!(play(&mut vector, up), VectorIntent::Locked(true));
}

/// Tab with Command or Option is no walk: the axis typed in keeps the keys, nothing validated.
#[test]
fn tab_held_with_command_or_option_leaves_the_axis_typed_in() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let spec = NumberSpec::new(0.01, 2);
    let rect = Rect::new(0, 0, 330, look.control);
    let mut vector = VectorField::new([1.0, 2.0, 4.0], true);
    let play = |vector: &mut VectorField, event| vector.event(event, rect, &spec, &look, &text);
    for event in click((30.0, 10.0)) {
        play(&mut vector, event);
    }
    play(&mut vector, Event::Text("3"));
    for held in [COMMAND, NONE.with_alt(true)] {
        assert_eq!(
            play(&mut vector, Event::Key(Key::Tab, held)),
            VectorIntent::None,
            "{held:?}"
        );
        assert_eq!(vector.editing(), Some(0), "{held:?}");
    }
}

#[test]
fn a_vector_in_a_line_links_its_proportions_and_puts_back_its_defaults_from_its_end() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let spec = NumberSpec::new(0.01, 2);
    let line = PropertyLine::at(&look, Rect::new(0, 0, 420, look.control));
    let mut vector = VectorField::new([1.0, 2.0, 4.0], true).with_defaults([0.0, 0.0, 1.0]);
    let play = |vector: &mut VectorField, point| {
        click(point)
            .into_iter()
            .map(|event| vector.event_line(event, &line, &spec, (&look, &text)))
            .find(|intent| *intent != VectorIntent::None)
            .unwrap_or(VectorIntent::None)
    };
    let (link, reset) = (
        Rect::middle(line.action(&look, 0)),
        Rect::middle(line.action(&look, 1)),
    );
    // The values take the control, the link and the button of the defaults the column at the end.
    let mut canvas = canvas(460, look.control as u32);
    canvas.fill(0, 0, 460, look.control, look.panel);
    vector.draw_line(&mut canvas, (&text, &look), ("Position", &spec), &line);
    let first = line.control.x + look.letter_slot.0 + look.gap;
    assert_ne!(
        canvas.pixel(first + look.edge, look.control / 2),
        Some(look.panel),
        "the first value starts after its letter"
    );
    let over = |vector: &VectorField, point| vector.cursor_line(&look, (&line, &spec), point);
    assert_eq!(over(&vector, reset), Cursor::Pointer);
    assert_eq!(over(&vector, link), Cursor::Pointer);
    assert_eq!(play(&mut vector, link), VectorIntent::Locked(true));
    assert_eq!(play(&mut vector, reset), VectorIntent::Reset);
    assert_eq!(vector.values(), [0.0, 0.0, 1.0]);
    // Nothing differs now: the button is not played.
    assert_eq!(over(&vector, reset), Cursor::NotAllowed);
    assert_eq!(play(&mut vector, reset), VectorIntent::None);
    let mut after = super::test_kit::canvas(460, look.control as u32);
    after.fill(0, 0, 460, look.control, look.panel);
    vector.draw_line(&mut after, (&text, &look), ("Position", &spec), &line);
    let button = line.action(&look, 1);
    let seen = |canvas: &Canvas| {
        (button.x..button.right())
            .flat_map(|x| (button.y..button.bottom()).map(move |y| (x, y)))
            .map(|(x, y)| canvas.pixel(x, y))
            .collect::<Vec<_>>()
    };
    assert!(
        seen(&canvas) != seen(&after),
        "the button fades when nothing differs"
    );
}

#[test]
fn a_color_typed_then_undone_or_validated_unreadable_comes_back_to_the_color_of_before() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
fn a_drag_in_the_picker_cut_by_the_loss_of_the_focus_ends_and_the_picker_keeps_its_color() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(20, 20, 200, look.control);
    let mut field = ColorField::new(rgb(40, 80, 160), None);
    let swatch = Rect::new(rect.x, rect.y, look.swatch.0, rect.h);
    for event in click(Rect::middle(swatch)) {
        field.event_field(event, rect, &look, &text);
    }
    let window = (ColorField::window_size(&look), PICKER_WORDS);
    let size = window.0;
    let middle = ((size.0 / 2) as f32, (look.gap + 40) as f32);
    let corner = ((size.0 - look.gap - 1) as f32, look.gap as f32);
    field.event_window(Event::Down(middle, NONE), (&text, &look), window);
    let ColorIntent::Changed(dragged) =
        field.event_window(Event::Move(corner, NONE), (&text, &look), window)
    else {
        panic!("the drag changes the color");
    };
    assert_eq!(
        field.event_window(Event::FocusLost, (&text, &look), window),
        ColorIntent::None,
        "the drag ends, the picker stays open"
    );
    assert_eq!(
        field.event_window(Event::Move(middle, NONE), (&text, &look), window),
        ColorIntent::None,
        "a move after it drags nothing"
    );
    assert_eq!(
        field.close_window(),
        ColorIntent::Committed(dragged),
        "the color dragged is kept"
    );
}

#[test]
fn a_color_is_typed_picked_dragged_and_put_back_to_its_default() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(10, 10, 220, look.control);
    let default = rgb(0x33, 0x36, 0x3b);
    let mut field = ColorField::new(default, Some(default));
    let play = |field: &mut ColorField, events: &[Event<'_>]| -> Vec<ColorIntent> {
        events
            .iter()
            .map(|event| field.event_field(*event, rect, &look, &text))
            .filter(|intent| *intent != ColorIntent::None)
            .collect()
    };
    let window = (ColorField::window_size(&look), PICKER_WORDS);
    let in_picker = |field: &mut ColorField, events: &[Event<'_>]| -> Vec<ColorIntent> {
        events
            .iter()
            .map(|event| field.event_window(*event, (&text, &look), window))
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
    // its hue, shown as it goes; Escape puts back the color of before it opened, no step of undo.
    let swatch = (20.0, 20.0);
    assert_eq!(play(&mut field, &click(swatch)), vec![ColorIntent::Opened]);
    assert!(field.is_open());
    // In the pixels of its window: its square starts an inset from its corner.
    let middle = ((look.gap + 100) as f32, (look.gap + 70) as f32);
    let corner = ((look.gap + 200) as f32, (look.gap + 1) as f32);
    let intents = in_picker(&mut field, &drag(middle, corner, NONE));
    assert_eq!(intents.len(), 3, "{intents:?}");
    let ColorIntent::Changed(picked) = intents[2] else {
        panic!("shown as it goes, final only when the picker closes: {intents:?}");
    };
    // Near the top right of the square: about the most value and the most saturation.
    let most = picked[0].max(picked[1]).max(picked[2]);
    let least = picked[0].min(picked[1]).min(picked[2]);
    assert!(most >= 240 && least <= 32, "a full color: {picked:?}");
    assert_eq!(
        in_picker(&mut field, &[Event::Key(Key::Escape, NONE)]),
        vec![ColorIntent::Cancelled(default)]
    );
    assert_eq!(field.color(), default);
    // Opened again, two drags; a press elsewhere in the window that opened it, or the loss of
    // the focus of its own, leave it open; its button that keeps closes it: one step of undo for
    // the whole, from the color it opened with to the color reached.
    play(&mut field, &click(swatch));
    in_picker(&mut field, &drag(middle, corner, NONE));
    let intents = in_picker(&mut field, &drag(corner, middle, NONE));
    assert!(
        intents
            .iter()
            .all(|intent| matches!(intent, ColorIntent::Changed(_))),
        "{intents:?}"
    );
    let reached = field.color();
    assert_eq!(
        play(&mut field, &[Event::Down((700.0, 500.0), NONE)]),
        vec![]
    );
    assert_eq!(in_picker(&mut field, &[Event::FocusLost]), vec![]);
    assert!(field.is_open(), "a press elsewhere leaves it open");
    assert_eq!(field.before(), default);
    let (picker, words) = window;
    let keep = (
        (picker.0 - look.gap - 10) as f32,
        (picker.1 - look.gap - look.control / 2) as f32,
    );
    assert_eq!(
        in_picker(&mut field, &click(keep)),
        vec![ColorIntent::Committed(reached)]
    );
    assert!(!field.is_open());
    // Its window closed by the system, or what it sets gone, keeps the color too; nothing
    // changed: no step.
    play(&mut field, &click(swatch));
    in_picker(&mut field, &drag(middle, corner, NONE));
    let reached = field.color();
    assert_eq!(field.close_window(), ColorIntent::Committed(reached));
    play(&mut field, &click(swatch));
    assert_eq!(field.close_window(), ColorIntent::Closed);
    assert_eq!(field.close_window(), ColorIntent::None);
    // Enter away from its fields keeps; the button that puts back puts back, no step.
    play(&mut field, &click(swatch));
    in_picker(&mut field, &drag(corner, middle, NONE));
    let reached = field.color();
    assert_eq!(
        in_picker(&mut field, &[Event::Key(Key::Enter, NONE)]),
        vec![ColorIntent::Committed(reached)]
    );
    play(&mut field, &click(swatch));
    in_picker(&mut field, &drag(middle, corner, NONE));
    let keep_width = Button::width(&text, &look, words.0);
    let back_width = Button::width(&text, &look, words.1);
    let back_x = picker.0 - look.gap - keep_width - look.gap - back_width / 2;
    let back = (back_x as f32, keep.1);
    assert_eq!(
        in_picker(&mut field, &click(back)),
        vec![ColorIntent::Cancelled(reached)]
    );
    assert_eq!(field.color(), reached);
}

/// The words of the buttons of the window of a picker in these tests.
const PICKER_WORDS: (&str, &str) = ("Valider", "Annuler");

#[test]
fn a_channel_typed_in_the_picker_changes_the_color() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(10, 10, 220, look.control);
    let mut field = ColorField::new(rgb(0, 0, 0), None);
    for event in click((20.0, 20.0)) {
        field.event_field(event, rect, &look, &text);
    }
    assert!(field.is_open(), "the picker is open");
    let window = (ColorField::window_size(&look), PICKER_WORDS);
    // The field of red, first of the row under the band of hues, in the pixels of the window.
    let row = look.gap * 3 + 140 + 12;
    let red = ((look.gap + 30) as f32, (row + look.control / 2) as f32);
    let mut last = ColorIntent::None;
    for event in [
        Event::Down(red, NONE),
        Event::Up(red, NONE),
        Event::Key(Key::Letter('a'), COMMAND),
        Event::Text("200"),
        Event::Key(Key::Enter, NONE),
    ] {
        let intent = field.event_window(event, (&text, &look), window);
        if intent != ColorIntent::None {
            last = intent;
        }
    }
    assert_eq!(last, ColorIntent::Changed(rgb(200, 0, 0)));
    assert!(field.is_open(), "the picker stays open");
    assert_eq!(
        field.close_window(),
        ColorIntent::Committed(rgb(200, 0, 0)),
        "final when the picker closes"
    );
}

/// Draws the controls of the chart in their states at `scale` on `canvas` from `x`.
fn chart_sheet(canvas: &mut Canvas, x: i64, scale: f64) {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        scale,
    );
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
}

#[test]
fn the_sheet_of_the_controls_of_the_chart() {
    let mut canvas = canvas(1340, 1130);
    canvas.fill(
        0,
        0,
        1340,
        1130,
        crate::canvas::rgb_word(crate::theme::CHASSIS),
    );
    chart_sheet(&mut canvas, 0, 1.0);
    chart_sheet(&mut canvas, 450, 2.0);
    keep_sheet(&canvas, "T3DD_CONTROLS_CHART_SHEET");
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
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let tall = super::test_kit::TAB_BAND;
    let band = Rect::new(0, 0, 600, tall);
    let mut canvas = canvas(600, tall as u32);
    // The second tab chosen: the first, not saved, is neither chosen nor under the pointer.
    TabStrip::default().draw(&mut canvas, &text, &look, (band, true), (&TABS, 1));
    let (down, across) = look.tab_margin;
    let width = 2 * look.tab_padding
        + look.glyph_row
        + look.gap / 2
        + text.width(Style::Row, TABS[0].label)
        + look.modified_mark
        + look.gap / 2
        + look.gap / 2
        + look.tab_close.0
        + look.tab_close.1;
    let right = band.x + look.gutter + across + width;
    let cross = (
        right - look.tab_padding - look.tab_close.1 - look.tab_close.0 / 2,
        band.y + down + (band.h - 2 * down) / 2,
    );
    let at = canvas.pixel(cross.0, cross.1);
    assert_ne!(at, Some(look.panel), "the cross is drawn at rest");
    assert_ne!(
        at,
        Some(look.warning),
        "the mark not saved is no longer in its place"
    );
    let marked = (band.x..right - look.tab_padding - look.tab_close.1 - look.tab_close.0)
        .flat_map(|x| (band.y..band.bottom()).map(move |y| (x, y)))
        .any(|(x, y)| canvas.pixel(x, y) == Some(look.warning));
    assert!(marked, "the mark follows the name");
}

#[test]
fn tabs_that_do_not_fit_stay_in_their_band_the_chosen_shown_the_rest_in_the_menu_of_the_overflow() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    // Room for about one tab and the button of the overflow.
    let tall = super::test_kit::TAB_BAND;
    let band = Rect::new(0, 0, 150, tall);
    let mut wide = canvas(600, tall as u32);
    wide.fill(
        0,
        0,
        600,
        tall,
        crate::canvas::rgb_word(crate::theme::CHASSIS),
    );
    let mut strip = TabStrip::default();
    // The last tab chosen: it is shown, nothing is drawn past the band.
    strip.draw(&mut wide, &text, &look, (band, true), (&TABS, 2));
    let past = (band.right()..600).any(|x| {
        (0..tall).any(|y| wide.pixel(x, y) != Some(crate::canvas::rgb_word(crate::theme::CHASSIS)))
    });
    assert!(!past, "nothing past the band");
    let middle = tall / 2;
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
    let roomy = Rect::new(0, 0, 600, tall);
    let second = (look.gutter as f32 + 140.0, 20.0);
    assert_eq!(
        strip.event(Event::Down(second, NONE), (&text, &look), roomy, (&TABS, 2)),
        TabIntent::Choose(1)
    );
}

#[test]
fn the_menu_of_the_overflow_of_the_tabs_opens_as_the_pointer_comes_over_its_button() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let band = Rect::new(0, 0, 150, super::test_kit::TAB_BAND);
    let mut strip = TabStrip::default();
    let play = |strip: &mut TabStrip, event| strip.event(event, (&text, &look), band, (&TABS, 2));
    let side = look.control_inline;
    let button = (
        (band.right() - look.tab_margin.1 - side / 2) as f32,
        (band.h / 2) as f32,
    );
    let _ = strip.menu_mut().tick(1000);
    play(&mut strip, Event::Move(button, NONE));
    assert!(
        strip.surface((&text, &look), (&TABS, 2)).is_some(),
        "open with no click"
    );
    // The pointer off the button and not on the menu: it closes a moment after.
    play(&mut strip, Event::Move((10.0, 10.0), NONE));
    let grace = look.menu_grace;
    assert_eq!(strip.menu_mut().due(), Some(1000 + grace));
    assert_eq!(strip.menu_mut().tick(1000 + grace), Intent::Closed);
    assert!(strip.surface((&text, &look), (&TABS, 2)).is_none());
}

#[test]
fn the_pointer_is_the_hand_over_a_tab_and_the_open_hand_over_the_empty_band() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let band = Rect::new(0, 0, 900, look.title_bar);
    let strip = TabStrip::default();
    let Some((first, Some(cross))) = TabStrip::tab_rect((&text, &look), band, (&TABS, 0), 0) else {
        panic!("the first tab is shown with its button");
    };
    let over = |point| strip.cursor_at((&text, &look), band, (&TABS, 0), point);
    assert_eq!(over(Rect::middle(first)), Cursor::Pointer);
    assert_eq!(over(Rect::middle(cross)), Cursor::Pointer);
    // Past the last tab: the band, where the group of tabs is taken.
    assert_eq!(over((850.0, Rect::middle(first).1)), Cursor::Grab);
    assert_eq!(over((850.0, 200.0)), Cursor::Default, "out of the band");
}

#[test]
fn a_tab_is_chosen_closed_on_its_button_and_asks_its_menu() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let band = Rect::new(0, 0, 600, look.title_bar);
    let mut strip = TabStrip::default();
    let play = |strip: &mut TabStrip, event| strip.event(event, (&text, &look), band, (&TABS, 0));
    let tab = |index| TabStrip::tab_rect((&text, &look), band, (&TABS, 0), index);
    let (Some((first, Some(cross))), Some((second, _))) = (tab(0), tab(1)) else {
        panic!("the first two tabs are shown, the first with its button");
    };
    assert!(cross.x >= first.x && cross.right() <= first.right());
    let second = Rect::middle(second);
    assert_eq!(
        play(&mut strip, Event::Down(second, NONE)),
        TabIntent::Choose(1)
    );
    assert_eq!(play(&mut strip, Event::Up(second, NONE)), TabIntent::None);
    let point = Rect::middle(cross);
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
fn a_list_of_a_window_shows_its_choice_soft_and_the_glyph_of_each_kind_in_its_color() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, look.nav.0, 200);
    let items: [(Option<Icon>, &str); 2] =
        [(Some(Icon::Cube), "Scène"), (Some(Icon::Cube), "Matière")];
    let tint = rgb(0xcb, 0x8f, 0xde);
    let mut canvas = canvas(look.nav.0 as u32, 200);
    canvas.fill(0, 0, look.nav.0, 200, look.chassis);
    // The pointer over the second line: its ground darkens to the panel's.
    let mut nav = NavList::default();
    let over = (
        (look.nav.0 / 2) as f32,
        (look.nav.1 + look.control + look.menu_gap + look.control / 2) as f32,
    );
    nav.event(Event::Move(over, NONE), &look, rect, (&items, 0));
    nav.draw_tinted(
        &mut canvas,
        (&text, &look),
        rect,
        (&items, 0),
        (&[tint, tint], &[]),
    );
    let (x, y) = (look.nav.1, look.nav.1);
    // The line chosen on the soft accent, at the small radius.
    assert_eq!(canvas.pixel(x + 2, y + 1), Some(look.accent_soft));
    assert_eq!(
        canvas.pixel(x + look.nav.0 / 2, y + look.control / 2),
        Some(look.accent_soft)
    );
    // The glyph of the second line in the color of its kind.
    let second = y + look.control + look.menu_gap;
    let tinted = (x..x + look.nav.0 / 3)
        .any(|px| (second..second + look.control).any(|py| canvas.pixel(px, py) == Some(tint)));
    assert!(tinted, "the glyph in the color of its kind");
    assert_eq!(
        canvas.pixel(x + look.nav.0 - 3 * look.nav.1, second + look.control / 2),
        Some(look.panel),
        "under the pointer"
    );
}

/// A line given its count shows it at its end, in figures and the muted ink, its name cut before
/// it; a line given none lets its name run to the end.
#[test]
fn a_list_of_a_window_shows_the_count_of_each_line_at_its_end_its_name_cut_before_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, look.nav.0, 200);
    let long = "Système de particules et de fumées en volume";
    let items: [(Option<Icon>, &str); 2] = [(Some(Icon::Sparkle), long), (None, "Scène")];
    let drawn = |counts: &[usize]| {
        let mut canvas = canvas(look.nav.0 as u32, 200);
        canvas.fill(0, 0, look.nav.0, 200, look.chassis);
        NavList::default().draw_tinted(
            &mut canvas,
            (&text, &look),
            rect,
            (&items, 1),
            (&[], counts),
        );
        canvas
    };
    let line = NavList::default().line_rect(&look, rect, (2, 0));
    let end = line.right() - look.field_padding;
    let width = text.width(crate::text::Style::Figures, "758");
    let inked = |canvas: &Canvas, (from, to): (i64, i64)| {
        (from..to)
            .flat_map(|x| (line.y..line.bottom()).map(move |y| (x, y)))
            .filter_map(|(x, y)| canvas.pixel(x, y))
            .filter(|pixel| *pixel != look.chassis)
            .collect::<Vec<_>>()
    };
    let counted = drawn(&[758, 7]);
    let figures = inked(&counted, (end - width, end));
    assert!(
        !figures.is_empty(),
        "the count drawn at the end of its line"
    );
    // On the dark ground, no pixel of the count lighter than the muted ink.
    let light =
        |pixel: &crate::canvas::Pixel| pixel[..3].iter().map(|one| u32::from(*one)).sum::<u32>();
    assert!(
        figures
            .iter()
            .all(|pixel| light(pixel) <= light(&look.muted)),
        "the count in the muted ink"
    );
    assert!(
        inked(&counted, (end - width - look.gap, end - width)).is_empty(),
        "the name cut before the count"
    );
    let bare = drawn(&[]);
    assert!(
        !inked(&bare, (end - width, end)).is_empty(),
        "with no count, the name runs to the end"
    );
}

#[test]
fn a_category_is_chosen_by_click_and_by_arrows() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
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

/// The list says where each of its lines lies, scrolled as it is: a click at the middle of the
/// place it gives chooses that line, the list scrolled or not.
#[test]
fn a_category_lies_where_the_list_says_scrolled_or_not() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    // Room for three lines of eight: the list scrolls.
    let rect = Rect::new(0, 0, look.nav.0, 2 * look.nav.1 + 3 * look.control);
    let items: [(Option<Icon>, &str); 8] = [(None, "Une"); 8];
    let mut nav = NavList::default();
    let click = |nav: &mut NavList, at: (f32, f32), chosen: usize| {
        nav.event(Event::Down(at, NONE), &look, rect, (&items, chosen));
        nav.event(Event::Up(at, NONE), &look, rect, (&items, chosen))
    };
    let second = nav.line_rect(&look, rect, (8, 1));
    assert_eq!(click(&mut nav, second.middle(), 0), Intent::Chosen(1));
    // The arrows walk down to the last, the list scrolling to show it.
    for chosen in 1..7 {
        let _ = nav.event(Event::Key(Key::Down, NONE), &look, rect, (&items, chosen));
    }
    let last = nav.line_rect(&look, rect, (8, 7));
    assert!(last.bottom() <= rect.bottom(), "in view: {last:?}");
    assert_eq!(click(&mut nav, last.middle(), 0), Intent::Chosen(7));
}

#[test]
fn a_line_of_setting_holds_its_name_its_control_and_its_reset_in_order() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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

#[test]
fn a_line_of_alert_under_a_setting_says_it_in_danger_and_its_button_ends_under_the_control() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let explained = SettingLine::height(&text, &look, true);
    let line = SettingLine::at(&text, &look, Rect::new(0, 0, 600, explained));
    let under = Rect::new(0, explained, 600, look.control + look.setting_padding);
    let row = SettingLine::alert_row(&text, &look, under);
    assert_eq!((row.x, row.y, row.h), (line.label.x, under.y, look.control));
    assert_eq!(
        row.right(),
        line.control.right(),
        "under the end of the control"
    );
    const WORDS: (&str, &str) = ("Déjà pris par Pause", "Remplacer");
    let (room, button) = AlertLine::parts(&text, &look, row, WORDS.1);
    assert_eq!(button.right(), row.right());
    assert!(room.right() + look.gap <= button.x);
    let mut alert = AlertLine::default();
    let mut canvas = canvas(600, 200);
    alert.draw(&mut canvas, (&text, &look), row, WORDS);
    let danger = (room.y..room.bottom())
        .any(|y| (room.x..room.right()).any(|x| canvas.pixel(x, y) == Some(look.danger)));
    assert!(danger, "its words in the color of danger");
    let pressed: Vec<Intent> = click(Rect::middle(button))
        .into_iter()
        .map(|event| alert.event(event, (&text, &look), row, WORDS.1))
        .collect();
    assert_eq!(pressed, [Intent::None, Intent::Pressed]);
    let away: Vec<Intent> = click(Rect::middle(room))
        .into_iter()
        .map(|event| alert.event(event, (&text, &look), row, WORDS.1))
        .collect();
    assert_eq!(away, [Intent::None, Intent::None], "its words do nothing");
    let counted =
        allocation_counter::measure(|| alert.draw(&mut canvas, (&text, &look), row, WORDS));
    assert_eq!(counted.count_total, 0, "{counted:?}");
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
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let mut table = Table::default();
    table.head.back_to_data = true;
    let wide = Rect::new(0, 0, 400, 200);
    let play =
        |table: &mut Table, rect: Rect, event| table.event(event, &look, rect, (&COLUMNS, &Files));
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
    // The second row; a press on it again keeps it chosen, a double click on it opens it; the
    // arrows move the choice.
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
        TableIntent::Choose(1),
        "a press a minute later opens nothing"
    );
    assert_eq!(
        play(
            &mut table,
            wide,
            Event::Down(second, NONE.with_double(true))
        ),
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

/// Ten rows of [`FILES`], over and over.
struct TenFiles;

impl Cells for TenFiles {
    fn rows(&self) -> usize {
        10
    }

    fn cell(&self, row: usize, column: usize) -> &str {
        FILES[row % FILES.len()][column]
    }
}

/// The wheel scrolls a table from its first row to its last seen at the foot of its view, its head
/// standing over them, to the fraction of a pixel a slow touchpad gives; its bar shows over the
/// rows, in the room kept at their end, as every list that scrolls.
#[test]
fn a_table_scrolls_by_the_wheel_between_its_first_row_and_its_last_and_shows_its_bar() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    // A view of the head and four rows, of ten rows.
    let rect = Rect::new(0, 0, 400, 5 * look.control);
    let last = 10 * look.control - 4 * look.control;
    let over_rows = (50.0, (2 * look.control) as f32);
    let mut table = Table::default();
    let wheel = |table: &mut Table, at, down| {
        let event = Event::Wheel(at, down);
        assert_eq!(
            table.event(event, &look, rect, (&COLUMNS, &TenFiles)),
            TableIntent::None
        );
        table.offset()
    };
    // A slow touchpad: less than a pixel each time, kept to the fraction.
    for _ in 0..3 {
        wheel(&mut table, over_rows, 0.4);
    }
    assert_eq!(table.offset(), 1, "1.2 pixels scrolled");
    assert_eq!(wheel(&mut table, over_rows, 1_000_000.0), last);
    assert_eq!(wheel(&mut table, over_rows, 1.0), last);
    assert_eq!(wheel(&mut table, over_rows, -1_000_000.0), 0);
    // Over the head too, as a list with columns.
    let over_head = (50.0, (look.control / 2) as f32);
    assert_eq!(
        wheel(&mut table, over_head, 10.0),
        10,
        "the wheel over the head"
    );
    wheel(&mut table, over_head, -10.0);
    // Fewer rows than the view holds: nothing to scroll.
    let mut short = Table::default();
    short.event(
        Event::Wheel(over_rows, 50.0),
        &look,
        rect,
        (&COLUMNS, &OneFile),
    );
    assert_eq!(short.offset(), 0);
    // Its bar, at the end of the rows, in the room they leave.
    let (text, ground) = (text(1.0), look.panel);
    let mut drawn = canvas(400, rect.h as u32);
    drawn.fill(0, 0, 400, rect.h, ground);
    table.draw(&mut drawn, &text, &look, rect, (&COLUMNS, &TenFiles));
    let thumb = (
        rect.right() - look.scroll_inset - 2,
        look.control + 2 * look.scroll_inset,
    );
    assert_ne!(drawn.pixel(thumb.0, thumb.1), Some(ground), "its thumb");
}

#[test]
fn a_table_that_shrank_never_gives_a_row_past_its_end_and_brings_the_choice_into_view() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let mut table = Table::default();
    // A view of the head and one row: the third row chosen by a key lies below it.
    let short = Rect::new(0, 0, 400, 2 * look.control);
    table.chosen = Some(1);
    assert_eq!(
        table.event(
            Event::Key(Key::Down, NONE),
            &look,
            short,
            (&COLUMNS, &Files)
        ),
        TableIntent::Choose(2)
    );
    assert_eq!(table.offset(), 2 * look.control, "brought into view");
    assert_eq!(
        table.event(
            Event::Key(Key::Enter, NONE),
            &look,
            short,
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
            short,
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
fn a_sash_shows_nothing_held_or_dragged_and_the_accent_only_with_the_focus_of_the_keys() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let spec = SashSpec {
        axis: SashAxis::Columns,
        span: (0, 1000),
        least: (200, 300),
    };
    let rect = Rect::new(397, 0, 6, 60);
    let mut sash = Sash::default();
    sash.event(
        Event::Down((400.0, 30.0), NONE),
        &look,
        (rect, &spec),
        400.0,
    );
    sash.event(
        Event::Move((420.0, 30.0), NONE),
        &look,
        (rect, &spec),
        400.0,
    );
    let drawn = |sash: &Sash| {
        let mut canvas = canvas(420, 60);
        canvas.fill(0, 0, 420, 60, look.chassis);
        sash.draw(&mut canvas, &look, rect);
        canvas.pixel(400, 30)
    };
    assert_eq!(
        drawn(&sash),
        Some(look.chassis),
        "dragged: the gutter alone"
    );
    sash.focused = true;
    assert_eq!(drawn(&sash), Some(look.accent));
}

#[test]
fn a_sash_moves_within_the_least_sizes_and_steps_by_the_keys_when_focused() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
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
    // An arrow moves it 16 points, as the web editor's handle.
    assert_eq!(
        sash.event(right, &look, (rect, &spec), 400.0),
        Intent::Committed(416.0)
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
    greyed: false,
};

#[test]
fn a_narrow_tree_row_leaves_out_its_suffix_rather_than_draw_it_over_its_glyph() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let spec = TreeSpec {
        suffix: ".gltf-binaire",
        ..ROW
    };
    let row = TreeRow::default();
    let narrow = Rect::new(0, 0, 90, look.control);
    let parts = TreeRow::parts(&look, narrow, (&spec, None));
    let mut with = canvas(90, look.control as u32);
    row.draw(&mut with, (&text, &look), narrow, &spec, None);
    let mut without = canvas(90, look.control as u32);
    row.draw(
        &mut without,
        (&text, &look),
        narrow,
        &TreeSpec { suffix: "", ..spec },
        None,
    );
    let glyph_same = (parts.glyph.x..parts.glyph.right())
        .all(|x| (0..narrow.h).all(|y| with.pixel(x, y) == without.pixel(x, y)));
    assert!(glyph_same, "the glyph is not drawn over");
}

#[test]
fn a_tree_row_with_a_button_at_its_end_presses_it_without_choosing_the_row() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 300, look.control);
    let mut row = TreeRow::default();
    let plus = Some(Icon::Plus);
    let side = look.control_inline;
    let button = Rect::new(
        rect.right() - look.row_padding - side,
        (rect.h - side) / 2,
        side,
        side,
    );
    assert_eq!(
        row.event_with(
            Event::Down(Rect::middle(button), NONE),
            &look,
            rect,
            (&ROW, plus)
        ),
        RowIntent::None,
        "a press on the button does not choose the row"
    );
    assert_eq!(
        row.event_with(
            Event::Up(Rect::middle(button), NONE),
            &look,
            rect,
            (&ROW, plus)
        ),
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
    // Its parts say where the button, the eye and the name lie.
    let parts = TreeRow::parts(&look, rect, (&ROW, plus));
    assert_eq!(parts.action, Some(button));
    assert!(parts.eye.is_some_and(|at| at.contains(eye)));
    let name = parts.name;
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
fn a_row_of_a_tree_keeps_the_space_of_a_line_of_a_list_not_of_a_tab() {
    let look = Look {
        tab_padding: 0,
        ..Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        )
    };
    let rect = Rect::new(0, 0, 300, look.control);
    let parts = TreeRow::parts(&look, rect, (&ROW, None));
    assert_eq!(parts.chevron.x, look.row_padding + look.indent);
    assert_eq!(
        parts.eye.map(|eye| eye.right()),
        Some(rect.right() - look.row_padding)
    );
}

#[test]
fn a_tree_row_keeps_the_spaces_of_the_web_editor() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 300, look.control);
    let parts = TreeRow::parts(&look, rect, (&ROW, None));
    assert_eq!(
        parts.name.x - parts.glyph.right(),
        look.gap,
        "8 between glyph and name"
    );
    let mut canvas = canvas(300, look.control as u32);
    canvas.fill(0, 0, 300, look.control, look.panel);
    TreeRow::default().draw(&mut canvas, (&text, &look), rect, &ROW, None);
    let at = |x: i64, y: i64| canvas.pixel(x, y);
    // The ground of the row chosen keeps a point clear above and under it.
    let middle = parts.name.right() - 2;
    assert_eq!(at(middle, look.row_clear - 1), Some(look.panel));
    assert_eq!(at(middle, look.row_clear), Some(look.accent_soft));
    assert_eq!(at(middle, look.control - look.row_clear), Some(look.panel));
    // The chevron in the ink of the name: lighter somewhere than the muted ink can be.
    let muted = look.muted[..3].iter().copied().max().unwrap_or(0);
    let chevron = (parts.chevron.x..parts.chevron.right()).any(|x| {
        (0..look.control).any(|y| {
            at(x, y).is_some_and(|pixel| pixel[..3].iter().all(|channel| *channel > muted))
        })
    });
    assert!(chevron, "the chevron in the text");
    // The suffix right after the name, half a gap after it, not at the end of the row.
    let after = parts.name.x + text.width(Style::Row, ROW.name) + look.gap / 2;
    let inked = |columns: std::ops::Range<i64>| {
        columns.into_iter().any(|x| {
            (0..look.control).any(|y| {
                at(x, y).is_some_and(|pixel| pixel[..3].iter().all(|channel| *channel > 0x60))
            })
        })
    };
    let width = text.width(Style::Value, ROW.suffix);
    assert!(inked(after..after + width), "the suffix after the name");
    assert!(
        !inked(after + width + look.gap..parts.name.right()),
        "nothing at the end of the room"
    );
}

#[test]
fn a_tree_row_folds_shows_chooses_and_opens() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = Rect::new(0, 0, 300, look.control);
    let mut row = TreeRow::default();
    let chevron = (
        (look.row_padding + look.indent + look.glyph_small / 2) as f32,
        (look.control / 2) as f32,
    );
    // The chevron folds at the press, as the web editor's does; the release does nothing more.
    assert_eq!(
        row.event_with(Event::Down(chevron, NONE), &look, rect, (&ROW, None)),
        RowIntent::Fold(true)
    );
    assert_eq!(
        row.event_with(Event::Up(chevron, NONE), &look, rect, (&ROW, None)),
        RowIntent::None
    );
    let eye = (
        (rect.right() - look.row_padding - look.control_inline / 2) as f32,
        (look.control / 2) as f32,
    );
    row.event_with(Event::Down(eye, NONE), &look, rect, (&ROW, None));
    assert_eq!(
        row.event_with(Event::Up(eye, NONE), &look, rect, (&ROW, None)),
        RowIntent::Show(false)
    );
    let name = Rect::middle(TreeRow::name_rect(&look, rect, &ROW));
    assert_eq!(
        row.event_with(Event::Down(name, SHIFT), &look, rect, (&ROW, None)),
        RowIntent::Choose {
            extend: true,
            add: false
        }
    );
    assert_eq!(
        row.event_with(Event::Key(Key::Right, NONE), &look, rect, (&ROW, None)),
        RowIntent::Fold(true)
    );
    assert_eq!(
        row.event_with(Event::Key(Key::Enter, NONE), &look, rect, (&ROW, None)),
        RowIntent::Open
    );
}

#[test]
fn a_tree_row_is_renamed_in_place_by_the_one_field_of_text() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
    empty_glyph: None,
    missing_word: "(introuvable)",
    playable: [false, true, true],
};

const ASSETS: [&str; 4] = ["sol.png", "ciel.hdr", "Ciel du soir.hdr", "arbre.glb"];

#[test]
fn a_field_of_a_file_opens_its_list_searches_chooses_and_plays_its_buttons() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(10, 10, 300, look.control);
    let mut field = AssetField::new();
    let play = |field: &mut AssetField, event| {
        field.event_field(event, (&text, &look), (rect, &ASSET), &ASSETS)
    };
    // The three buttons in the room of the tools at the end: the first cannot play, the second
    // shows the file.
    let columns = super::ChooserColumns::of(&look, rect);
    let button = |index: i64| columns.tool(&look, index).middle();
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
    let [down, up] = click((60.0, 20.0));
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
    let [down, up] = click((60.0, 20.0));
    play(&mut field, down);
    play(&mut field, up);
    assert_eq!(
        play(&mut field, Event::Key(Key::Escape, NONE)),
        AssetIntent::Closed
    );
}

#[test]
fn the_page_keys_walk_the_open_list_of_a_field_of_a_file_not_its_search() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(10, 10, 300, look.control);
    let mut field = AssetField::new();
    let mut play = |event| field.event_field(event, (&text, &look), (rect, &ASSET), &ASSETS);
    let [down, up] = click((60.0, 20.0));
    play(down);
    assert_eq!(play(up), AssetIntent::Opened);
    play(Event::Key(Key::PageDown, NONE));
    play(Event::Key(Key::PageUp, NONE));
    assert_eq!(
        play(Event::Key(Key::Enter, NONE)),
        AssetIntent::Chosen(0),
        "a page down then up: the first file"
    );
}

#[test]
fn a_file_gone_with_a_long_name_still_says_it_is_gone() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 300, look.control);
    let gone = AssetSpec {
        name: Some("un nom de fichier bien trop long pour tenir dans le champ.hdr"),
        missing: true,
        ..ASSET
    };
    let mut canvas = canvas(300, look.control as u32);
    AssetField::new().draw(&mut canvas, &text, &look, rect, &gone);
    // Between the glyph and the chevron, the name in the color of danger, then the word in the
    // muted grey: some of its ink is grey, lighter than the field.
    let side = look.control_inline;
    let field_end = rect.right() - 3 * (side + look.gap / 2) + look.gap / 2 - look.gap;
    let from = look.field_padding + look.glyph_row + look.gap;
    let to = field_end - look.field_padding - look.glyph_small - look.gap;
    let grey = |pixel: [u8; 4]| {
        pixel[0].abs_diff(pixel[1]) < 12
            && pixel[1].abs_diff(pixel[2]) < 12
            && pixel[0] > look.surface[0].saturating_add(40)
    };
    let worded = (from..to)
        .flat_map(|x| (0..rect.h).map(move |y| (x, y)))
        .filter(|(x, y)| canvas.pixel(*x, *y).is_some_and(grey))
        .count();
    assert!(worded > 0, "the word that says the file is gone is written");
}

#[test]
fn a_field_of_a_file_closed_is_the_closed_box_of_a_list_as_a_select_is() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 300, look.control);
    let size = (300, look.control as u32);
    let asset = AssetField::new();
    let field = asset.field_in(&look, rect);
    let mut drawn = canvas(size.0, size.1);
    drawn.fill(0, 0, rect.w, rect.h, look.panel);
    asset.draw(&mut drawn, &text, &look, rect, &ASSET);
    let mut boxed = canvas(size.0, size.1);
    boxed.fill(0, 0, rect.w, rect.h, look.panel);
    Select::default().draw(&mut boxed, &text, &look, field, "ciel.hdr");
    // Its frame, its name, its chevron: the very pixels of a select of the same name.
    for x in field.x..field.right() {
        for y in field.y..field.bottom() {
            assert_eq!(drawn.pixel(x, y), boxed.pixel(x, y), "{x}, {y}");
        }
    }
}

#[test]
fn a_field_of_a_file_says_its_list_closed_when_made_unplayable_and_asks_its_menu() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(10, 10, 300, look.control);
    let mut field = AssetField::new();
    let play = |field: &mut AssetField, event| {
        field.event_field(event, (&text, &look), (rect, &ASSET), &ASSETS)
    };
    for event in click((60.0, 20.0)) {
        play(&mut field, event);
    }
    assert!(field.is_open());
    field.disabled = true;
    assert_eq!(
        play(&mut field, Event::Move((60.0, 20.0), NONE)),
        AssetIntent::Closed
    );
    assert!(!field.is_open());
    field.disabled = false;
    assert_eq!(
        play(&mut field, Event::Secondary((60.0, 20.0), NONE)),
        AssetIntent::Menu((60, 20))
    );
    // Over the first button, which cannot take now: the tooltip names it and says why.
    let slot = super::ChooserColumns::of(&look, rect).tool(&look, 0);
    let first = slot.middle();
    play(&mut field, Event::Move(first, NONE));
    assert_eq!(field.button_over(), Some(0));
}

#[test]
fn an_empty_panel_wraps_its_sentence_within_its_width() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
    state
        .tabs
        .draw(canvas, text, look, (band, true), (&TABS, 0));
    // The same tabs in a group without the focus.
    let window_tabs = Rect::new(0, band.bottom() + unit / 2, 24 * unit, look.title_bar);
    state
        .tabs
        .draw(canvas, text, look, (window_tabs, false), (&TABS, 1));
    let nav = Rect::new(0, window_tabs.bottom() + unit / 2, look.nav.0, 10 * unit);
    let items: [(Option<Icon>, &str); 3] = [
        (Some(Icon::Settings), "Apparence"),
        (Some(Icon::Controls), "Clavier"),
        (Some(Icon::Cube), "Modules"),
    ];
    state
        .nav
        .draw_tinted(canvas, (text, look), nav, (&items, 0), (&[], &[]));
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
    state
        .reset
        .draw_kept(canvas, (text, look), line.reset, true);
    let table = Rect::new(left, row.bottom() + unit / 2, 14 * unit, 4 * unit);
    let columns = columns_for(look);
    state
        .table
        .draw(canvas, text, look, table, (&columns, &Files));
    let tree = Rect::new(left, table.bottom() + unit / 2, 10 * unit, unit);
    state.row.draw(canvas, (text, look), tree, &ROW, None);
    let asset = Rect::new(left, tree.bottom() + unit / 2, 14 * unit, unit);
    state.asset.draw(canvas, text, look, asset, &ASSET);
    let empty = Rect::new(1500, 120, 560, 440);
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
            sash,
        }
    }
}

#[test]
fn the_components_of_the_windows_draw_again_without_allocating() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        text(2.0),
    );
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
    canvas.fill(
        0,
        0,
        2100,
        860,
        crate::canvas::rgb_word(crate::theme::CHASSIS),
    );
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        text(2.0),
    );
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
    keep_sheet(&canvas, "T3DD_CONTROLS_PANELS_SHEET");
}

#[test]
fn a_chip_plays_through_the_one_button() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let chip = Rect::new(0, 0, Chip::width(&text, &look, "Images"), look.control);
    let mut state = ButtonState::default();
    let [down, up] = click(Rect::middle(chip));
    state.event(down, chip);
    assert_eq!(state.event(up, chip), Intent::Pressed);
}

#[test]
fn a_trail_opens_each_of_its_folders_the_last_included_and_gives_way_at_its_start() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
    // The last (the folder shown) opens too: it is shown whole again.
    let mut canvas = canvas(600, 40);
    crumbs.draw(&mut canvas, &text, &look, wide, &items);
    let middle = look.control / 2;
    let last_x = (0..600)
        .rev()
        .find(|x| canvas.pixel(*x, middle) != canvas.pixel(599, 39))
        .unwrap_or(0);
    assert!(last_x > 0, "the trail is drawn on the row read");
    // Its words are the small text, a chevron and a gap on each side between two crumbs.
    let mini = |word| text.width(crate::text::Style::Mini, word);
    assert!(mini("Projet") < text.width(crate::text::Style::Row, "Projet"));
    let joint = look.glyph_small + 2 * look.gap;
    let start_of_last = items[..3]
        .iter()
        .map(|word| mini(word) + joint)
        .sum::<i64>();
    assert!(last_x >= start_of_last, "the last is drawn where it lies");
    let last = ((start_of_last + mini("Bois") / 2) as f32, 10.0);
    play(&mut crumbs, wide, Event::Down(last, NONE));
    assert_eq!(
        play(&mut crumbs, wide, Event::Up(last, NONE)),
        Intent::Chosen(3)
    );
    let second = (mini("Projet") + joint + 2) as f32;
    play(&mut crumbs, wide, Event::Down((second, 10.0), NONE));
    assert_eq!(
        play(&mut crumbs, wide, Event::Up((second, 10.0), NONE)),
        Intent::Chosen(1)
    );
    // Narrow: the start gives way; a press at the start opens nothing (an ellipsis).
    let narrow = Rect::new(0, 0, 120, look.control);
    play(&mut crumbs, narrow, Event::Down(first, NONE));
    assert_eq!(
        play(&mut crumbs, narrow, Event::Up(first, NONE)),
        Intent::None
    );
    // A last folder wider than the whole trail is cut at its end, never drawn past it.
    let long = ["Projet", "Un dossier au nom bien trop long pour la place"];
    let room = Rect::new(0, 0, 120, look.control);
    let mut cut = super::test_kit::canvas(600, 40);
    let ground = cut.pixel(599, 39);
    Crumbs::default().draw(&mut cut, &text, &look, room, &long);
    let past = (room.right()..600).all(|x| (0..40).all(|y| cut.pixel(x, y) == ground));
    assert!(past, "nothing past the trail");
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
            icon: Some(Icon::Angle),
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
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
    // Where each item lies: the one pressed above, past the rule.
    assert_eq!(
        bar.item_rect((&text, &look), at, (&TOOLS, 4))
            .map(Rect::middle),
        Some(item_center(&look, at, 3, Some(2)))
    );
    assert_eq!(bar.item_rect((&text, &look), at, (&TOOLS, 9)), None);
}

#[test]
fn a_bar_of_tools_wears_its_frame_and_its_tool_on_in_the_accent() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let bar = Toolbar::new(TOOLS.len(), ToolHost::Bar, Lay::Row);
    let mut canvas = canvas(400, 100);
    canvas.fill(0, 0, 400, 100, look.panel);
    let at = (20, 20);
    bar.draw(
        (&mut canvas, &mut super::Shadow::default()),
        (&text, &look),
        at,
        &TOOLS,
    );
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
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
    let [down, up] = click(Rect::middle(list));
    assert_eq!(
        bar.event(down, (&text, &look), at, &items),
        ToolIntent::Opened(2),
        "a list opens at the press"
    );
    assert_eq!(bar.event(up, (&text, &look), at, &items), ToolIntent::None);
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
    // As wide as the web editor's (`ToggleMenu`): 4 at each end, 2 between its glyph, its value
    // (as wide as its widest line) and its chevron.
    let ToolItem::List(shown) = &items[2] else {
        panic!("the third item is a list")
    };
    let widest = |text: &Text, look: &Look| {
        let style = look.field_style;
        shown
            .lines
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) | MenuEntry::Submenu(item, _) => {
                    Some(text.width(style, item.label))
                }
                _ => None,
            })
            .fold(text.width(style, shown.value), i64::max)
    };
    let (room, gap) = look.bar_list;
    assert_eq!(
        list.w,
        2 * room + look.glyph_bar + gap + widest(&text, &look) + gap + look.glyph_small
    );
    // Its value in the muted ink at rest, in the color of text under the pointer, between its
    // glyph and its chevron: seen at a density of 2, where its strokes cover whole pixels.
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        super::test_kit::text(2.0),
    );
    let (room, gap) = look.bar_list;
    let (w, _) = Toolbar::new(items.len(), ToolHost::Bar, Lay::Row).size((&text, &look), &items);
    let (side, _) = ToolButton::sizes(&look, ToolHost::Bar);
    let inset = look.edge + look.menu_padding;
    let list_x = inset + 2 * (side + look.menu_gap);
    let list = Rect::new(list_x, inset, w - inset - list_x, side);
    let value = (
        list.x + room + look.glyph_bar + gap,
        list.right() - room - look.glyph_small - gap,
    );
    let inks = |bar: &mut Toolbar| {
        let mut canvas = canvas(800, 120);
        canvas.fill(0, 0, 800, 120, look.panel);
        bar.draw(
            (&mut canvas, &mut super::Shadow::default()),
            (&text, &look),
            at,
            &items,
        );
        let seen = |ink| {
            (value.0..value.1)
                .flat_map(|x| (list.y..list.bottom()).map(move |y| (x, y)))
                .any(|(x, y)| canvas.pixel(x, y) == Some(ink))
        };
        (seen(look.muted), seen(look.text))
    };
    let mut at_rest = Toolbar::new(items.len(), ToolHost::Bar, Lay::Row);
    assert_eq!(inks(&mut at_rest), (true, false), "muted at rest");
    let mut over = Toolbar::new(items.len(), ToolHost::Bar, Lay::Row);
    let _ = over.event(
        Event::Move(Rect::middle(list), NONE),
        (&text, &look),
        at,
        &items,
    );
    assert!(inks(&mut over).1, "the color of text under the pointer");
}

#[test]
fn a_tool_with_modes_opens_them_at_its_right_in_a_column_at_a_click_or_at_a_right_click_once_armed()
{
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let at = (0, 0);
    let free = bar_with_lists(false);
    let mut bar = Toolbar::new(free.len(), ToolHost::Bar, Lay::Column);
    let tool = item_center(&look, at, 1, None);
    let [down, up] = click(tool);
    assert_eq!(
        bar.event(down, (&text, &look), at, &free),
        ToolIntent::Opened(1),
        "no mode armed: a press opens its modes"
    );
    bar.event(up, (&text, &look), at, &free);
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

/// A column of two tools of modes and a third one greyed, none armed.
fn column_of_modes() -> [ToolItem<'static>; 3] {
    let modes = |icon, disabled| {
        ToolItem::Tool(Tool {
            modes: &MODES,
            disabled,
            ..Tool::new(icon)
        })
    };
    [
        modes(Icon::Shapes, false),
        modes(Icon::Bulb, false),
        modes(Icon::LayersSearch, true),
    ]
}

#[test]
fn the_pointer_coming_over_a_tool_with_modes_opens_them_at_once_with_no_bubble_and_a_greyed_one_opens_nothing()
 {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let items = column_of_modes();
    let mut bar = Toolbar::new(items.len(), ToolHost::Bar, Lay::Column);
    let at = (0, 0);
    let list = (Level::List, Rect::default());
    let greyed = item_center(&look, at, 2, None);
    assert_eq!(
        bar.event(Event::Move(greyed, NONE), (&text, &look), at, &items),
        ToolIntent::None,
        "a greyed tool opens nothing"
    );
    assert!(bar.surface(list, (&text, &look), &items).is_none());
    assert!(
        bar.tip((&text, &look), at, &items).is_some(),
        "the greyed tool keeps its bubble"
    );
    let first = item_center(&look, at, 0, None);
    assert_eq!(
        bar.event(Event::Move(first, NONE), (&text, &look), at, &items),
        ToolIntent::Opened(0),
        "the pointer over the tool opens its modes, with no click and no wait"
    );
    let Some(surface) = bar.surface(list, (&text, &look), &items) else {
        panic!("its modes open over the content");
    };
    assert!(surface.anchor.contains(first));
    assert_eq!(
        bar.tip((&text, &look), at, &items),
        None,
        "no bubble while its menu shows"
    );
}

#[test]
fn a_menu_the_pointer_opened_stays_on_the_way_to_it_and_closes_a_moment_after_the_pointer_left_all()
{
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let items = column_of_modes();
    let mut bar = Toolbar::new(items.len(), ToolHost::Bar, Lay::Column);
    let at = (0, 0);
    let list = (Level::List, Rect::default());
    let play = |bar: &mut Toolbar, event| bar.event(event, (&text, &look), at, &items);
    let tool = item_center(&look, at, 0, None);
    play(&mut bar, Event::Tick(1000));
    assert_eq!(
        play(&mut bar, Event::Move(tool, NONE)),
        ToolIntent::Opened(0)
    );
    let Some(surface) = bar.surface(list, (&text, &look), &items) else {
        panic!("its modes open");
    };
    let placed = surface.place(Rect::new(0, 0, 4000, 4000));
    let anchor = surface.anchor;
    assert!(placed.x > anchor.right(), "at the right of the column");
    let grace = look.menu_grace;
    // Where the window says the pointer is over the window of the surface: to the menu open.
    let on_surface = |bar: &mut Toolbar, point| {
        for menu in bar.menus_mut().filter(|menu| menu.is_open()) {
            menu.pointer_on_surface((Level::List, placed), Some(point), grace);
        }
    };
    // The pointer leaves the main window for the window of the menu: no list is lit there yet.
    play(&mut bar, Event::Tick(1010));
    play(&mut bar, pointer_gone(NONE));
    assert_eq!(bar.due(), Some(1010 + grace), "it waits to close");
    // Over the gap between the button and the menu, in the margin of the shadow of its window.
    let gap = ((anchor.right() + placed.x) as f32 / 2.0, tool.1);
    play(&mut bar, Event::Tick(1012));
    on_surface(&mut bar, gap);
    assert_eq!(bar.due(), None, "on its way to the menu it stays");
    let on_menu = ((placed.x + 10) as f32, (placed.y + 10) as f32);
    on_surface(&mut bar, on_menu);
    play(&mut bar, Event::Tick(5000));
    assert!(
        bar.surface(list, (&text, &look), &items).is_some(),
        "over it, it stays"
    );
    // The pointer in the margin of the shadow under the menu: off it.
    let under = (on_menu.0, (placed.bottom() + 4) as f32);
    on_surface(&mut bar, under);
    assert_eq!(bar.due(), Some(5000 + grace));
    assert_eq!(
        play(&mut bar, Event::Tick(5000 + grace - 1)),
        ToolIntent::None
    );
    assert!(
        bar.surface(list, (&text, &look), &items).is_some(),
        "not before the grace"
    );
    assert_eq!(
        play(&mut bar, Event::Tick(5000 + grace)),
        ToolIntent::Closed
    );
    assert!(
        bar.surface(list, (&text, &look), &items).is_none(),
        "then it closes"
    );
    assert_eq!(bar.due(), None, "and nothing waits any more");
}

#[test]
fn a_second_tool_the_pointer_comes_over_closes_the_menu_of_the_first_at_once() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let items = column_of_modes();
    let mut bar = Toolbar::new(items.len(), ToolHost::Bar, Lay::Column);
    let at = (0, 0);
    let list = (Level::List, Rect::default());
    let (first, second) = (
        item_center(&look, at, 0, None),
        item_center(&look, at, 1, None),
    );
    bar.event(Event::Move(first, NONE), (&text, &look), at, &items);
    assert_eq!(
        bar.event(Event::Move(second, NONE), (&text, &look), at, &items),
        ToolIntent::Opened(1)
    );
    let Some(surface) = bar.surface(list, (&text, &look), &items) else {
        panic!("the modes of the second tool open");
    };
    assert!(
        surface.anchor.contains(second),
        "the menu of the second, alone"
    );
    assert_eq!(bar.due(), None, "nothing of the first waits on screen");
}

#[test]
fn a_menu_the_pointer_opened_takes_no_key_until_a_click_asks_it_and_an_armed_tool_still_acts() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let at = (0, 0);
    let list = (Level::List, Rect::default());
    let free = bar_with_lists(false);
    let mut bar = Toolbar::new(free.len(), ToolHost::Bar, Lay::Column);
    let tool = item_center(&look, at, 1, None);
    bar.event(Event::Move(tool, NONE), (&text, &look), at, &free);
    assert!(!bar.asked(), "crossed by the pointer, not asked");
    assert_eq!(
        bar.event(Event::Key(Key::Escape, NONE), (&text, &look), at, &free),
        ToolIntent::None
    );
    assert!(
        bar.surface(list, (&text, &look), &free).is_some(),
        "the keys go to the editor, not to it"
    );
    let [down, up] = click(tool);
    bar.event(down, (&text, &look), at, &free);
    bar.event(up, (&text, &look), at, &free);
    assert!(bar.asked(), "a click on its tool asks it");
    assert!(
        bar.surface(list, (&text, &look), &free).is_some(),
        "and does not close it"
    );
    assert_eq!(
        bar.event(Event::Key(Key::Escape, NONE), (&text, &look), at, &free),
        ToolIntent::Closed
    );
    let armed = bar_with_lists(true);
    let mut bar = Toolbar::new(armed.len(), ToolHost::Bar, Lay::Column);
    assert_eq!(
        bar.event(Event::Move(tool, NONE), (&text, &look), at, &armed),
        ToolIntent::Opened(1)
    );
    bar.event(down, (&text, &look), at, &armed);
    assert_eq!(
        bar.event(up, (&text, &look), at, &armed),
        ToolIntent::Pressed(1),
        "a mode armed: the click acts"
    );
    assert!(bar.surface(list, (&text, &look), &armed).is_some());
}

#[test]
fn the_tool_under_the_pointer_is_named_for_its_tooltip_even_greyed() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
fn draw_small(canvas: &mut Canvas, text: &Text, look: &Look, state: &mut SmallState) {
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
    y += unit + look.gap;
    draw_task(
        canvas,
        (text, look),
        Rect::new(unit / 2, y, 12 * unit, unit),
        ("Import de sol.png", 0.37),
    );
    y += unit + look.gap;
    let [toolbar_shadow, lists_shadow] = &mut state.shadows;
    state.toolbar.draw(
        (&mut *canvas, toolbar_shadow),
        (text, look),
        (unit / 2, y),
        &TOOLS,
    );
    let lists = bar_with_lists(true);
    state.lists.draw(
        (&mut *canvas, lists_shadow),
        (text, look),
        (8 * unit, y),
        &lists,
    );
}

/// The state of the small components drawn.
struct SmallState {
    button: ButtonState,
    toolbar: Toolbar,
    lists: Toolbar,
    /// The shadows of the two bars, kept from one drawing to the next.
    shadows: [super::Shadow; 2],
}

impl SmallState {
    fn new() -> Self {
        Self {
            button: ButtonState::default(),
            toolbar: Toolbar::new(TOOLS.len(), ToolHost::Bar, Lay::Row),
            lists: Toolbar::new(3, ToolHost::Bar, Lay::Row),
            shadows: Default::default(),
        }
    }
}

#[test]
fn the_small_components_draw_again_without_allocating() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        text(2.0),
    );
    let mut canvas = canvas(1000, 900);
    let mut state = SmallState::new();
    draw_small(&mut canvas, &text, &look, &mut state);
    let counted = allocation_counter::measure(|| {
        for _ in 0..64 {
            draw_small(&mut canvas, &text, &look, &mut state);
        }
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn the_sheet_of_the_small_components() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        text(2.0),
    );
    let mut canvas = canvas(1000, 900);
    canvas.fill(
        0,
        0,
        1000,
        900,
        crate::canvas::rgb_word(crate::theme::PANEL),
    );
    let mut state = SmallState::new();
    draw_small(&mut canvas, &text, &look, &mut state);
    keep_sheet(&canvas, "T3DD_CONTROLS_SMALL_SHEET");
}

#[test]
fn a_button_with_a_menu_opens_it_and_chooses_a_line() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(
        10,
        10,
        MenuButton::width(&text, &look, "Affichage"),
        look.control,
    );
    let mut button = MenuButton::default();
    let [down, up] = click(Rect::middle(rect));
    assert_eq!(
        button.event_button(down, rect, &Entries(&ENTRIES)),
        Intent::Opened
    );
    button.event_button(up, rect, &Entries(&ENTRIES));
    button.event_button(Event::Key(Key::Down, NONE), rect, &Entries(&ENTRIES));
    let chosen = button.event_button(Event::Key(Key::Enter, NONE), rect, &Entries(&ENTRIES));
    assert_eq!(
        chosen,
        Intent::Chosen(1),
        "the first line that plays, under the title"
    );
    assert!(!button.is_open());
    // A press on the button while its menu is open closes it.
    let [press, release] = click(Rect::middle(rect));
    button.event_button(press, rect, &Entries(&ENTRIES));
    button.event_button(release, rect, &Entries(&ENTRIES));
    assert!(button.is_open());
    assert_eq!(
        button.event_button(press, rect, &Entries(&ENTRIES)),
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
        kind: (Icon::Bulb, [80, 200, 240, 255]),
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
fn the_cards_of_templates_lie_6_apart_and_show_their_kind_their_choice_and_the_pointer() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let lay = (TileLay::Cards(96), TILES.len());
    let rect = Rect::new(0, 0, 400, 200);
    let mut tiles = Tiles::default();
    tiles.chosen = Some(0);
    let second = Tiles::place(&text, &look, (rect, 0), TileLay::Cards(96), 1);
    assert_eq!((second.x, second.w, second.h), (96 + 6, 96, 96));
    tiles.event(
        Event::Move(Rect::middle(second), NONE),
        (&text, &look),
        (rect, 0),
        lay,
    );
    let mut canvas = canvas(400, 200);
    canvas.fill(0, 0, 400, 200, look.panel);
    tiles.draw(
        &mut canvas,
        (&text, &look),
        (rect, 0),
        (TileLay::Cards(96), &TILES),
        None,
    );
    assert_eq!(canvas.pixel(48, 0), Some(look.border), "its edge");
    assert_eq!(
        canvas.pixel(10, 10),
        Some(look.accent_soft),
        "the card chosen"
    );
    assert_eq!(
        canvas.pixel(second.x + 10, 10),
        Some(look.elevated),
        "under the pointer"
    );
    let third = Tiles::place(&text, &look, (rect, 0), TileLay::Cards(96), 2);
    assert_eq!(
        canvas.pixel(third.x + 10, 10),
        Some(look.surface),
        "at rest"
    );
    let glyph = (0..96).any(|x| (0..96).any(|y| canvas.pixel(x, y) == Some(TILES[0].kind.1)));
    assert!(glyph, "the glyph in the color of its kind");
}

#[test]
fn no_tile_stays_lit_once_the_pointer_or_the_window_is_gone() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let side = look.tile.1;
    let rect = Rect::new(0, 0, 3 * side + 2 * look.gap, 400);
    let lay = TileLay::Grid(side);
    let over = Rect::middle(Tiles::place(&text, &look, (rect, 0), lay, 1));
    for gone in [Event::FocusLost, crate::widgets::pointer_gone(NONE)] {
        let mut tiles = Tiles::default();
        let mut play = |event| tiles.event(event, (&text, &look), (rect, 0), (lay, TILES.len()));
        play(Event::Move(over, NONE));
        play(gone);
        assert_eq!(tiles, Tiles::default(), "{gone:?}");
    }
}

#[test]
fn a_grid_of_tiles_chooses_opens_and_moves_by_rows() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let side = look.tile.1;
    let rect = Rect::new(0, 0, 3 * side + 2 * look.gap, 400);
    let lay = TileLay::Grid(side);
    let mut tiles = Tiles::default();
    let play = |tiles: &mut Tiles, event| {
        tiles.event(event, (&text, &look), (rect, 0), (lay, TILES.len()))
    };
    let second = Rect::middle(Tiles::place(&text, &look, (rect, 0), lay, 1));
    assert_eq!(
        play(&mut tiles, Event::Down(second, NONE)),
        TileIntent::Choose(1, false)
    );
    assert_eq!(
        play(&mut tiles, Event::Down(second, NONE)),
        TileIntent::Choose(1, false),
        "a press a minute later opens nothing"
    );
    assert_eq!(
        play(&mut tiles, Event::Down(second, NONE.with_double(true))),
        TileIntent::Open(1)
    );
    assert_eq!(
        play(&mut tiles, Event::Key(Key::Down, NONE)),
        TileIntent::Choose(4, false)
    );
    assert_eq!(
        play(&mut tiles, Event::Key(Key::Right, NONE)),
        TileIntent::None,
        "the last stays"
    );
    assert_eq!(
        play(&mut tiles, Event::Key(Key::Enter, NONE)),
        TileIntent::Open(4)
    );
}

#[test]
fn the_keys_of_a_grid_pass_to_the_next_row_at_its_ends_and_jump_to_its_ends_and_by_pages() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let side = look.tile.1;
    // Three to a row: rows 0 1 2, 3 4 5, 6 7; a view two rows high, a page of six tiles.
    let lay = TileLay::Grid(side);
    let wide = Rect::new(0, 0, 3 * side + 2 * look.gap, 0);
    let pitch = Tiles::place(&text, &look, (wide, 0), lay, 3).y;
    let rect = Rect {
        h: 2 * pitch,
        ..wide
    };
    let mut tiles = Tiles::default();
    let mut key = |key| tiles.event(Event::Key(key, NONE), (&text, &look), (rect, 0), (lay, 8));
    assert_eq!(key(Key::End), TileIntent::Choose(7, false));
    assert_eq!(key(Key::Home), TileIntent::Choose(0, false));
    assert_eq!(
        key(Key::Up),
        TileIntent::None,
        "up on the first row does nothing"
    );
    assert_eq!(key(Key::Left), TileIntent::None, "nothing before the first");
    key(Key::Right);
    key(Key::Right);
    assert_eq!(
        key(Key::Right),
        TileIntent::Choose(3, false),
        "right at the end of a row: the start of the next"
    );
    assert_eq!(
        key(Key::Left),
        TileIntent::Choose(2, false),
        "left at the start of a row: the end of the one before"
    );
    assert_eq!(
        key(Key::PageDown),
        TileIntent::Choose(7, false),
        "past the end: the last"
    );
    assert_eq!(
        key(Key::PageUp),
        TileIntent::Choose(1, false),
        "two rows up"
    );
    assert_eq!(
        key(Key::PageUp),
        TileIntent::None,
        "on the first row it stays"
    );
}

#[test]
fn the_keys_of_tiles_start_from_the_first_stay_in_the_source_and_bring_the_choice_into_view() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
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
        TileIntent::None,
        "up on the first row does nothing"
    );
    play(&mut tiles, key(Key::Right), 5);
    play(&mut tiles, key(Key::Right), 5);
    assert_eq!(
        play(&mut tiles, key(Key::Down), 5),
        TileIntent::Choose(4, false),
        "down over a shorter last row takes its last tile"
    );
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
    let width = MenuButton::width(text, look, "Affichage");
    let button = Rect::new(unit / 2, unit / 2, width, unit);
    state
        .menu_button
        .draw(canvas, text, look, button, "Affichage");
    let grid = Rect::new(10 * unit, 2 * unit, 3 * look.tile.0 + 2 * look.gap, 400);
    state.grid.draw(
        canvas,
        (text, look),
        (grid, 0),
        (TileLay::Grid(look.tile.0), &TILES),
        Some((4, &mut state.rename)),
    );
}

/// The state of the second group drawn.
struct SecondState {
    menu_button: MenuButton,
    grid: Tiles,
    rename: TextField,
}

impl SecondState {
    fn new(text: &Text, look: &Look) -> Self {
        let mut grid = Tiles::default();
        grid.chosen = Some(0);
        let mut rename = TextField::new(FieldKind::Bare, "Matières", 64);
        let room = Rect::new(0, 0, 100, look.control);
        rename.start(room, look, text, 100.0);
        Self {
            menu_button: MenuButton::default(),
            grid,
            rename,
        }
    }
}

#[test]
fn the_second_group_draws_again_without_allocating() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        text(2.0),
    );
    let mut canvas = canvas(1400, 1000);
    let mut state = SecondState::new(&text, &look);
    draw_second(&mut canvas, &text, &look, &mut state);
    let counted =
        allocation_counter::measure(|| draw_second(&mut canvas, &text, &look, &mut state));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn the_sheet_of_the_second_group() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        text(2.0),
    );
    let mut canvas = canvas(1400, 1000);
    canvas.fill(
        0,
        0,
        1400,
        1000,
        crate::canvas::rgb_word(crate::theme::PANEL),
    );
    let mut state = SecondState::new(&text, &look);
    draw_second(&mut canvas, &text, &look, &mut state);
    keep_sheet(&canvas, "T3DD_CONTROLS_SECOND_SHEET");
}
