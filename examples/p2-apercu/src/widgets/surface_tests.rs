//! What opens over the content, each control in its surface of its own: nothing drawn in the
//! window that opens it, the size it wants, its place by the one placing (past the edges of its
//! window), its events in its own pixels, what closes it, and nothing allocated at a second
//! opening.

use super::test_kit::{NONE, canvas, center, click, drag, drawn_tooltip, text};
use super::{
    AssetField, AssetIntent, AssetSpec, BarIntent, BarLay, BarView, BarWords, BrowserBar,
    ColorField, ColorIntent, Combo, ComboIntent, Dialog, DialogIntent, DialogKind, DialogWords,
    Event, FieldKind, Form, FormField, FormIntent, FormKind, FormValue, Grip, Intent, Key, Level,
    Look, MenuButton, MenuEntry, MenuItem, Placement, PropertyLine, Rect, SYSTEM_BUTTONS,
    SYSTEM_TIPS, Select, StatusFlyout, StatusLine, SurfaceKeys, Tip, Tooltip, WindowButton,
    WindowHead, WindowPart, draw_status_task, status_task_width,
};
use super::{ModelChoice, ModelIntent, Models, TileSpec};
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
    let (text, look) = (text(1.0), Look::chart(1.0));
    let field = Rect::new(20, 360, 160, look.control);
    let options = (&OPTIONS[..], 0);
    let mut closed = canvas(400, 400);
    Select::default().draw(&mut closed, &text, &look, field, OPTIONS[0]);
    let mut select = Select::default();
    let [down, up] = click(center(field));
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
    let look = Look::chart(1.0);
    let field = Rect::new(20, 20, 160, look.control);
    let options = (&OPTIONS[..], 0);
    let mut select = Select::default();
    for closing in [
        Event::Key(Key::Escape, NONE),
        Event::Down(center(field), NONE),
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
    let [down, up] = click(center(field));
    // A button with a menu: open at the press; a press on it open closes it, its release does
    // not open it again.
    let mut button = MenuButton::default();
    assert_eq!(button.event_button(down, field, &ENTRIES), Intent::Opened);
    assert_eq!(button.event_button(up, field, &ENTRIES), Intent::None);
    assert_eq!(button.event_button(down, field, &ENTRIES), Intent::Closed);
    assert_eq!(button.event_button(up, field, &ENTRIES), Intent::None);
    assert!(!button.is_open());
    // A press away closes it and is not swallowed: the host plays it on what is under it.
    button.event_button(down, field, &ENTRIES);
    let away = Event::Down((500.0, 500.0), NONE);
    assert_eq!(button.event_button(away, field, &ENTRIES), Intent::Closed);
    // A select: the same; the wheel over it closed changes nothing; the arrows with the focus
    // change its value without opening it.
    let options = (&OPTIONS[..], 1);
    let mut select = Select::default();
    assert_eq!(select.event_field(down, field, options), Intent::Opened);
    select.event_field(up, field, options);
    assert_eq!(select.event_field(down, field, options), Intent::Closed);
    assert_eq!(select.event_field(up, field, options), Intent::None);
    let wheel = Event::Wheel(center(field), 30.0);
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
    let (text, look) = (text(1.0), Look::chart(1.0));
    let field = Rect::new(10, 0, 200, look.control);
    let options = (&OPTIONS[..], 1);
    let mut select = Select::default();
    let [down, up] = click(center(field));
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
    let (text, look) = (text(1.0), Look::chart(1.0));
    let names: Vec<String> = (0..40).map(|index| format!("Option {index}")).collect();
    let options: Vec<&str> = names.iter().map(String::as_str).collect();
    let field = Rect::new(20, 20, 160, look.control);
    let mut select = Select::default();
    select.event_field(Event::Key(Key::Enter, NONE), field, (&options, 0));
    let Some(surface) = select.surface((&text, &look), (&options, 0)) else {
        panic!("open");
    };
    assert_eq!(
        surface.size.1, look.flyout_height,
        "no taller than the look"
    );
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
fn a_menu_opens_its_submenu_in_a_surface_at_the_right_of_its_line() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let button = Rect::new(20, 20, 80, look.control);
    let mut menu = MenuButton::default();
    for event in click(center(button)) {
        menu.event_button(event, button, &ENTRIES);
    }
    let no_list = Rect::default();
    let Some(surface) = menu.surface((Level::List, no_list), (&text, &look), &ENTRIES) else {
        panic!("open");
    };
    let list = surface.place(WORK);
    let size = (list.w, list.h);
    let over = line_middle(&look, 1);
    let moved = Event::Move(over, NONE);
    menu.event_surface((Level::List, moved), &look, &ENTRIES, size);
    let Some(sub) = menu.surface((Level::Sub, list), (&text, &look), &ENTRIES) else {
        panic!("the submenu opens");
    };
    let sub = sub.place(WORK);
    assert_eq!(sub.x, list.right(), "at the right of its list");
    assert_eq!(sub.y, list.y + look.control + look.menu_gap, "at its line");
    let sub_size = (sub.w, sub.h);
    let [down, up] = click(line_middle(&look, 1));
    menu.event_surface((Level::Sub, down), &look, &ENTRIES, sub_size);
    assert_eq!(
        menu.event_surface((Level::Sub, up), &look, &ENTRIES, sub_size),
        Intent::ChosenIn(1, 1)
    );
    assert!(!menu.is_open());
}

#[test]
fn tab_in_a_submenu_closes_the_menu() {
    let button = Rect::new(20, 20, 80, 24);
    let mut menu = MenuButton::default();
    for event in click(center(button)) {
        menu.event_button(event, button, &ENTRIES);
    }
    for key in [Key::Down, Key::Down, Key::Right] {
        menu.event_button(Event::Key(key, NONE), button, &ENTRIES);
    }
    assert_eq!(
        menu.event_button(Event::Key(Key::Tab, NONE), button, &ENTRIES),
        Intent::Closed
    );
}

#[test]
fn a_list_opened_again_allocates_nothing() {
    let (text, look) = (text(1.0), Look::chart(1.0));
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

const TIP: Tip<'static> = Tip {
    name: "Déplacer",
    shortcut: "W",
    explains: "Déplace ce qui est choisi le long de ses axes.",
};

#[test]
fn where_the_system_shows_the_bubbles_of_help_ours_opens_nothing_nor_wakes_the_host() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let mut tip = Tooltip::default();
    tip.hover(Some(7), 1000);
    tip.event(Event::Tick(1000 + look.tooltip_delay), &look);
    let at = (Rect::new(300, 380, 24, 20), Placement::Bottom);
    let opened = tip.surface((&text, &look), at, &TIP).is_some();
    assert_eq!(opened, !SYSTEM_TIPS, "ours only where the system has none");
    let mut systems = drawn_tooltip();
    systems.drawn = false;
    systems.hover(Some(7), 1000);
    assert_eq!(systems.due(&look), None, "no wake for a bubble never shown");
    systems.event(Event::Tick(1000 + look.tooltip_delay), &look);
    assert_eq!(systems.shown(), None);
    assert!(systems.surface((&text, &look), at, &TIP).is_none());
}

#[test]
fn a_tooltip_opens_in_a_surface_the_pointer_goes_through_past_the_edge_of_its_window() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let control = Rect::new(300, 380, 24, 20);
    let mut tip = drawn_tooltip();
    tip.hover(Some(7), 1000);
    let at = (control, Placement::Bottom);
    assert!(tip.surface((&text, &look), at, &TIP).is_none(), "not yet");
    tip.event(Event::Tick(1000 + look.tooltip_delay), &look);
    let Some(surface) = tip.surface((&text, &look), at, &TIP) else {
        panic!("shown after its delay");
    };
    assert_eq!(surface.keys, SurfaceKeys::Leaves);
    assert!(surface.pointer_through);
    let placed = surface.place(WORK);
    assert_eq!(placed.y, control.bottom() + look.tooltip_offset);
    assert_eq!(
        placed.x,
        control.x + (control.w - placed.w) / 2,
        "in the middle"
    );
    assert!(placed.bottom() > 400, "past the edge of its window");
    let mut own = canvas(placed.w as u32, placed.h as u32);
    tip.draw_surface(&mut own, (&text, &look), &TIP, (placed.w, placed.h));
    assert_eq!(own.pixel(0, 0), Some(look.border), "its frame from (0, 0)");
    let inside = (look.tooltip_padding.1..placed.h - look.tooltip_padding.1)
        .any(|y| (look.tooltip_padding.0..placed.w).any(|x| own.pixel(x, y) != Some(look.surface)));
    assert!(inside, "its words drawn");
}

#[test]
fn a_tooltip_closed_stays_closed_over_the_same_control_and_says_when_it_opens() {
    let look = Look::chart(1.0);
    let delay = look.tooltip_delay;
    let mut tip = drawn_tooltip();
    tip.hover(Some(7), 1000);
    assert_eq!(tip.due(&look), Some(1000 + delay));
    tip.event(Event::Tick(1000 + delay), &look);
    assert_eq!(tip.shown(), Some(7));
    assert_eq!(tip.due(&look), None, "open");
    for closing in [
        Event::Key(Key::Escape, NONE),
        Event::Wheel((0.0, 0.0), 10.0),
        Event::Down((0.0, 0.0), NONE),
        Event::FocusLost,
    ] {
        tip.hover(Some(8), 10_000);
        tip.event(Event::Tick(10_000 + delay), &look);
        assert_eq!(tip.shown(), Some(8));
        tip.event(closing, &look);
        tip.hover(Some(8), 20_000);
        tip.event(Event::Tick(20_000 + 10 * delay), &look);
        assert_eq!(tip.shown(), None, "{closing:?} keeps it closed");
        assert_eq!(tip.due(&look), None);
        tip.hover(None, 30_000);
    }
    tip.hover(Some(9), 40_000);
    tip.event(Event::Tick(40_000 + delay), &look);
    assert_eq!(tip.shown(), Some(9), "another control opens it again");
}

#[test]
fn a_color_opens_its_picker_in_a_window_of_its_own_that_says_when_it_is_to_be_drawn_again() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let rect = Rect::new(20, 20, 200, look.control);
    let mut field = ColorField::new(crate::canvas::rgb(40, 80, 160), None);
    let swatch = Rect::new(rect.x, rect.y, look.swatch.0, rect.h);
    let [down, up] = click(center(swatch));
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
        play(&mut field, Event::Move(center(keep), NONE)),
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
    let (text, look) = (text(1.0), Look::chart(1.0));
    let rect = Rect::new(20, 20, 200, look.control);
    let swatch = center(Rect::new(rect.x, rect.y, look.swatch.0, rect.h));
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

const NAMES: [&str; 4] = ["Bois clair", "Bois sombre", "Pierre", "Bois flotté"];

#[test]
fn a_field_that_proposes_opens_its_list_in_a_surface_and_keeps_the_text_typed() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let rect = Rect::new(20, 20, 200, look.control);
    let mut combo = Combo::new(FieldKind::Text, "", 64);
    let typing = |combo: &mut Combo, event| combo.event_field(event, (&text, &look), rect, &NAMES);
    for event in click(center(rect)) {
        typing(&mut combo, event);
    }
    assert_eq!(typing(&mut combo, Event::Text("bois")), ComboIntent::Edited);
    let Some(surface) = combo.surface((&text, &look), &NAMES) else {
        panic!("open as it is typed");
    };
    let lines = 3 * look.control + 2 * look.menu_gap + 2 * look.menu_padding;
    assert_eq!(surface.size.1, lines, "the three lines found");
    assert_eq!(
        surface.keys,
        SurfaceKeys::Shares,
        "the text stays in the field"
    );
    // The wheel of its window closes it.
    assert_eq!(
        typing(&mut combo, Event::Wheel(center(rect), 10.0)),
        ComboIntent::None
    );
    assert!(combo.surface((&text, &look), &NAMES).is_none());
    // A line lit, then a letter more: no line lit any more, Enter keeps what is typed.
    typing(&mut combo, Event::Text(" "));
    typing(&mut combo, Event::Key(Key::Down, NONE));
    typing(&mut combo, Event::Text("s"));
    assert_eq!(
        typing(&mut combo, Event::Key(Key::Enter, NONE)),
        ComboIntent::Submitted
    );
    // A line chosen in its own pixels fills the field.
    for event in click(center(rect)) {
        typing(&mut combo, event);
    }
    typing(
        &mut combo,
        Event::Key(Key::Letter('a'), super::test_kit::COMMAND),
    );
    typing(&mut combo, Event::Text("flo"));
    let Some(surface) = combo.surface((&text, &look), &NAMES) else {
        panic!("open");
    };
    let placed = surface.place(WORK);
    let size = (placed.w, placed.h);
    let [down, up] = click(line_middle(&look, 0));
    combo.event_surface(down, (&text, &look), (rect, &NAMES), size);
    assert_eq!(
        combo.event_surface(up, (&text, &look), (rect, &NAMES), size),
        ComboIntent::Chosen(3)
    );
    assert_eq!(combo.text(), "Bois flotté");
}

#[test]
fn a_field_that_proposes_copies_and_cuts_and_a_drag_from_it_never_chooses() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let command = super::test_kit::COMMAND;
    let rect = Rect::new(20, 20, 200, look.control);
    let mut combo = Combo::new(FieldKind::Text, "", 64);
    let typing = |combo: &mut Combo, event| combo.event_field(event, (&text, &look), rect, &NAMES);
    for event in click(center(rect)) {
        typing(&mut combo, event);
    }
    typing(&mut combo, Event::Text("pierre"));
    typing(&mut combo, Event::Key(Key::Letter('a'), command));
    assert_eq!(
        typing(&mut combo, Event::Key(Key::Letter('c'), command)),
        ComboIntent::Copy
    );
    assert_eq!(combo.clip(), "pierre");
    assert_eq!(
        typing(&mut combo, Event::Key(Key::Letter('x'), command)),
        ComboIntent::Cut
    );
    assert_eq!((combo.clip(), combo.text()), ("pierre", ""));
    assert!(combo.is_open(), "the list follows the text cut");
    // A press in the field dragged down over where its list hangs, then released: the field
    // selects, no line is chosen.
    let below = (center(rect).0, (rect.bottom() + 2 * look.control) as f32);
    for event in drag(center(rect), below, NONE) {
        assert!(!matches!(typing(&mut combo, event), ComboIntent::Chosen(_)));
    }
}

#[test]
fn a_bar_with_no_room_puts_no_tool_on_its_neighbour_and_draws_its_sizes_as_they_are_now() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let orders = ["Nom", "Date", "Taille"];
    let words = BarWords {
        search: "Chercher",
        views: ("Icônes", "Liste"),
        sizes: ("Plus petites", "Plus grandes"),
    };
    let (_, _, greatest) = look.tile;
    let view = BarView {
        grid: true,
        tile: 96,
        orders: &orders,
        order: 0,
    };
    let narrow = (Rect::new(40, 0, 0, look.control), BarLay::Inline);
    assert_eq!(
        BrowserBar::part_rect((&text, &look), narrow, &view, super::BarPart::More),
        None,
        "nothing of « ⋯ » past the start of the bar"
    );
    // The side set to the greatest from elsewhere: « larger » is drawn unplayable at once.
    let wide = (Rect::new(0, 0, 900, look.control), BarLay::Inline);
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
    let (text, look) = (text(1.0), Look::chart(1.0));
    let (side, least) = (look.control, look.header_search.1);
    let lay = (Rect::new(0, 0, least + side, look.control), BarLay::Inline);
    let more = ((least + side / 2) as f32, 10.0);
    let orders = ["Nom", "Date", "Taille"];
    let view = BarView {
        grid: false,
        tile: 96,
        orders: &orders,
        order: 0,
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
    let [down, up] = click(line_middle(&look, 1));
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
    let wide = (Rect::new(0, 0, 2000, look.control), BarLay::Inline);
    assert!(bar.surface((&text, &look), wide, shown).is_none());
    bar.event_bar(Event::Move((5.0, 5.0), NONE), (&text, &look), wide, shown);
    assert!(
        bar.surface((&text, &look), lay, shown).is_none(),
        "closed once its button is gone"
    );
}

const QUESTION: DialogWords<'static> = DialogWords {
    title: "Fermer sans appliquer ?",
    message: "Trois réglages changés seront perdus.",
    confirm: "Fermer",
    cancel: "Annuler",
};

#[test]
fn a_dialog_is_the_content_of_its_window_and_enter_never_approves_a_loss() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let loses = DialogKind::Confirm { danger: true };
    let size = Dialog::size(loses, (&text, &look), &QUESTION);
    assert_eq!(size.0, look.dialog_width);
    let mut dialog = Dialog::in_window(loses, (&text, &look), (&QUESTION, 64));
    let play =
        |dialog: &mut Dialog, event| dialog.event_window(event, (&text, &look), &QUESTION, size);
    assert_eq!(
        play(&mut dialog, Event::Key(Key::Enter, NONE)),
        DialogIntent::Cancelled,
        "Enter keeps the work"
    );
    assert_eq!(
        play(&mut dialog, Event::Key(Key::Escape, NONE)),
        DialogIntent::Cancelled
    );
    let mut safe = Dialog::in_window(
        DialogKind::Confirm { danger: false },
        (&text, &look),
        (&QUESTION, 64),
    );
    assert_eq!(
        safe.event_window(
            Event::Key(Key::Enter, NONE),
            (&text, &look),
            &QUESTION,
            size
        ),
        DialogIntent::Confirmed
    );
    // Drawn from (0, 0) of its own canvas, no veil: its ground is the chassis to its edges.
    let mut own = canvas(size.0 as u32, size.1 as u32);
    dialog.draw_window(&mut own, (&text, &look), &QUESTION, size);
    assert_eq!(own.pixel(0, size.1 - 1), Some(look.chassis));
    assert_eq!(own.pixel(size.0 - 1, 0), Some(look.chassis));
    // The button that loses work is in danger; pressing it is the only way to confirm.
    let x = size.0 - look.dialog_padding - 4;
    let Some(y) = (0..size.1)
        .rev()
        .find(|y| own.pixel(x, *y) == Some(look.danger))
    else {
        panic!("the button that loses work is in danger");
    };
    let [down, up] = click((x as f32, (y - 2) as f32));
    play(&mut dialog, down);
    assert_eq!(play(&mut dialog, up), DialogIntent::Confirmed);
}

#[test]
fn a_prompt_keeps_what_is_typed_after_a_press_away_from_its_field() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let words = DialogWords {
        title: "Renommer",
        message: "Le nouveau nom de la scène.",
        confirm: "Renommer",
        cancel: "Annuler",
    };
    let size = Dialog::size(DialogKind::Prompt, (&text, &look), &words);
    let mut prompt = Dialog::in_window(DialogKind::Prompt, (&text, &look), (&words, 64));
    let play =
        |prompt: &mut Dialog, event| prompt.event_window(event, (&text, &look), &words, size);
    play(&mut prompt, Event::Text("Sol"));
    let message = (
        (look.dialog_padding + 4) as f32,
        (WindowHead::height(&look) + 4) as f32,
    );
    for event in click(message) {
        play(&mut prompt, event);
    }
    play(&mut prompt, Event::Text("eil"));
    assert_eq!(prompt.typed(), "Soleil");
}

#[test]
fn the_head_of_a_window_says_what_lies_under_a_point() {
    let look = Look::chart(1.0);
    let mut head = WindowHead::WINDOW;
    head.tools = 120;
    let size = (800, 600);
    let part = |point: (f32, f32)| head.part_at(&look, (size, true), point);
    let tools = head.tools_rect(&look, size.0);
    assert_eq!(tools.w, 120);
    assert_eq!(
        part(center(tools)),
        WindowPart::Content,
        "the commands of the caller"
    );
    assert_eq!(part((400.0, 300.0)), WindowPart::Content);
    let title = (
        (look.window_start.0 + 20) as f32,
        (look.title_bar / 2) as f32,
    );
    assert_eq!(part(title), WindowPart::Drag);
    let side = (2.0, 300.0);
    let close = ((size.0 - look.gap / 2 - look.control / 2) as f32, title.1);
    if SYSTEM_BUTTONS {
        assert_eq!(part(side), WindowPart::Content, "the system resizes it");
    } else {
        assert_eq!(part(side), WindowPart::Edge(Grip::West));
        assert_eq!(part(close), WindowPart::Button(WindowButton::Close));
        assert!(
            tools.right() <= close.0 as i64,
            "the commands before the buttons"
        );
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
    if SYSTEM_BUTTONS {
        assert_eq!(at, WindowPart::Content, "the system resizes it");
    } else {
        assert_eq!(at, WindowPart::Edge(Grip::West));
        assert_eq!(part(inside), WindowPart::Content);
    }
}

const FILE: AssetSpec<'static> = AssetSpec {
    kind: (crate::icons::Icon::File, [0, 160, 255, 255]),
    name: Some("ciel.hdr"),
    missing: false,
    empty: "Aucun",
    missing_word: "(introuvable)",
    playable: [false, true, true],
};

const FILES: [&str; 4] = ["ciel.hdr", "sol.png", "sable.png", "eau.png"];

#[test]
fn a_field_of_a_file_opens_its_search_and_list_in_a_surface_of_its_own() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let rect = Rect::new(20, 20, 260, look.control);
    let mut closed = canvas(400, 400);
    AssetField::new().draw(&mut closed, &text, &look, rect, &FILE);
    let mut asset = AssetField::new();
    let play = |asset: &mut AssetField, event| {
        asset.event_field(event, (&text, &look), (rect, &FILE), &FILES)
    };
    let field = Rect::new(rect.x, rect.y, 100, rect.h);
    let [down, up] = click(center(field));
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
    assert_eq!(
        (placed.x, placed.y),
        (rect.x, rect.bottom() + look.menu_gap)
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
    assert_eq!(own.pixel(0, 0), Some(look.border));
    let (x, y) = line_middle(&look, 0);
    let on_line = (x, y + head as f32);
    let [down, up] = click(on_line);
    asset.event_surface(down, (&text, &look), &FILES, size);
    assert_eq!(
        asset.event_surface(up, (&text, &look), &FILES, size),
        AssetIntent::Chosen(2)
    );
    // Opened again, a press in its window closes it.
    let [down, up] = click(center(field));
    play(&mut asset, down);
    play(&mut asset, up);
    assert_eq!(
        play(&mut asset, Event::Down((390.0, 390.0), NONE)),
        AssetIntent::Closed
    );
    // A search typed then Escape: opened again, the list starts with no search.
    for event in click(center(field)) {
        play(&mut asset, event);
    }
    play(&mut asset, Event::Text("sa"));
    play(&mut asset, Event::Key(Key::Escape, NONE));
    for event in click(center(field)) {
        play(&mut asset, event);
    }
    let Some(surface) = asset.surface((&text, &look), rect, &FILES) else {
        panic!("open");
    };
    assert_eq!(surface.size.1, head + lines, "the four files, never « sa »");
}

#[test]
fn a_field_of_a_file_ends_its_list_with_a_line_that_asks_the_box_of_files_of_the_system() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let rect = Rect::new(20, 20, 260, look.control);
    let mut asset = AssetField::new();
    asset.set_browse(Some("Parcourir…"));
    let play = |asset: &mut AssetField, event| {
        asset.event_field(event, (&text, &look), (rect, &FILE), &FILES)
    };
    let field = Rect::new(rect.x, rect.y, 100, rect.h);
    for event in click(center(field)) {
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
    for event in click(center(field)) {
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
    let (text, look) = (text(1.0), Look::chart(1.0));
    let rect = Rect::new(20, 20, 260, look.control);
    let field = center(Rect::new(rect.x, rect.y, 100, rect.h));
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

const GRADES: [&str; 3] = ["Basse", "Moyenne", "Haute"];

const FORM: [FormField<'static>; 3] = [
    FormField {
        name: "Qualité",
        kind: FormKind::Choice(&GRADES),
        required: false,
        default: FormValue::Choice(1),
    },
    FormField {
        name: "Teinte",
        kind: FormKind::Color,
        required: false,
        default: FormValue::Color([40, 80, 160, 255]),
    },
    FormField {
        name: "Lueur",
        kind: FormKind::Color,
        required: false,
        default: FormValue::Color([200, 180, 20, 255]),
    },
];

/// The words of the two buttons of the window of a picker.
const PICKER: (&str, &str) = ("Valider", "Annuler");

#[test]
fn a_form_opens_its_list_in_a_surface_and_its_picker_in_a_window_one_at_a_time() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let place = (Rect::new(0, 0, 360, 200), 0);
    let line = |index: i64| {
        let y = index * (look.control + look.gap);
        PropertyLine::at(&look, Rect::new(0, y, 360, look.control)).control
    };
    let mut closed = canvas(400, 400);
    Form::new(&FORM, &[], &look).draw(&mut closed, (&text, &look), place, &FORM);
    let mut form = Form::new(&FORM, &[], &look);
    let [down, up] = click(center(line(0)));
    form.event_form(down, (&text, &look), place, &FORM);
    form.event_form(up, (&text, &look), place, &FORM);
    let mut window = canvas(400, 400);
    form.draw(&mut window, (&text, &look), place, &FORM);
    assert!(
        window.bytes() == closed.bytes(),
        "nothing of its list in its window"
    );
    let Some(surface) = form.surface((&text, &look), &FORM) else {
        panic!("the list of the choice is open");
    };
    let placed = surface.place(WORK);
    assert_eq!(placed.y, line(0).bottom() + look.menu_gap);
    let size = (placed.w, placed.h);
    let [down, up] = click(line_middle(&look, 2));
    form.event_surface(down, &look, &FORM, size);
    assert_eq!(
        form.event_surface(up, &look, &FORM, size),
        FormIntent::Committed(0)
    );
    assert_eq!(form.value(0), Some(FormValue::Choice(2)));
    assert!(form.surface((&text, &look), &FORM).is_none(), "closed");
    // The swatch of a color opens its picker in a window of its own: no surface; a press
    // elsewhere in the form leaves it open.
    let swatch = |index: i64| Rect::new(line(index).x, line(index).y, look.swatch.0, look.control);
    for event in click(center(swatch(1))) {
        form.event_form(event, (&text, &look), place, &FORM);
    }
    assert_eq!(form.picker(), Some(1));
    assert!(form.surface((&text, &look), &FORM).is_none());
    form.event_form(
        Event::Down((390.0, 390.0), NONE),
        (&text, &look),
        place,
        &FORM,
    );
    assert_eq!(form.picker(), Some(1), "a press elsewhere leaves it open");
    // A drag in its square, in the pixels of its window, changes the color as it goes.
    let window = (ColorField::window_size(&look), PICKER);
    let corner = ((look.gap + 200) as f32, (look.gap + 1) as f32);
    let intents: Vec<FormIntent> = drag(center(Rect::new(0, 0, 100, 100)), corner, NONE)
        .into_iter()
        .map(|event| form.event_picker(event, (&text, &look), window))
        .collect();
    assert!(intents.contains(&FormIntent::Changed(1)), "{intents:?}");
    let Some(FormValue::Color(changed)) = form.value(1) else {
        panic!("a color");
    };
    // The picker of another field closes the first, keeping its color in one step.
    let mut opened = FormIntent::None;
    for event in click(center(swatch(2))) {
        let intent = form.event_form(event, (&text, &look), place, &FORM);
        if intent != FormIntent::None {
            opened = intent;
        }
    }
    assert_eq!(opened, FormIntent::Committed(1));
    assert_eq!(form.value(1), Some(FormValue::Color(changed)));
    assert_ne!(changed, [40, 80, 160, 255], "the drag changed it");
    assert_eq!(form.picker(), Some(2), "one picker open at a time");
    // Its window closed by the system: closed, nothing changed, no step.
    assert_eq!(form.close_picker(), FormIntent::None);
    assert_eq!(form.picker(), None);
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
fn the_list_of_models_opens_in_a_surface_of_its_own() {
    let (text, look) = (text(1.0), Look::chart(1.0));
    let rect = Rect::new(20, 20, 200, look.control);
    let mut choice = ModelChoice::new(64);
    let none = (0, 0);
    for event in click(center(rect)) {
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
    assert_eq!(own.pixel(0, 0), Some(look.border));
    // The second line, in its own pixels: chosen.
    let line = (
        (pad + 20) as f32,
        (pad + look.control + look.gap + look.tile_row + look.tile_row / 2) as f32,
    );
    choice.event_surface(Event::Move(line, NONE), (&text, &look), &Three, size);
    assert_eq!(
        choice.event_surface(Event::Down(line, NONE), (&text, &look), &Three, size),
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
    let (text, look) = (text(1.0), Look::chart(1.0));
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
fn a_face_of_the_status_bar_opens_its_flyout_above_it_in_a_surface_of_its_own() {
    let (text, look) = (text(1.0), Look::chart(1.0));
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
    let [down, up] = click(center(face));
    assert_eq!(flyout.event_face(down, face), Intent::Opened);
    assert_eq!(flyout.event_face(up, face), Intent::None);
    assert!(
        window.bytes() == before.as_slice(),
        "nothing drawn in the window"
    );
    let Some(surface) = flyout.surface(&look, &GENERATIONS) else {
        panic!("open");
    };
    assert_eq!(surface.size.0, look.flyout_width);
    let placed = surface.place(WORK);
    assert!(placed.bottom() <= face.y, "over its face");
    let size = (placed.w, placed.h);
    let mut own = canvas(size.0 as u32, size.1 as u32);
    flyout.draw_surface(&mut own, (&text, &look), &GENERATIONS, size);
    assert!(holds(&own, look.accent), "the bar of the task in it");
    // The words of a long task take the room its bar of the status bar leaves: written where a
    // bar half the line wide would lie, its rail raised so that it shows on the surface.
    let long = [("Texte vers image en cours de génération", Some(0.4))];
    let mut lined = canvas(size.0 as u32, size.1 as u32);
    flyout.draw_surface(&mut lined, (&text, &look), &long, size);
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
        flyout.event_surface(down, &look, &GENERATIONS, size),
        Intent::Chosen(1)
    );
    // A press on its face again closes it; Escape too.
    assert_eq!(flyout.event_face(down_at(face), face), Intent::Closed);
    assert!(flyout.surface(&look, &GENERATIONS).is_none());
    flyout.event_face(down_at(face), face);
    assert_eq!(
        flyout.event_surface(Event::Key(Key::Escape, NONE), &look, &GENERATIONS, size),
        Intent::Closed
    );
    // Opened and drawn again: nothing allocated.
    let mut open_draw_close = |flyout: &mut StatusFlyout| {
        flyout.event_face(down_at(face), face);
        flyout.event_surface(Event::Move((30.0, 20.0), NONE), &look, &GENERATIONS, size);
        flyout.draw_surface(&mut own, (&text, &look), &GENERATIONS, size);
        draw_status_task(&mut window, (&text, &look), face, (words, 0.4));
        flyout.close();
    };
    open_draw_close(&mut flyout);
    let counted = allocation_counter::measure(|| open_draw_close(&mut flyout));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// A press at the middle of `rect`.
fn down_at(rect: Rect) -> Event<'static> {
    let [down, _] = click(center(rect));
    down
}
