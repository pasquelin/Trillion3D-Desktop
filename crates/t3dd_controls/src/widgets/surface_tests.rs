//! What opens over the content, each control in its surface of its own: nothing drawn in the
//! window that opens it, the size it wants, its place by the one placing (past the edges of its
//! window), its events in its own pixels, what closes it, and nothing allocated at a second
//! opening.

use super::test_kit::{NONE, canvas, click, drag, text};
use super::window::Grip;
use super::{
    AssetField, AssetIntent, AssetSpec, BarIntent, BarLay, BarView, BarWords, BrowserBar,
    ChooserColumns, ColorField, ColorIntent, Cursor, Event, Intent, Key, Level, Look, MenuButton,
    MenuEntry, MenuItem, Rect, Select, StatusFlyout, StatusLine, WindowButton, WindowHead,
    WindowPart, draw_status_task, status_task_width,
};
use super::{Entries, ModelChoice, ModelIntent, Models, TileSpec};
use crate::canvas::Canvas;

/// The work area of the screen, in the pixels of the window that opens (the window is 400 by
/// 400).
const WORK: Rect = Rect::new(0, 0, 1000, 800);

const OPTIONS: [&str; 3] = ["Lumen", "Lumière", "Sans"];

/// Whether `canvas` holds `color` anywhere.
fn holds(canvas: &Canvas, color: crate::canvas::Pixel) -> bool {
    let (width, height) = (i64::from(canvas.width()), i64::from(canvas.height()));
    (0..height).any(|y| (0..width).any(|x| canvas.pixel(x, y) == Some(color)))
}

/// The middle of the line `index` of a list of lines of one height, in its own pixels.
fn line_middle(look: &Look, index: i64) -> (f32, f32) {
    let y = look.menu_padding + index * (look.control + look.menu_gap) + look.control / 2;
    (look.menu_padding as f32 + 20.0, y as f32)
}

#[test]
fn a_select_opens_its_list_in_a_surface_of_its_own_and_draws_nothing_in_its_window() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let field = Rect::new(20, 360, 160, look.control);
    let options = (&OPTIONS[..], 0);
    let mut closed = canvas(400, 400);
    Select::default().draw(&mut closed, &text, &look, field, OPTIONS[0]);
    let mut select = Select::default();
    let [down, up] = click(Rect::middle(field));
    assert_eq!(select.event_field(down, field, options), Intent::Opened);
    assert_eq!(select.event_field(up, field, options), Intent::None);
    let mut window = canvas(400, 400);
    select.draw(&mut window, &text, &look, field, OPTIONS[0]);
    assert!(
        window.bytes() == closed.bytes(),
        "nothing of the list in its window"
    );
    let Some(surface) = select.surface((&text, &look), options) else {
        panic!("open");
    };
    let lines = 3 * look.control + 2 * look.menu_gap + 2 * look.menu_padding;
    assert_eq!(surface.size.1, lines, "as tall as its lines");
    assert!(surface.size.0 >= field.w, "at least as wide as its field");
    let placed = surface.place(WORK);
    assert_eq!(
        (placed.x, placed.y),
        (field.x, field.bottom() + look.menu_gap)
    );
    assert!(placed.bottom() > 400, "past the edge of its window");
    let size = (placed.w, placed.h);
    let mut own = canvas(placed.w as u32, placed.h as u32);
    select.draw_surface(&mut own, (&text, &look), options, size);
    assert!(holds(&own, look.accent), "the choice lit, from (0, 0)");
    let [down, up] = click(line_middle(&look, 1));
    assert_eq!(
        select.event_surface(down, &look, options, size),
        Intent::None
    );
    assert_eq!(
        select.event_surface(up, &look, options, size),
        Intent::Chosen(1)
    );
    assert!(select.surface((&text, &look), options).is_none(), "closed");
}

#[test]
fn a_list_closes_at_escape_and_at_a_press_or_the_wheel_in_the_window_that_opened_it() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let field = Rect::new(20, 20, 160, look.control);
    let options = (&OPTIONS[..], 0);
    let mut select = Select::default();
    for closing in [
        Event::Key(Key::Escape, NONE),
        Event::Down(Rect::middle(field), NONE),
        Event::Down((300.0, 300.0), NONE),
        Event::Wheel((300.0, 300.0), 40.0),
        Event::FocusLost,
    ] {
        let enter = Event::Key(Key::Enter, NONE);
        assert_eq!(select.event_field(enter, field, options), Intent::Opened);
        assert_eq!(
            select.event_field(closing, field, options),
            Intent::Closed,
            "{closing:?}"
        );
        assert!(!select.is_open());
    }
    // The keys of its window go to the open list: down to the second line, Enter chooses it.
    select.event_field(Event::Key(Key::Enter, NONE), field, options);
    select.event_field(Event::Key(Key::Down, NONE), field, options);
    assert_eq!(
        select.event_field(Event::Key(Key::Enter, NONE), field, options),
        Intent::Chosen(1)
    );
}

#[test]
fn a_list_opens_at_the_press_a_press_on_its_button_closes_it_for_good_and_the_arrows_change_a_closed_one()
 {
    let field = Rect::new(10, 10, 200, 24);
    let [down, up] = click(Rect::middle(field));
    // A button with a menu: open at the press; a press on it open closes it, its release does
    // not open it again.
    let mut button = MenuButton::default();
    assert_eq!(
        button.event_button(down, field, &Entries(&ENTRIES)),
        Intent::Opened
    );
    assert_eq!(
        button.event_button(up, field, &Entries(&ENTRIES)),
        Intent::None
    );
    assert_eq!(
        button.event_button(down, field, &Entries(&ENTRIES)),
        Intent::Closed
    );
    assert_eq!(
        button.event_button(up, field, &Entries(&ENTRIES)),
        Intent::None
    );
    assert!(!button.is_open());
    // A press away closes it and is not swallowed: the host plays it on what is under it.
    button.event_button(down, field, &Entries(&ENTRIES));
    let away = Event::Down((500.0, 500.0), NONE);
    assert_eq!(
        button.event_button(away, field, &Entries(&ENTRIES)),
        Intent::Closed
    );
    // A select: the same; the wheel over it closed changes nothing; the arrows with the focus
    // change its value without opening it.
    let options = (&OPTIONS[..], 1);
    let mut select = Select::default();
    assert_eq!(select.event_field(down, field, options), Intent::Opened);
    select.event_field(up, field, options);
    assert_eq!(select.event_field(down, field, options), Intent::Closed);
    assert_eq!(select.event_field(up, field, options), Intent::None);
    let wheel = Event::Wheel(Rect::middle(field), 30.0);
    assert_eq!(select.event_field(wheel, field, options), Intent::None);
    let key = |key| Event::Key(key, NONE);
    assert_eq!(
        select.event_field(key(Key::Down), field, options),
        Intent::Chosen(2)
    );
    assert_eq!(
        select.event_field(key(Key::Up), field, options),
        Intent::Chosen(0)
    );
    let last = (&OPTIONS[..], OPTIONS.len() - 1);
    assert_eq!(
        select.event_field(key(Key::Down), field, last),
        Intent::None
    );
    assert!(!select.is_open());
}

#[test]
fn the_release_of_the_press_that_opens_a_list_never_chooses() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let field = Rect::new(10, 0, 200, look.control);
    let options = (&OPTIONS[..], 1);
    let mut select = Select::default();
    let [down, up] = click(Rect::middle(field));
    assert_eq!(select.event_field(down, field, options), Intent::Opened);
    assert_eq!(select.event_field(up, field, options), Intent::None);
    assert!(select.is_open());
    // A release over its first line, with no press nor move on the list before, chooses nothing.
    let Some(size) = select
        .surface((&text, &look), options)
        .map(|surface| surface.size)
    else {
        panic!("open");
    };
    let first = (20.0, (look.menu_padding + look.control / 2) as f32);
    assert_eq!(
        select.event_surface(Event::Up(first, NONE), &look, options, size),
        Intent::None
    );
    assert!(select.is_open());
}

#[test]
fn a_long_list_is_held_to_its_room_scrolls_by_the_wheel_and_follows_the_keys() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let names: Vec<String> = (0..40).map(|index| format!("Option {index}")).collect();
    let options: Vec<&str> = names.iter().map(String::as_str).collect();
    let field = Rect::new(20, 20, 160, look.control);
    let mut select = Select::default();
    select.event_field(Event::Key(Key::Enter, NONE), field, (&options, 0));
    let Some(surface) = select.surface((&text, &look), (&options, 0)) else {
        panic!("open");
    };
    assert_eq!(surface.size.1, look.menu_most, "no taller than the look");
    let work = Rect::new(0, 0, 1000, 240);
    let placed = surface.place(work);
    assert_eq!(placed.bottom(), work.bottom(), "held to the room below");
    let size = (placed.w, placed.h);
    // The wheel scrolls the list: the line at its top is no longer the first.
    let top = line_middle(&look, 0);
    let wheel = Event::Wheel(top, (look.control * 5) as f32);
    select.event_surface(wheel, &look, (&options, 0), size);
    let [down, up] = click(top);
    select.event_surface(down, &look, (&options, 0), size);
    let Intent::Chosen(chosen) = select.event_surface(up, &look, (&options, 0), size) else {
        panic!("a line chosen");
    };
    assert!(chosen >= 4, "scrolled: {chosen}");
    // Up from the first line lights the last, brought into view.
    select.event_field(Event::Key(Key::Enter, NONE), field, (&options, 0));
    select.event_field(Event::Key(Key::Up, NONE), field, (&options, 0));
    let mut own = canvas(placed.w as u32, placed.h as u32);
    select.draw_surface(&mut own, (&text, &look), (&options, 0), size);
    assert!(holds(&own, look.accent), "the line lit is in view");
    assert_eq!(
        select.event_field(Event::Key(Key::Enter, NONE), field, (&options, 0)),
        Intent::Chosen(39)
    );
}

/// A list without its bar brought to its end by the keys stays there under the pointer that moves
/// over it: a click takes the line under the pointer, not the one that was there before the keys.
#[test]
fn a_list_the_keys_scrolled_stays_where_it_is_under_the_pointer() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let names: Vec<String> = (0..40).map(|index| format!("Option {index}")).collect();
    let options: Vec<&str> = names.iter().map(String::as_str).collect();
    let field = Rect::new(20, 20, 160, look.control);
    let mut select = Select::default();
    select.event_field(Event::Key(Key::Enter, NONE), field, (&options, 0));
    select.event_field(Event::Key(Key::Up, NONE), field, (&options, 0));
    let Some(surface) = select.surface((&text, &look), (&options, 0)) else {
        panic!("open");
    };
    let size = (surface.size.0, surface.size.1);
    let top = line_middle(&look, 0);
    select.event_surface(Event::Move(top, NONE), &look, (&options, 0), size);
    let [down, up] = click(top);
    select.event_surface(down, &look, (&options, 0), size);
    let Intent::Chosen(chosen) = select.event_surface(up, &look, (&options, 0), size) else {
        panic!("a line chosen");
    };
    assert!(
        chosen > 20,
        "the line seen at the top, near the end: {chosen}"
    );
}

const INNER: [MenuEntry<'static>; 2] = [
    MenuEntry::Item(MenuItem::new("Petit")),
    MenuEntry::Item(MenuItem::new("Grand")),
];

const ENTRIES: [MenuEntry<'static>; 3] = [
    MenuEntry::Item(MenuItem::new("Nom")),
    MenuEntry::Submenu(MenuItem::new("Taille"), &INNER),
    MenuEntry::Item(MenuItem::new("Date")),
];

#[test]
fn the_mark_of_a_submenu_at_rest_is_small_and_grey_as_a_shortcut() {
    let (text, look) = (
        text(2.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
    );
    let button = Rect::new(20, 20, 80, look.control);
    let mut menu = MenuButton::default();
    for event in click(Rect::middle(button)) {
        menu.event_button(event, button, &Entries(&ENTRIES));
    }
    let Some(surface) = menu.surface(
        (Level::List, Rect::default()),
        (&text, &look),
        &Entries(&ENTRIES),
    ) else {
        panic!("the menu opens");
    };
    let size = (surface.place(WORK).w, surface.place(WORK).h);
    let mut drawn = canvas(
        u32::try_from(size.0).unwrap_or(1),
        u32::try_from(size.1).unwrap_or(1),
    );
    menu.draw_surface(
        (Level::List, &mut drawn),
        (&text, &look),
        &Entries(&ENTRIES),
        size,
    );
    // The line of the submenu, second; its mark in the column at its end.
    let top = look.menu_padding + look.control + look.menu_gap;
    let column = look.glyph_row + look.gap;
    let end = size.0 - look.scroll_room - look.field_padding;
    let mut inked = Vec::new();
    let mut brightest = 0;
    for y in top..top + look.control {
        for x in end - column..end {
            let pixel = drawn.pixel(x, y).unwrap_or_default();
            if pixel != look.surface {
                inked.push(y);
                brightest = brightest.max(pixel[0]).max(pixel[1]).max(pixel[2]);
            }
        }
    }
    let rows = inked.iter().max().zip(inked.iter().min());
    let Some((low, high)) = rows else {
        panic!("the mark is drawn");
    };
    assert!(
        brightest <= look.muted[0].max(look.muted[1]).max(look.muted[2]),
        "grey as a shortcut, never the white of the words: {brightest}"
    );
    assert!(
        low - high < look.glyph_row / 2,
        "the small type of a shortcut, not a glyph of a line: {} rows",
        low - high + 1
    );
}

#[test]
fn a_menu_opens_its_submenu_in_a_surface_at_the_right_of_its_line() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let button = Rect::new(20, 20, 80, look.control);
    let mut menu = MenuButton::default();
    for event in click(Rect::middle(button)) {
        menu.event_button(event, button, &Entries(&ENTRIES));
    }
    let no_list = Rect::default();
    let Some(surface) = menu.surface((Level::List, no_list), (&text, &look), &Entries(&ENTRIES))
    else {
        panic!("open");
    };
    let list = surface.place(WORK);
    let size = (list.w, list.h);
    let over = line_middle(&look, 1);
    let moved = Event::Move(over, NONE);
    menu.event_surface((Level::List, moved), &look, &Entries(&ENTRIES), size);
    // The pointer rests on the line the delay of the theme, by the clock of the caller.
    let tick = |menu: &mut MenuButton, now| {
        menu.event_surface(
            (Level::List, Event::Tick(now)),
            &look,
            &Entries(&ENTRIES),
            size,
        );
    };
    tick(&mut menu, look.submenu_delay - 1);
    assert!(
        menu.surface((Level::Sub, list), (&text, &look), &Entries(&ENTRIES))
            .is_none(),
        "not before its delay"
    );
    assert_eq!(menu.due(), Some(look.submenu_delay));
    tick(&mut menu, look.submenu_delay);
    assert_eq!(menu.due(), None, "nothing waits once it opened");
    let Some(sub) = menu.surface((Level::Sub, list), (&text, &look), &Entries(&ENTRIES)) else {
        panic!("the submenu opens");
    };
    let sub = sub.place(WORK);
    // As the web editor hangs it: two points past the right end of its line, over the margin of
    // the list, its top at the top of its line.
    assert_eq!(
        sub.x,
        list.right() - look.scroll_room + look.menu_gap,
        "past the end of its line"
    );
    assert_eq!(
        sub.y,
        list.y + look.menu_padding + look.control + look.menu_gap,
        "at the top of its line"
    );
    let sub_size = (sub.w, sub.h);
    let [down, up] = click(line_middle(&look, 1));
    menu.event_surface((Level::Sub, down), &look, &Entries(&ENTRIES), sub_size);
    assert_eq!(
        menu.event_surface((Level::Sub, up), &look, &Entries(&ENTRIES), sub_size),
        Intent::ChosenIn(1, 1)
    );
    assert!(!menu.is_open());
}

#[test]
fn a_sweep_over_a_list_opens_no_submenu_on_its_way_and_a_press_opens_one_at_once() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let button = Rect::new(20, 20, 80, look.control);
    let mut menu = MenuButton::default();
    for event in click(Rect::middle(button)) {
        menu.event_button(event, button, &Entries(&ENTRIES));
    }
    let no_list = Rect::default();
    let Some(surface) = menu.surface((Level::List, no_list), (&text, &look), &Entries(&ENTRIES))
    else {
        panic!("open");
    };
    let list = surface.place(WORK);
    let size = (list.w, list.h);
    let give = |menu: &mut MenuButton, event| {
        menu.event_surface((Level::List, event), &look, &Entries(&ENTRIES), size);
    };
    let delay = look.submenu_delay;
    let sub = |menu: &MenuButton| {
        menu.surface((Level::Sub, list), (&text, &look), &Entries(&ENTRIES))
            .is_some()
    };
    // Across the line of the submenu, onto a plain line before the delay: nothing opens.
    give(&mut menu, Event::Move(line_middle(&look, 1), NONE));
    give(&mut menu, Event::Tick(delay / 2));
    give(&mut menu, Event::Move(line_middle(&look, 2), NONE));
    give(&mut menu, Event::Tick(delay + delay / 4));
    assert!(!sub(&menu), "the sweep opened nothing");
    // A move within the line waited for keeps its instant.
    give(&mut menu, Event::Move(line_middle(&look, 1), NONE));
    give(&mut menu, Event::Tick(2 * delay));
    give(&mut menu, Event::Move(line_middle(&look, 1), NONE));
    give(&mut menu, Event::Tick(2 * delay + delay / 2));
    assert!(sub(&menu), "its delay counted from the line first reached");
    // Onto a plain line: the submenu open closes after the delay, not at once.
    let now = 4 * delay;
    give(&mut menu, Event::Tick(now));
    give(&mut menu, Event::Move(line_middle(&look, 0), NONE));
    assert!(sub(&menu), "still open");
    give(&mut menu, Event::Tick(now + delay));
    assert!(!sub(&menu), "closed after the delay");
    // A press on the line opens it at once.
    give(&mut menu, Event::Down(line_middle(&look, 1), NONE));
    assert!(sub(&menu), "at once");
    assert_eq!(menu.due(), None);
}

#[test]
fn tab_in_a_submenu_closes_the_menu() {
    let button = Rect::new(20, 20, 80, 24);
    let mut menu = MenuButton::default();
    for event in click(Rect::middle(button)) {
        menu.event_button(event, button, &Entries(&ENTRIES));
    }
    for key in [Key::Down, Key::Down, Key::Right] {
        menu.event_button(Event::Key(key, NONE), button, &Entries(&ENTRIES));
    }
    assert_eq!(
        menu.event_button(Event::Key(Key::Tab, NONE), button, &Entries(&ENTRIES)),
        Intent::Closed
    );
}

#[test]
fn a_list_opened_again_allocates_nothing() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let field = Rect::new(20, 20, 160, look.control);
    let options = (&OPTIONS[..], 0);
    let mut own = canvas(400, 400);
    let open_draw_close = |select: &mut Select, own: &mut Canvas| {
        select.event_field(Event::Key(Key::Enter, NONE), field, options);
        if let Some(surface) = select.surface((&text, &look), options) {
            let placed = surface.place(WORK);
            let size = (placed.w, placed.h);
            select.event_surface(
                Event::Move(line_middle(&look, 2), NONE),
                &look,
                options,
                size,
            );
            select.draw_surface(own, (&text, &look), options, size);
        }
        select.event_field(Event::Key(Key::Escape, NONE), field, options);
    };
    let mut select = Select::default();
    open_draw_close(&mut select, &mut own);
    let counted = allocation_counter::measure(|| open_draw_close(&mut select, &mut own));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn a_color_opens_its_picker_in_a_window_of_its_own_that_says_when_it_is_to_be_drawn_again() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let rect = Rect::new(20, 20, 200, look.control);
    let mut field = ColorField::new(crate::canvas::rgb(40, 80, 160), None);
    let swatch = Rect::new(rect.x, rect.y, look.swatch.0, rect.h);
    let [down, up] = click(Rect::middle(swatch));
    field.event_field(down, rect, &look, &text);
    assert_eq!(
        field.event_field(up, rect, &look, &text),
        ColorIntent::Opened
    );
    let mut window = canvas(400, 400);
    let ground = window.pixel(0, 399);
    field.draw(&mut window, &text, &look, rect);
    let below = (rect.bottom()..400).all(|y| (0..400).all(|x| window.pixel(x, y) == ground));
    assert!(below, "nothing of the picker in the window of the field");
    let words = ("Valider", "Annuler");
    let size = ColorField::window_size(&look);
    let content = (size, words);
    // Drawn at an origin of a larger canvas, it is the same as drawn at (0, 0) of its own.
    let mut own = canvas(size.0 as u32, size.1 as u32);
    field.draw_window(&mut own, (&text, &look), content);
    let head = 30;
    let mut under = canvas(size.0 as u32, (size.1 + head) as u32);
    field.draw_window_at(&mut under, (&text, &look), ((0, head), size, words));
    let same =
        (0..size.1).all(|y| (0..size.0).all(|x| own.pixel(x, y) == under.pixel(x, y + head)));
    assert!(same, "drawn at its origin");
    // A move over nothing it lights: nothing to draw again; over its button that keeps: drawn.
    let play =
        |field: &mut ColorField, event| field.event_window_seen(event, (&text, &look), content);
    let [back, keep] = ColorField::window_buttons((&text, &look), content);
    assert!(
        back.right() <= keep.x,
        "the button that puts back, then the one that keeps"
    );
    let rest = ((size.0 / 2) as f32, (size.1 - 2) as f32);
    play(&mut field, Event::Move(rest, NONE));
    assert_eq!(
        play(&mut field, Event::Move(rest, NONE)),
        (ColorIntent::None, false)
    );
    assert_eq!(
        play(&mut field, Event::Move(Rect::middle(keep), NONE)),
        (ColorIntent::None, true),
        "the button lit"
    );
    // A drag in its square to the top right: a full color, drawn as it goes.
    let inset = look.gap;
    let middle = ((size.0 / 2) as f32, (inset + 40) as f32);
    let corner = ((size.0 - inset - 1) as f32, inset as f32);
    let intents: Vec<(ColorIntent, bool)> = drag(middle, corner, NONE)
        .into_iter()
        .map(|event| play(&mut field, event))
        .collect();
    let [
        (ColorIntent::Changed(_), true),
        (ColorIntent::Changed(_), true),
        (ColorIntent::Changed(picked), true),
    ] = intents[..]
    else {
        panic!("{intents:?}");
    };
    let most = picked[0].max(picked[1]).max(picked[2]);
    let least = picked[0].min(picked[1]).min(picked[2]);
    assert!(most >= 240 && least <= 32, "a full color: {picked:?}");
    // Escape puts back the color it opened with, and closes it: drawn again.
    let before = crate::canvas::rgb(40, 80, 160);
    assert_eq!(
        play(&mut field, Event::Key(Key::Escape, NONE)),
        (ColorIntent::Cancelled(before), true)
    );
    assert!(!field.is_open());
}

#[test]
fn a_picker_opened_again_allocates_nothing() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let rect = Rect::new(20, 20, 200, look.control);
    let swatch = Rect::middle(Rect::new(rect.x, rect.y, look.swatch.0, rect.h));
    let mut own = canvas(400, 400);
    let mut field = ColorField::new(crate::canvas::rgb(40, 80, 160), None);
    let content = (ColorField::window_size(&look), ("Valider", "Annuler"));
    let mut open_draw_close = |field: &mut ColorField| {
        for event in click(swatch) {
            field.event_field(event, rect, &look, &text);
        }
        field.event_window_seen(Event::Move((10.0, 10.0), NONE), (&text, &look), content);
        field.draw_window(&mut own, (&text, &look), content);
        field.event_window(Event::Key(Key::Escape, NONE), (&text, &look), content);
    };
    open_draw_close(&mut field);
    let counted = allocation_counter::measure(|| open_draw_close(&mut field));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn a_bar_with_no_room_puts_no_tool_on_its_neighbour_and_draws_its_sizes_as_they_are_now() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let orders = ["Nom", "Date", "Taille"];
    let words = BarWords {
        search: "Chercher",
        views: ("Icônes", "Liste"),
        sizes: ("Plus petites", "Plus grandes"),
    };
    let (_, _, greatest) = look.tile;
    let view = BarView {
        display: true,
        grid: true,
        tile: 96,
        orders: &orders,
        order: 0,
        tools: &[],
    };
    let narrow = (Rect::new(40, 0, 0, look.control), BarLay::Header);
    assert_eq!(
        BrowserBar::part_rect((&text, &look), narrow, &view, super::BarPart::More),
        None,
        "nothing of « ⋯ » past the start of the bar"
    );
    // The side set to the greatest from elsewhere: « larger » is drawn unplayable at once.
    let wide = (Rect::new(0, 0, 900, look.control), BarLay::Header);
    let largest = BarView {
        tile: greatest,
        ..view
    };
    let drawn = |bar: &mut BrowserBar| {
        let mut canvas = canvas(900, look.control as u32);
        bar.draw(&mut canvas, (&text, &look), wide, (&largest, &words));
        canvas.bytes().to_vec()
    };
    let mut told = BrowserBar::new(64);
    told.event_bar(
        Event::Move((1.0, 1.0), NONE),
        (&text, &look),
        wide,
        (&largest, &words),
    );
    let mut fresh = BrowserBar::new(64);
    fresh.event_bar(
        Event::Move((1.0, 1.0), NONE),
        (&text, &look),
        wide,
        (&view, &words),
    );
    assert!(drawn(&mut fresh) == drawn(&mut told), "drawn as it is now");
}

#[test]
fn the_menus_of_a_bar_open_in_a_surface_of_their_own() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let (side, least) = (look.control, look.header_search.1);
    let lay = (Rect::new(0, 0, least + side, look.control), BarLay::Header);
    let more = ((least + side / 2) as f32, 10.0);
    let orders = ["Nom", "Date", "Taille"];
    let view = BarView {
        display: true,
        grid: false,
        tile: 96,
        orders: &orders,
        order: 0,
        tools: &[],
    };
    let words = BarWords {
        search: "Chercher",
        views: ("Icônes", "Liste"),
        sizes: ("Plus petites", "Plus grandes"),
    };
    let shown = (&view, &words);
    let mut bar = BrowserBar::new(64);
    for event in click(more) {
        bar.event_bar(event, (&text, &look), lay, shown);
    }
    let Some(surface) = bar.surface((&text, &look), lay, shown) else {
        panic!("« ⋯ » open");
    };
    let placed = surface.place(WORK);
    assert!(placed.y >= look.control, "under the bar: {placed:?}");
    let size = (placed.w, placed.h);
    // Icons and list first, as they stood on the bar, then the orders: the fourth line, « Date ».
    let [down, up] = click(line_middle(&look, 3));
    bar.event_surface(down, (&text, &look), lay, shown, size);
    assert_eq!(
        bar.event_surface(up, (&text, &look), lay, shown, size),
        BarIntent::Order(1)
    );
    assert!(bar.surface((&text, &look), lay, shown).is_none(), "closed");
    for event in click(more) {
        bar.event_bar(event, (&text, &look), lay, shown);
    }
    bar.event_bar(Event::Key(Key::Escape, NONE), (&text, &look), lay, shown);
    assert!(
        bar.surface((&text, &look), lay, shown).is_none(),
        "Escape closes it"
    );
    // Open, then the window widened from its edge: « ⋯ » is gone, its menu too, never frozen.
    for event in click(more) {
        bar.event_bar(event, (&text, &look), lay, shown);
    }
    let wide = (Rect::new(0, 0, 2000, look.control), BarLay::Header);
    assert!(bar.surface((&text, &look), wide, shown).is_none());
    bar.event_bar(Event::Move((5.0, 5.0), NONE), (&text, &look), wide, shown);
    assert!(
        bar.surface((&text, &look), lay, shown).is_none(),
        "closed once its button is gone"
    );
}

#[test]
fn the_head_of_a_window_says_what_lies_under_a_point() {
    let values = crate::settings::LookValues::default();
    // The system draws its buttons and resizes the window, or not: the host says which.
    for buttons in [false, true] {
        let system = crate::widgets::SystemLook {
            buttons,
            title_bar: values.title_bar,
        };
        let look = Look::chart(&values, &system, 1.0);
        let head = WindowHead::WINDOW;
        let size = (800, 600);
        let part = |point: (f32, f32)| head.part_at(&look, (size, true), point);
        assert_eq!(part((400.0, 300.0)), WindowPart::Content);
        let title = ((size.0 / 2) as f32, (head.height(&look) / 2) as f32);
        assert_eq!(part(title), WindowPart::Drag);
        let side = (2.0, 300.0);
        let close = ((size.0 - look.gap / 2 - look.control / 2) as f32, title.1);
        if buttons {
            assert_eq!(part(side), WindowPart::Content, "the system resizes it");
        } else {
            assert_eq!(part(side), WindowPart::Edge(Grip::West));
            assert_eq!(part(close), WindowPart::Button(WindowButton::Close));
        }
        let not_resized = head.part_at(&look, (size, false), side);
        assert_eq!(not_resized, WindowPart::Content);
        // The band that resizes is the look's.
        let wide = Look {
            window_grip: 3 * look.gap,
            ..look
        };
        let inside = ((2 * look.gap) as f32, 300.0);
        let at = head.part_at(&wide, (size, true), inside);
        if buttons {
            assert_eq!(at, WindowPart::Content, "the system resizes it");
        } else {
            assert_eq!(at, WindowPart::Edge(Grip::West));
            assert_eq!(part(inside), WindowPart::Content);
        }
    }
}

const FILE: AssetSpec<'static> = AssetSpec {
    kind: (crate::icons::Icon::File, [0, 160, 255, 255]),
    name: Some("ciel.hdr"),
    missing: false,
    empty: "Aucun",
    empty_glyph: None,
    missing_word: "(introuvable)",
    playable: [false, true, true],
};

const FILES: [&str; 4] = ["ciel.hdr", "sol.png", "sable.png", "eau.png"];

/// In a section too narrow for its three tools, a field of a file keeps the room of one: one « ⋯ »
/// in the frame of a field, which opens the three as the lines of a menu in a surface of its own
/// under it, as the web editor's folded tools; a line chosen plays its tool, a line that cannot
/// play is greyed and plays nothing.
#[test]
fn a_field_of_a_file_folds_its_tools_into_one_box_that_opens_them_in_a_menu() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let rect = Rect::new(20, 20, 260, look.control);
    let mut asset = AssetField::new();
    asset.set_tools(true, ["Prendre", "Montrer", "Ouvrir"]);
    let one = ChooserColumns::keeping(&look, rect, 1);
    assert_eq!(asset.field_in(&look, rect), one.control);
    let more = one.tool(&look, 0);
    assert_eq!(more.right(), rect.right(), "« ⋯ » ends the line");
    let mut drawn = canvas(400, 400);
    asset.draw(&mut drawn, &text, &look, rect, &FILE);
    let top = (more.x + more.w / 2, more.y);
    assert_eq!(drawn.pixel(top.0, top.1), Some(look.field_edge), "a box");
    let play = |asset: &mut AssetField, event| {
        asset.event_field(event, (&text, &look), (rect, &FILE), &FILES)
    };
    let [down, up] = click(Rect::middle(more));
    let opened = [play(&mut asset, down), play(&mut asset, up)];
    assert!(opened.contains(&AssetIntent::Opened), "{opened:?}");
    let Some(surface) = asset.surface((&text, &look), rect, &FILES) else {
        panic!("its menu open");
    };
    assert_eq!(surface.anchor, more, "under « ⋯ »");
    let size = (surface.size.0, surface.size.1);
    let line = |index: i64| {
        let y = look.menu_padding + index * (look.control + look.menu_gap) + look.control / 2;
        ((size.0 / 2) as f32, y as f32)
    };
    let choose = |asset: &mut AssetField, index: i64| {
        let [down, up] = click(line(index));
        [down, up].map(|event| asset.event_surface(event, (&text, &look), &FILES, size))
    };
    // Take cannot play (nothing chosen in the browser): greyed, it plays nothing.
    let taken = choose(&mut asset, 0);
    assert!(!taken.contains(&AssetIntent::Take), "{taken:?}");
    let shown = choose(&mut asset, 1);
    assert!(shown.contains(&AssetIntent::Show), "{shown:?}");
}

#[test]
fn a_field_of_a_file_opens_its_search_and_list_in_a_surface_of_its_own() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let rect = Rect::new(20, 20, 260, look.control);
    let mut closed = canvas(400, 400);
    AssetField::new().draw(&mut closed, &text, &look, rect, &FILE);
    let mut asset = AssetField::new();
    let play = |asset: &mut AssetField, event| {
        asset.event_field(event, (&text, &look), (rect, &FILE), &FILES)
    };
    let field = Rect::new(rect.x, rect.y, 100, rect.h);
    let [down, up] = click(Rect::middle(field));
    play(&mut asset, down);
    assert_eq!(play(&mut asset, up), AssetIntent::Opened);
    let mut window = canvas(400, 400);
    asset.draw(&mut window, &text, &look, rect, &FILE);
    assert!(
        window.bytes() == closed.bytes(),
        "nothing of it in its window"
    );
    let Some(surface) = asset.surface((&text, &look), rect, &FILES) else {
        panic!("open");
    };
    let head = look.control + look.menu_gap;
    let lines = 4 * look.control + 3 * look.menu_gap + 2 * look.menu_padding;
    assert_eq!(
        surface.size.1,
        head + lines,
        "its search and its four files"
    );
    let placed = surface.place(WORK);
    // Under the field itself, after the box of its glyph.
    assert_eq!(
        (placed.x, placed.y),
        (asset.field_in(&look, rect).x, rect.bottom() + look.menu_gap)
    );
    let size = (placed.w, placed.h);
    // What is typed in its window searches; a line in its own pixels is chosen.
    play(&mut asset, Event::Text("sa"));
    let Some(surface) = asset.surface((&text, &look), rect, &FILES) else {
        panic!("open");
    };
    assert_eq!(
        surface.size.1,
        head + look.control + 2 * look.menu_padding,
        "one found"
    );
    let mut own = canvas(placed.w as u32, placed.h as u32);
    asset.draw_surface(&mut own, (&text, &look), &FILES, size);
    // Its edge along its side; its corner rounded, clear.
    assert_eq!(own.pixel(0, placed.h / 2), Some(look.border));
    assert_eq!(own.pixel(0, 0).map(|pixel| pixel[3]), Some(0));
    let (x, y) = line_middle(&look, 0);
    let on_line = (x, y + head as f32);
    let [down, up] = click(on_line);
    asset.event_surface(down, (&text, &look), &FILES, size);
    assert_eq!(
        asset.event_surface(up, (&text, &look), &FILES, size),
        AssetIntent::Chosen(2)
    );
    // Opened again, a press in its window closes it.
    let [down, up] = click(Rect::middle(field));
    play(&mut asset, down);
    play(&mut asset, up);
    assert_eq!(
        play(&mut asset, Event::Down((390.0, 390.0), NONE)),
        AssetIntent::Closed
    );
    // A search typed then Escape: opened again, the list starts with no search.
    for event in click(Rect::middle(field)) {
        play(&mut asset, event);
    }
    play(&mut asset, Event::Text("sa"));
    play(&mut asset, Event::Key(Key::Escape, NONE));
    for event in click(Rect::middle(field)) {
        play(&mut asset, event);
    }
    let Some(surface) = asset.surface((&text, &look), rect, &FILES) else {
        panic!("open");
    };
    assert_eq!(surface.size.1, head + lines, "the four files, never « sa »");
}

#[test]
fn a_field_of_a_file_ends_its_list_with_a_line_that_asks_the_box_of_files_of_the_system() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let rect = Rect::new(20, 20, 260, look.control);
    let mut asset = AssetField::new();
    asset.set_browse(Some("Parcourir…"));
    let play = |asset: &mut AssetField, event| {
        asset.event_field(event, (&text, &look), (rect, &FILE), &FILES)
    };
    let field = Rect::new(rect.x, rect.y, 100, rect.h);
    for event in click(Rect::middle(field)) {
        play(&mut asset, event);
    }
    let head = look.control + look.menu_gap;
    let height = |count: i64| {
        head + count * look.control + (count - 1) * look.menu_gap + 2 * look.menu_padding
    };
    let Some(surface) = asset.surface((&text, &look), rect, &FILES) else {
        panic!("open");
    };
    assert_eq!(
        surface.size.1,
        height(5),
        "its four files and the line at their foot"
    );
    // The search keeps it: one file found, and the line.
    play(&mut asset, Event::Text("sa"));
    let Some(surface) = asset.surface((&text, &look), rect, &FILES) else {
        panic!("open");
    };
    assert_eq!(surface.size.1, height(2));
    // Reached by the keys as a line: Down twice, then Enter.
    play(&mut asset, Event::Key(Key::Down, NONE));
    play(&mut asset, Event::Key(Key::Down, NONE));
    assert_eq!(
        play(&mut asset, Event::Key(Key::Enter, NONE)),
        AssetIntent::Browse
    );
    // Pressed in its own pixels.
    for event in click(Rect::middle(field)) {
        play(&mut asset, event);
    }
    let Some(surface) = asset.surface((&text, &look), rect, &FILES) else {
        panic!("open");
    };
    let placed = surface.place(WORK);
    let size = (placed.w, placed.h);
    let (x, y) = line_middle(&look, 4);
    let [down, up] = click((x, y + head as f32));
    asset.event_surface(down, (&text, &look), &FILES, size);
    assert_eq!(
        asset.event_surface(up, (&text, &look), &FILES, size),
        AssetIntent::Browse
    );
}

#[test]
fn a_list_of_files_opened_again_allocates_nothing() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let rect = Rect::new(20, 20, 260, look.control);
    let field = Rect::middle(Rect::new(rect.x, rect.y, 100, rect.h));
    let mut own = canvas(400, 400);
    let mut asset = AssetField::new();
    let mut open_draw_close = |asset: &mut AssetField| {
        for event in click(field) {
            asset.event_field(event, (&text, &look), (rect, &FILE), &FILES);
        }
        if let Some(surface) = asset.surface((&text, &look), rect, &FILES) {
            let placed = surface.place(WORK);
            let size = (placed.w, placed.h);
            asset.event_surface(
                Event::Move((20.0, 60.0), NONE),
                (&text, &look),
                &FILES,
                size,
            );
            asset.draw_surface(&mut own, (&text, &look), &FILES, size);
        }
        asset.event_field(
            Event::Key(Key::Escape, NONE),
            (&text, &look),
            (rect, &FILE),
            &FILES,
        );
    };
    open_draw_close(&mut asset);
    let counted = allocation_counter::measure(|| open_draw_close(&mut asset));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// Three models to choose from, the last refused.
struct Three;

impl Models for Three {
    fn count(&self) -> usize {
        3
    }

    fn model(&self, index: usize) -> TileSpec<'_> {
        TileSpec {
            kind: (crate::icons::Icon::Sparkle, [180, 120, 240, 255]),
            title: ["Aube", "Brise", "Cime"][index % 3],
            sentence: "Nuage",
        }
    }

    fn refusal(&self, index: usize) -> Option<&str> {
        (index == 2).then_some("Hors de l'abonnement.")
    }
}

#[test]
fn the_list_of_models_shows_the_bar_of_text_over_its_search_the_hand_over_a_model_and_not_allowed_over_one_refused()
 {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let choice = ModelChoice::new(64);
    let pad = look.menu_padding;
    let size = (240, look.control + look.gap + 2 * pad + 3 * look.tile_row);
    let at = |y: i64| choice.surface_cursor(&look, &Three, (size, (120.0, y as f32)));
    let view_top = pad + look.control + look.gap;
    assert_eq!(at(pad + look.control / 2), Cursor::Text);
    assert_eq!(at(view_top + look.tile_row / 2), Cursor::Pointer);
    assert_eq!(
        at(view_top + 2 * look.tile_row + look.tile_row / 2),
        Cursor::NotAllowed,
        "the third model is refused"
    );
}

#[test]
fn the_list_of_models_opens_in_a_surface_of_its_own() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let rect = Rect::new(20, 20, 200, look.control);
    let mut choice = ModelChoice::new(64);
    let none = (0, 0);
    for event in click(Rect::middle(rect)) {
        choice.event_field(event, (&text, &look), (rect, &Three), none);
    }
    let Some(surface) = choice.surface(&look, rect, &Three) else {
        panic!("open");
    };
    let pad = look.menu_padding;
    assert_eq!(
        surface.size.1,
        look.control + look.gap + 2 * pad + 3 * look.tile_row,
        "its search and its three lines"
    );
    let placed = surface.place(WORK);
    assert_eq!(
        (placed.x, placed.y),
        (rect.x, rect.bottom() + look.menu_gap)
    );
    let size = (placed.w, placed.h);
    let mut own = canvas(placed.w as u32, placed.h as u32);
    choice.draw_surface(&mut own, (&text, &look), &Three, "Chercher", size);
    // Its edge along its top; its corner rounded, clear.
    assert_eq!(own.pixel(placed.w / 2, 0), Some(look.border));
    assert_eq!(own.pixel(0, 0).map(|pixel| pixel[3]), Some(0));
    // The second line, in its own pixels: chosen.
    let line = (
        (pad + 20) as f32,
        (pad + look.control + look.gap + look.tile_row + look.tile_row / 2) as f32,
    );
    choice.event_surface(Event::Move(line, NONE), (&text, &look), &Three, size);
    choice.event_surface(Event::Down(line, NONE), (&text, &look), &Three, size);
    assert_eq!(
        choice.event_surface(Event::Up(line, NONE), (&text, &look), &Three, size),
        ModelIntent::Chosen(1)
    );
    // Opened again: Down and Enter in its window choose the first; a press there closes it.
    choice.event_field(
        Event::Key(Key::Down, NONE),
        (&text, &look),
        (rect, &Three),
        none,
    );
    choice.event_field(
        Event::Key(Key::Down, NONE),
        (&text, &look),
        (rect, &Three),
        size,
    );
    assert_eq!(
        choice.event_field(
            Event::Key(Key::Enter, NONE),
            (&text, &look),
            (rect, &Three),
            size
        ),
        ModelIntent::Chosen(0)
    );
    choice.event_field(
        Event::Key(Key::Down, NONE),
        (&text, &look),
        (rect, &Three),
        none,
    );
    assert_eq!(
        choice.event_field(
            Event::Down((390.0, 390.0), NONE),
            (&text, &look),
            (rect, &Three),
            size
        ),
        ModelIntent::Closed
    );
}

#[test]
fn a_list_of_models_opened_again_allocates_nothing() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    let rect = Rect::new(20, 20, 200, look.control);
    let mut own = canvas(400, 400);
    let mut choice = ModelChoice::new(64);
    let mut open_draw_close = |choice: &mut ModelChoice| {
        let size = (240, 200);
        choice.event_field(
            Event::Key(Key::Down, NONE),
            (&text, &look),
            (rect, &Three),
            size,
        );
        if choice.surface(&look, rect, &Three).is_some() {
            choice.event_surface(
                Event::Move((30.0, 90.0), NONE),
                (&text, &look),
                &Three,
                size,
            );
            choice.draw_surface(&mut own, (&text, &look), &Three, "Chercher", size);
        }
        choice.event_field(
            Event::Key(Key::Escape, NONE),
            (&text, &look),
            (rect, &Three),
            size,
        );
    };
    open_draw_close(&mut choice);
    let counted = allocation_counter::measure(|| open_draw_close(&mut choice));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// The generations under way, as a flyout of the status bar lists them.
const GENERATIONS: [StatusLine<'static>; 2] = [("Rocher", Some(0.4)), ("Ciel du soir", None)];

#[test]
fn the_bar_of_a_flyout_scrolled_shows_a_moment_then_hides_on_the_clock_of_the_host() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let face = Rect::new(300, 380, 80, 20);
    let mut flyout = StatusFlyout::default();
    flyout.event_face(down_at(face), face);
    // Lower than its lines: they scroll.
    let size = (look.flyout_width, 2 * look.control);
    let lines = 20;
    let over = (30.0, (look.control / 2) as f32);
    for event in [Event::Tick(1000), Event::Wheel(over, 30.0)] {
        flyout.event_surface(event, &look, lines, size);
    }
    assert!(flyout.lingers(), "a moment after the scroll");
    let later = Event::Tick(1000 + look.scroll_linger);
    flyout.event_surface(later, &look, lines, size);
    assert!(!flyout.lingers(), "then hidden");
}

#[test]
fn a_face_of_the_status_bar_opens_its_flyout_above_it_in_a_surface_of_its_own() {
    let (text, look) = (
        text(1.0),
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
    );
    // The face of a task: its bar the width of the status bar, its words muted.
    let words = "1 génération";
    let width = status_task_width(&text, &look, words);
    let face = Rect::new(400 - width - 10, 380, width, 20);
    let mut window = canvas(400, 400);
    draw_status_task(&mut window, (&text, &look), face, (words, 0.4));
    let accent = (face.x..face.right())
        .filter(|x| (face.y..face.bottom()).any(|y| window.pixel(*x, y) == Some(look.accent)))
        .map(|_| 1)
        .sum::<i64>();
    assert!(accent > 0 && accent <= look.status_progress, "{accent}");
    let mut flyout = StatusFlyout::default();
    let before = window.bytes().to_vec();
    let [down, up] = click(Rect::middle(face));
    assert_eq!(flyout.event_face(down, face), Intent::Opened);
    assert_eq!(flyout.event_face(up, face), Intent::None);
    assert!(
        window.bytes() == before.as_slice(),
        "nothing drawn in the window"
    );
    let generations = || GENERATIONS.iter().copied();
    let Some(surface) = flyout.surface(&look, GENERATIONS.len()) else {
        panic!("open");
    };
    assert_eq!(surface.size.0, look.flyout_width);
    let placed = surface.place(WORK);
    assert!(placed.bottom() <= face.y, "over its face");
    let size = (placed.w, placed.h);
    let mut own = canvas(size.0 as u32, size.1 as u32);
    flyout.draw_surface(
        &mut own,
        (&text, &look),
        (&mut generations(), GENERATIONS.len()),
        size,
    );
    assert!(holds(&own, look.accent), "the bar of the task in it");
    // The words of a long task take the room its bar of the status bar leaves: written where a
    // bar half the line wide would lie, its rail raised so that it shows on the surface.
    let long: StatusLine<'_> = ("Texte vers image en cours de génération", Some(0.4));
    let mut lined = canvas(size.0 as u32, size.1 as u32);
    flyout.draw_surface(
        &mut lined,
        (&text, &look),
        (&mut std::iter::once(long), 1),
        size,
    );
    let (pad, inset) = (look.menu_padding, look.button_padding);
    let row = Rect::new(pad + inset, pad, size.0 - 2 * pad - 2 * inset, look.control);
    let figures = text.width(crate::text::Style::Figures, "100 %");
    let half_bar = row.right() - figures - look.gap - row.w / 2;
    let short_bar = row.right() - figures - look.gap - look.status_progress;
    // Above the band of a bar: only words ink there.
    let above_bar = row.y + (row.h - look.progress.0) / 2 - 1;
    let inked = (half_bar..short_bar - look.gap)
        .any(|x| (row.y..above_bar).any(|y| lined.pixel(x, y).is_some_and(|p| p != look.surface)));
    assert!(inked, "the words written past half the line");
    let rail_end = Some(look.elevated);
    let middle = row.y + row.h / 2;
    assert_eq!(
        lined.pixel(row.right() - figures - look.gap - 2, middle),
        rail_end
    );
    let [down, _] = click(line_middle(&look, 1));
    assert_eq!(
        flyout.event_surface(down, &look, GENERATIONS.len(), size),
        Intent::Chosen(1)
    );
    // A press on its face again closes it; Escape too.
    assert_eq!(flyout.event_face(down_at(face), face), Intent::Closed);
    assert!(flyout.surface(&look, GENERATIONS.len()).is_none());
    flyout.event_face(down_at(face), face);
    assert_eq!(
        flyout.event_surface(
            Event::Key(Key::Escape, NONE),
            &look,
            GENERATIONS.len(),
            size
        ),
        Intent::Closed
    );
    // Opened and drawn again: nothing allocated.
    let mut open_draw_close = |flyout: &mut StatusFlyout| {
        flyout.event_face(down_at(face), face);
        let count = GENERATIONS.len();
        flyout.event_surface(Event::Move((30.0, 20.0), NONE), &look, count, size);
        flyout.draw_surface(
            &mut own,
            (&text, &look),
            (&mut generations(), GENERATIONS.len()),
            size,
        );
        draw_status_task(&mut window, (&text, &look), face, (words, 0.4));
        flyout.close();
    };
    open_draw_close(&mut flyout);
    let counted = allocation_counter::measure(|| open_draw_close(&mut flyout));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// A press at the middle of `rect`.
fn down_at(rect: Rect) -> Event<'static> {
    let [down, _] = click(Rect::middle(rect));
    down
}

#[test]
fn a_menu_that_follows_the_pointer_opens_over_its_button_and_closes_a_moment_after_it_left() {
    // The chooser of the project, as every button whose menu the pointer opens.
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = Rect::new(20, 20, 120, look.control);
    let grace = look.menu_grace;
    let mut menu = MenuButton::default();
    let hover =
        |menu: &mut MenuButton, event| menu.event_hover(event, rect, &Entries(&ENTRIES), grace);
    let _ = menu.tick(1000);
    assert_eq!(
        hover(&mut menu, Event::Move(Rect::middle(rect), NONE)),
        Intent::Opened,
        "open with no click and no wait"
    );
    assert!(!menu.asked(), "crossed by the pointer, not asked");
    assert_eq!(
        hover(&mut menu, Event::Key(Key::Escape, NONE)),
        Intent::None
    );
    assert!(menu.is_open(), "the keys go to the editor, not to it");
    // The pointer leaves the window for the window of the menu.
    let _ = menu.tick(1010);
    hover(&mut menu, super::pointer_gone(NONE));
    assert_eq!(menu.due(), Some(1010 + grace), "it waits to close");
    assert_eq!(menu.tick(1010 + grace - 1), Intent::None);
    assert_eq!(menu.tick(1010 + grace), Intent::Closed, "then it closes");
    // Back over it: open again; a click asks it, which it keeps.
    hover(&mut menu, Event::Move(Rect::middle(rect), NONE));
    for event in click(Rect::middle(rect)) {
        hover(&mut menu, event);
    }
    assert!(
        menu.is_open() && menu.asked(),
        "a click asks it and does not close it"
    );
    assert_eq!(
        hover(&mut menu, Event::Key(Key::Escape, NONE)),
        Intent::Closed,
        "asked, it takes the keys"
    );
    // Crossed by the pointer, a press away closes it and plays where it falls.
    hover(&mut menu, Event::Move(Rect::middle(rect), NONE));
    assert_eq!(
        hover(&mut menu, Event::Down((400.0, 400.0), NONE)),
        Intent::None
    );
    assert!(!menu.is_open());
    // Greyed: nothing opens.
    menu.button_mut().disabled = true;
    hover(&mut menu, Event::Move((0.0, 0.0), NONE));
    assert_eq!(
        hover(&mut menu, Event::Move(Rect::middle(rect), NONE)),
        Intent::None
    );
    assert!(!menu.is_open());
}

#[test]
fn of_two_menus_open_the_one_opened_last_stays_and_one_the_keys_walk_keeps_the_screen() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let (first, second) = (
        Rect::new(20, 20, 80, look.control),
        Rect::new(200, 20, 80, look.control),
    );
    let grace = look.menu_grace;
    let keep_one = |menus: &mut [MenuButton; 2]| {
        let mut one = super::OneMenu::default();
        menus.iter().for_each(|menu| one.see(menu));
        menus.iter_mut().for_each(|menu| one.keep(menu));
    };
    let mut menus = [MenuButton::default(); 2];
    let _ = menus[0].tick(1000);
    menus[0].event_hover(
        Event::Move(Rect::middle(first), NONE),
        first,
        &Entries(&ENTRIES),
        grace,
    );
    // The pointer goes on to the second button: the first waits out its grace, the second opens.
    for menu in &mut menus {
        let _ = menu.tick(1020);
    }
    menus[0].event_hover(
        Event::Move(Rect::middle(second), NONE),
        first,
        &Entries(&ENTRIES),
        grace,
    );
    menus[1].event_hover(
        Event::Move(Rect::middle(second), NONE),
        second,
        &Entries(&ENTRIES),
        grace,
    );
    assert!(menus[0].is_open() && menus[1].is_open());
    keep_one(&mut menus);
    assert!(!menus[0].is_open(), "the first closes at once");
    assert!(menus[1].is_open(), "the one opened last stays");
    // The second walked by the keys: a menu the pointer opens elsewhere does not take its place.
    for event in [
        Event::Down(Rect::middle(second), NONE),
        Event::Key(Key::Down, NONE),
    ] {
        menus[1].event_hover(event, second, &Entries(&ENTRIES), grace);
    }
    let _ = menus[0].tick(1040);
    menus[0].event_hover(
        Event::Move(Rect::middle(first), NONE),
        first,
        &Entries(&ENTRIES),
        grace,
    );
    keep_one(&mut menus);
    assert!(
        !menus[0].is_open() && menus[1].is_open(),
        "the keys keep theirs"
    );
}
