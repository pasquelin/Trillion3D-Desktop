//! The tests of the components made of the others: the events of a real use give the intent
//! expected, they draw again without allocating, and their sheet.

use super::category::ShelfPart;
use super::form::FormIntent;
use super::name::draw_document_name;
use super::test_kit::*;
use super::*;
use std::cell::Cell;

use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::{Style, Text};

/// A slider of 0 to 100 by ones.
const PERCENT: SliderSpec = SliderSpec {
    min: 0.0,
    max: 100.0,
    step: 1.0,
};

#[test]
fn a_key_at_the_end_of_a_slider_moves_nothing_and_a_step_counts_from_its_start() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = Rect::new(0, 0, 200 + look.slider_thumb, look.control);
    let mut single = Slider::default();
    assert_eq!(
        single.event(Event::Key(Key::Right, NONE), rect, &look, &PERCENT, 100.0),
        Intent::None,
        "at its end"
    );
    // A step counted from the start, its error of rounding away.
    let tenths = SliderSpec {
        min: 0.05,
        max: 1.0,
        step: 0.1,
    };
    let Intent::Committed(stepped) =
        single.event(Event::Key(Key::Right, NONE), rect, &look, &tenths, 0.25)
    else {
        panic!("a step");
    };
    assert_eq!(stepped, 0.35);
    assert_eq!(NumberSpec::new(0.1, 2).within(0.05, 1.0).snap(0.21), 0.25);
}

/// The things to place, by category; or one category of `many` cubes. It counts the things read,
/// and the things asked whether they can be added.
struct Shelf {
    many: usize,
    reads: Cell<usize>,
    asked: Cell<usize>,
    /// The thing that cannot be added yet, if any.
    greyed: Option<(usize, usize)>,
}

const SHAPES: [TileSpec<'static>; 3] = [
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
        kind: (Icon::Cube, [80, 200, 240, 255]),
        title: "Cylindre",
        sentence: "Un tube fermé",
    },
];

const LIGHTS: [TileSpec<'static>; 3] = [
    TileSpec {
        kind: (Icon::Bulb, [240, 200, 80, 255]),
        title: "Ponctuelle",
        sentence: "Rayonne partout",
    },
    TileSpec {
        kind: (Icon::Sun, [240, 200, 80, 255]),
        title: "Directionnelle",
        sentence: "Le soleil",
    },
    TileSpec {
        kind: (Icon::Spotlight, [240, 200, 80, 255]),
        title: "Spot",
        sentence: "Un cône de lumière",
    },
];

const CATEGORIES: [&str; 3] = ["Formes", "Lumières", "Caméras"];

impl Catalog for Shelf {
    fn categories(&self) -> usize {
        if self.many > 0 { 1 } else { CATEGORIES.len() }
    }

    fn title(&self, category: usize) -> &str {
        CATEGORIES[category]
    }

    fn count(&self, category: usize) -> usize {
        match (self.many, category) {
            (0, 0) | (0, 1) => 3,
            (0, _) => 1,
            (many, _) => many,
        }
    }

    fn item(&self, category: usize, index: usize) -> TileSpec<'_> {
        self.reads.set(self.reads.get() + 1);
        match (self.many, category) {
            (0, 0) => SHAPES[index],
            (0, 1) => LIGHTS[index],
            (0, _) => TILES_CAMERA,
            _ => SHAPES[0],
        }
    }

    fn playable(&self, category: usize, index: usize) -> bool {
        self.asked.set(self.asked.get() + 1);
        self.greyed != Some((category, index))
    }
}

const TILES_CAMERA: TileSpec<'static> = TileSpec {
    kind: (Icon::Camera, [80, 80, 240, 255]),
    title: "Caméra",
    sentence: "Un point de vue",
};

fn shelf(many: usize) -> Shelf {
    Shelf {
        many,
        reads: Cell::new(0),
        asked: Cell::new(0),
        greyed: None,
    }
}

#[test]
fn a_thing_greyed_is_never_lit_nor_taken_and_the_arrows_step_over_it_but_it_is_named() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, body) = panel_rect(&look);
    let shelf = Shelf {
        greyed: Some((0, 1)),
        ..shelf(0)
    };
    let mut panel = Shelves::new(3, 64);
    let play = |panel: &mut Shelves, event| panel.event(event, (&text, &look), rect, &shelf);
    let sphere = (
        150.0,
        (body + look.control + pitch(&look) + look.tile_row / 2) as f32,
    );
    play(&mut panel, Event::Move(sphere, NONE));
    assert_eq!(panel.hovered(), Some((0, 1)), "named for its tooltip");
    assert_eq!(
        panel.cursor(&shelf),
        Cursor::NotAllowed,
        "it cannot be taken"
    );
    // The arrow over a line that can be taken, as the web editor shows it; the hand over a head.
    let cube = (150.0, (body + look.control + look.tile_row / 2) as f32);
    play(&mut panel, Event::Move(cube, NONE));
    assert_eq!(panel.cursor(&shelf), Cursor::Default, "a line");
    let head = (150.0, (body + look.control / 2) as f32);
    play(&mut panel, Event::Move(head, NONE));
    assert_eq!(panel.cursor(&shelf), Cursor::Pointer, "a head");
    play(&mut panel, Event::Move(cube, NONE));
    assert_eq!(panel.cursor(&shelf), Cursor::Default, "the head left");
    for _ in 0..2 {
        assert_eq!(
            play(&mut panel, Event::Down(sphere, NONE)),
            ShelfIntent::None
        );
        play(&mut panel, Event::Up(sphere, NONE));
    }
    assert_eq!(panel.lit(), None, "never lit");
    assert_eq!(
        play(&mut panel, Event::Key(Key::Down, NONE)),
        ShelfIntent::Lit(0, 0)
    );
    assert_eq!(
        play(&mut panel, Event::Key(Key::Down, NONE)),
        ShelfIntent::Lit(0, 2),
        "the arrows step over it"
    );
    assert_eq!(
        play(&mut panel, Event::Key(Key::Up, NONE)),
        ShelfIntent::Lit(0, 0)
    );
    // Drawn faded: its title is not in the color of text.
    let mut canvas = canvas(300, 600);
    canvas.fill(0, 0, 300, 600, look.panel);
    panel.draw(&mut canvas, (&text, &look), rect, &shelf, "");
    let line = |y: i64| {
        (0..300)
            .flat_map(|x| (y..y + look.tile_row).map(move |y| (x, y)))
            .any(|(x, y)| canvas.pixel(x, y) == Some(look.text))
    };
    assert!(line(body + look.control), "the cube is written in the text");
    assert!(
        !line(body + look.control + pitch(&look)),
        "the sphere is faded"
    );
}

#[test]
fn a_panel_follows_its_catalog_as_it_changes_and_its_pointer_as_it_scrolls() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, body) = panel_rect(&look);
    // A catalog of one category of many, then of three: the new heads fold.
    let many = shelf(40);
    let mut panel = Shelves::new(1, 64);
    let line = |index: i64| {
        (
            150.0,
            (body + look.control + index * pitch(&look) + 2) as f32,
        )
    };
    panel.event(Event::Down(line(30), NONE), (&text, &look), rect, &many);
    panel.event(Event::Wheel(line(0), 0.0), (&text, &look), rect, &many);
    // Scrolled under a pointer that stays: the line under it is the one seen there now.
    panel.event(Event::Move(line(1), NONE), (&text, &look), rect, &many);
    assert_eq!(panel.hovered(), Some((0, 1)));
    let rows = pitch(&look) as f32 * 3.0;
    panel.event(Event::Wheel(line(1), rows), (&text, &look), rect, &many);
    assert_eq!(panel.hovered(), Some((0, 4)), "three lines on");
    // Lit, then gone from the catalog: let go, Enter takes nothing.
    panel.event(Event::Down(line(1), NONE), (&text, &look), rect, &many);
    assert_eq!(panel.lit(), Some((0, 4)));
    let few = shelf(2);
    assert_eq!(
        panel.event(Event::Key(Key::Enter, NONE), (&text, &look), rect, &few),
        ShelfIntent::Changed,
        "nothing taken; the light let go is seen"
    );
    assert_eq!(panel.lit(), None);
    // Three categories now: the head of the third folds and unfolds.
    let three = shelf(0);
    let mut grown = Shelves::new(1, 64);
    grown.event(Event::Move((0.0, 0.0), NONE), (&text, &look), rect, &three);
    let mut sizes = Vec::new();
    let Some(third) = grown.part_rect(&look, (rect, false), &three, ShelfPart::Head(2)) else {
        panic!("the third head is seen");
    };
    let head = Rect::middle(third);
    for _ in 0..2 {
        for event in click(head) {
            grown.event(event, (&text, &look), rect, &three);
        }
        let mut canvas = canvas(300, 600);
        grown.draw(&mut canvas, (&text, &look), rect, &three, "");
        sizes.push(canvas.bytes().to_vec());
    }
    assert!(sizes[0] != sizes[1], "the third head folds and unfolds");
    // The focus lost lets go of the head pressed: a release then folds nothing.
    let before = {
        let mut canvas = canvas(300, 600);
        grown.draw(&mut canvas, (&text, &look), rect, &three, "");
        canvas.bytes().to_vec()
    };
    grown.event(Event::Down(head, NONE), (&text, &look), rect, &three);
    grown.event(Event::FocusLost, (&text, &look), rect, &three);
    grown.event(Event::Up(head, NONE), (&text, &look), rect, &three);
    let mut canvas = canvas(300, 600);
    grown.draw(&mut canvas, (&text, &look), rect, &three, "");
    assert!(canvas.bytes() == before.as_slice(), "nothing folded");
}

#[test]
fn a_panel_says_when_what_is_seen_changed_and_only_then() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, body) = panel_rect(&look);
    let shelf = shelf(0);
    let mut panel = Shelves::new(3, 64);
    let play = |panel: &mut Shelves, event| panel.event(event, (&text, &look), rect, &shelf);
    let line = |index: i64, dy: i64| {
        Event::Move(
            (
                150.0,
                (body + look.control + index * pitch(&look) + look.tile_row / 2 + dy) as f32,
            ),
            NONE,
        )
    };
    // A line takes no hover: the pointer that crosses the lines changes nothing seen, and the
    // thing under it is still named, for its tooltip.
    assert_eq!(play(&mut panel, line(0, 0)), ShelfIntent::None);
    assert_eq!(panel.hovered(), Some((0, 0)));
    assert_eq!(play(&mut panel, line(1, 0)), ShelfIntent::None);
    assert_eq!(panel.hovered(), Some((0, 1)));
    let below = Event::Move((150.0, (rect.bottom() + 40) as f32), NONE);
    assert_eq!(play(&mut panel, below), ShelfIntent::None);
    assert_eq!(panel.hovered(), None);
    // A fold is seen.
    let head = (150.0, (body + look.control / 2) as f32);
    play(&mut panel, Event::Down(head, NONE));
    assert_eq!(
        play(&mut panel, Event::Up(head, NONE)),
        ShelfIntent::Changed
    );
    // Pressed on a head, released on another: neither folds.
    let Some(second) = panel.part_rect(&look, (rect, false), &shelf, ShelfPart::Head(1)) else {
        panic!("the second head is seen");
    };
    play(&mut panel, Event::Down(head, NONE));
    play(&mut panel, Event::Move(Rect::middle(second), NONE));
    assert_eq!(
        play(&mut panel, Event::Up(Rect::middle(second), NONE)),
        ShelfIntent::None
    );
}

#[test]
fn a_line_of_things_takes_no_hover_and_its_sentence_reads_on_the_accent_when_lit() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, _) = panel_rect(&look);
    let shelf = shelf(0);
    let mut panel = Shelves::new(3, 64);
    let Some(first) = panel.part_rect(&look, (rect, false), &shelf, ShelfPart::Thing(0, 0)) else {
        panic!("the first thing is seen");
    };
    let draw = |panel: &mut Shelves| {
        let mut canvas = canvas(300, 600);
        panel.draw(&mut canvas, (&text, &look), rect, &shelf, "");
        canvas
    };
    let at_rest = draw(&mut panel);
    panel.event(
        Event::Move(Rect::middle(first), NONE),
        (&text, &look),
        rect,
        &shelf,
    );
    assert!(
        draw(&mut panel).bytes() == at_rest.bytes(),
        "the line under the pointer is drawn as at rest"
    );
    panel.event(
        Event::Down(Rect::middle(first), NONE),
        (&text, &look),
        rect,
        &shelf,
    );
    let lit = draw(&mut panel);
    // The sentence is the second line of words, under the title: some of its ink is the text's.
    let title_end = first.y + (first.h + text.line_height(Style::Row)) / 2;
    let inked = (title_end..first.bottom())
        .flat_map(|y| (first.x..first.right()).map(move |x| (x, y)))
        .filter(|(x, y)| lit.pixel(*x, *y) == Some(look.text))
        .count();
    assert!(
        inked > 0,
        "the sentence of the line lit is in the ink of the text"
    );
}

#[test]
fn the_list_at_the_end_of_the_bar_keeps_one_category_by_a_surface_of_its_own() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, body) = panel_rect(&look);
    let shelf = shelf(0);
    let all = "Catégorie";
    let mut panel = Shelves::new(3, 64);
    let list = Rect::new(
        rect.right() - look.gap - look.category_width,
        rect.y + look.gap,
        look.category_width,
        look.control,
    );
    let at_list = Rect::middle(list);
    // The pixels of the field of the list in `ink`, the panel drawn as it is.
    let inked = |panel: &mut Shelves, ink| {
        let mut canvas = canvas(300, 600);
        panel.draw_listed(&mut canvas, (&text, &look), rect, (&shelf, all), "");
        (list.x..list.right())
            .flat_map(|x| (list.y..list.bottom()).map(move |y| (x, y)))
            .filter(|(x, y)| canvas.pixel(*x, *y) == Some(ink))
            .count()
    };
    // Nothing chosen, the field shows the name of the list in the muted ink, as the web editor's
    // bar does; its first line is that name.
    assert!(inked(&mut panel, look.muted) > 0, "the name, muted");
    assert_eq!(
        inked(&mut panel, look.text),
        0,
        "nothing in the ink of a choice"
    );
    assert_eq!("Catégorie", all, "the web editor's word");
    assert_eq!(
        panel.event_listed(
            Event::Down(at_list, NONE),
            (&text, &look),
            rect,
            (&shelf, all)
        ),
        ShelfIntent::Opened
    );
    panel.event_listed(
        Event::Up(at_list, NONE),
        (&text, &look),
        rect,
        (&shelf, all),
    );
    let Some(surface) = panel.surface((&text, &look), (&shelf, all)) else {
        panic!("the list opens");
    };
    assert_eq!(surface.anchor, list, "it hangs from the end of the bar");
    // The third line, the lights, in the pixels of the surface.
    let lights = (
        (surface.size.0 / 2) as f32,
        (look.menu_padding + 2 * (look.control + look.menu_gap) + look.control / 2) as f32,
    );
    let [down, up] = click(lights);
    panel.event_surface(down, &look, (&shelf, all), surface.size);
    assert_eq!(
        panel.event_surface(up, &look, (&shelf, all), surface.size),
        ShelfIntent::Shown(Some(1))
    );
    assert_eq!(panel.shown(), Some(1));
    assert!(panel.surface((&text, &look), (&shelf, all)).is_none());
    assert!(
        inked(&mut panel, look.text) > 0,
        "the category chosen, in the ink of the text"
    );
    // Only the lights: the first line under the head is the first light.
    let first = (150.0, (body + look.control + look.tile_row / 2) as f32);
    assert_eq!(
        panel.event_listed(
            Event::Down(first, NONE),
            (&text, &look),
            rect,
            (&shelf, all)
        ),
        ShelfIntent::Lit(1, 0)
    );
    // The search keeps clear of the list: a press on the list does not edit the search.
    panel.event_listed(Event::Up(first, NONE), (&text, &look), rect, (&shelf, all));
    assert_eq!(
        panel.event_listed(
            Event::Down(at_list, NONE),
            (&text, &look),
            rect,
            (&shelf, all)
        ),
        ShelfIntent::Opened
    );
    assert_eq!(
        panel.event_listed(
            Event::Key(Key::Escape, NONE),
            (&text, &look),
            rect,
            (&shelf, all)
        ),
        ShelfIntent::Closed
    );
    let mut canvas = canvas(300, 600);
    panel.draw_listed(&mut canvas, (&text, &look), rect, (&shelf, all), "");
    let counted = allocation_counter::measure(|| {
        panel.draw_listed(&mut canvas, (&text, &look), rect, (&shelf, all), "");
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// The panel at the scale 1, and the top of its body.
fn panel_rect(look: &Look) -> (Rect, i64) {
    (Rect::new(0, 0, 300, 600), look.control + 2 * look.gap)
}

/// The pixels from the top of a line of a panel of categories to the top of the next.
fn pitch(look: &Look) -> i64 {
    look.tile_row + look.row_gap
}

#[test]
fn a_panel_of_categories_gives_where_its_heads_and_its_things_lie() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, _) = panel_rect(&look);
    let shelf = shelf(0);
    let mut panel = Shelves::new(3, 64);
    let part = |panel: &Shelves, part| panel.part_rect(&look, (rect, false), &shelf, part);
    let Some(sphere) = part(&panel, ShelfPart::Thing(0, 1)) else {
        panic!("the sphere is in view");
    };
    assert_eq!(
        panel.event(
            Event::Down(Rect::middle(sphere), NONE),
            (&text, &look),
            rect,
            &shelf
        ),
        ShelfIntent::Lit(0, 1)
    );
    let Some(head) = part(&panel, ShelfPart::Head(0)) else {
        panic!("the head of the shapes is in view");
    };
    for event in click(Rect::middle(head)) {
        panel.event(event, (&text, &look), rect, &shelf);
    }
    assert_eq!(part(&panel, ShelfPart::Thing(0, 1)), None, "folded away");
    assert_eq!(part(&panel, ShelfPart::Categories), None, "no list asked");
    assert!(part(&panel, ShelfPart::Search).is_some());
}

#[test]
fn the_lines_of_a_panel_of_categories_keep_the_spaces_of_the_chart() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, _) = panel_rect(&look);
    let shelf = shelf(0);
    let mut panel = Shelves::new(3, 64);
    let part = |part| panel.part_rect(&look, (rect, false), &shelf, part);
    let (Some(first), Some(second), Some(last), Some(head)) = (
        part(ShelfPart::Thing(0, 0)),
        part(ShelfPart::Thing(0, 1)),
        part(ShelfPart::Thing(0, SHAPES.len() - 1)),
        part(ShelfPart::Head(1)),
    ) else {
        panic!("the shapes and the head of the lights are in view");
    };
    // 48 points high, 4 between two lines, set in 12 at the start and 4 at the end besides the
    // room of the bar, 8 under the last line of a section.
    assert_eq!(first.h, look.tile_row);
    assert_eq!(second.y - first.bottom(), look.row_gap);
    assert_eq!(first.x, rect.x + look.list_inset.0);
    assert_eq!(
        first.right(),
        rect.right() - look.scroll_room - look.list_inset.1
    );
    assert_eq!(head.y - last.bottom(), look.section_foot);
    assert_eq!(head.x, rect.x, "a head runs from the edge");
    // Drawn: the tile of 32 points at the middle of the box of the picture, the title 8 points
    // after that box, the ground of the line chosen at the small radius.
    for event in click(Rect::middle(first)) {
        panel.event(event, (&text, &look), rect, &shelf);
    }
    let mut canvas = canvas(300, 600);
    canvas.fill(0, 0, 300, 600, look.panel);
    panel.draw(&mut canvas, (&text, &look), rect, &shelf, "");
    let (tile, _) = look.tile_mark;
    let inset = (look.tile_row - tile) / 2;
    let ground = |x: i64, y: i64| canvas.pixel(first.x + x, first.y + y);
    assert_eq!(ground(inset - 1, look.tile_row / 2), Some(look.accent_soft));
    assert_ne!(ground(inset, look.tile_row / 2), Some(look.accent_soft));
    assert_ne!(
        ground(inset + tile - 1, look.tile_row / 2),
        Some(look.accent_soft)
    );
    assert_eq!(
        ground(inset + tile, look.tile_row / 2),
        Some(look.accent_soft)
    );
    // The tile is seen through: on the line chosen it is not what it is on a line at rest.
    let tile_at = |line: Rect| canvas.pixel(line.x + inset + 1, line.y + look.tile_row / 2);
    assert_ne!(
        tile_at(first),
        tile_at(second),
        "the ground of the line chosen shows through the tile"
    );
    let words = look.row_padding + (look.tile_row - 2 * look.row_padding) + look.gap;
    // Ink of the title, even where a letter only grazes a pixel: lighter than the ground.
    let written = |columns: std::ops::Range<i64>| {
        columns.into_iter().any(|x| {
            (0..look.tile_row).any(|y| {
                ground(x, y).is_some_and(|pixel| pixel[..3].iter().all(|channel| *channel > 0x60))
            })
        })
    };
    assert!(
        !written(inset + tile..words),
        "nothing written between the tile and the title"
    );
    assert!(written(words..words + 3), "the title starts there");
    assert_eq!(
        ground(2, 1),
        Some(look.accent_soft),
        "a corner of the small radius: filled whole there, a larger one is not"
    );
}

#[test]
fn a_panel_of_categories_lights_takes_and_folds() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, body) = panel_rect(&look);
    let shelf = shelf(0);
    let mut panel = Shelves::new(3, 64);
    let play = |panel: &mut Shelves, event| panel.event(event, (&text, &look), rect, &shelf);
    let line = |y: i64| (150.0, (body + y) as f32);
    let second = line(look.control + pitch(&look) + look.tile_row / 2);
    assert_eq!(
        play(&mut panel, Event::Down(second, NONE)),
        ShelfIntent::Lit(0, 1)
    );
    play(&mut panel, Event::Up(second, NONE));
    assert_eq!(
        play(&mut panel, Event::Down(second, NONE)),
        ShelfIntent::Take(0, 1)
    );
    play(&mut panel, Event::Up(second, NONE));
    // The head of the shapes folds: the lights come up under it.
    let [down, up] = click(line(look.control / 2));
    play(&mut panel, down);
    play(&mut panel, up);
    let first_light = line(2 * look.control + look.tile_row / 2);
    assert_eq!(
        play(&mut panel, Event::Down(first_light, NONE)),
        ShelfIntent::Lit(1, 0)
    );
    play(&mut panel, Event::Up(first_light, NONE));
    // Pressed on a head and let go elsewhere: no fold.
    play(&mut panel, Event::Down(line(look.control / 2), NONE));
    play(&mut panel, Event::Up(line(-look.gap), NONE));
    assert_eq!(
        play(&mut panel, Event::Down(first_light, NONE)),
        ShelfIntent::Take(1, 0)
    );
}

#[test]
fn a_search_opens_every_section_shows_what_it_finds_and_the_arrows_walk_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, body) = panel_rect(&look);
    let shelf = shelf(0);
    let mut panel = Shelves::new(3, 64);
    let play = |panel: &mut Shelves, event| panel.event(event, (&text, &look), rect, &shelf);
    // Fold the shapes, then search.
    let [down, up] = click((150.0, (body + look.control / 2) as f32));
    play(&mut panel, down);
    play(&mut panel, up);
    let [down, up] = click((150.0, (look.gap + look.control / 2) as f32));
    play(&mut panel, down);
    play(&mut panel, up);
    assert_eq!(play(&mut panel, Event::Text("sp")), ShelfIntent::Searched);
    assert_eq!(panel.query(), "sp");
    assert_eq!(
        play(&mut panel, Event::Key(Key::Down, NONE)),
        ShelfIntent::Lit(0, 1),
        "Sphère, its section open"
    );
    assert_eq!(
        play(&mut panel, Event::Key(Key::Down, NONE)),
        ShelfIntent::Lit(1, 2),
        "Spot"
    );
    assert_eq!(
        play(&mut panel, Event::Key(Key::Down, NONE)),
        ShelfIntent::Lit(1, 2),
        "the last stays"
    );
    assert_eq!(
        play(&mut panel, Event::Key(Key::Up, NONE)),
        ShelfIntent::Lit(0, 1)
    );
    assert_eq!(
        play(&mut panel, Event::Key(Key::Enter, NONE)),
        ShelfIntent::Take(0, 1)
    );
    // The second line found lies under the head of the lights: the cameras are gone.
    let spot = (
        150.0,
        (body + 2 * look.control + look.tile_row + look.section_foot + look.tile_row / 2) as f32,
    );
    assert_eq!(
        play(&mut panel, Event::Down(spot, NONE)),
        ShelfIntent::Lit(1, 2)
    );
    // Back in the search, Escape clears it; the fold of the shapes comes back.
    play(&mut panel, Event::Up(spot, NONE));
    play(&mut panel, down);
    play(&mut panel, up);
    assert_eq!(
        play(&mut panel, Event::Key(Key::Escape, NONE)),
        ShelfIntent::Searched
    );
    let first_light = (150.0, (body + 2 * look.control + look.tile_row / 2) as f32);
    assert_eq!(
        play(&mut panel, Event::Down(first_light, NONE)),
        ShelfIntent::Lit(1, 0)
    );
    // A category with nothing found is not shown: the spot is the first line.
    let mut panel = Shelves::new(3, 64);
    play(&mut panel, down);
    play(&mut panel, up);
    play(&mut panel, Event::Text("spot"));
    let first = (150.0, (body + look.control + look.tile_row / 2) as f32);
    assert_eq!(
        play(&mut panel, Event::Down(first, NONE)),
        ShelfIntent::Lit(1, 2)
    );
}

/// A search or the arrows move the lines under a pointer that stays: drawn again, the thing it
/// met is under it no more, and no bubble hangs from where it lay; the line come under it is.
#[test]
fn a_line_moved_from_under_a_pointer_that_stays_is_under_it_no_more_once_drawn() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, body) = panel_rect(&look);
    let draw = |panel: &mut Shelves, shelf: &Shelf| {
        let mut canvas = canvas(300, 600);
        panel.draw(&mut canvas, (&text, &look), rect, shelf, "");
    };
    let line = |index: i64| {
        (
            150.0,
            (body + look.control + index * pitch(&look) + look.tile_row / 2) as f32,
        )
    };
    // The search: the sphere, found alone, rises to the first line.
    let shapes = shelf(0);
    let mut panel = Shelves::new(3, 64);
    let play = |panel: &mut Shelves, event| panel.event(event, (&text, &look), rect, &shapes);
    for event in click((150.0, (look.gap + look.control / 2) as f32)) {
        play(&mut panel, event);
    }
    play(&mut panel, Event::Move(line(1), NONE));
    draw(&mut panel, &shapes);
    assert_eq!(
        panel.hovered(),
        Some((0, 1)),
        "drawn where the pointer met it"
    );
    play(&mut panel, Event::Text("sph"));
    draw(&mut panel, &shapes);
    assert_eq!(
        panel.hovered(),
        None,
        "the sphere rose from under the pointer"
    );
    // The arrows: the list scrolls to the line lit, the one met moved away.
    let many = shelf(40);
    let mut panel = Shelves::new(1, 64);
    let play = |panel: &mut Shelves, event| panel.event(event, (&text, &look), rect, &many);
    play(&mut panel, Event::Move(line(1), NONE));
    for _ in 0..12 {
        play(&mut panel, Event::Key(Key::Down, NONE));
    }
    draw(&mut panel, &many);
    let come = panel.hovered();
    assert!(
        come.is_some_and(|at| at != (0, 1)),
        "scrolled from under the pointer, another line under it: {come:?}"
    );
    play(&mut panel, Event::Move(line(1), NONE));
    assert_eq!(panel.hovered(), come, "the line the pointer meets there");
}

#[test]
fn a_panel_of_ten_thousand_things_reads_only_those_in_view() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, body) = panel_rect(&look);
    let shelf = shelf(10_000);
    let mut panel = Shelves::new(1, 64);
    let mut canvas = canvas(300, 600);
    panel.draw(
        &mut canvas,
        (&text, &look),
        rect,
        &shelf,
        "Chercher une forme",
    );
    let in_view = usize::try_from((rect.h - body) / look.tile_row + 2).unwrap_or(0);
    assert!(shelf.reads.get() <= in_view, "{} read", shelf.reads.get());
    // Up from nothing lights the last; the view follows it.
    assert_eq!(
        panel.event(Event::Key(Key::Up, NONE), (&text, &look), rect, &shelf),
        ShelfIntent::Lit(0, 9_999)
    );
    let bottom = (150.0, (rect.bottom() - 2) as f32);
    assert_eq!(
        panel.event(Event::Down(bottom, NONE), (&text, &look), rect, &shelf),
        ShelfIntent::Take(0, 9_999)
    );
    shelf.reads.set(0);
    panel.draw(
        &mut canvas,
        (&text, &look),
        rect,
        &shelf,
        "Chercher une forme",
    );
    assert!(shelf.reads.get() <= in_view, "{} read", shelf.reads.get());
    let counted = allocation_counter::measure(|| {
        panel.draw(
            &mut canvas,
            (&text, &look),
            rect,
            &shelf,
            "Chercher une forme",
        );
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn a_search_in_ten_thousand_things_searches_once_and_an_arrow_reads_only_its_neighbour() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, body) = panel_rect(&look);
    let shelf = shelf(10_000);
    let mut panel = Shelves::new(1, 64);
    let mut canvas = canvas(300, 600);
    let play = |panel: &mut Shelves, event| panel.event(event, (&text, &look), rect, &shelf);
    // Without a search: an arrow asks only the thing next to the one lit.
    play(&mut panel, Event::Key(Key::Down, NONE));
    shelf.asked.set(0);
    assert_eq!(
        play(&mut panel, Event::Key(Key::Down, NONE)),
        ShelfIntent::Lit(0, 1)
    );
    assert!(shelf.asked.get() <= 2, "{} asked", shelf.asked.get());
    // A search reads every thing once, then only those in view.
    play(&mut panel, Event::Down((40.0, 20.0), NONE));
    play(&mut panel, Event::Up((40.0, 20.0), NONE));
    play(&mut panel, Event::Text("cu"));
    assert_eq!(panel.query(), "cu");
    panel.draw(&mut canvas, (&text, &look), rect, &shelf, "");
    shelf.reads.set(0);
    shelf.asked.set(0);
    for step in 0..5 {
        let point = (150.0, (body + 40 + step * 10) as f32);
        play(&mut panel, Event::Move(point, NONE));
    }
    play(&mut panel, Event::Key(Key::Down, NONE));
    panel.draw(&mut canvas, (&text, &look), rect, &shelf, "");
    let in_view = usize::try_from((rect.h - body) / look.tile_row + 2).unwrap_or(0);
    assert!(
        shelf.reads.get() <= 2 * in_view,
        "{} read",
        shelf.reads.get()
    );
    assert!(
        shelf.asked.get() <= in_view + 2,
        "{} asked",
        shelf.asked.get()
    );
}

#[test]
fn an_empty_panel_or_a_tiny_one_takes_every_event_without_harm() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let mut canvas = canvas(300, 600);
    let empty = shelf(0);
    for (rect, categories) in [
        (Rect::new(0, 0, 300, 600), 0),
        (Rect::new(0, 0, 0, 0), 3),
        (Rect::new(3, 3, 5, 9), 1),
    ] {
        let mut panel = Shelves::new(categories, 16);
        for event in [
            Event::Key(Key::Down, NONE),
            Event::Key(Key::Enter, NONE),
            Event::Down((4.0, 4.0), NONE),
            Event::Up((4.0, 4.0), NONE),
            Event::Wheel((4.0, 4.0), 900.0),
            Event::Text("zz"),
        ] {
            panel.event(event, (&text, &look), rect, &empty);
        }
        panel.draw(&mut canvas, (&text, &look), rect, &empty, "");
    }
}

const HEADS: [Column<'static>; 3] = [
    Column {
        title: "Nom",
        width: 120,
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
        title: "Modifié",
        width: 100,
        drops: 1,
        numeric: false,
    },
];

#[test]
fn a_head_of_columns_kept_wider_than_its_room_writes_nothing_past_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let kept = |title| Column {
        title,
        width: 120,
        drops: 0,
        numeric: false,
    };
    let columns = [kept("Nom du fichier"), kept("Taille"), kept("Modifié le")];
    let rect = Rect::new(0, 0, 150, look.control);
    let mut drawn = canvas(400, look.control as u32);
    let ground = drawn.pixel(399, 0);
    ColumnHead::default().draw(&mut drawn, &text, &look, rect, &columns);
    let past = (rect.right()..400).all(|x| (0..rect.h).all(|y| drawn.pixel(x, y) == ground));
    assert!(past, "nothing past its head");
    // Laid out once by the caller for the head and its rows, it draws the same.
    let mut laid = canvas(400, look.control as u32);
    let spans = ColumnHead::spans(&columns, rect);
    ColumnHead::default().draw_spans(&mut laid, (&text, &look), rect, (&columns, &spans));
    assert!(laid.bytes() == drawn.bytes(), "the same head");
}

#[test]
fn a_head_of_columns_sorts_only_on_the_title_released_and_gives_the_room_of_each_column() {
    // The cycle of the orders is played through the table, in chart_tests.rs.
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = Rect::new(0, 0, 300, look.control);
    let mut head = ColumnHead::default();
    let size = (150.0, 10.0);
    let [down, up] = click(size);
    head.event(down, rect, &HEADS);
    assert_eq!(head.event(up, rect, &HEADS), Some(Some((1, Order::Up))));
    // Pressed on one title, let go on another: nothing.
    head.event(Event::Down(size, NONE), rect, &HEADS);
    assert_eq!(
        head.event(Event::Up((10.0, 10.0), NONE), rect, &HEADS),
        None
    );
    assert_eq!(
        head.event(Event::Up(size, NONE), rect, &HEADS),
        None,
        "the press is spent"
    );
    // Narrow, « Modifié » goes first, then « Taille »; the name stays, taking the room left.
    let spans = ColumnHead::spans(&HEADS, Rect::new(0, 0, 210, 20));
    assert_eq!(
        (spans[0], spans[1], spans[2]),
        (Some((0, 130)), Some((130, 80)), None)
    );
    let spans = ColumnHead::spans(&HEADS, Rect::new(0, 0, 100, 20));
    assert_eq!((spans[0], spans[1], spans[2]), (Some((0, 100)), None, None));
}

const ORDERS: [&str; 3] = ["Nom", "Date", "Taille"];

const BAR_WORDS: BarWords<'static> = BarWords {
    search: "Chercher un fichier",
    views: ("Icônes", "Liste"),
    sizes: ("Plus petites", "Plus grandes"),
};

/// What a bar shows: icons or a list, tiles of `tile`.
fn bar_view(grid: bool, tile: i64) -> BarView<'static> {
    BarView {
        display: true,
        grid,
        tile,
        orders: &ORDERS,
        order: 0,
        tools: &[],
    }
}

/// Plays `events` on `bar` at `rect` showing `view`; gives the last intent that is not `None`.
fn play_bar(
    bar: &mut BrowserBar,
    (text, look): (&Text, &Look),
    (rect, lay): (Rect, BarLay),
    view: &BarView<'_>,
    events: &[Event<'_>],
) -> BarIntent {
    events
        .iter()
        .map(|event| bar.event_bar(*event, (text, look), (rect, lay), (view, &BAR_WORDS)))
        .filter(|intent| *intent != BarIntent::None)
        .last()
        .unwrap_or(BarIntent::None)
}

#[test]
fn a_bar_gives_where_its_parts_lie_and_says_when_what_it_shows_changed() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let lay = (Rect::new(0, 0, 600, look.control), BarLay::Header);
    let both = (&text, &look);
    let view = bar_view(true, 96);
    let mut bar = BrowserBar::new(64);
    let part = |part| BrowserBar::part_rect(both, lay, &view, part);
    let (Some(larger), Some(smaller)) = (part(BarPart::Larger), part(BarPart::Smaller)) else {
        panic!("a wide bar shows its sizes");
    };
    assert_eq!(part(BarPart::More), None, "nothing folded");
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &click(Rect::middle(larger))),
        BarIntent::Tile(120)
    );
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &click(Rect::middle(smaller))),
        BarIntent::Tile(72)
    );
    let seen = |bar: &mut BrowserBar, event| bar.event_seen(event, both, lay, (&view, &BAR_WORDS));
    let over = Rect::middle(larger);
    assert!(seen(&mut bar, Event::Move(over, NONE)).1, "lit");
    assert_eq!(
        seen(&mut bar, Event::Move(over, NONE)),
        (BarIntent::None, false)
    );
    let search = Rect::middle(part(BarPart::Search).unwrap_or_default());
    assert!(seen(&mut bar, Event::Move(search, NONE)).1, "unlit");
    assert_eq!(
        seen(&mut bar, Event::Move(search, NONE)),
        (BarIntent::None, false)
    );
}

#[test]
fn a_bar_in_a_line_of_title_keeps_the_gap_of_a_row_between_every_two_parts() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let lay = (Rect::new(0, 0, 600, look.control), BarLay::Header);
    let view = bar_view(true, 96);
    let part = |part| BrowserBar::part_rect((&text, &look), lay, &view, part).unwrap_or_default();
    let line = [
        BarPart::Order,
        BarPart::View(true),
        BarPart::View(false),
        BarPart::Smaller,
        BarPart::Larger,
    ]
    .map(part);
    for pair in line.windows(2) {
        assert_eq!(pair[1].x - pair[0].right(), look.gap, "{pair:?}");
    }
    assert_eq!(line[4].right(), 600, "the last part at the end of the bar");
    // Icons and list: two buttons of a glyph, apart, each the side of a control.
    assert_eq!((line[1].w, line[2].w), (look.control, look.control));
}

#[test]
fn the_bubble_of_a_search_hangs_from_its_field_and_not_from_its_button_that_clears() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let lay = (Rect::new(0, 0, 600, look.control), BarLay::Header);
    let both = (&text, &look);
    let view = bar_view(true, 96);
    let mut bar = BrowserBar::new(64);
    let search = BrowserBar::part_rect(both, lay, &view, BarPart::Search).unwrap_or_default();
    let tip = |bar: &BrowserBar, point| bar.search_tip_at(both, lay, (&view, point));
    assert_eq!(tip(&bar, Rect::middle(search)), Some(search));
    let [down, up] = click(Rect::middle(search));
    play_bar(&mut bar, both, lay, &view, &[down, up, Event::Text("sol")]);
    let clear = (
        (search.right() - look.field_padding / 2 - look.glyph_row / 2) as f32,
        Rect::middle(search).1,
    );
    assert_eq!(tip(&bar, clear), None, "not over its button that clears");
    assert_eq!(
        tip(&bar, Rect::middle(search)),
        Some(search),
        "over the words"
    );
    let order = BrowserBar::part_rect(both, lay, &view, BarPart::Order).unwrap_or_default();
    assert_eq!(tip(&bar, Rect::middle(order)), None, "nor over the order");
}

/// A caller's tools as the file browser's: one that never folds and one that folds at 3
/// before the search, a switch that folds at 2 after it; none plays yet.
const CALLER_TOOLS: [BarTool<'static>; 3] = [
    BarTool {
        icon: Icon::Plus,
        label: "",
        end: false,
        folds: None,
        tick: None,
        disabled: true,
    },
    BarTool {
        icon: Icon::ArrowLeft,
        label: "Précédent",
        end: false,
        folds: Some(3),
        tick: None,
        disabled: true,
    },
    BarTool {
        icon: Icon::EyeOff,
        label: "Corbeille",
        end: true,
        folds: Some(2),
        tick: Some(false),
        disabled: true,
    },
];

#[test]
fn a_bar_keeps_the_places_of_its_callers_tools_and_folds_them_one_rank_after_another() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let both = (&text, &look);
    let view = BarView {
        tools: &CALLER_TOOLS,
        ..bar_view(true, 96)
    };
    let step = look.control + look.gap;
    let lay = (Rect::new(0, 0, 900, look.control), BarLay::Header);
    let part = |part| BrowserBar::part_rect(both, lay, &view, part);
    let (Some(add), Some(back), Some(eye), Some(order), Some(search)) = (
        part(BarPart::Tool(0)),
        part(BarPart::Tool(1)),
        part(BarPart::Tool(2)),
        part(BarPart::Order),
        part(BarPart::Search),
    ) else {
        panic!("a wide bar shows every tool and its order");
    };
    // The tools of the start from its start, a gap apart, then the search; the tool of the end
    // after the search, before the order.
    assert_eq!((add.x, add.w, add.h), (0, look.control, look.control));
    assert_eq!(back.x - add.right(), look.gap);
    assert_eq!(search.x, back.right() + look.gap);
    assert!(search.right() + look.gap <= eye.x, "after the search");
    assert_eq!(order.x - eye.right(), look.gap, "the order after it");
    assert_eq!(part(BarPart::More), None, "nothing folded");
    // Narrower and narrower: the order and the sizes, then the eye (2), then back (3), then the
    // views; add never.
    let (_, least) = look.header_search;
    let at = |width: i64, part| {
        let lay = (Rect::new(0, 0, width, look.control), BarLay::Header);
        BrowserBar::part_rect(both, lay, &view, part)
    };
    let shown = |width| {
        [
            BarPart::Tool(0),
            BarPart::Tool(1),
            BarPart::Tool(2),
            BarPart::Order,
            BarPart::View(true),
            BarPart::More,
        ]
        .map(|part| at(width, part).is_some())
    };
    let views = 2 * step;
    assert_eq!(
        shown(least + 2 * step + step + views + step),
        [true, true, true, false, true, true],
        "the order folds first"
    );
    assert_eq!(
        shown(least + 2 * step + views + step),
        [true, true, false, false, true, true],
        "then the eye"
    );
    assert_eq!(
        shown(least + step + views + step),
        [true, false, false, false, true, true],
        "then back"
    );
    assert_eq!(
        shown(least + step + step),
        [true, false, false, false, false, true],
        "then the views; add stays"
    );
    // « ⋯ » lists what folded as it stood on the bar: back and the eye (greyed, passed over),
    // the views, the orders, the sizes.
    let width = least + step + step;
    let lay = (Rect::new(0, 0, width, look.control), BarLay::Header);
    let Some(more) = at(width, BarPart::More) else {
        panic!("« ⋯ » is shown");
    };
    let [press, release] = click(Rect::middle(more));
    let (down, enter) = (Event::Key(Key::Down, NONE), Event::Key(Key::Enter, NONE));
    let mut bar = BrowserBar::new(64);
    let first = [press, release, down, enter];
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &first),
        BarIntent::View(true)
    );
    let third = [press, release, down, down, down, enter];
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &third),
        BarIntent::Order(0)
    );
}

#[test]
fn a_bar_searches_switches_orders_and_sizes_its_tiles_within_their_bounds() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let lay = (Rect::new(0, 0, 600, look.control), BarLay::Header);
    let side = look.control;
    let gap = look.gap;
    let mut bar = BrowserBar::new(64);
    let both = (&text, &look);
    // From the end: larger, smaller, list, icons, each a button a gap apart.
    let larger = (600.0 - side as f32 / 2.0, 10.0);
    let smaller = (larger.0 - (side + gap) as f32, 10.0);
    let list = (smaller.0 - (side + gap) as f32, 10.0);
    let icons = (list.0 - (side + gap) as f32, 10.0);
    let view = bar_view(true, 96);
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &click(larger)),
        BarIntent::Tile(120)
    );
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &click(smaller)),
        BarIntent::Tile(72)
    );
    let (_, least, greatest) = look.tile;
    let top = bar_view(true, greatest);
    assert_eq!(
        play_bar(&mut bar, both, lay, &top, &click(larger)),
        BarIntent::None,
        "at the greatest"
    );
    let bottom = bar_view(true, least);
    assert_eq!(
        play_bar(&mut bar, both, lay, &bottom, &click(smaller)),
        BarIntent::None,
        "at the least"
    );
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &click(list)),
        BarIntent::View(false)
    );
    // The one shown plays nothing; the other plays from a list.
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &click(icons)),
        BarIntent::None
    );
    // In a list, no sizes: the two views at the end.
    let listed = bar_view(false, 96);
    let icons = BrowserBar::part_rect(both, lay, &listed, BarPart::View(true)).unwrap_or_default();
    assert_eq!(icons.right(), 600 - side - gap);
    assert_eq!(
        play_bar(&mut bar, both, lay, &listed, &click(Rect::middle(icons))),
        BarIntent::View(true)
    );
    // The search.
    let [down, up] = click((20.0, 10.0));
    let typed = [down, up, Event::Text("sol")];
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &typed),
        BarIntent::Searched
    );
    assert_eq!(bar.query(), "sol");
    // The order: its button opens the list of orders, the arrows and Enter choose.
    let order = MenuButton::width(&text, &look, ORDERS[0]);
    let switch = 2 * side + gap;
    let order_at = (
        600.0 - (2 * side + 2 * gap + switch + gap + order / 2) as f32,
        10.0,
    );
    let keys = [
        Event::Down(order_at, NONE),
        Event::Up(order_at, NONE),
        Event::Key(Key::Down, NONE),
        Event::Key(Key::Down, NONE),
        Event::Key(Key::Enter, NONE),
    ];
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &keys),
        BarIntent::Order(1)
    );
}

#[test]
fn a_narrow_bar_folds_the_order_and_the_sizes_first_then_the_switch() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let both = (&text, &look);
    let side = look.control;
    let (_, least) = look.header_search;
    let switch = 2 * side + look.gap;
    // Room for the search, the two views and « ⋯ » only.
    let width = least + switch + side + 2 * look.gap;
    let lay = (Rect::new(0, 0, width, look.control), BarLay::Header);
    let more = ((width - side / 2) as f32, 10.0);
    let mut bar = BrowserBar::new(64);
    let down = Event::Key(Key::Down, NONE);
    let enter = Event::Key(Key::Enter, NONE);
    let [press, release] = click(more);
    // Three orders, smaller, larger, no rule between them: the fifth line is « larger ».
    let events = [press, release, down, down, down, down, down, enter];
    assert_eq!(
        play_bar(&mut bar, both, lay, &bar_view(true, 96), &events),
        BarIntent::Tile(120)
    );
    let events = [press, release, down, down, enter];
    assert_eq!(
        play_bar(&mut bar, both, lay, &bar_view(true, 96), &events),
        BarIntent::Order(1)
    );
    // The switch stays out, before « ⋯ ».
    let list = ((width - side - look.gap - 6) as f32, 10.0);
    assert_eq!(
        play_bar(&mut bar, both, lay, &bar_view(true, 96), &click(list)),
        BarIntent::View(false)
    );
    // Narrower: the switch folds too; in a list, no sizes: icons, list, then the orders, as they
    // stood on the bar.
    let lay = (Rect::new(0, 0, least + side, look.control), BarLay::Header);
    let more = ((least + side / 2) as f32, 10.0);
    let [press, release] = click(more);
    let events = [press, release, down, enter];
    assert_eq!(
        play_bar(&mut bar, both, lay, &bar_view(false, 96), &events),
        BarIntent::View(true)
    );
    // Too narrow even for the search: nothing breaks.
    let lay = (Rect::new(0, 0, 3, 2), BarLay::Header);
    play_bar(&mut bar, both, lay, &bar_view(true, 96), &events);
}

/// What the bar of a tree shows: one way only, no switch, no sizes.
fn tree_view() -> BarView<'static> {
    BarView {
        display: false,
        ..bar_view(true, 96)
    }
}

#[test]
fn a_bar_on_its_own_line_grows_its_search_to_its_order_at_the_end_and_folds_nothing() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let both = (&text, &look);
    let view = tree_view();
    let order = MenuButton::width(&text, &look, ORDERS[0]);
    for width in [408, 200, order + look.gap + 4] {
        let rect = Rect::new(20, 6, width, look.control);
        let lay = (rect, BarLay::Inline);
        let part = |part| BrowserBar::part_rect(both, lay, &view, part);
        let (Some(search), Some(at)) = (part(BarPart::Search), part(BarPart::Order)) else {
            panic!("a bar of {width}: its search and its order");
        };
        // The search from the start, the order at the end, a gap of a row between them.
        assert_eq!(
            (search.x, search.y, search.h),
            (rect.x, rect.y, look.control)
        );
        assert_eq!((at.right(), at.w), (rect.right(), order), "{width}");
        assert_eq!(search.right() + look.gap, at.x, "{width}");
        // Shown one way: no switch, no sizes; on its own line: nothing folds.
        for gone in [
            BarPart::View(true),
            BarPart::View(false),
            BarPart::Smaller,
            BarPart::Larger,
            BarPart::More,
        ] {
            assert_eq!(part(gone), None, "{width}: {gone:?}");
        }
    }
    // Its order plays from its button, its search from what is typed.
    let rect = Rect::new(20, 6, 408, look.control);
    let lay = (rect, BarLay::Inline);
    let mut bar = BrowserBar::new(64);
    let at = BrowserBar::part_rect(both, lay, &view, BarPart::Order).unwrap_or_default();
    let keys = [
        Event::Down(Rect::middle(at), NONE),
        Event::Up(Rect::middle(at), NONE),
        Event::Key(Key::Down, NONE),
        Event::Key(Key::Down, NONE),
        Event::Key(Key::Enter, NONE),
    ];
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &keys),
        BarIntent::Order(1)
    );
    let [down, up] = click((40.0, 20.0));
    let typed = [down, up, Event::Text("Light")];
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &typed),
        BarIntent::Searched
    );
    assert_eq!(bar.query(), "Light");
}

#[test]
fn a_bar_in_a_title_that_shows_one_way_folds_only_its_order() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let both = (&text, &look);
    let view = tree_view();
    let (_, least) = look.header_search;
    let side = look.control;
    // Room for the search and « ⋯ » only: the order folds; there is no switch to fold.
    let lay = (Rect::new(0, 0, least + side, look.control), BarLay::Header);
    let part = |part| BrowserBar::part_rect(both, lay, &view, part);
    assert_eq!(
        (part(BarPart::Order), part(BarPart::View(true))),
        (None, None)
    );
    let Some(more) = part(BarPart::More) else {
        panic!("its order folded into « ⋯ »");
    };
    let mut bar = BrowserBar::new(64);
    let [press, release] = click(Rect::middle(more));
    let down = Event::Key(Key::Down, NONE);
    let enter = Event::Key(Key::Enter, NONE);
    // The three orders alone, no rule after them: the third is the last line.
    let events = [press, release, down, down, down, enter];
    assert_eq!(
        play_bar(&mut bar, both, lay, &view, &events),
        BarIntent::Order(2)
    );
}

#[test]
fn the_menu_of_what_folded_opens_as_the_pointer_comes_over_it_and_the_order_waits_for_a_click() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let both = (&text, &look);
    let view = tree_view();
    // On its own line: the order, a list, at the end.
    let inline = (Rect::new(20, 6, 408, look.control), BarLay::Inline);
    let Some(order) = BrowserBar::part_rect(both, inline, &view, BarPart::Order) else {
        panic!("the order is shown");
    };
    let mut bar = BrowserBar::new(64);
    let opened = |bar: &BrowserBar, lay| {
        bar.surface(both, lay, (&view, &BAR_WORDS))
            .map(|surface| surface.anchor)
    };
    play_bar(
        &mut bar,
        both,
        inline,
        &view,
        &[Event::Move(Rect::middle(order), NONE)],
    );
    assert_eq!(
        opened(&bar, inline),
        None,
        "the order opens at a click only"
    );
    // In a title with room for its search only: « ⋯ ».
    let (_, least) = look.header_search;
    let header = (
        Rect::new(0, 0, least + look.control, look.control),
        BarLay::Header,
    );
    let Some(more) = BrowserBar::part_rect(both, header, &view, BarPart::More) else {
        panic!("« ⋯ » is shown");
    };
    play_bar(
        &mut bar,
        both,
        header,
        &view,
        &[Event::Move(Rect::middle(more), NONE)],
    );
    assert_eq!(
        opened(&bar, header),
        Some(more),
        "« ⋯ » opens with no click"
    );
}

#[test]
fn in_a_title_the_search_keeps_its_width() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let both = (&text, &look);
    let rect = Rect::new(0, 0, 900, look.control);
    let (wide, _) = look.header_search;
    let past = ((wide + 10) as f32, 10.0);
    let [down, up] = click(past);
    let typed = [down, up, Event::Text("sol")];
    let mut bar = BrowserBar::new(64);
    let view = bar_view(true, 96);
    assert_eq!(
        play_bar(&mut bar, both, (rect, BarLay::Header), &view, &typed),
        BarIntent::None
    );
}

#[test]
fn a_name_not_saved_keeps_the_room_of_its_mark_and_gives_way_itself() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let mut canvas = canvas(400, 40);
    let name = "Niveau principal de la démonstration";
    let saved = draw_document_name(
        &mut canvas,
        (&text, &look),
        ((0, 10), 400),
        (name, false, look.text),
    );
    let unsaved = draw_document_name(
        &mut canvas,
        (&text, &look),
        ((0, 10), 400),
        (name, true, look.text),
    );
    assert_eq!(unsaved, saved + look.modified_mark + look.gap / 2);
    // Narrow: the name is cut, the mark stays whole within the room.
    canvas.fill(0, 0, 400, 40, look.panel);
    let room = 120;
    let end = draw_document_name(
        &mut canvas,
        (&text, &look),
        ((0, 10), room),
        (name, true, look.text),
    );
    assert!(end <= room, "{end} over {room}");
    let marked = |mut columns: std::ops::Range<i64>| {
        columns.any(|x| (0..40).any(|y| canvas.pixel(x, y) == Some(look.warning)))
    };
    assert!(marked(0..room), "the mark is drawn within the room");
    assert!(!marked(room..400), "nothing of the mark past the room");
}

/// The words of the line of alert under a refused field of the forms of these tests.
const REFUSAL: &str = "Valeur invalide.";

const FIELDS: [FormField<'static>; 4] = [
    FormField {
        name: "Ombres",
        kind: FormKind::Switch,
        required: false,
        default: FormValue::On(true),
        unbuilt: false,
        tool: None,
    },
    FormField {
        name: "Intensité",
        kind: FormKind::Number(NumberSpec::new(0.1, 1).within(0.0, 10.0)),
        required: false,
        default: FormValue::Number(1.0),
        unbuilt: false,
        tool: None,
    },
    FormField {
        name: "Graine",
        kind: FormKind::Number(NumberSpec::new(1.0, 0)),
        required: false,
        default: FormValue::Number(0.0),
        unbuilt: false,
        tool: None,
    },
    FormField {
        name: "Nom",
        kind: FormKind::Text(32, 1),
        required: true,
        default: FormValue::Text(""),
        unbuilt: false,
        tool: None,
    },
];

/// A field the engine cannot apply yet is greyed and played by nothing: a click on its number
/// and a key typed leave its value as it was.
#[test]
fn a_field_not_developed_yet_is_played_by_nothing() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = (Rect::new(0, 0, 400, 200), 0);
    let mut fields = FIELDS;
    fields[1].unbuilt = true;
    let mut form = Form::new(&fields, &[], &look);
    let number = Rect::middle(form_line(&look, 1).control);
    assert_eq!(
        form.cursor_at((&text, &look), rect, (&fields, number)),
        Cursor::NotAllowed
    );
    for event in click(number).into_iter().chain([Event::Text("7")]) {
        assert_eq!(
            form.event_form(event, (&text, &look), rect, &fields),
            FormIntent::None
        );
    }
    assert_eq!(form.value(1), Some(FormValue::Number(1.0)));
}

/// The pointer over the field of a color of a form says the part it is over, as the form asks it
/// with no motion given to the field: the bar of text over its value in hexadecimal, the hand over
/// its swatch, before any click and after one in its value.
#[test]
fn the_pointer_over_the_color_of_a_form_says_its_part_with_no_motion_given_to_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = (Rect::new(0, 0, 400, 200), 0);
    let fields = [FormField {
        name: "Teinte",
        kind: FormKind::Colour,
        required: false,
        default: FormValue::Colour(crate::canvas::rgb(10, 20, 30)),
        unbuilt: false,
        tool: None,
    }];
    let mut form = Form::new(&fields, &[], &look);
    let control = form_line(&look, 0).control;
    let middle = (control.y + control.h / 2) as f32;
    let swatch = ((control.x + look.swatch.0 / 2) as f32, middle);
    let value = ((control.x + look.swatch.0 + look.gap + 4) as f32, middle);
    let over = |form: &Form, point| form.cursor_at((&text, &look), rect, (&fields, point));
    assert_eq!(over(&form, value), Cursor::Text, "before any click");
    assert_eq!(over(&form, swatch), Cursor::Pointer);
    for event in click(value) {
        form.event_form(event, (&text, &look), rect, &fields);
    }
    assert_eq!(
        over(&form, swatch),
        Cursor::Pointer,
        "after a click in its value"
    );
    assert_eq!(over(&form, value), Cursor::Text);
}

/// The control of the line `index` of a form 400 wide at the scale 1, and its line.
fn form_line(look: &Look, index: i64) -> PropertyLine {
    let y = index * (look.control + look.gap);
    PropertyLine::at(look, Rect::new(0, y, 400, look.control))
}

/// The line of the prompt of the generation at the top of a form 400 wide: its name over its box
/// of four lines.
fn prompt_line(look: &Look, text: &Text) -> PropertyLine {
    let name = text.line_height(look.form_style);
    let area = 4 * text.line_height(look.field_style) + 2 * TextField::lines_rise(look);
    PropertyLine::stacked(Rect::new(0, 0, 400, name), (look.gap, area))
}

/// The fields of the form of a generation, as the editor's model of example declares them (its
/// words in French): the prompt, a box of four lines that holds 512 bytes, then the size of the
/// image, the steps and the seed.
fn generation_fields() -> [FormField<'static>; 5] {
    let side = FormKind::Number(NumberSpec::new(64.0, 0).within(256.0, 2048.0));
    let field = |name, kind, required, default| FormField {
        name,
        kind,
        required,
        default,
        unbuilt: false,
        tool: None,
    };
    [
        field("Invite", FormKind::Text(512, 4), true, FormValue::Text("")),
        field("Largeur (px)", side, false, FormValue::Number(1024.0)),
        field("Hauteur (px)", side, false, FormValue::Number(1024.0)),
        field(
            "Étapes",
            FormKind::Number(NumberSpec::new(1.0, 0).within(1.0, 50.0)),
            false,
            FormValue::Number(28.0),
        ),
        field(
            "Graine",
            FormKind::Number(NumberSpec::new(1.0, 0).within(0.0, 4_294_967_295.0)),
            false,
            FormValue::Number(0.0),
        ),
    ]
}

/// The prompt of the generation, as the web editor's (`LongText`, a stacked `PropertyRow` over a
/// `TextArea` of four rows): its name above its box, muted; its box the width of the line, four
/// lines high, with no button that puts back its default; Enter breaks a line and sends nothing;
/// the arrows up and down move from line to line; a click on a line puts the caret on it.
#[test]
fn the_prompt_stands_under_its_name_on_four_lines_and_enter_breaks_a_line() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = (Rect::new(0, 0, 400, 600), 0);
    let fields = generation_fields();
    let line = prompt_line(&look, &text);
    let prompt = line.control;
    assert_eq!((prompt.x, prompt.w), (0, 400), "the width of the line");
    let mut form = Form::new(&fields, &[], &look);
    let mut drawn = canvas(400, 600);
    form.draw(&mut drawn, (&text, &look), rect, (&fields, REFUSAL));
    let (name, blank) = (line.label, canvas(400, 600));
    let inked = (name.x..name.x + 60)
        .any(|x| (name.y..name.bottom()).any(|y| drawn.pixel(x, y) != blank.pixel(x, y)));
    assert!(inked, "its name above its box");
    assert_eq!(
        drawn.pixel(prompt.x + prompt.w / 2, prompt.bottom() - 1),
        Some(look.field_edge),
        "its box four lines high"
    );
    let end = ((prompt.right() - 2) as f32, Rect::middle(prompt).1);
    assert_eq!(
        form.cursor_at((&text, &look), rect, (&fields, end)),
        Cursor::Text
    );
    let play = |form: &mut Form, event| form.event_form(event, (&text, &look), rect, &fields);
    for event in click(Rect::middle(prompt)) {
        play(&mut form, event);
    }
    play(&mut form, Event::Text("un"));
    assert_eq!(
        play(&mut form, Event::Key(Key::Enter, NONE)),
        FormIntent::Changed(0),
        "a line broken, nothing sent"
    );
    play(&mut form, Event::Text("chat noir"));
    play(&mut form, Event::Key(Key::Up, NONE));
    play(&mut form, Event::Text("e"));
    assert_eq!(form.value(0), Some(FormValue::Text("une\nchat noir")));
    play(&mut form, Event::Key(Key::Down, NONE));
    play(&mut form, Event::Key(Key::End, NONE));
    play(&mut form, Event::Text("!"));
    assert_eq!(form.value(0), Some(FormValue::Text("une\nchat noir!")));
    // A click at the start of the first line puts the caret there.
    let inner_left = (prompt.x + look.input_padding) as f32;
    let first = prompt.y + TextField::lines_rise(&look) + text.line_height(look.field_style) / 2;
    for event in click((inner_left, first as f32)) {
        play(&mut form, event);
    }
    play(&mut form, Event::Text(">"));
    assert_eq!(form.value(0), Some(FormValue::Text(">une\nchat noir!")));
}

#[test]
fn a_form_bounds_its_numbers_takes_the_default_for_a_value_of_another_kind_and_shows_what_is_missing()
 {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = (Rect::new(0, 0, 400, 600), 0);
    // A default past its bounds, a value given of another kind, a name required left empty.
    let fields = [
        FormField {
            default: FormValue::Number(50.0),
            ..FIELDS[1]
        },
        FormField {
            default: FormValue::Text("pas un nombre"),
            ..FIELDS[2]
        },
        FIELDS[3],
    ];
    let mut form = Form::new(
        &fields,
        &[FormValue::Number(70.0), FormValue::Text("7")],
        &look,
    );
    assert_eq!(
        form.value(0),
        Some(FormValue::Number(10.0)),
        "within its bounds"
    );
    assert_eq!(
        form.value(1),
        Some(FormValue::Number(0.0)),
        "a text for a number: the empty number"
    );
    // At its default, bounded: the button that puts it back has nothing to put back.
    let reset = Rect::middle(form_line(&look, 0).action(&look, 1));
    for event in click(reset) {
        assert_eq!(
            form.event_form(event, (&text, &look), rect, &fields),
            FormIntent::None
        );
    }
    // The name required is empty: typed in, emptied and left, it says nothing; Enter in it tries
    // the sending, which it refuses: a line of alert under it; typed in again, the line goes and
    // Enter sends.
    let name = form_line(&look, 2).control;
    let alerted = |form: &mut Form| {
        let mut drawn = canvas(400, 200);
        form.draw(&mut drawn, (&text, &look), rect, (&fields, REFUSAL));
        danger_within(&drawn, &look, Rect::new(0, 0, 400, 200))
    };
    let typed = [Event::Text("a"), Event::Key(Key::Backspace, NONE)];
    for event in click(Rect::middle(name)).into_iter().chain(typed) {
        let _ = form.event_form(event, (&text, &look), rect, &fields);
    }
    let _ = form.event_form(Event::FocusLost, (&text, &look), rect, &fields);
    assert!(!alerted(&mut form), "emptied and left, before any sending");
    let enter = Event::Key(Key::Enter, NONE);
    for event in click(Rect::middle(name)) {
        let _ = form.event_form(event, (&text, &look), rect, &fields);
    }
    assert_eq!(
        form.event_form(enter, (&text, &look), rect, &fields),
        FormIntent::Committed(2),
        "refused: not sent"
    );
    assert!(alerted(&mut form), "refused once a sending was tried");
    for event in click(Rect::middle(name))
        .into_iter()
        .chain([Event::Text("Ana")])
    {
        let _ = form.event_form(event, (&text, &look), rect, &fields);
    }
    assert!(!alerted(&mut form), "filled: accepted at once");
    assert_eq!(
        form.event_form(enter, (&text, &look), rect, &fields),
        FormIntent::Sent
    );
}

/// Whether a pixel of `rect` of `canvas` is in the color of danger.
fn danger_within(canvas: &Canvas, look: &Look, rect: Rect) -> bool {
    (rect.y..rect.bottom())
        .any(|y| (rect.x..rect.right()).any(|x| canvas.pixel(x, y) == Some(look.danger)))
}

/// The prompt of the generation, required and empty, as the form of the panel declares it, as the
/// web editor's form: nothing refused before a sending is tried (shown, focused, typed in, emptied
/// and left, its edge is a field's, no word of alert); a sending tried, a line of alert in the
/// color of danger under its line, from the start of its name, its edge still a field's and the
/// lines under it moved down by the room of the alert; typed in, the alert goes at once.
#[test]
fn the_prompt_of_the_generation_says_it_is_refused_under_it_only_once_a_sending_was_tried() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = (Rect::new(0, 0, 400, 600), 0);
    // The panel's fields, played as they will be once the engine generates.
    let fields = generation_fields();
    let prompt_line = prompt_line(&look, &text);
    let prompt = prompt_line.control;
    // The lines under it lie lower by what its name and its box take past a control.
    let lift = prompt_line.whole().h - look.control;
    assert!(fields[0].required && fields[0].default == FormValue::Text(""));
    let mut form = Form::new(&fields, &[], &look);
    let drawn = |form: &mut Form| {
        let mut drawn = canvas(400, 600);
        form.draw(&mut drawn, (&text, &look), rect, (&fields, REFUSAL));
        drawn
    };
    let edge = |form: &mut Form| drawn(form).pixel(prompt.x + prompt.w / 2, prompt.y);
    let play = |form: &mut Form, event| {
        let _ = form.event_form(event, (&text, &look), rect, &fields);
    };
    let whole = Rect::new(0, 0, 400, 600);
    assert_eq!(edge(&mut form), Some(look.field_edge), "shown");
    for event in click(Rect::middle(prompt)) {
        play(&mut form, event);
    }
    assert_eq!(edge(&mut form), Some(look.text), "focused, nothing typed");
    play(&mut form, Event::Text("un chat"));
    play(&mut form, Event::Key(Key::Letter('a'), COMMAND));
    play(&mut form, Event::Key(Key::Backspace, NONE));
    play(&mut form, Event::FocusLost);
    assert_eq!(edge(&mut form), Some(look.field_edge), "emptied, then left");
    assert!(
        !danger_within(&drawn(&mut form), &look, whole),
        "no alert before a sending"
    );
    let height = form.height((&text, &look), &fields);
    // The sending tried, from the panel's button.
    assert!(!form.send(&fields));
    let shown = drawn(&mut form);
    let under = text.line_height(look.menu_style) + look.gap;
    let alert = Rect::new(0, prompt.bottom() + look.gap, 200, under - look.gap);
    assert!(
        !danger_within(&shown, &look, prompt),
        "the alert under the box, not in it"
    );
    assert!(
        danger_within(&shown, &look, alert),
        "the line of alert under the prompt"
    );
    assert_eq!(
        shown.pixel(prompt.x + prompt.w / 2, prompt.y),
        Some(look.field_edge)
    );
    assert_eq!(form.height((&text, &look), &fields), height + under);
    // The second line, moved down by the room of the alert: its number under the pointer there.
    let second = form_line(&look, 1).control;
    let number = (
        (second.right() - 4) as f32,
        (second.y + lift + under + second.h / 2) as f32,
    );
    assert_eq!(
        form.cursor_at((&text, &look), rect, (&fields, number)),
        Cursor::ResizeHorizontal
    );
    for event in click(Rect::middle(prompt))
        .into_iter()
        .chain([Event::Text("un chat")])
    {
        play(&mut form, event);
    }
    assert!(
        !danger_within(&drawn(&mut form), &look, whole),
        "accepted at once"
    );
    assert!(form.send(&fields));
}

#[test]
fn a_form_draws_each_field_with_its_control_and_puts_back_its_default() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = (Rect::new(0, 0, 400, 600), 0);
    let mut form = Form::new(&FIELDS, &[], &look);
    let play = |form: &mut Form, event| form.event_form(event, (&text, &look), rect, &FIELDS);
    let clicked = |form: &mut Form, point| {
        let [down, up] = click(point);
        let first = play(form, down);
        let second = play(form, up);
        if second == FormIntent::None {
            first
        } else {
            second
        }
    };
    // The switch, then its default back by the button at the end of its line.
    let switch = form_line(&look, 0);
    let at = Checkbox::at_start(&look, switch.control);
    assert_eq!(
        clicked(&mut form, Rect::middle(at)),
        FormIntent::Committed(0)
    );
    assert_eq!(form.value(0), Some(FormValue::On(false)));
    let reset = switch.action(&look, 1);
    assert_eq!(
        clicked(&mut form, Rect::middle(reset)),
        FormIntent::Committed(0)
    );
    assert_eq!(form.value(0), Some(FormValue::On(true)));
    // A bounded number is the box of a slider: dragged to its middle, the middle, given once at
    // the release; nothing given while it moves.
    let intensity = form_line(&look, 1).control;
    let from = ((intensity.x + 2) as f32, Rect::middle(intensity).1);
    assert_eq!(play(&mut form, Event::Down(from, NONE)), FormIntent::None);
    assert_eq!(
        play(&mut form, Event::Move(Rect::middle(intensity), NONE)),
        FormIntent::None
    );
    assert_eq!(
        play(&mut form, Event::Up(Rect::middle(intensity), NONE)),
        FormIntent::Committed(1)
    );
    let Some(FormValue::Number(value)) = form.value(1) else {
        panic!("a number");
    };
    assert!((value - 5.0).abs() <= 0.1, "{value}");
    // An unbounded number has none: its whole control is typed.
    let seed = form_line(&look, 2).control;
    let start = ((seed.x + 6) as f32, Rect::middle(seed).1);
    clicked(&mut form, start);
    play(&mut form, Event::Key(Key::Letter('a'), COMMAND));
    play(&mut form, Event::Text("42"));
    assert_eq!(
        play(&mut form, Event::Key(Key::Enter, NONE)),
        FormIntent::Committed(2)
    );
    assert_eq!(form.value(2), Some(FormValue::Number(42.0)));
    // A line of text: Enter makes it final and, the form accepted, asks for it to be sent.
    clicked(&mut form, Rect::middle(form_line(&look, 3).control));
    play(&mut form, Event::Text("Sol"));
    assert_eq!(
        play(&mut form, Event::Key(Key::Enter, NONE)),
        FormIntent::Sent
    );
    assert_eq!(form.value(3), Some(FormValue::Text("Sol")));
}

/// The box of a slider, as the web editor's (`SliderBox`, 04839057): one frame of a field, its
/// value written at its start, behind it a lighter fill from its start edge to the share of the
/// value, no rail and no thumb; a click without moving types it; a run of arrows is one gesture,
/// given once by the next other event; Home and End its bounds, a page key ten steps.
#[test]
fn a_bounded_number_is_one_box_filled_to_its_share_typed_at_a_click_and_stepped_as_one_gesture() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = (Rect::new(0, 0, 400, 600), 0);
    // Intensity at 2.5 of 0 to 10: a quarter filled.
    let mut form = Form::new(
        &FIELDS,
        &[FormValue::On(true), FormValue::Number(2.5)],
        &look,
    );
    let control = form_line(&look, 1).control;
    let mut drawn = canvas(400, 600);
    form.draw(&mut drawn, (&text, &look), rect, (&FIELDS, ""));
    let quarter = control.x + control.w / 4;
    let low = control.y + control.h - look.edge - 2;
    assert_eq!(
        drawn.pixel(quarter - 4, low),
        Some(look.elevated),
        "filled to its share"
    );
    assert_eq!(
        drawn.pixel(quarter + 4, low),
        Some(look.surface),
        "the rest of the box"
    );
    assert_eq!(
        drawn.pixel(control.x + control.w / 2, control.y),
        Some(look.field_edge)
    );
    let play = |form: &mut Form, event| form.event_form(event, (&text, &look), rect, &FIELDS);
    // A click without moving: the value typed.
    for event in click(Rect::middle(control)) {
        assert_eq!(play(&mut form, event), FormIntent::None);
    }
    let over = form.cursor_at((&text, &look), rect, (&FIELDS, Rect::middle(control)));
    assert_eq!(over, Cursor::Text, "typed");
    assert_eq!(
        play(&mut form, Event::Key(Key::Escape, NONE)),
        FormIntent::Cancelled(1)
    );
    // Three arrows held: shown as they come, one gesture given once.
    for _ in 0..3 {
        assert_eq!(
            play(&mut form, Event::Key(Key::Right, NONE)),
            FormIntent::Changed(1)
        );
    }
    assert_eq!(form.value(1), Some(FormValue::Number(2.8)));
    assert_eq!(play(&mut form, Event::FocusLost), FormIntent::Committed(1));
    assert_eq!(
        play(&mut form, Event::FocusLost),
        FormIntent::None,
        "given once"
    );
    play(&mut form, Event::Key(Key::End, NONE));
    assert_eq!(form.value(1), Some(FormValue::Number(10.0)));
    play(&mut form, Event::Key(Key::PageDown, NONE));
    assert_eq!(form.value(1), Some(FormValue::Number(9.0)));
}

/// In a language written from right to left the box of a slider runs from its right edge, as the
/// web editor's (`SliderBox`, `insetInlineStart`): its fill grows from there, a drag reads the
/// value from there, the left arrow grows it.
#[test]
fn a_slider_box_written_from_right_to_left_fills_from_its_right_edge() {
    let (mut look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    look.right_to_left = true;
    let rect = (Rect::new(0, 0, 400, 600), 0);
    let mut form = Form::new(
        &FIELDS,
        &[FormValue::On(true), FormValue::Number(2.5)],
        &look,
    );
    let control = form_line(&look, 1).control;
    let mut drawn = canvas(400, 600);
    form.draw(&mut drawn, (&text, &look), rect, (&FIELDS, ""));
    let quarter = control.right() - control.w / 4;
    let low = control.y + control.h - look.edge - 2;
    assert_eq!(drawn.pixel(quarter + 4, low), Some(look.elevated), "filled");
    assert_eq!(drawn.pixel(quarter - 4, low), Some(look.surface), "rest");
    let play = |form: &mut Form, event| form.event_form(event, (&text, &look), rect, &FIELDS);
    // Focused by a click, its typing given up.
    for event in click(Rect::middle(control)) {
        play(&mut form, event);
    }
    play(&mut form, Event::Key(Key::Escape, NONE));
    play(&mut form, Event::Key(Key::Left, NONE));
    assert_eq!(form.value(1), Some(FormValue::Number(2.6)), "left grows it");
    play(&mut form, Event::Key(Key::Right, NONE));
    assert_eq!(form.value(1), Some(FormValue::Number(2.5)));
    // A drag to a tenth of the box from its right edge: a tenth of the bounds.
    let from = control.middle();
    let y = from.1;
    let to = ((control.right() - control.w / 10) as f32, y);
    for event in drag(from, to, NONE) {
        play(&mut form, event);
    }
    assert_eq!(form.value(1), Some(FormValue::Number(1.0)));
}

/// The far end of a span a switch opens (the last stage of the HLOD with « At any distance »):
/// while the switch is on, it reads its word, « infinite », and is typed nowhere; off, its number.
#[test]
fn a_span_opened_by_its_switch_reads_its_word_at_its_far_end_and_takes_nothing_there() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let fields = [
        FormField {
            name: "À l’infini",
            kind: FormKind::Switch,
            required: false,
            default: FormValue::On(false),
            unbuilt: false,
            tool: None,
        },
        FormField {
            name: "HLOD loin",
            kind: FormKind::Span(
                NumberSpec::new(1.0, 0).within(0.0, 20_000.0),
                ["de", "à", "m"],
            ),
            required: false,
            default: FormValue::Span(2048.0, 4096.0),
            unbuilt: false,
            tool: None,
        },
    ];
    let rect = (Rect::new(0, 0, 400, 200), 0);
    let mut form = Form::new(&fields, &[], &look);
    form.set_open_end(Some((0, 1, "infinie")));
    let span = form_line(&look, 1).control;
    let far = ((span.x + span.w * 3 / 4) as f32, Rect::middle(span).1);
    let far_half = Rect::new(span.x + span.w / 2, span.y, span.w / 2, span.h);
    let cursor = |form: &Form| form.cursor_at((&text, &look), rect, (&fields, far));
    let drawn = |form: &mut Form| {
        let mut drawn = canvas(400, 200);
        form.draw(&mut drawn, (&text, &look), rect, (&fields, ""));
        drawn
    };
    assert_eq!(cursor(&form), Cursor::ResizeHorizontal, "off: its number");
    let off = drawn(&mut form);
    let switch = Checkbox::at_start(&look, form_line(&look, 0).control);
    for event in click(Rect::middle(switch)) {
        form.event_form(event, (&text, &look), rect, &fields);
    }
    assert_eq!(form.value(0), Some(FormValue::On(true)));
    assert_eq!(cursor(&form), Cursor::Default, "on: typed nowhere");
    let on = drawn(&mut form);
    let changed = (far_half.x..far_half.right())
        .any(|x| (far_half.y..far_half.bottom()).any(|y| on.pixel(x, y) != off.pixel(x, y)));
    assert!(changed, "its word in place of its number");
}

#[test]
fn a_form_gives_back_the_end_of_the_field_left_and_escape_as_a_cancel() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = (Rect::new(0, 0, 400, 600), 0);
    let mut form = Form::new(&FIELDS, &[], &look);
    let play = |form: &mut Form, event| form.event_form(event, (&text, &look), rect, &FIELDS);
    // A name typed, then a press on another line: the name is final, never lost.
    for event in click(Rect::middle(form_line(&look, 3).control)) {
        play(&mut form, event);
    }
    play(&mut form, Event::Text("Sol"));
    let seed = form_line(&look, 2).control;
    let start = ((seed.x + 6) as f32, Rect::middle(seed).1);
    assert_eq!(
        play(&mut form, Event::Down(start, NONE)),
        FormIntent::Committed(3)
    );
    play(&mut form, Event::Up(start, NONE));
    // A number typed then Escape: put back, a cancel, never a step of undo.
    play(&mut form, Event::Key(Key::Letter('a'), COMMAND));
    assert_eq!(play(&mut form, Event::Text("42")), FormIntent::Changed(2));
    assert_eq!(
        play(&mut form, Event::Key(Key::Escape, NONE)),
        FormIntent::Cancelled(2)
    );
    assert_eq!(form.value(2), Some(FormValue::Number(0.0)));
    // A text typed then Escape: the same.
    for event in click(Rect::middle(form_line(&look, 3).control)) {
        play(&mut form, event);
    }
    play(&mut form, Event::Text("x"));
    assert_eq!(
        play(&mut form, Event::Key(Key::Escape, NONE)),
        FormIntent::Cancelled(3)
    );
}

#[test]
fn a_form_draws_again_without_allocating_and_nothing_out_of_its_rect() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        text(2.0),
    );
    let rect = (Rect::new(0, 0, 800, 3 * (look.control + look.gap)), 0);
    let values = [FormValue::On(false), FormValue::Number(3.5)];
    let mut form = Form::new(&FIELDS, &values, &look);
    let mut canvas = canvas(800, 900);
    form.draw(&mut canvas, (&text, &look), rect, (&FIELDS, REFUSAL));
    // The fourth line lies out of view: nothing of it shows (the clip hides it; that the lines out
    // of view are not even drawn is not seen here).
    let below = 3 * (look.control + look.gap);
    let drawn = (0..800).any(|x| canvas.pixel(x, below + look.control / 2) != Some([0, 0, 0, 0]));
    assert!(!drawn, "a line out of view shows");
    let counted = allocation_counter::measure(|| {
        form.draw(&mut canvas, (&text, &look), rect, (&FIELDS, REFUSAL))
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// Models to choose from: five, the third refused; or `many` of the first. It counts the reads.
struct Studio {
    many: usize,
    reads: Cell<usize>,
}

const MODEL_NAMES: [&str; 5] = ["Flux", "Sana", "Kling", "Veo", "Luma"];

impl Models for Studio {
    fn count(&self) -> usize {
        if self.many > 0 {
            self.many
        } else {
            MODEL_NAMES.len()
        }
    }

    fn model(&self, index: usize) -> TileSpec<'_> {
        self.reads.set(self.reads.get() + 1);
        TileSpec {
            kind: (Icon::Sparkle, [180, 120, 240, 255]),
            title: MODEL_NAMES[index % MODEL_NAMES.len()],
            sentence: "Nuage",
        }
    }

    fn refusal(&self, index: usize) -> Option<&str> {
        (self.many == 0 && index == 2).then_some("Votre abonnement ne l'inclut pas.")
    }
}

fn studio(many: usize) -> Studio {
    Studio {
        many,
        reads: Cell::new(0),
    }
}

/// The control of a choice of a model, and the middle of the line `place` of its open list, in
/// the pixels of its surface.
fn model_places(look: &Look) -> (Rect, impl Fn(i64) -> (f32, f32)) {
    let rect = Rect::new(10, 10, 300, look.control);
    let top = look.menu_padding + look.control + look.gap;
    let row = look.tile_row;
    (rect, move |place| {
        (100.0, (top + place * row + row / 2) as f32)
    })
}

/// The size of the surface of the open list of `choice` of `models` under `rect`, `(0, 0)` closed.
fn model_size<M: Models>(choice: &ModelChoice, look: &Look, rect: Rect, models: &M) -> (i64, i64) {
    choice
        .surface(look, rect, models)
        .map_or((0, 0), |surface| surface.size)
}

#[test]
fn a_choice_of_a_model_opens_walks_what_can_be_chosen_and_takes_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, line) = model_places(&look);
    let models = studio(0);
    let mut choice = ModelChoice::new(64);
    // The window that opened it, and its surface.
    let play = |choice: &mut ModelChoice, event| {
        let size = model_size(choice, &look, rect, &models);
        choice.event_field(event, (&text, &look), (rect, &models), size)
    };
    let in_list = |choice: &mut ModelChoice, event| {
        let size = model_size(choice, &look, rect, &models);
        choice.event_surface(event, (&text, &look), &models, size)
    };
    let [down, up] = click(Rect::middle(rect));
    play(&mut choice, down);
    assert_eq!(play(&mut choice, up), ModelIntent::Opened);
    for _ in 0..3 {
        play(&mut choice, Event::Key(Key::Down, NONE));
    }
    assert_eq!(
        play(&mut choice, Event::Key(Key::Enter, NONE)),
        ModelIntent::Chosen(3),
        "the refused one stepped over"
    );
    assert!(!choice.is_open());
    // A search: what holds « l »; the refused « Kling » is stepped over.
    play(&mut choice, Event::Key(Key::Down, NONE));
    play(&mut choice, Event::Text("l"));
    play(&mut choice, Event::Key(Key::Down, NONE));
    play(&mut choice, Event::Key(Key::Down, NONE));
    assert_eq!(
        play(&mut choice, Event::Key(Key::Enter, NONE)),
        ModelIntent::Chosen(4)
    );
    // A click on a refused line does nothing; on another, takes it.
    play(&mut choice, down);
    play(&mut choice, up);
    let [on_refused, off_refused] = click(line(2));
    in_list(&mut choice, on_refused);
    assert_eq!(in_list(&mut choice, off_refused), ModelIntent::None);
    assert!(choice.is_open());
    // Taken at the release, as every line of a list.
    let [press, release] = click(line(1));
    assert_eq!(in_list(&mut choice, press), ModelIntent::None);
    assert_eq!(in_list(&mut choice, release), ModelIntent::Chosen(1));
    // Escape, or a press in the window that opened it, closes.
    play(&mut choice, down);
    play(&mut choice, up);
    assert_eq!(
        play(&mut choice, Event::Key(Key::Escape, NONE)),
        ModelIntent::Closed
    );
    play(&mut choice, down);
    play(&mut choice, up);
    assert_eq!(
        play(&mut choice, Event::Down((790.0, 790.0), NONE)),
        ModelIntent::Closed
    );
    assert!(!choice.is_open());
}

#[test]
fn a_long_list_of_models_reads_only_its_lines_in_view_and_draws_again_without_allocating() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, _) = model_places(&look);
    let models = studio(5_000);
    let mut choice = ModelChoice::new(64);
    choice.event_field(
        Event::Key(Key::Down, NONE),
        (&text, &look),
        (rect, &models),
        (0, 0),
    );
    let size = model_size(&choice, &look, rect, &models);
    let mut canvas = canvas(800, 800);
    let mut list = super::test_kit::canvas(size.0 as u32, size.1 as u32);
    let draw = |canvas: &mut Canvas, list: &mut Canvas, choice: &mut ModelChoice| {
        choice.draw(canvas, (&text, &look), rect, (&models, Some(7)), "Aucun");
        let placeholder = "Chercher un modèle";
        choice.draw_surface(list, (&text, &look), &models, placeholder, size);
    };
    models.reads.set(0);
    draw(&mut canvas, &mut list, &mut choice);
    let in_view = usize::try_from(look.flyout_height / look.tile_row + 3).unwrap_or(0);
    assert!(models.reads.get() <= in_view, "{} read", models.reads.get());
    let counted = allocation_counter::measure(|| draw(&mut canvas, &mut list, &mut choice));
    assert_eq!(counted.count_total, 0, "{counted:?}");
    // Nothing chosen, nothing found, no room: nothing breaks.
    let none = studio(0);
    let mut choice = ModelChoice::new(8);
    let tiny = Rect::new(0, 0, 2, 2);
    let mut play = |event| choice.event_field(event, (&text, &look), (tiny, &none), (2, 2));
    play(Event::Key(Key::Down, NONE));
    play(Event::Text("zzz"));
    play(Event::Key(Key::Down, NONE));
    assert_eq!(play(Event::Key(Key::Enter, NONE)), ModelIntent::None);
    choice.draw(&mut canvas, (&text, &look), tiny, (&none, None), "Aucun");
    choice.draw_surface(&mut canvas, (&text, &look), &none, "", (2, 2));
}

/// A choice of `models` opened by the keys under the control of `model_places`, and the size of
/// its surface.
fn opened_models(look: &Look, text: &Text, models: &Studio) -> (ModelChoice, (i64, i64)) {
    let (rect, _) = model_places(look);
    let mut choice = ModelChoice::new(64);
    let down = Event::Key(Key::Down, NONE);
    choice.event_field(down, (text, look), (rect, models), (0, 0));
    let size = model_size(&choice, look, rect, models);
    (choice, size)
}

/// The line of a model the self-test points at is the line the list lays there, and the list
/// takes it at the release of the press, not before.
#[test]
fn the_line_of_a_model_the_self_test_points_at_is_taken_at_its_release() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (_, line) = model_places(&look);
    let models = studio(0);
    let (mut choice, size) = opened_models(&look, &text, &models);
    let Some(row) = choice.line_rect(&look, &models, (size, 3)) else {
        panic!("the line 3 of the models is seen");
    };
    assert!(row.contains(line(3)), "{row:?}");
    let mut play = |event| choice.event_surface(event, (&text, &look), &models, size);
    play(Event::Move(row.middle(), NONE));
    assert_eq!(play(Event::Down(row.middle(), NONE)), ModelIntent::None);
    assert_eq!(play(Event::Up(row.middle(), NONE)), ModelIntent::Chosen(3));
}

#[test]
fn a_press_on_the_bar_of_the_models_released_over_a_line_chooses_nothing() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (_, line) = model_places(&look);
    let models = studio(5_000);
    let (mut choice, size) = opened_models(&look, &text, &models);
    let mut play = |event| choice.event_surface(event, (&text, &look), &models, size);
    // The thumb, at the end of the list, at its top.
    let thumb = (
        (size.0 - look.menu_padding - look.scroll_room / 2) as f32,
        line(0).1,
    );
    play(Event::Move(line(1), NONE));
    play(Event::Down(thumb, NONE));
    play(Event::Move(line(2), NONE));
    assert_eq!(play(Event::Up(line(2), NONE)), ModelIntent::None);
    assert!(choice.is_open());
}

/// A move of the pointer over a long list of models reads the one model under it, not every line
/// in view.
#[test]
fn a_move_over_the_models_reads_only_the_line_under_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (_, line) = model_places(&look);
    let models = studio(5_000);
    let (mut choice, size) = opened_models(&look, &text, &models);
    for place in [3, 4] {
        models.reads.set(0);
        choice.event_surface(
            Event::Move(line(place), NONE),
            (&text, &look),
            &models,
            size,
        );
        assert!(models.reads.get() <= 1, "{} read", models.reads.get());
    }
}

/// A button held in the list, the pointer gone from the window: what it lit in the search goes
/// out too (its button that empties it).
#[test]
fn the_pointer_gone_puts_out_the_search_of_the_models_while_the_list_holds_a_press() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (_, line) = model_places(&look);
    let models = studio(5_000);
    let (mut choice, size) = opened_models(&look, &text, &models);
    choice.event_surface(Event::Text("a"), (&text, &look), &models, size);
    let y = (look.menu_padding + look.control / 2) as f32;
    let over_clear = (0..size.0).rev().map(|x| (x as f32, y)).find(|point| {
        choice.event_surface(Event::Move(*point, NONE), (&text, &look), &models, size);
        choice.surface_cursor(&look, &models, (size, *point)) == super::Cursor::Pointer
    });
    let Some(over_clear) = over_clear else {
        panic!("the button that empties the search");
    };
    choice.event_surface(Event::Down(line(1), NONE), (&text, &look), &models, size);
    let gone = crate::widgets::pointer_gone(NONE);
    choice.event_surface(gone, (&text, &look), &models, size);
    assert_eq!(
        choice.surface_cursor(&look, &models, (size, over_clear)),
        super::Cursor::Text,
        "the button of the search put out"
    );
}

#[test]
fn the_thumb_of_the_models_is_let_go_with_the_focus() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (_, line) = model_places(&look);
    let models = studio(5_000);
    // The bar pressed then let go by a release, or by the loss of the focus; then a move with no
    // button held drags nothing, and a click takes the same line.
    let [released, lost] = [Event::Up(line(0), NONE), Event::FocusLost].map(|ended| {
        let (mut choice, size) = opened_models(&look, &text, &models);
        let mut play = |event| choice.event_surface(event, (&text, &look), &models, size);
        let x = (size.0 - look.menu_padding - look.scroll_room / 2) as f32;
        // The thumb, at the top of the list.
        let top = line(0).1 - (look.tile_row / 2) as f32 + 1.0;
        play(Event::Down((x, top), NONE));
        play(ended);
        play(Event::Move((x, line(6).1), NONE));
        play(Event::Down(line(1), NONE));
        play(Event::Up(line(1), NONE))
    });
    assert!(matches!(released, ModelIntent::Chosen(_)));
    assert_eq!(lost, released);
}

#[test]
fn a_press_in_the_search_or_the_margin_released_over_a_line_chooses_nothing_nor_does_its_wheel_close()
 {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (_, line) = model_places(&look);
    let models = studio(0);
    let (mut choice, size) = opened_models(&look, &text, &models);
    let pad = look.menu_padding;
    let in_search = ((pad + 20) as f32, (pad + look.control / 2) as f32);
    let in_margin = ((size.0 - 1) as f32, (pad / 2) as f32);
    for from in [in_search, in_margin] {
        let mut play = |event| choice.event_surface(event, (&text, &look), &models, size);
        play(Event::Down(from, NONE));
        play(Event::Move(line(1), NONE));
        assert_eq!(play(Event::Up(line(1), NONE)), ModelIntent::None);
        assert!(choice.is_open(), "{from:?}");
    }
    let mut play = |event| choice.event_surface(event, (&text, &look), &models, size);
    assert_eq!(play(Event::Wheel(in_search, 40.0)), ModelIntent::None);
    assert!(choice.is_open(), "the wheel over the search keeps the list");
    // A click on a line still takes it.
    let mut play = |event| choice.event_surface(event, (&text, &look), &models, size);
    play(Event::Down(line(1), NONE));
    assert_eq!(play(Event::Up(line(1), NONE)), ModelIntent::Chosen(1));
}

#[test]
fn page_down_by_the_keys_alone_moves_a_page_and_a_search_takes_the_list_back_to_its_top() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, line) = model_places(&look);
    let models = studio(5_000);
    let (mut choice, size) = opened_models(&look, &text, &models);
    let key = |key| Event::Key(key, NONE);
    let play = |choice: &mut ModelChoice, event| {
        choice.event_field(event, (&text, &look), (rect, &models), size)
    };
    play(&mut choice, key(Key::PageDown));
    let ModelIntent::Chosen(paged) = play(&mut choice, key(Key::Enter)) else {
        panic!("a model lit by Page Down");
    };
    let page = usize::try_from(look.flyout_height / look.tile_row).unwrap_or(0);
    assert!(
        paged > 0 && paged <= page,
        "a page down, not the last: {paged}"
    );
    // Scrolled far and a line lit, then a search: back at the top, nothing lit.
    play(&mut choice, key(Key::Down));
    let rows = (300 * look.tile_row) as f32;
    choice.event_surface(Event::Wheel(line(0), rows), (&text, &look), &models, size);
    play(&mut choice, key(Key::Down));
    play(&mut choice, Event::Text("a"));
    assert_eq!(
        play(&mut choice, key(Key::Enter)),
        ModelIntent::None,
        "nothing lit"
    );
    // Drawn as a list opened and searched at once: from its top.
    let (mut fresh, _) = opened_models(&look, &text, &models);
    play(&mut fresh, Event::Text("a"));
    let drawn = |choice: &mut ModelChoice| {
        let mut list = super::test_kit::canvas(size.0 as u32, size.1 as u32);
        choice.draw_surface(&mut list, (&text, &look), &models, "", size);
        (0..size.1)
            .map(|y| list.pixel(size.0 / 3, y))
            .collect::<Vec<_>>()
    };
    assert!(
        drawn(&mut choice) == drawn(&mut fresh),
        "scrolled back to the top"
    );
}

#[test]
fn the_bar_of_the_models_shows_after_the_wheel_hides_at_its_clock_and_lines_never_cover_the_edge() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (_, line) = model_places(&look);
    let models = studio(5_000);
    let (mut choice, size) = opened_models(&look, &text, &models);
    let half = (look.tile_row / 2) as f32;
    choice.event_surface(Event::Wheel(line(0), half), (&text, &look), &models, size);
    assert!(choice.lingers(), "the bar shows after the wheel");
    let mut list = super::test_kit::canvas(size.0 as u32, size.1 as u32);
    choice.draw_surface(&mut list, (&text, &look), &models, "", size);
    // Scrolled by half a line, the last line seen is cut at the margin: the edge stays whole.
    let bottom = size.1 - 1;
    for x in [size.0 / 4, size.0 / 2] {
        assert_eq!(list.pixel(x, bottom), Some(look.border), "the edge at {x}");
        assert_eq!(
            list.pixel(x, bottom - 1),
            Some(look.surface),
            "the margin at {x}"
        );
    }
    let late = Event::Tick(look.scroll_linger * 10);
    choice.event_surface(late, (&text, &look), &models, size);
    assert!(!choice.lingers(), "hidden at its clock");
}

#[test]
fn a_line_hidden_in_the_margin_of_the_models_is_neither_lit_nor_chosen_nor_read() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, line) = model_places(&look);
    let models = studio(5_000);
    let (mut choice, size) = opened_models(&look, &text, &models);
    let (pad, row) = (look.menu_padding, look.tile_row);
    // The lines start under the search; scrolled so that one starts just inside the margin at the
    // bottom, which shows no line.
    let top = pad + look.control + look.gap;
    let shown_end = size.1 - pad;
    let first_past = (shown_end - top + row - 1) / row;
    let offset = top + first_past * row - shown_end;
    let wheel = Event::Wheel(line(0), offset as f32);
    choice.event_surface(wheel, (&text, &look), &models, size);
    let in_margin = (100.0, (size.1 - pad / 2) as f32);
    let mut play = |event| choice.event_surface(event, (&text, &look), &models, size);
    play(Event::Move(in_margin, NONE));
    play(Event::Down(in_margin, NONE));
    assert_eq!(play(Event::Up(in_margin, NONE)), ModelIntent::None);
    let enter = Event::Key(Key::Enter, NONE);
    assert_eq!(
        choice.event_field(enter, (&text, &look), (rect, &models), size),
        ModelIntent::None,
        "nothing lit by the pointer over the margin"
    );
    // Drawn: the lines seen above the margin are read, each once, never the one under it.
    let mut list = super::test_kit::canvas(size.0 as u32, size.1 as u32);
    models.reads.set(0);
    choice.draw_surface(&mut list, (&text, &look), &models, "", size);
    let seen = usize::try_from(first_past - offset / row).unwrap_or(0);
    assert_eq!(models.reads.get(), seen);
}

#[test]
fn a_search_among_models_reads_them_once_and_keeps_the_keys_after_tab_or_a_press_in_its_margin() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let (rect, line) = model_places(&look);
    let models = studio(5_000);
    let mut choice = ModelChoice::new(64);
    choice.event_field(
        Event::Key(Key::Down, NONE),
        (&text, &look),
        (rect, &models),
        (0, 0),
    );
    let size = model_size(&choice, &look, rect, &models);
    let in_list = |choice: &mut ModelChoice, event| {
        choice.event_surface(event, (&text, &look), &models, size)
    };
    // « a » holds two names of five: the search, then far down the lines found.
    in_list(&mut choice, Event::Text("a"));
    let rows = (200 * look.tile_row) as f32;
    in_list(&mut choice, Event::Wheel(line(0), rows));
    assert!(
        choice.lingers(),
        "the bar of the list shows a moment after the wheel"
    );
    let mut list = super::test_kit::canvas(size.0 as u32, size.1 as u32);
    models.reads.set(0);
    choice.draw_surface(&mut list, (&text, &look), &models, "", size);
    let in_view = usize::try_from(look.flyout_height / look.tile_row + 3).unwrap_or(0);
    assert!(
        models.reads.get() <= in_view,
        "{} read: the models found before the view are not read again",
        models.reads.get()
    );
    // Tab, then a press in the margin of the frame: what is typed still searches.
    for event in [Event::Key(Key::Tab, NONE), Event::Down((1.0, 1.0), NONE)] {
        in_list(&mut choice, event);
        assert!(choice.is_open());
    }
    in_list(&mut choice, Event::Text("zzz"));
    assert!(
        model_size(&choice, &look, rect, &models).1 < size.1,
        "nothing holds « azzz »: the list shrinks"
    );
}

/// Twelve pages of a window of settings, the second holding two pages under it.
fn pages(open: bool) -> [NavPage<'static>; 12] {
    let page = |label, depth, fold| NavPage {
        answer: (None, label),
        depth,
        fold,
    };
    [
        page("Général", 0, None),
        page("Rendu", 0, Some(open)),
        page("Ombres", 1, None),
        page("Lumière", 1, None),
        page("Clavier", 0, None),
        page("Modules", 0, None),
        page("Son", 0, None),
        page("Réseau", 0, None),
        page("Entrées", 0, None),
        page("Langue", 0, None),
        page("Sauvegarde", 0, None),
        page("Licences", 0, None),
    ]
}

#[test]
fn a_list_of_pages_folds_by_its_chevron_and_its_keys_scrolls_and_keeps_the_page_walked_to_in_view()
{
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let pitch = look.control + look.menu_gap;
    let inset = look.nav.1;
    // Five lines of room.
    let rect = Rect::new(0, 0, 220, 2 * inset + 5 * pitch);
    let open = pages(true);
    let mut nav = NavList::default();
    let row = |line: i64| (60.0, (inset + line * pitch + look.control / 2) as f32);
    let chevron = (
        (inset + look.field_padding + look.glyph_small / 2) as f32,
        row(1).1,
    );
    let [down, up] = click(chevron);
    nav.event_pages(down, &look, rect, (&open, 0));
    assert_eq!(
        nav.event_pages(up, &look, rect, (&open, 0)),
        NavIntent::Fold(1, false)
    );
    let [down, up] = click(row(3));
    nav.event_pages(down, &look, rect, (&open, 0));
    assert_eq!(
        nav.event_pages(up, &look, rect, (&open, 0)),
        NavIntent::Chosen(3)
    );
    // The keys fold and show the pages under the chosen one.
    let right = Event::Key(Key::Right, NONE);
    let left = Event::Key(Key::Left, NONE);
    assert_eq!(
        nav.event_pages(left, &look, rect, (&open, 1)),
        NavIntent::Fold(1, false)
    );
    let folded = pages(false);
    assert_eq!(
        nav.event_pages(right, &look, rect, (&folded, 1)),
        NavIntent::Fold(1, true)
    );
    // Walked down to the last, the view follows: the last line of the view is the last page.
    let key = Event::Key(Key::Down, NONE);
    assert_eq!(
        nav.event_pages(key, &look, rect, (&open, 10)),
        NavIntent::Chosen(11)
    );
    let [down, up] = click(row(4));
    nav.event_pages(down, &look, rect, (&open, 11));
    assert_eq!(
        nav.event_pages(up, &look, rect, (&open, 11)),
        NavIntent::None,
        "the last, chosen"
    );
    nav.event_pages(down, &look, rect, (&open, 0));
    assert_eq!(
        nav.event_pages(up, &look, rect, (&open, 0)),
        NavIntent::Chosen(11)
    );
    // The wheel back to the top; a press under the view takes nothing.
    nav.event_pages(Event::Wheel(row(0), -10_000.0), &look, rect, (&open, 0));
    let [down, up] = click(row(1));
    nav.event_pages(down, &look, rect, (&open, 0));
    assert_eq!(
        nav.event_pages(up, &look, rect, (&open, 0)),
        NavIntent::Chosen(1)
    );
    let [down, up] = click((60.0, (rect.bottom() + 5) as f32));
    nav.event_pages(down, &look, rect, (&open, 0));
    assert_eq!(
        nav.event_pages(up, &look, rect, (&open, 0)),
        NavIntent::None
    );
    let mut canvas = canvas(240, 400);
    let text = text(1.0);
    nav.draw_pages(&mut canvas, &text, &look, rect, (&open, 2));
    let counted =
        allocation_counter::measure(|| nav.draw_pages(&mut canvas, &text, &look, rect, (&open, 2)));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn a_legend_of_a_page_wraps_on_its_lines_within_the_widest_it_runs() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let words = "Ces réglages valent pour tout le projet : chaque scène les lit à son ouverture, \
                 et une scène peut en reprendre certains pour elle seule.";
    let line = text.line_height(Style::Row);
    let mut wide = canvas(2_000, 200);
    let mut canvas = canvas(800, 200);
    let bottom = draw_legend(&mut canvas, &text, &look, ((10, 20), 300), words);
    let height = legend_height(&text, &look, 300, words);
    assert_eq!(bottom, 20 + height);
    assert!(height >= 3 * line, "{height} for lines of {line}");
    // Wide room: no wider than the look allows.
    assert_eq!(
        legend_height(&text, &look, 5_000, words),
        legend_height(&text, &look, look.legend_width, words)
    );
    assert_eq!(
        draw_legend(&mut wide, &text, &look, ((0, 0), 5_000), words),
        legend_height(&text, &look, look.legend_width, words),
        "drawn no wider than the look allows"
    );
    let ink = |x: i64| (0..200).any(|y| canvas.pixel(x, y).is_some_and(|pixel| pixel[3] > 0));
    assert!(!(311 + look.gap..800).any(ink), "nothing past its width");
    let counted = allocation_counter::measure(|| {
        draw_legend(&mut canvas, &text, &look, ((10, 20), 300), words);
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn a_window_other_than_the_main_one_is_headed_by_the_bar_of_the_system_over_the_one_ground() {
    let text = text(1.0);
    let values = crate::settings::LookValues::default();
    // The system draws its buttons in a bar of its own (as macOS does), or draws none: the host
    // says which, and the look made again keeps it.
    for buttons in [false, true] {
        let system = crate::widgets::SystemLook {
            buttons,
            title_bar: values.title_bar - 3.0 * values.gap,
        };
        let look = Look::chart(&values, &system, 1.0);
        assert_eq!(look.system_buttons, buttons, "what the host read is kept");
        let size = (600, 400);
        let (main, other) = (WindowHead::MAIN, WindowHead::WINDOW);
        assert_eq!(main.height(&look), look.title_bar, "the editor's band");
        let mut canvas = Canvas::with_capacity(600 * 400);
        canvas.resize(600, 400);
        canvas.fill(0, 0, 600, 400, [1, 2, 3, 255]);
        other.draw(&mut canvas, (&text, &look), size.0, "Licences");
        let height = other.height(&look);
        let row = |y: i64| (0..size.0).map(move |x| (x, y));
        if look.system_buttons {
            assert_eq!(height, look.window_bar, "as high as the system's bar");
        } else {
            assert_eq!(height, look.title_bar);
        }
        // A fine rule under the bar, across the whole width; nothing drawn under it.
        let rule = height - look.edge;
        assert!(
            (rule..height)
                .flat_map(row)
                .all(|(x, y)| canvas.pixel(x, y) == Some(look.border))
        );
        assert!(row(height).all(|(x, y)| canvas.pixel(x, y) == Some([1, 2, 3, 255])));
        // Where the buttons the head draws begin: the end of the bar where the system draws them.
        let buttons_from = |head: WindowHead, height: i64| {
            let line = (height / 2) as f32;
            (0..size.0)
                .find(|x| {
                    matches!(
                        head.part_at(&look, (size, false), (*x as f32, line)),
                        WindowPart::Button(_)
                    )
                })
                .unwrap_or(size.0)
        };
        let from = buttons_from(other, height);
        assert_eq!(
            from < size.0,
            !look.system_buttons,
            "its own buttons where the system draws none"
        );
        // The room at each end, clear of the buttons: the system's, or those the head draws.
        let room = look.window_title_room.max(size.0 - from + look.gap);
        // The title, centred on the width and on the line of the buttons (the middle of the bar).
        let inked = |canvas: &Canvas| {
            let inked = |(x, y): &(i64, i64)| canvas.pixel(*x, *y) != Some(look.chassis);
            (0..rule)
                .flat_map(|y| (0..from).map(move |x| (x, y)))
                .filter(inked)
                .collect::<Vec<_>>()
        };
        let ink = inked(&canvas);
        assert!(!ink.is_empty(), "a title is drawn");
        let (left, right) = ink
            .iter()
            .fold((size.0, 0), |(l, r), (x, _)| (l.min(*x), r.max(*x)));
        let (top, bottom) = ink
            .iter()
            .fold((height, 0), |(t, b), (_, y)| (t.min(*y), b.max(*y)));
        assert!(left > room, "clear of the buttons: {left}");
        assert!(
            (left + right - size.0).abs() <= 2,
            "centred on the width: {left}..{right}"
        );
        let middle = text.centred(Style::Title, 0, height) + text.line_height(Style::Title) / 2;
        assert!(
            (top + bottom - 2 * middle).abs() <= 3 * look.edge + 2 && top > 0 && bottom < rule,
            "on the line of the buttons: {top}..{bottom} in {height}"
        );
        // A title too long for the room between the buttons is cut, still clear of them at each end.
        canvas.fill(0, 0, 600, 400, [1, 2, 3, 255]);
        let words = "Licences ".repeat(10);
        other.draw(&mut canvas, (&text, &look), size.0, &words);
        let long = inked(&canvas);
        assert!(!long.is_empty(), "a part of it kept");
        let between = size.0 - 2 * room;
        assert!(
            text.fit_cut(Style::Title, &words, between, crate::text::Cut::End)
                .is_cut()
        );
        assert!(
            long.iter().all(|(x, _)| *x >= room && *x < size.0 - room),
            "cut within the room"
        );
        // The main window's head draws neither title nor rule: its band is the editor's, with
        // its own buttons at its end where the system draws none.
        canvas.fill(0, 0, 600, 400, [1, 2, 3, 255]);
        main.draw(&mut canvas, (&text, &look), size.0, "Licences");
        let main_height = main.height(&look);
        let main_from = buttons_from(main, main_height);
        let mut plain = (0..main_height).flat_map(|y| (0..main_from).map(move |x| (x, y)));
        assert!(plain.all(|(x, y)| canvas.pixel(x, y) == Some(look.chassis)));
        // Pulling the head moves the window; under it is the content.
        let away = ((size.0 / 2) as f32, (height / 2) as f32);
        assert_eq!(other.part_at(&look, (size, false), away), WindowPart::Drag);
        let under = ((size.0 / 2) as f32, height as f32);
        assert_eq!(
            other.part_at(&look, (size, false), under),
            WindowPart::Content
        );
    }
}

const KEY_WORDS: KeyWords<'static> = KeyWords {
    mods: ["⇧", "⌘", "⌥"],
    keys: &[(Key::Enter, "↩"), (Key::Delete, "⌦"), (Key::Up, "↑")],
};

#[test]
fn a_capture_waits_for_the_next_combination_gives_it_and_escape_leaves_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(10, 10, 200, look.control);
    let mut capture = KeyCapture::default();
    assert_eq!(
        capture.event(Event::Key(Key::Letter('k'), COMMAND), rect),
        CaptureIntent::None,
        "not before it waits"
    );
    let [down, up] = click(Rect::middle(rect));
    capture.event(down, rect);
    assert_eq!(capture.event(up, rect), CaptureIntent::Waiting);
    assert!(capture.is_waiting());
    assert_eq!(
        capture.event(Event::Key(Key::Letter('k'), COMMAND), rect),
        CaptureIntent::Captured(Key::Letter('k'), COMMAND)
    );
    assert!(!capture.is_waiting());
    // A key of one letter (as the move, turn and scale tools have) comes as the text it types.
    for (typed, wanted) in [
        ("g", (Key::Letter('g'), NONE)),
        ("G", (Key::Letter('g'), SHIFT)),
        ("5", (Key::Letter('5'), NONE)),
    ] {
        capture.event(down, rect);
        capture.event(up, rect);
        assert_eq!(
            capture.event(Event::Text(typed), rect),
            CaptureIntent::Captured(wanted.0, wanted.1),
            "{typed}"
        );
    }
    capture.event(down, rect);
    capture.event(up, rect);
    assert_eq!(capture.event(Event::Text("ab"), rect), CaptureIntent::None);
    assert_eq!(capture.event(Event::Text(" "), rect), CaptureIntent::None);
    // Escape is a key like another; a press away, or the focus lost, leaves it as it was.
    assert_eq!(
        capture.event(Event::Key(Key::Escape, NONE), rect),
        CaptureIntent::Captured(Key::Escape, NONE)
    );
    capture.event(down, rect);
    capture.event(up, rect);
    assert_eq!(
        capture.event(Event::Down((500.0, 500.0), NONE), rect),
        CaptureIntent::Cancelled
    );
    capture.event(down, rect);
    capture.event(up, rect);
    assert_eq!(
        capture.event(Event::FocusLost, rect),
        CaptureIntent::Cancelled
    );
    // A combination another command holds is not taken: the host is told which holds it.
    let held = |combination: (Key, Mods)| (combination == (Key::Letter('s'), COMMAND)).then_some(4);
    capture.event(down, rect);
    capture.event(up, rect);
    assert_eq!(
        capture.event_against(Event::Key(Key::Letter('s'), COMMAND), rect, &held),
        CaptureIntent::Conflict(Key::Letter('s'), COMMAND, 4)
    );
    assert!(!capture.is_waiting());
    capture.event(down, rect);
    capture.event(up, rect);
    assert_eq!(
        capture.event_against(Event::Key(Key::Letter('d'), COMMAND), rect, &held),
        CaptureIntent::Captured(Key::Letter('d'), COMMAND)
    );
    // Drawn without allocating.
    let mut canvas = canvas(400, 60);
    let shift_k = COMMAND.with_shift(true);
    let words = (Some((Key::Up, shift_k)), &KEY_WORDS);
    let prompt = ("Appuyez sur une combinaison", "Aucune");
    let at = (rect, true);
    capture.draw_with_help(&mut canvas, (&text, &look), at, words, prompt);
    let counted = allocation_counter::measure(|| {
        capture.draw_with_help(&mut canvas, (&text, &look), at, words, prompt);
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// Forty files in a table.
struct ManyFiles;

#[test]
fn the_row_chosen_of_a_table_keeps_a_point_clear_and_lifts_its_quiet_columns() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = Rect::new(0, 0, 300, 4 * look.control);
    let mut table = Table::default();
    table.chosen = Some(0);
    let mut canvas = canvas(300, 4 * look.control as u32);
    canvas.fill(0, 0, 300, 4 * look.control, look.panel);
    table.draw(&mut canvas, &text, &look, rect, (&HEADS, &ManyFiles));
    let top = look.control;
    assert_eq!(
        canvas.pixel(150, top + look.row_clear - 1),
        Some(look.panel)
    );
    assert_eq!(
        canvas.pixel(150, top + look.row_clear),
        Some(look.accent_soft)
    );
    let muted = look.muted[..3].iter().copied().max().unwrap_or(0);
    let lifted = (200..300).any(|x| {
        (top..top + look.control).any(|y| {
            canvas
                .pixel(x, y)
                .is_some_and(|pixel| pixel[..3].iter().all(|channel| *channel > muted))
        })
    });
    assert!(
        lifted,
        "the last column in the color of text on the row chosen"
    );
}

impl Cells for ManyFiles {
    fn rows(&self) -> usize {
        40
    }

    fn cell(&self, _row: usize, column: usize) -> &str {
        ["sol.png", "2,4 Mo", "hier"][column % 3]
    }
}

/// Whether anything was drawn on `canvas` (filled with `ground`) under `rect`, in the band of
/// `band` pixels below it.
fn spills(canvas: &Canvas, rect: Rect, band: i64, ground: crate::canvas::Pixel) -> bool {
    (rect.bottom()..rect.bottom() + band)
        .any(|y| (rect.x..rect.right()).any(|x| canvas.pixel(x, y) != Some(ground)))
}

#[test]
fn the_lists_that_scroll_cut_their_lines_at_their_edges_and_so_does_text() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let ground = [1, 2, 3, 255];
    // Heights that end in the middle of a line.
    let rect = Rect::new(0, 0, 300, 3 * look.control + look.control / 2);
    let band = 2 * look.tile_row;
    let fresh = || {
        let mut canvas = canvas(400, 600);
        canvas.fill(0, 0, 400, 600, ground);
        canvas
    };
    let mut canvas = fresh();
    Table::default().draw(&mut canvas, &text, &look, rect, (&HEADS, &ManyFiles));
    assert!(!spills(&canvas, rect, band, ground), "the table");
    let mut canvas = fresh();
    let tall = Rect::new(0, 0, 300, 3 * look.tile_row + look.tile_row / 2);
    Tiles::default().draw(
        &mut canvas,
        (&text, &look),
        (tall, 0),
        (TileLay::Grid(look.tile_row), &[SHAPES[0]; 8]),
        None,
    );
    assert!(!spills(&canvas, tall, band, ground), "the tiles");
    let mut canvas = fresh();
    Shelves::new(3, 16).draw(&mut canvas, (&text, &look), tall, &shelf(0), "");
    assert!(!spills(&canvas, tall, band, ground), "the shelves");
    let mut canvas = fresh();
    let pages = pages(true);
    NavList::default().draw_pages(&mut canvas, &text, &look, rect, (&pages, 2));
    // Inside its padding: nothing under the view of its lines but its rule.
    let inner = Rect::new(rect.x, rect.y, rect.w - 2 * look.edge, rect.h - look.nav.1);
    assert!(!spills(&canvas, inner, look.nav.1, ground), "the pages");
    // A text drawn in a clip is cut at it.
    let mut canvas = fresh();
    let before = canvas.clip_to((0, 0, 40, 600));
    text.draw(
        &mut canvas,
        (0, 10),
        Style::Row,
        look.text,
        "Lumière du soleil",
    );
    canvas.restore(before);
    assert!(
        (40..400).all(|x| (0..40).all(|y| canvas.pixel(x, y) == Some(ground))),
        "the text"
    );
    assert!(
        (0..40).any(|x| (0..40).any(|y| canvas.pixel(x, y) != Some(ground))),
        "the text drawn"
    );
}

/// The size of the sheet.
const SHEET: (u32, u32) = (1400, 1700);

/// The whole sheet: the bounds of what floats on it.
fn sheet_rect() -> Rect {
    Rect::new(0, 0, i64::from(SHEET.0), i64::from(SHEET.1))
}

/// The components drawn: once seen, drawn again with no allocation.
fn draw_composed(canvas: &mut Canvas, text: &Text, look: &Look, state: &mut ComposedState) {
    let unit = look.control;
    let rail = Rect::new(unit / 2, unit / 2, 8 * unit, unit);
    state.slider.draw(canvas, look, rail, &PERCENT, 40.0);
    let readout = rail.right() + look.gap + look.readout_width;
    draw_readout(canvas, text, look, rail, readout, "40");
    let panel = Rect::new(10 * unit, 2 * unit, 9 * unit, 14 * unit);
    state.panel.draw(
        canvas,
        (text, look),
        panel,
        &state.shelf,
        "Chercher un acteur",
    );
    let mut y = panel.bottom() + unit;
    for (width, lay) in [
        (20 * unit, BarLay::Header),
        (11 * unit, BarLay::Header),
        (8 * unit, BarLay::Header),
    ] {
        let rect = (Rect::new(unit / 2, y, width, unit), lay);
        let view = bar_view(true, 96);
        state
            .bar
            .draw(canvas, (text, look), rect, (&view, &BAR_WORDS));
        y += unit + look.gap;
    }
    // A button, and a name not saved.
    let width = Button::width(text, look, "Importer");
    let button = Rect::new(unit / 2, y, width, unit);
    Button::draw(
        canvas,
        text,
        look,
        button,
        ("Importer", ButtonKind::Primary),
        &ButtonState::default(),
    );
    let y = y + unit + look.gap;
    let frame = Rect::new(unit / 2, y, 8 * unit, 5 * unit);
    let at = (frame.right() + unit, text.centred(Style::Row, y, unit));
    draw_document_name(
        canvas,
        (text, look),
        (at, 6 * unit),
        ("Niveau principal", true, look.text),
    );
    // A form drawn from a schema.
    let rect = (
        Rect::new(
            frame.right() + unit,
            y + unit,
            12 * unit,
            6 * (unit + look.gap),
        ),
        0,
    );
    state
        .form
        .draw(canvas, (text, look), rect, (&FIELDS, REFUSAL));
    // The choice of a model, its list open in the canvas of its own window.
    let model = Rect::new(unit / 2, 11 * unit, 8 * unit, unit);
    state.model.draw(
        canvas,
        (text, look),
        model,
        (&state.studio, Some(0)),
        "Aucun",
    );
    let (list, size) = &mut state.model_list;
    let placeholder = "Chercher un modèle";
    state
        .model
        .draw_surface(list, (text, look), &state.studio, placeholder, *size);
}

/// The state of the components drawn.
struct ComposedState {
    slider: Slider,
    panel: Shelves,
    shelf: Shelf,
    bar: BrowserBar,
    form: Form,
    model: ModelChoice,
    /// The canvas of the surface of the list of the model, and its size.
    model_list: (Canvas, (i64, i64)),
    studio: Studio,
}

impl ComposedState {
    /// The state drawn with `text` and `look`: a form with two values given, a model walked to.
    fn new(text: &Text, look: &Look) -> Self {
        let studio = studio(0);
        let mut model = ModelChoice::new(64);
        let rect = Rect::new(0, 0, 400, look.control);
        model.event_field(
            Event::Key(Key::Down, NONE),
            (text, look),
            (rect, &studio),
            (0, 0),
        );
        let size = model_size(&model, look, rect, &studio);
        model.event_surface(Event::Key(Key::Down, NONE), (text, look), &studio, size);
        Self {
            slider: Slider::default(),
            panel: Shelves::new(3, 64),
            shelf: shelf(0),
            bar: BrowserBar::new(64),
            form: Form::new(
                &FIELDS,
                &[FormValue::On(false), FormValue::Number(3.5)],
                look,
            ),
            model,
            model_list: (canvas(size.0 as u32, size.1 as u32), size),
            studio,
        }
    }
}

#[test]
fn the_composed_components_draw_again_without_allocating() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        text(2.0),
    );
    let mut canvas = canvas(SHEET.0, SHEET.1);
    let mut state = ComposedState::new(&text, &look);
    draw_composed(&mut canvas, &text, &look, &mut state);
    let counted =
        allocation_counter::measure(|| draw_composed(&mut canvas, &text, &look, &mut state));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn the_sheet_of_the_composed_components() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            2.0,
        ),
        text(2.0),
    );
    let mut canvas = canvas(SHEET.0, SHEET.1);
    let whole = sheet_rect();
    canvas.fill(
        whole.x,
        whole.y,
        whole.w,
        whole.h,
        crate::canvas::rgb_word(crate::theme::PANEL),
    );
    let mut state = ComposedState::new(&text, &look);
    draw_composed(&mut canvas, &text, &look, &mut state);
    keep_sheet(&canvas, "T3DD_CONTROLS_COMPOSED_SHEET");
}

/// A tree of `count` rows laid flat, in fours: a branch open, a branch open under it, two leaves;
/// it counts the rows read.
struct Forest {
    count: usize,
    reads: Cell<usize>,
}

const LEAVES: [&str; 4] = ["Sol", "Arbre", "Lumière du soleil", "Caméra"];

impl Forest {
    fn new(count: usize) -> Self {
        Self {
            count,
            reads: Cell::new(0),
        }
    }
}

impl Branches for Forest {
    fn count(&self) -> usize {
        self.count
    }

    fn row(&self, index: usize) -> TreeSpec<'_> {
        self.reads.set(self.reads.get() + 1);
        let depth = [0, 1, 2, 2][index % 4];
        TreeSpec {
            depth,
            branch: (depth < 2).then_some(true),
            icon: Some((Icon::Cube, None)),
            name: LEAVES[index % LEAVES.len()],
            suffix: "",
            chosen: index == 4,
            shown: Some(!index.is_multiple_of(5)),
            greyed: false,
        }
    }
}

/// Ten rows of a tree at the scale 1.
fn tree_rect(look: &Look) -> Rect {
    Rect::new(0, 0, 300, 10 * look.control)
}

/// The middle of the row `row` in view of the tree at `rect`.
fn on_row(look: &Look, rect: Rect, row: i64) -> (f32, f32) {
    (
        150.0,
        (rect.y + row * look.control + look.control / 2) as f32,
    )
}

/// A row chosen alone.
const CHOSEN: RowIntent = RowIntent::Choose {
    extend: false,
    add: false,
};

#[test]
fn a_tree_of_twenty_thousand_rows_reads_only_those_in_view() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(20_000);
    let mut tree = ScrolledTree::default();
    let mut canvas = canvas(300, 400);
    tree.draw(&mut canvas, (&text, &look), rect, &forest, None);
    assert!(forest.reads.get() <= 11, "{} rows read", forest.reads.get());
    assert_eq!(tree.in_view(&look, rect, forest.count), 0..10);
    // The end of the tree: the view follows, the last row is under the bottom of the view.
    forest.reads.set(0);
    assert_eq!(
        tree.event(Event::Key(Key::End, NONE), &look, rect, &forest),
        TreeIntent::Row(19_999, CHOSEN)
    );
    tree.draw(&mut canvas, (&text, &look), rect, &forest, None);
    assert!(forest.reads.get() <= 11, "{} rows read", forest.reads.get());
    assert_eq!(tree.in_view(&look, rect, forest.count), 19_990..20_000);
    assert_eq!(
        tree.event(
            Event::Down(on_row(&look, rect, 9), NONE),
            &look,
            rect,
            &forest
        ),
        TreeIntent::Row(19_999, CHOSEN)
    );
    let counted =
        allocation_counter::measure(|| tree.draw(&mut canvas, (&text, &look), rect, &forest, None));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// The eyes of the rows drawn are told where they lie as the rows are laid for the drawing, each
/// row read once, and cut to the tree: a row half scrolled out gives only the part in view.
#[test]
fn the_eyes_told_are_those_drawn_each_row_read_once_and_cut_to_the_tree() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(100);
    let mut tree = ScrolledTree::default();
    tree.scroll_to(look.control / 2);
    let mut canvas = canvas(300, 400);
    let mut eyes = Vec::new();
    let mut tell = |eye: Rect| eyes.push(eye);
    tree.draw_telling_eyes(
        &mut canvas,
        (&text, &look),
        (rect, &forest),
        None,
        &mut tell,
    );
    let seen = tree.in_view(&look, rect, forest.count);
    assert_eq!(forest.reads.get(), seen.len(), "each row read once");
    assert_eq!(eyes.len(), seen.len(), "an eye a row seen");
    let inside = |eye: &Rect| {
        eye.x >= rect.x
            && eye.y >= rect.y
            && eye.right() <= rect.right()
            && eye.bottom() <= rect.bottom()
    };
    assert!(eyes.iter().all(inside), "{eyes:?} within {rect:?}");
    assert!(eyes.iter().all(|eye| eye.w > 0 && eye.h > 0));
    let side = look.control_inline;
    assert!(
        eyes.first().is_some_and(|eye| eye.h < side),
        "the first, cut"
    );
}

#[test]
fn a_tree_goes_where_a_command_asks_and_says_where_its_rows_lie() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = tree_rect(&look);
    let mut tree = ScrolledTree::default();
    tree.scroll_to(100 * look.control);
    assert_eq!(tree.offset(), 100 * look.control);
    assert_eq!(tree.in_view(&look, rect, 1000), 100..110);
    assert_eq!(tree.row_rect(&look, rect, (1000, 101)).y, look.control);
    // Past its end, it shows its last rows.
    assert_eq!(tree.in_view(&look, rect, 50), 40..50);
}

/// The eyes greyed show and hide nothing; played again, they toggle.
#[test]
fn an_eye_greyed_toggles_nothing() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let mut tree = ScrolledTree::default();
    let end = rect.w - look.scroll_room - look.row_padding - look.control_inline / 2;
    let eye = (end as f32, on_row(&look, rect, 1).1);
    for (greyed, wanted) in [
        (true, TreeIntent::None),
        (false, TreeIntent::Row(1, RowIntent::Show(false))),
    ] {
        tree.grey_eyes(greyed);
        tree.event(Event::Down(eye, NONE), &look, rect, &forest);
        assert_eq!(
            tree.event(Event::Up(eye, NONE), &look, rect, &forest),
            wanted
        );
    }
}

#[test]
fn a_row_pressed_keeps_the_pointer_until_released_and_a_loss_of_the_focus_lets_it_go() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let mut tree = ScrolledTree::default();
    // The eye of the second row (shown: it is not a fifth).
    let eye = |row: i64| {
        let end = rect.w - look.scroll_room - look.row_padding - look.control_inline / 2;
        (end as f32, on_row(&look, rect, row).1)
    };
    let mut play = |event| tree.event(event, &look, rect, &forest);
    play(Event::Down(eye(1), NONE));
    play(Event::Move(eye(2), NONE));
    play(Event::Move(eye(1), NONE));
    assert_eq!(
        play(Event::Up(eye(1), NONE)),
        TreeIntent::Row(1, RowIntent::Show(false)),
        "out and back over the eye pressed, released on it: it toggles"
    );
    play(Event::Down(eye(1), NONE));
    play(Event::Move(eye(2), NONE));
    assert_eq!(
        play(Event::Up(eye(2), NONE)),
        TreeIntent::None,
        "pressed on one eye, released on another: neither toggles"
    );
    // The chevron of the first row (a branch open) folds at its press; out to the next row and
    // back, its release does nothing more.
    let chevron = (
        (rect.x + look.row_padding + look.glyph_small / 2) as f32,
        on_row(&look, rect, 0).1,
    );
    assert_eq!(
        play(Event::Down(chevron, NONE)),
        TreeIntent::Row(0, RowIntent::Fold(false))
    );
    play(Event::Move(on_row(&look, rect, 1), NONE));
    play(Event::Move(chevron, NONE));
    assert_eq!(play(Event::Up(chevron, NONE)), TreeIntent::None);
    play(Event::Down(eye(1), NONE));
    play(Event::FocusLost);
    assert_eq!(
        play(Event::Up(eye(1), NONE)),
        TreeIntent::None,
        "a release with no press since the focus was lost plays on nothing"
    );
}

#[test]
fn the_empty_room_of_the_chevron_of_a_leaf_chooses_its_row() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let mut tree = ScrolledTree::default();
    // The third row is a leaf two deep.
    let start = rect.x + look.row_padding + 2 * look.indent;
    let chevron_room = (
        (start + look.glyph_small / 2) as f32,
        on_row(&look, rect, 2).1,
    );
    assert!(matches!(
        tree.event(Event::Down(chevron_room, NONE), &look, rect, &forest),
        TreeIntent::Row(2, RowIntent::Choose { .. })
    ));
}

#[test]
fn a_tree_walks_by_its_arrows_into_a_branch_and_back_to_its_parent() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let mut tree = ScrolledTree::default();
    let key = |tree: &mut ScrolledTree, key, mods| match tree.event(
        Event::Key(key, mods),
        &look,
        rect,
        &forest,
    ) {
        TreeIntent::Row(index, RowIntent::Choose { extend, .. }) => Some((index, extend)),
        _ => None,
    };
    assert_eq!(key(&mut tree, Key::Down, NONE), Some((0, false)));
    assert_eq!(
        key(&mut tree, Key::Right, NONE),
        Some((1, false)),
        "into the branch"
    );
    assert_eq!(key(&mut tree, Key::Down, SHIFT), Some((2, true)), "extends");
    assert_eq!(
        tree.event(Event::Key(Key::Right, NONE), &look, rect, &forest),
        TreeIntent::None,
        "a leaf has nothing inside"
    );
    assert_eq!(
        key(&mut tree, Key::Left, NONE),
        Some((1, false)),
        "to the parent"
    );
    assert_eq!(key(&mut tree, Key::Up, NONE), Some((0, false)));
    assert_eq!(
        key(&mut tree, Key::Up, NONE),
        Some((0, false)),
        "the first stays"
    );
    for _ in 0..3 {
        key(&mut tree, Key::Down, NONE);
    }
    assert_eq!(tree.lead(), Some(3));
    assert_eq!(
        key(&mut tree, Key::Left, NONE),
        Some((1, false)),
        "over its sibling, to the parent"
    );
    assert_eq!(key(&mut tree, Key::Home, NONE), Some((0, false)));
    assert_eq!(
        tree.event(Event::Key(Key::Enter, NONE), &look, rect, &forest),
        TreeIntent::Row(0, RowIntent::Open)
    );
    assert_eq!(
        tree.event(Event::Key(Key::Rename, NONE), &look, rect, &forest),
        TreeIntent::Row(0, RowIntent::Rename)
    );
    assert_eq!(
        tree.event(Event::Key(Key::Delete, NONE), &look, rect, &forest),
        TreeIntent::Remove
    );
    assert_eq!(
        tree.event(Event::Key(Key::Letter('a'), COMMAND), &look, rect, &forest),
        TreeIntent::ChooseAll
    );
    assert_eq!(
        tree.event(Event::Key(Key::Letter('d'), COMMAND), &look, rect, &forest),
        TreeIntent::Duplicate
    );
    // With Shift too, another shortcut: neither chooses all nor duplicates.
    let shifted = COMMAND.with_shift(true);
    for letter in ['a', 'd'] {
        let intent = tree.event(
            Event::Key(Key::Letter(letter), shifted),
            &look,
            rect,
            &forest,
        );
        assert!(
            !matches!(intent, TreeIntent::ChooseAll | TreeIntent::Duplicate),
            "{letter}: {intent:?}"
        );
    }
}

#[test]
fn only_a_bar_pressed_lingers_after_a_release_so_a_click_elsewhere_arms_no_hiding() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let track = (
        (rect.right() - look.scroll_inset - 2) as f32,
        (rect.bottom() - look.scroll_inset - 2) as f32,
    );
    let click = |at| {
        let mut tree = ScrolledTree::default();
        for event in [
            Event::Tick(1000),
            Event::Down(at, NONE),
            Event::Tick(1100),
            Event::Up(at, NONE),
        ] {
            tree.event(event, &look, rect, &forest);
        }
        tree.lingers()
    };
    assert!(!click(on_row(&look, rect, 1)), "a click on a row");
    assert!(click(track), "a press on the track");
}

#[test]
fn a_tree_scrolled_by_the_keys_leaves_no_row_lit_under_a_pointer_that_did_not_move() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let row = ScrolledTree::default().row_rect(&look, rect, (forest.count(), 5));
    let Some(eye) = TreeRow::parts(&look, row, (&forest.row(5), None)).eye else {
        panic!("the eye of the row");
    };
    let walk = |tree: &mut ScrolledTree| {
        for _ in 0..11 {
            tree.event(Event::Key(Key::Down, NONE), &look, rect, &forest);
        }
    };
    let drawn = |tree: &ScrolledTree| {
        let mut drawn = canvas(300, rect.h as u32);
        tree.draw(&mut drawn, (&text, &look), rect, &forest, None);
        drawn.bytes().to_vec()
    };
    let mut pointed = ScrolledTree::default();
    pointed.event(Event::Move(Rect::middle(eye), NONE), &look, rect, &forest);
    walk(&mut pointed);
    let mut alone = ScrolledTree::default();
    walk(&mut alone);
    assert!(alone.offset() > 0, "the walk scrolled");
    assert!(drawn(&pointed) == drawn(&alone), "no eye left lit");
}

#[test]
fn a_double_click_on_a_row_opens_it_or_in_the_tree_of_the_scene_renames_it() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let row = on_row(&look, rect, 1);
    let double = NONE.with_double(true);
    let press = |tree: &mut ScrolledTree, mods| {
        let intent = tree.event(Event::Down(row, mods), &look, rect, &forest);
        tree.event(Event::Up(row, mods), &look, rect, &forest);
        intent
    };
    for (mut tree, second) in [
        (ScrolledTree::default(), RowIntent::Open),
        (
            ScrolledTree::default().renaming_on_double_click(),
            RowIntent::Rename,
        ),
    ] {
        assert_eq!(
            press(&mut tree, NONE),
            TreeIntent::Row(
                1,
                RowIntent::Choose {
                    extend: false,
                    add: false
                }
            )
        );
        assert_eq!(press(&mut tree, double), TreeIntent::Row(1, second));
    }
    // A second press marked double on another row than the first (the border crossed): that row
    // is only chosen.
    let mut tree = ScrolledTree::default().renaming_on_double_click();
    press(&mut tree, NONE);
    let other = on_row(&look, rect, 2);
    assert_eq!(
        tree.event(Event::Down(other, double), &look, rect, &forest),
        TreeIntent::Row(
            2,
            RowIntent::Choose {
                extend: false,
                add: false
            }
        ),
        "never renamed without its own first press"
    );
    // On the chevron, a double click folds then unfolds: nothing is opened nor renamed.
    let mut tree = ScrolledTree::default().renaming_on_double_click();
    let chevron = TreeRow::parts(
        &look,
        tree.row_rect(&look, rect, (forest.count(), 1)),
        (&forest.row(1), None),
    )
    .chevron;
    let on_chevron = Event::Down(Rect::middle(chevron), double);
    assert_eq!(
        tree.event(on_chevron, &look, rect, &forest),
        TreeIntent::Row(1, RowIntent::Fold(false))
    );
}

#[test]
fn a_tree_folds_by_a_chevron_scrolls_by_the_wheel_and_asks_its_menu() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let mut tree = ScrolledTree::default();
    let play = |tree: &mut ScrolledTree, event| tree.event(event, &look, rect, &forest);
    let chevron = (
        (look.row_padding + look.glyph_small / 2) as f32,
        on_row(&look, rect, 0).1,
    );
    // The chevron folds at its press; its release, here or on another row, does nothing more.
    let [down, up] = click(chevron);
    assert_eq!(
        play(&mut tree, down),
        TreeIntent::Row(0, RowIntent::Fold(false))
    );
    assert_eq!(play(&mut tree, up), TreeIntent::None);
    play(&mut tree, Event::Down(chevron, NONE));
    play(&mut tree, Event::Move(on_row(&look, rect, 3), NONE));
    assert_eq!(
        play(&mut tree, Event::Up(on_row(&look, rect, 3), NONE)),
        TreeIntent::None
    );
    // Three rows down by the wheel: the top row is the fourth.
    let wheel = Event::Wheel(on_row(&look, rect, 0), (3 * look.control) as f32);
    assert_eq!(play(&mut tree, wheel), TreeIntent::None);
    assert_eq!(
        play(&mut tree, Event::Down(on_row(&look, rect, 0), NONE)),
        TreeIntent::Row(3, CHOSEN)
    );
    let at = on_row(&look, rect, 1);
    assert_eq!(
        play(&mut tree, Event::Secondary(at, NONE)),
        TreeIntent::Menu(Some(4), (at.0 as i64, at.1 as i64))
    );
    // A short tree: under its rows, the menu of the tree.
    let short = Forest::new(2);
    let mut tree = ScrolledTree::default();
    let at = on_row(&look, rect, 5);
    assert_eq!(
        tree.event(Event::Secondary(at, NONE), &look, rect, &short),
        TreeIntent::Menu(None, (at.0 as i64, at.1 as i64))
    );
}

/// One open branch and its leaves under it, a source that knows the parent of each row; it counts
/// the rows read.
struct Broad {
    count: usize,
    reads: Cell<usize>,
}

impl Branches for Broad {
    fn count(&self) -> usize {
        self.count
    }

    fn row(&self, index: usize) -> TreeSpec<'_> {
        self.reads.set(self.reads.get() + 1);
        TreeSpec {
            depth: usize::from(index > 0),
            branch: (index == 0).then_some(true),
            icon: None,
            name: LEAVES[index % LEAVES.len()],
            suffix: "",
            chosen: false,
            shown: None,
            greyed: false,
        }
    }

    fn parent(&self, index: usize) -> Option<usize> {
        (index > 0).then_some(0)
    }
}

#[test]
fn left_from_the_last_of_a_hundred_thousand_children_asks_its_parent_of_the_source() {
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        1.0,
    );
    let rect = tree_rect(&look);
    let broad = Broad {
        count: 100_000,
        reads: Cell::new(0),
    };
    let mut tree = ScrolledTree::default();
    tree.event(Event::Key(Key::End, NONE), &look, rect, &broad);
    broad.reads.set(0);
    assert_eq!(
        tree.event(Event::Key(Key::Left, NONE), &look, rect, &broad),
        TreeIntent::Row(0, CHOSEN)
    );
    assert!(broad.reads.get() <= 2, "{} rows read", broad.reads.get());
}

#[test]
fn a_tree_scrolled_under_a_pointer_that_stays_lights_the_eye_now_under_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let mut tree = ScrolledTree::default();
    let side = look.control_inline;
    let end = rect.w - look.scroll_room - look.row_padding;
    let eye = ((end - side / 2) as f32, on_row(&look, rect, 1).1);
    // The ground of the eye of the row seen at `row`, beside its glyph.
    let ground = |canvas: &Canvas, row: i64| {
        canvas.pixel(
            end - side + look.edge * 2,
            on_row(&look, rect, row).1 as i64,
        )
    };
    tree.event(Event::Move(eye, NONE), &look, rect, &forest);
    tree.event(Event::Wheel(eye, look.control as f32), &look, rect, &forest);
    let mut canvas = canvas(300, 400);
    tree.draw(&mut canvas, (&text, &look), rect, &forest, None);
    assert_eq!(
        ground(&canvas, 1),
        Some(look.elevated),
        "the eye under the pointer is lit"
    );
    assert_ne!(
        ground(&canvas, 0),
        Some(look.elevated),
        "the eye scrolled away from the pointer is not"
    );
}

#[test]
fn an_empty_or_flat_tree_takes_every_event_without_harm() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let empty = Forest::new(0);
    let mut canvas = canvas(300, 400);
    for rect in [
        tree_rect(&look),
        Rect::new(0, 0, 0, 0),
        Rect::new(5, 5, 3, 2),
    ] {
        let mut tree = ScrolledTree::default();
        for event in [
            Event::Key(Key::Down, NONE),
            Event::Key(Key::End, NONE),
            Event::Key(Key::Left, NONE),
            Event::Down((1.0, 1.0), NONE),
            Event::Up((1.0, 1.0), NONE),
            Event::Wheel((1.0, 1.0), 400.0),
        ] {
            assert_eq!(tree.event(event, &look, rect, &empty), TreeIntent::None);
        }
        tree.draw(&mut canvas, (&text, &look), rect, &empty, None);
        let full = Forest::new(50);
        tree.event(Event::Key(Key::End, NONE), &look, rect, &full);
        tree.draw(&mut canvas, (&text, &look), rect, &full, None);
        // The rows shrink under the row walked to: the keys start again from the end.
        let few = Forest::new(3);
        assert_eq!(
            tree.event(Event::Key(Key::Up, NONE), &look, rect, &few),
            TreeIntent::Row(2, CHOSEN)
        );
    }
}

/// A row, a group greyed with a « + » at its end, and a row chosen; under columns, a kind and a
/// dash past the name.
struct Groups;

impl Branches for Groups {
    fn count(&self) -> usize {
        3
    }

    fn row(&self, index: usize) -> TreeSpec<'_> {
        TreeSpec {
            depth: 0,
            branch: None,
            icon: Some((Icon::Cube, None)),
            name: LEAVES[index % LEAVES.len()],
            suffix: "",
            chosen: index == 2,
            shown: None,
            greyed: index == 1,
        }
    }

    fn action(&self, index: usize) -> Option<Icon> {
        (index == 1).then_some(Icon::Plus)
    }

    fn cell(&self, _: usize, column: usize) -> &str {
        if column == 1 { "Dossier" } else { "—" }
    }
}

/// The lightest of the pixels of `canvas` in the columns `xs` of the row `row` of the tree at
/// `rect`, as the sum of its three channels.
fn lightest(
    canvas: &Canvas,
    look: &Look,
    (rect, row): (Rect, i64),
    xs: std::ops::Range<i64>,
) -> u32 {
    let top = rect.y + row * look.control;
    xs.flat_map(|x| (top..top + look.control).map(move |y| (x, y)))
        .filter_map(|(x, y)| canvas.pixel(x, y))
        .map(|[red, green, blue, _]| u32::from(red) + u32::from(green) + u32::from(blue))
        .max()
        .unwrap_or(0)
}

/// The sum of the three channels of `ink`.
fn light(ink: crate::canvas::Pixel) -> u32 {
    ink[..3].iter().map(|channel| u32::from(*channel)).sum()
}

#[test]
fn a_row_greyed_chooses_nothing_its_button_still_plays_and_the_pointer_says_so() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = tree_rect(&look);
    let mut tree = ScrolledTree::default();
    let [down, up] = click(on_row(&look, rect, 1));
    assert_eq!(
        tree.event(down, &look, rect, &Groups),
        TreeIntent::None,
        "a press on a row greyed chooses nothing"
    );
    tree.event(up, &look, rect, &Groups);
    let line = tree.row_rect(&look, rect, (3, 1));
    let Some(plus) = TreeRow::parts(&look, line, (&Groups.row(1), Groups.action(1))).action else {
        panic!("the row greyed keeps its « + »");
    };
    let [down, up] = click(Rect::middle(plus));
    tree.event(down, &look, rect, &Groups);
    assert_eq!(
        tree.event(up, &look, rect, &Groups),
        TreeIntent::Row(1, RowIntent::Action),
        "its « + » plays"
    );
    // The pointer: not allowed over the row greyed, the hand over its « + » and over a row, the
    // arrow under the rows.
    let cursor = |point| tree.cursor_at(&look, rect, (&Groups, point));
    assert_eq!(cursor(on_row(&look, rect, 1)), Cursor::NotAllowed);
    assert_eq!(cursor(Rect::middle(plus)), Cursor::Pointer);
    assert_eq!(cursor(on_row(&look, rect, 0)), Cursor::Pointer);
    assert_eq!(cursor(on_row(&look, rect, 5)), Cursor::Default);
    // Drawn at rest: the name and the glyph of the row greyed are muted, nothing on it lighter;
    // the row before is written in the color of text.
    let mut canvas = canvas(300, 400);
    canvas.fill(0, 0, 300, 400, look.panel);
    ScrolledTree::default().draw(&mut canvas, (&text, &look), rect, &Groups, None);
    let name = 0..plus.x;
    assert!(lightest(&canvas, &look, (rect, 1), name.clone()) <= light(look.muted));
    assert!(lightest(&canvas, &look, (rect, 0), name) > light(look.muted));
}

#[test]
fn a_tree_under_columns_writes_its_cells_quiet_and_grounds_the_whole_row_chosen() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let rect = tree_rect(&look);
    let column = |title, width, drops| Column {
        title,
        width,
        drops,
        numeric: false,
    };
    let columns = [
        column("Nom", 0, 0),
        column("Type", 100, 1),
        column("Taille", 60, 2),
    ];
    let head = Rect::new(rect.x, rect.y, rect.w - look.scroll_room, look.control);
    let spans = ColumnHead::spans(&columns, head);
    let mut canvas = canvas(300, 400);
    canvas.fill(0, 0, 300, 400, look.panel);
    let tree = ScrolledTree::default();
    tree.draw_columns(
        &mut canvas,
        (&text, &look),
        rect,
        &Groups,
        (&columns, &spans),
    );
    // The far end of the last column, past its dash: the ground of the row chosen there, none on
    // a row not chosen.
    let Some((left, width)) = spans[2] else {
        panic!("the last column is shown");
    };
    let middle = |row: i64| row * look.control + look.control / 2;
    assert_eq!(canvas.pixel(left + width - 2, middle(0)), Some(look.panel));
    assert_ne!(canvas.pixel(left + width - 2, middle(2)), Some(look.panel));
    // The kind of a row is written in its column, quiet; on the row chosen, in the color of
    // text.
    let Some((left, width)) = spans[1] else {
        panic!("the column of the kind is shown");
    };
    let kind = left..left + width;
    let quiet = lightest(&canvas, &look, (rect, 0), kind.clone());
    assert!(quiet > light(look.panel), "the kind is written");
    assert!(quiet <= light(look.muted), "quiet");
    assert!(lightest(&canvas, &look, (rect, 2), kind) > light(look.muted));
}

const ROUNDS: [Round<'static>; 2] = [
    (
        "Liée à Main",
        "Son onglet montre le monde de cette scène, et le modèle choisi se construit avec ses \
         caméras et ses acteurs",
    ),
    (
        "Aucune",
        "Un film à part, sur une scène vide : il apporte lui-même ses caméras et ses acteurs. \
         Vous pourrez le lier à une scène dans ses Détails",
    ),
];

#[test]
fn a_list_of_rounds_lays_each_answer_with_what_it_does_and_a_click_on_a_line_chooses_it() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let width = 400;
    let height = RadioList::height(&text, &look, width, &ROUNDS);
    let rect = Rect::new(10, 20, width, height);
    // Each line: its padding above and under, its name, what it does wrapped under it.
    let style = look.caption.1;
    let line = text.line_height(style);
    assert!(
        height >= 2 * (2 * look.setting_padding + 2 * line),
        "{height}"
    );
    let mut list = RadioList::default();
    let first_name = (
        rect.x as f32 + 40.0,
        (rect.y + look.setting_padding + 4) as f32,
    );
    let last = (
        rect.x as f32 + 40.0,
        (rect.bottom() - look.setting_padding - 4) as f32,
    );
    let play = |list: &mut RadioList, point, chosen| {
        let [down, up] = click(point);
        list.event(down, (&text, &look), rect, (&ROUNDS, chosen));
        list.event(up, (&text, &look), rect, (&ROUNDS, chosen))
    };
    assert_eq!(
        play(&mut list, last, 0),
        Intent::Chosen(1),
        "the line of « none »"
    );
    assert_eq!(play(&mut list, last, 1), Intent::None, "the one chosen");
    assert_eq!(play(&mut list, first_name, 1), Intent::Chosen(0));
    // The hand over a round, the arrow over the words, as the web editor's (its round alone
    // shows the hand); the arrow out of the list.
    let round = |top: i64| {
        (
            (rect.x + look.tick / 2) as f32,
            (top + look.setting_padding + look.round.0 + look.tick / 2) as f32,
        )
    };
    let cursor = |point| RadioList::cursor_at((&text, &look), rect, &ROUNDS, point);
    assert_eq!(cursor(round(rect.y)), Cursor::Pointer);
    let second = rect.y + RadioList::height(&text, &look, width, &ROUNDS[..1]);
    assert_eq!(
        cursor(round(second)),
        Cursor::Pointer,
        "the round of « none »"
    );
    assert_eq!(cursor(first_name), Cursor::Default);
    assert_eq!(cursor(last), Cursor::Default);
    let under = (last.0, (rect.bottom() + 2) as f32);
    assert_eq!(cursor(under), Cursor::Default);
}

#[test]
fn a_list_of_rounds_fills_the_one_chosen_rules_between_its_lines_and_draws_without_allocating() {
    let (look, text) = (
        Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        ),
        text(1.0),
    );
    let width = 400;
    let height = RadioList::height(&text, &look, width, &ROUNDS);
    let rect = Rect::new(0, 0, width, height);
    let mut canvas = canvas(width as u32, height as u32);
    canvas.fill(0, 0, width, height, look.chassis);
    let list = RadioList::default();
    list.draw(&mut canvas, (&text, &look), rect, (&ROUNDS, 1));
    // The round of the second line holds its dot in the color of text; the first none.
    let dot = |line_top: i64| {
        let top = line_top + look.setting_padding + look.round.0;
        canvas.pixel(look.tick / 2, top + look.tick / 2)
    };
    let second_top = RadioList::height(&text, &look, width, &ROUNDS[..1]);
    assert_eq!(dot(second_top), Some(look.text), "the answer chosen");
    assert_eq!(dot(0), Some(look.chassis), "the other, empty");
    // A rule under the first line, none under the last.
    let rule = second_top - look.edge;
    assert_eq!(canvas.pixel(width - 1, rule), Some(look.border));
    assert_eq!(canvas.pixel(width - 1, height - 1), Some(look.chassis));
    let counted = allocation_counter::measure(|| {
        for _ in 0..16 {
            list.draw(&mut canvas, (&text, &look), rect, (&ROUNDS, 0));
        }
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn about_shows_the_mark_on_the_accent_then_the_name_and_a_button_to_the_licences_centred() {
    let text = test_kit::text(2.0);
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        2.0,
    );
    let mut canvas = Canvas::with_capacity(800 * 800);
    canvas.resize(800, 800);
    canvas.fill(0, 0, 800, 800, look.chassis);
    let room = Rect::new(40, 30, 720, 740);
    let words = AboutWords {
        name: "Trillion3D",
        version: "Version 0.0.0",
        rights: "© 2026",
        licences: "Licences",
    };
    AboutCard::draw(
        &mut canvas,
        (&text, &look),
        room,
        &words,
        &ButtonState::default(),
    );
    let side = crate::theme::px(crate::theme::ABOUT_MARK, look.scale);
    let middle = room.x + room.w / 2;
    // The square of the accent at the top, centred, the cube in it.
    assert_eq!(canvas.pixel(middle, room.y + 1), Some(look.accent));
    assert_eq!(
        canvas.pixel(middle - side / 2 - 1, room.y + side / 2),
        Some(look.chassis)
    );
    let cube =
        (room.y..room.y + side).any(|y| canvas.pixel(middle, y) == Some(look.accent_content));
    assert!(cube, "the cube in the colour over the accent");
    // The button under the words, centred.
    let button = AboutCard::button((&text, &look), room, &words);
    assert!(button.y > room.y + side + text.line_height(Style::Body) * 2);
    assert!((button.x + button.w / 2 - middle).abs() <= 1);
    // The name written between the mark and the button.
    let inked = (room.y + side..button.y).any(|y| {
        (room.x..room.right()).any(|x| canvas.pixel(x, y).is_some_and(|p| p != look.chassis))
    });
    assert!(inked, "the name, the version, the rights");
}

#[test]
fn a_card_shows_the_picture_of_its_kind_its_name_and_its_button_at_its_foot_when_it_holds() {
    let text = test_kit::text(2.0);
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        2.0,
    );
    let mut canvas = Canvas::with_capacity(400 * 800);
    canvas.resize(400, 800);
    canvas.fill(0, 0, 400, 800, look.panel);
    let room = Rect::new(20, 20, 360, 760);
    let spec = TileSpec {
        kind: (Icon::Cube, look.danger),
        title: "Rivage",
        sentence: "",
    };
    let button = ("Ouvrir", ButtonKind::Primary, &ButtonState::default());
    let drawn = TileCard::draw(
        &mut canvas,
        (&text, &look),
        room,
        (&spec, "Scène", ""),
        button,
    );
    let Some(placed) = drawn else {
        panic!("the button holds under the words");
    };
    assert_eq!(
        (placed.right(), placed.bottom()),
        (room.right(), room.bottom())
    );
    // The glyph of its kind, in its tint, in the middle of the picture, square across the room.
    let middle = room.x + room.w / 2;
    let glyph = (room.y..room.y + room.w).any(|y| canvas.pixel(middle, y) == Some(look.danger));
    assert!(glyph, "the glyph of its kind");
    // Its name and its line written between the picture and the button.
    let inked = (room.y + room.w..placed.y).any(|y| {
        (room.x..room.right()).any(|x| canvas.pixel(x, y).is_some_and(|p| p != look.panel))
    });
    assert!(inked, "its name and its line");
    // Too low for its button under its words: none drawn, none given.
    let low = Rect::new(20, 20, 360, 3 * look.control);
    assert_eq!(
        TileCard::draw(
            &mut canvas,
            (&text, &look),
            low,
            (&spec, "Scène", ""),
            button
        ),
        None
    );
}

/// A card given a note writes it on a row of its own under its line, muted, its picture giving
/// it the room; too low for its button under the note, it draws none.
#[test]
fn a_card_writes_its_note_under_its_line_and_keeps_its_button_under_it() {
    let text = test_kit::text(2.0);
    let look = Look::chart(
        &crate::settings::LookValues::default(),
        &crate::widgets::SystemLook::default(),
        2.0,
    );
    let room = Rect::new(20, 20, 360, 900);
    let spec = TileSpec {
        kind: (Icon::Cube, look.danger),
        title: "Rivage",
        sentence: "",
    };
    let button = ("Ouvrir", ButtonKind::Primary, &ButtonState::default());
    let drawn = |note: &str| {
        let mut canvas = Canvas::with_capacity(400 * 940);
        canvas.resize(400, 940);
        canvas.fill(0, 0, 400, 940, look.panel);
        let placed = TileCard::draw(
            &mut canvas,
            (&text, &look),
            room,
            (&spec, "Scène", note),
            button,
        );
        (canvas, placed)
    };
    let (noted, placed) = drawn("Un double-clic rouvre ce document");
    let Some(placed) = placed else {
        panic!("the button holds under the note");
    };
    // The picture a row shorter: the note's row, between the line and the button.
    let row = look.control;
    let side = (room.h - 4 * row - 2 * look.field_padding).min(room.w);
    let note_y = room.y + side + look.field_padding + 2 * row;
    let ink = |canvas: &Canvas, (from, to): (i64, i64)| {
        (from..to).any(|y| {
            (room.x..room.right()).any(|x| canvas.pixel(x, y).is_some_and(|p| p != look.panel))
        })
    };
    assert!(ink(&noted, (note_y, note_y + row)), "the note on its row");
    assert!(placed.y >= note_y + row, "the button under the note");
    // The note in the muted ink: none of its pixels lighter.
    let light =
        |pixel: crate::canvas::Pixel| pixel[..3].iter().map(|one| u32::from(*one)).sum::<u32>();
    let lightest = (note_y..note_y + row)
        .flat_map(|y| (room.x..room.right()).map(move |x| (x, y)))
        .filter_map(|(x, y)| noted.pixel(x, y))
        .map(light)
        .max();
    assert!(lightest <= Some(light(look.muted)), "the note muted");
    // Too low for its button under the note: none drawn, none given.
    let mut canvas = Canvas::with_capacity(400 * 400);
    canvas.resize(400, 400);
    let low = Rect::new(20, 20, 360, 4 * row - 1);
    let noted = (&spec, "Scène", "Un double-clic rouvre ce document");
    assert_eq!(
        TileCard::draw(&mut canvas, (&text, &look), low, noted, button),
        None
    );
}
