//! The bars of tools over the view of the scene (`docs/references/trillion3d-interface.md`
//! §4.11, §7.2): the column of tools at its top left and the bar beside it, each the component of
//! a bar of tools ([`widgets::Toolbar`]); here only what they hold. The column: the tools that add
//! (their kinds a list of modes), choose and move (the one armed in the accent), and those the
//! engine has not yet, greyed. The bar: the mode of the editor, the speed of the camera, the field
//! of view, how what is moved lies on a surface, the steps of the grid, of an angle and of a scale,
//! each a list whose lines open in a surface of its own; then play and stop, greyed (the engine
//! plays no game yet). The lists hold what is chosen while the engine does not. At the foot of
//! the column, behind its own rule, the menu of the views of the engine: each family of its views
//! a submenu, a family of one view a line of its own; the view drawn ticked, the views the engine
//! does not draw yet greyed.

use crate::canvas::Canvas;
use crate::command::Action;
use crate::icons::Icon;
use crate::labels::{ENGINE_VIEW_COUNT, ENGINE_VIEW_FAMILY_COUNT, Label, Language};
use crate::text::Text;
use crate::theme;
use crate::widgets::{
    Event, Lay, Level, Look, MenuEntry, MenuItem, Rect, Surface, Tool, ToolHost, ToolIntent,
    ToolItem, ToolList, Toolbar, write_number,
};

/// The two bars: the column of tools, and the bar beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bar {
    Column,
    Row,
}

impl Bar {
    pub(crate) const ALL: [Self; 2] = [Self::Column, Self::Row];

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Column => 0,
            Self::Row => 1,
        }
    }
}

/// The items of the column, of the bar, and the room for either.
const COLUMN_ITEMS: usize = 18;
const ROW_ITEMS: usize = 13;
const ITEMS_MOST: usize = if COLUMN_ITEMS > ROW_ITEMS {
    COLUMN_ITEMS
} else {
    ROW_ITEMS
};
/// In the column: the tool that adds a shape, the tool that chooses, the tool that moves.
pub(crate) const ADD_SHAPE: usize = 0;
pub(crate) const CHOOSE: usize = 5;
pub(crate) const MOVE: usize = 7;
/// In the column: the menu of the views of the engine, at its foot.
pub(crate) const VIEWS: usize = COLUMN_ITEMS - 1;
/// In the bar: the list of the mode, each list of numbers, the list of the surface, and the items
/// that always end the bar (the rule, play, stop).
const MODE: usize = 0;
const NUMBERS: [usize; NUMBER_LISTS] = [2, 3, 7, 8, 9];
const SURFACE: usize = 5;
const ENDING: usize = 3;
/// The list of the speed of the camera in the bar.
pub(crate) const SPEED: usize = 2;

/// The lists of numbers of the bar: the speed of the camera, the field of view, the steps of the
/// grid, of an angle, of a scale.
const NUMBER_LISTS: usize = 5;
/// The most lines a list of numbers has.
const LINES_MOST: usize = 7;

/// The shapes the tool that adds offers; the engine adds the box alone.
const SHAPES: [Label; 7] = [
    Label::PlaceCube,
    Label::PlaceSphere,
    Label::PlaceCylinder,
    Label::PlaceCone,
    Label::PlaceTorus,
    Label::PlacePlane,
    Label::PlaceShapeCapsule,
];
/// The lights the tool that adds a light offers; the engine adds none yet.
const LIGHTS: [Label; 3] = [Label::PlacePoint, Label::PlaceSun, Label::PlaceSpot];
/// The modes of the editor; the engine has the mode that chooses alone.
const MODES: [Label; 3] = [Label::ModeSelect, Label::ModeTerrain, Label::ModePlants];
/// How what is moved lies on a surface.
const SURFACES: [Label; 2] = [Label::Oriented, Label::SurfaceFlat];
/// The count of the views of the engine in each of its families, family after family in the order
/// of its table (their words: [`Label::EngineViewFamily`], [`Label::EngineView`]).
const VIEW_FAMILIES: [usize; ENGINE_VIEW_FAMILY_COUNT] = [1, 9, 4, 11, 6, 12, 4, 9, 8, 12, 7];
/// The one view the engine draws: the final image, the first of its table. Every other view is
/// greyed until the engine draws it.
const VIEW_DRAWN: usize = 0;

/// How a number of the bar is written.
#[derive(Clone, Copy)]
enum Unit {
    Speed,
    Degrees,
    Metres,
    Times,
}

/// The values of the list of numbers `list` (the style's, `theme.rs`), how they are written, and
/// the one it starts on (the default of its setting).
fn numbers(list: usize) -> (&'static [f64], Unit, f64) {
    match list {
        0 => (&theme::CAMERA_SPEEDS, Unit::Speed, theme::CAMERA_SPEED),
        1 => (
            &theme::FIELDS_OF_VIEW,
            Unit::Degrees,
            theme::FIELD_OF_VIEW_DEGREES,
        ),
        2 => (&theme::GRID_STEPS, Unit::Metres, theme::GRID_STEP),
        3 => (&theme::ANGLE_STEPS, Unit::Degrees, theme::ANGLE_STEP),
        _ => (&theme::SCALE_STEPS, Unit::Times, theme::SCALE_STEP),
    }
}

/// The decimals `value` needs to be written whole, two at most.
fn places(value: f64) -> usize {
    let whole = |scaled: f64| (scaled - scaled.round()).abs() < theme::NUMBER_EPSILON;
    if whole(value) {
        0
    } else if whole(value * 10.0) {
        1
    } else {
        2
    }
}

/// The words of the lists of numbers, written for a language (its decimal sign), and the lines of
/// the views of the engine in it: written again when the language changes, never on the path of
/// an image otherwise.
#[derive(Debug)]
struct Words {
    language: Option<Language>,
    numbers: [Vec<String>; NUMBER_LISTS],
    views: [MenuEntry<'static>; ENGINE_VIEW_COUNT],
}

impl Words {
    /// No word written yet.
    fn new() -> Self {
        Self {
            language: None,
            numbers: std::array::from_fn(|_| Vec::new()),
            views: [MenuEntry::Separator; ENGINE_VIEW_COUNT],
        }
    }

    /// Writes the words for `language`, unless they are written for it. Off the images.
    fn write(&mut self, language: Language) {
        if self.language == Some(language) {
            return;
        }
        self.language = Some(language);
        for (index, slot) in self.views.iter_mut().enumerate() {
            let drawn = index == VIEW_DRAWN;
            *slot = line(Label::EngineView(index).text(language), Some(drawn), !drawn);
        }
        for (list, words) in self.numbers.iter_mut().enumerate() {
            let (values, unit, _) = numbers(list);
            words.clear();
            for value in values {
                let mut word = String::new();
                if matches!(unit, Unit::Times) {
                    word.push('×');
                }
                let sign = crate::labels::decimal_sign();
                let _ = write_number(&mut word, *value, places(*value), sign);
                match unit {
                    Unit::Speed => word.push_str(" m/s"),
                    Unit::Degrees => word.push('°'),
                    Unit::Metres => {
                        word.push(' ');
                        word.push_str(Label::Metres.text(language));
                    }
                    Unit::Times => {}
                }
                words.push(word);
            }
        }
    }
}

/// A line of a list: its words, ticked when it is the one chosen, greyed when the engine does not
/// have it.
fn line(label: &str, tick: Option<bool>, disabled: bool) -> MenuEntry<'_> {
    MenuEntry::Item(MenuItem {
        tick,
        disabled,
        ..MenuItem::new(label)
    })
}

/// What the lists chose.
#[derive(Debug, Clone, Copy)]
struct Chosen {
    mode: usize,
    numbers: [usize; NUMBER_LISTS],
    surface: usize,
}

/// The lines of every list of the bars, and the value each list shows.
struct Lines<'a> {
    shapes: [MenuEntry<'a>; SHAPES.len()],
    lights: [MenuEntry<'a>; LIGHTS.len()],
    modes: [MenuEntry<'a>; MODES.len()],
    surfaces: [MenuEntry<'a>; SURFACES.len()],
    numbers: [([MenuEntry<'a>; LINES_MOST], usize); NUMBER_LISTS],
    shown: (&'a str, &'a str, [&'a str; NUMBER_LISTS]),
    /// The lines of the menu of the views of the engine: a submenu of its views by family, the
    /// view of a family of one.
    views: [MenuEntry<'a>; ENGINE_VIEW_FAMILY_COUNT],
}

/// The lines of the menu of the views of the engine, of the lines of its views `views` in
/// `language`: each family a submenu of its views, a family of one view its view.
fn view_families<'a>(
    views: &'a [MenuEntry<'a>],
    language: Language,
) -> [MenuEntry<'a>; ENGINE_VIEW_FAMILY_COUNT] {
    let mut first = 0;
    std::array::from_fn(|family| {
        let count = VIEW_FAMILIES[family];
        let members = views.get(first..first + count).unwrap_or(&[]);
        first += count;
        match members {
            [one] => *one,
            _ => MenuEntry::Submenu(
                MenuItem::new(Label::EngineViewFamily(family).text(language)),
                members,
            ),
        }
    })
}

impl<'a> Lines<'a> {
    fn new(words: &'a Words, chosen: Chosen, language: Language) -> Self {
        let tick = |index: usize, at: usize| Some(index == at);
        let numbers = std::array::from_fn(|list| {
            let words = &words.numbers[list];
            let mut lines = [MenuEntry::Separator; LINES_MOST];
            for (index, (slot, word)) in lines.iter_mut().zip(words).enumerate() {
                *slot = line(word, tick(index, chosen.numbers[list]), false);
            }
            (lines, words.len().min(LINES_MOST))
        });
        let shown_number = |list: usize| {
            words.numbers[list]
                .get(chosen.numbers[list])
                .map_or("", String::as_str)
        };
        let word = |labels: &[Label], at: usize| labels.get(at).map_or("", |l| l.text(language));
        Self {
            shapes: std::array::from_fn(|index| {
                line(SHAPES[index].text(language), None, index != 0)
            }),
            lights: LIGHTS.map(|label| line(label.text(language), None, true)),
            modes: std::array::from_fn(|index| {
                line(
                    MODES[index].text(language),
                    tick(index, chosen.mode),
                    index != 0,
                )
            }),
            surfaces: std::array::from_fn(|index| {
                line(
                    SURFACES[index].text(language),
                    tick(index, chosen.surface),
                    false,
                )
            }),
            numbers,
            shown: (
                word(&MODES, chosen.mode),
                word(&SURFACES, chosen.surface),
                std::array::from_fn(shown_number),
            ),
            views: view_families(&words.views, language),
        }
    }

    /// The items of `bar`; `moving` whether the tool that moves is armed; the bar keeps its first
    /// `keep` items, then those that end it. With their count.
    fn items(&'a self, bar: Bar, moving: bool, keep: usize) -> ([ToolItem<'a>; ITEMS_MOST], usize) {
        let off = |icon| ToolItem::button(icon, false, true);
        let mut items = [ToolItem::Separator; ITEMS_MOST];
        match bar {
            Bar::Column => {
                // The glyphs and the order of the web editor's column: what is added (shapes,
                // lights, figures, objects), then choose, navigate, move, turn, size; snap and the
                // space of the handles; the way the view draws and the four views.
                let column: [ToolItem<'a>; COLUMN_ITEMS] = [
                    ToolItem::Tool(Tool {
                        modes: &self.shapes,
                        ..Tool::new(Icon::Shapes)
                    }),
                    ToolItem::Tool(Tool {
                        modes: &self.lights,
                        ..Tool::new(Icon::Bulb)
                    }),
                    off(Icon::Person),
                    off(Icon::PlaceShapes),
                    ToolItem::Separator,
                    ToolItem::button(Icon::Select, !moving, false),
                    off(Icon::ThreeD),
                    ToolItem::button(Icon::Move, moving, false),
                    off(Icon::Axes),
                    off(Icon::Scale),
                    ToolItem::Separator,
                    off(Icon::Magnet),
                    off(Icon::AxesLocked),
                    ToolItem::Separator,
                    off(Icon::Hexagon),
                    off(Icon::Grid),
                    ToolItem::Separator,
                    ToolItem::Tool(Tool {
                        modes: &self.views,
                        ..Tool::new(Icon::LayersSearch)
                    }),
                ];
                items[..COLUMN_ITEMS].copy_from_slice(&column);
                (items, COLUMN_ITEMS)
            }
            Bar::Row => {
                let list = |icon, value, lines: &'a [MenuEntry<'a>]| {
                    ToolItem::List(ToolList {
                        icon: Some(icon),
                        value,
                        lines,
                        disabled: false,
                    })
                };
                let (mode, surface, numbers) = self.shown;
                let number = |at: usize, icon| {
                    let (lines, count) = &self.numbers[at];
                    list(icon, numbers[at], &lines[..*count])
                };
                let row: [ToolItem<'a>; ROW_ITEMS] = [
                    list(Icon::SelectBox, mode, &self.modes),
                    ToolItem::Separator,
                    number(0, Icon::Walk),
                    number(1, Icon::Aperture),
                    ToolItem::Separator,
                    list(Icon::Anchor, surface, &self.surfaces),
                    ToolItem::Separator,
                    number(2, Icon::Grid),
                    number(3, Icon::Angle),
                    number(4, Icon::Scale),
                    ToolItem::Separator,
                    // Play in green, Stop in red, as the web editor's transport.
                    ToolItem::Tool(Tool {
                        tone: Some(theme::SUCCESS),
                        disabled: true,
                        ..Tool::new(Icon::Play)
                    }),
                    ToolItem::Tool(Tool {
                        tone: Some(theme::DANGER),
                        disabled: true,
                        ..Tool::new(Icon::Stop)
                    }),
                ];
                // What gives way leaves no rule at its end.
                let mut kept = keep.min(ROW_ITEMS - ENDING);
                while kept > 0 && row[kept - 1] == ToolItem::Separator {
                    kept -= 1;
                }
                items[..kept].copy_from_slice(&row[..kept]);
                items[kept..kept + ENDING].copy_from_slice(&row[ROW_ITEMS - ENDING..]);
                (items, kept + ENDING)
            }
        }
    }
}

/// What a press in the bars asks of the editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ToolAsk {
    /// Nothing but to draw again (a hover, a list opened or closed, a choice the bar keeps).
    None,
    /// The command of this action.
    Play(Action),
}

/// The bars of tools over the view, where they lie, and what their lists chose.
#[derive(Debug)]
pub(crate) struct ViewTools {
    bars: [Toolbar; 2],
    words: Words,
    chosen: Chosen,
    /// The top left of each bar's frame, and its size, where it was last drawn (none: not drawn).
    frames: [Option<Rect>; 2],
    /// The items of the bar kept before those that end it, where it was last drawn.
    keep: usize,
}

impl ViewTools {
    /// The bars, their lists on the defaults of their settings. Off the images.
    pub(crate) fn new() -> Self {
        let numbers = std::array::from_fn(|list| {
            let (values, _, default) = numbers(list);
            values
                .iter()
                .position(|value| (value - default).abs() < theme::NUMBER_EPSILON)
                .unwrap_or(0)
        });
        Self {
            bars: [
                Toolbar::new(COLUMN_ITEMS, ToolHost::Bar, Lay::Column),
                Toolbar::new(ROW_ITEMS, ToolHost::Bar, Lay::Row),
            ],
            words: Words::new(),
            chosen: Chosen {
                mode: 0,
                numbers,
                surface: 0,
            },
            frames: [None; 2],
            keep: ROW_ITEMS - ENDING,
        }
    }

    /// Runs `with` on the bar `bar`, its items in `language` (`moving`: the tool that moves is
    /// armed) and the top left of its frame.
    fn with<R>(
        &mut self,
        bar: Bar,
        (moving, language): (bool, Language),
        with: impl FnOnce(&mut Toolbar, &[ToolItem<'_>], (i64, i64)) -> R,
    ) -> R {
        self.words.write(language);
        let Self {
            bars,
            words,
            chosen,
            frames,
            keep,
        } = self;
        let lines = Lines::new(words, *chosen, language);
        let (items, count) = lines.items(bar, moving, *keep);
        let at = frames[bar.index()].map_or((0, 0), |frame| (frame.x, frame.y));
        with(&mut bars[bar.index()], &items[..count], at)
    }

    /// The instant of the clock a submenu of the list open of the bar `bar` waited for opens at,
    /// if one waits.
    pub(crate) fn due(&self, bar: Bar) -> Option<u64> {
        self.bars[bar.index()].due()
    }

    /// The frame of the bar `bar` where it was last drawn, if it was.
    pub(crate) fn frame(&self, bar: Bar) -> Option<Rect> {
        self.frames[bar.index()]
    }

    /// Takes `event` of the main window for the bar `bar`: what it asks of the editor.
    pub(crate) fn event(
        &mut self,
        bar: Bar,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        state: (bool, Language),
    ) -> ToolAsk {
        let intent = self.with(bar, state, |toolbar, items, at| {
            toolbar.event(event, (text, look), at, items)
        });
        self.chose(bar, intent)
    }

    /// What the list open of the bar `bar` opens over the content (`Level::List`), or the submenu
    /// open from it (`Level::Sub`, the list lying at `list`, where its surface was placed), if
    /// one is open.
    pub(crate) fn surface(
        &mut self,
        bar: Bar,
        (level, list): (Level, Rect),
        (text, look): (&Text, &Look),
        state: (bool, Language),
    ) -> Option<Surface> {
        self.with(bar, state, |toolbar, items, _| {
            toolbar.surface((level, list), (text, look), items)
        })
    }

    /// Takes `event`, in the pixels of the surface of `level` of the list open of the bar `bar`
    /// (`size` large).
    pub(crate) fn event_surface(
        &mut self,
        bar: Bar,
        (level, event): (Level, Event<'_>),
        look: &Look,
        (state, size): ((bool, Language), (i64, i64)),
    ) -> ToolAsk {
        let intent = self.with(bar, state, |toolbar, items, _| {
            toolbar.event_surface((level, event), look, items, size)
        });
        self.chose(bar, intent)
    }

    /// What the pointer looks like at `point` of the surface of `level` of the list open of the
    /// bar `bar`, `size` large.
    pub(crate) fn surface_cursor(
        &mut self,
        bar: Bar,
        (level, look): (Level, &Look),
        state: (bool, Language),
        at: ((i64, i64), (f32, f32)),
    ) -> crate::widgets::Cursor {
        self.with(bar, state, |toolbar, items, _| {
            toolbar.surface_cursor((level, look), items, at)
        })
    }

    /// Draws the surface of `level` of the list open of the bar `bar` at (0, 0) of its canvas.
    pub(crate) fn draw_surface(
        &mut self,
        bar: Bar,
        (level, canvas): (Level, &mut Canvas),
        (text, look): (&Text, &Look),
        (state, size): ((bool, Language), (i64, i64)),
    ) {
        self.with(bar, state, |toolbar, items, _| {
            toolbar.draw_surface((level, canvas), (text, look), items, size);
        });
    }

    /// What the pointer looks like over the item `index` of the bar `bar`, as the bar says of a
    /// tool; a list is pressed as a tool is; a rule is no item.
    pub(crate) fn cursor(
        &mut self,
        bar: Bar,
        index: usize,
        state: (bool, Language),
    ) -> crate::widgets::Cursor {
        use crate::widgets::Cursor;
        self.with(bar, state, |_, items, _| match items.get(index) {
            Some(ToolItem::Tool(tool)) => Toolbar::cursor(std::slice::from_ref(tool), 0),
            Some(ToolItem::List(_)) => Cursor::hand(false),
            Some(ToolItem::Separator) | None => Cursor::Default,
        })
    }

    /// The item of the bar `bar` under the pointer that has a tooltip, and its rectangle.
    pub(crate) fn tip(
        &mut self,
        bar: Bar,
        (text, look): (&Text, &Look),
        state: (bool, Language),
    ) -> Option<(usize, Rect)> {
        self.with(bar, state, |toolbar, items, at| {
            toolbar
                .tip((text, look), at, items)
                .map(|(index, rect, _)| (index, rect))
        })
    }

    /// Where the item `index` of the bar `bar` lies, as the bar lays it.
    pub(crate) fn item_rect(
        &mut self,
        bar: Bar,
        (text, look): (&Text, &Look),
        state: (bool, Language),
        index: usize,
    ) -> Option<Rect> {
        self.with(bar, state, |toolbar, items, at| {
            toolbar.item_rect((text, look), at, (items, index))
        })
    }

    /// What the tooltip of the item `index` of the bar `bar` says: its name, or that the engine
    /// has it not yet.
    pub(crate) fn tip_of(bar: Bar, index: usize) -> Label {
        match (bar, index) {
            (Bar::Column, ADD_SHAPE) => Label::GroupShapes,
            (Bar::Column, CHOOSE) => Label::ToolSelect,
            (Bar::Column, MOVE) => Label::ToolMove,
            (Bar::Column, VIEWS) => Label::EngineViews,
            (Bar::Row, MODE) => Label::ModeSelect,
            (Bar::Row, SURFACE) => Label::Oriented,
            _ => Label::NotYet,
        }
    }

    /// Draws the bars over `view` (§4.11): the column at its top left, the bar beside it, each
    /// within the view (the lists of the bar give way first, the last first, when it is narrow).
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (view, inset): (Rect, i64),
        state: (bool, Language),
    ) {
        let column_at = (view.x + inset, view.y + inset);
        let (column_w, column_h) = self.with(Bar::Column, state, |toolbar, items, _| {
            toolbar.size((text, look), items)
        });
        let fits = column_h <= view.h - 2 * inset && column_w <= view.w - 2 * inset;
        self.frames[0] = fits.then(|| Rect::new(column_at.0, column_at.1, column_w, column_h));
        let row_at = (column_at.0 + column_w + inset, column_at.1);
        let room = view.right() - inset - row_at.0;
        // The items kept: as many as the room holds.
        let before = self.keep;
        self.keep = ROW_ITEMS - ENDING;
        loop {
            let (width, _) = self.with(Bar::Row, state, |toolbar, items, _| {
                toolbar.size((text, look), items)
            });
            if width <= room || self.keep == 0 {
                break;
            }
            self.keep -= 1;
        }
        // A list that gave way while open closes.
        if self.keep != before {
            let _ = self.event(Bar::Row, Event::FocusLost, (text, look), state);
        }
        let (row_w, row_h) = self.with(Bar::Row, state, |toolbar, items, _| {
            toolbar.size((text, look), items)
        });
        let row_fits = fits && row_w <= room && row_h <= view.h - 2 * inset;
        self.frames[1] = row_fits.then(|| Rect::new(row_at.0, row_at.1, row_w, row_h));
        for bar in Bar::ALL {
            if self.frames[bar.index()].is_some() {
                self.with(bar, state, |toolbar, items, at| {
                    toolbar.draw(canvas, (text, look), at, items);
                });
            }
        }
    }

    /// What the intent `intent` of the bar `bar` asks: a tool armed, a box added, a line kept.
    fn chose(&mut self, bar: Bar, intent: ToolIntent) -> ToolAsk {
        match (bar, intent) {
            (Bar::Column, ToolIntent::Pressed(CHOOSE)) => ToolAsk::Play(Action::ToolSelect),
            (Bar::Column, ToolIntent::Pressed(MOVE)) => ToolAsk::Play(Action::ToolMove),
            (Bar::Column, ToolIntent::Chosen(ADD_SHAPE, 0)) => ToolAsk::Play(Action::CreateBox),
            (Bar::Row, ToolIntent::Chosen(MODE, line)) => {
                self.chosen.mode = line;
                ToolAsk::None
            }
            (Bar::Row, ToolIntent::Chosen(SURFACE, line)) => {
                self.chosen.surface = line;
                ToolAsk::None
            }
            (Bar::Row, ToolIntent::Chosen(item, line)) => {
                if let Some(list) = NUMBERS.iter().position(|at| *at == item) {
                    self.chosen.numbers[list] = line;
                }
                ToolAsk::None
            }
            _ => ToolAsk::None,
        }
    }

    /// The item of a bar named `name` (`--open view.<name>`): add, light, views, mode, speed,
    /// field, surface, grid, angle or scale.
    pub(crate) fn item_named(name: &str) -> Option<(Bar, usize)> {
        Some(match name {
            "add" => (Bar::Column, ADD_SHAPE),
            "light" => (Bar::Column, ADD_SHAPE + 1),
            "views" => (Bar::Column, VIEWS),
            "mode" => (Bar::Row, MODE),
            "surface" => (Bar::Row, SURFACE),
            "speed" => (Bar::Row, NUMBERS[0]),
            "field" => (Bar::Row, NUMBERS[1]),
            "grid" => (Bar::Row, NUMBERS[2]),
            "angle" => (Bar::Row, NUMBERS[3]),
            "scale" => (Bar::Row, NUMBERS[4]),
            _ => return None,
        })
    }

    /// The line chosen in the list of numbers at `item` of the bar, if it is one.
    pub(crate) fn number_chosen(&self, item: usize) -> Option<usize> {
        let list = NUMBERS.iter().position(|at| *at == item)?;
        Some(self.chosen.numbers[list])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_written_with_the_decimals_it_needs() {
        assert_eq!(places(4.0), 0);
        assert_eq!(places(0.5), 1);
        assert_eq!(places(0.25), 2);
    }

    #[test]
    fn the_transport_plays_in_green_and_stops_in_red_at_the_end_of_the_row() {
        let mut words = Words::new();
        words.write(Language::French);
        let lines = Lines::new(&words, ViewTools::new().chosen, Language::French);
        let (items, count) = lines.items(Bar::Row, false, ROW_ITEMS);
        let tone = |item: ToolItem<'_>| match item {
            ToolItem::Tool(tool) => (tool.icon, tool.tone),
            _ => panic!("the transport is two buttons"),
        };
        assert_eq!(
            [tone(items[count - 2]), tone(items[count - 1])],
            [
                (Icon::Play, Some(theme::SUCCESS)),
                (Icon::Stop, Some(theme::DANGER)),
            ]
        );
    }

    #[test]
    fn the_lists_start_on_the_defaults_of_their_settings() {
        let tools = ViewTools::new();
        for (list, at) in tools.chosen.numbers.into_iter().enumerate() {
            let (values, _, default) = numbers(list);
            assert!(
                (values[at] - default).abs() < theme::NUMBER_EPSILON,
                "{list}"
            );
        }
    }

    #[test]
    fn the_column_wears_the_glyphs_of_the_web_editor_s_in_its_order() {
        let mut words = Words::new();
        words.write(Language::French);
        let lines = Lines::new(&words, ViewTools::new().chosen, Language::French);
        let (items, count) = lines.items(Bar::Column, false, 0);
        let glyphs: Vec<Option<Icon>> = items[..count]
            .iter()
            .map(|item| match item {
                ToolItem::Tool(tool) => Some(tool.icon),
                _ => None,
            })
            .collect();
        let tool = Some;
        assert_eq!(
            glyphs,
            [
                tool(Icon::Shapes),
                tool(Icon::Bulb),
                tool(Icon::Person),
                tool(Icon::PlaceShapes),
                None,
                tool(Icon::Select),
                tool(Icon::ThreeD),
                tool(Icon::Move),
                tool(Icon::Axes),
                tool(Icon::Scale),
                None,
                tool(Icon::Magnet),
                tool(Icon::AxesLocked),
                None,
                tool(Icon::Hexagon),
                tool(Icon::Grid),
                None,
                tool(Icon::LayersSearch),
            ]
        );
        assert_eq!(glyphs[CHOOSE], Some(Icon::Select));
        assert_eq!(glyphs[MOVE], Some(Icon::Move));
    }

    #[test]
    fn the_menu_of_the_views_has_a_submenu_by_family_and_greys_what_the_engine_does_not_draw() {
        assert_eq!(VIEW_FAMILIES.iter().sum::<usize>(), ENGINE_VIEW_COUNT);
        let mut words = Words::new();
        words.write(Language::French);
        let lines = Lines::new(&words, ViewTools::new().chosen, Language::French);
        let (items, _) = lines.items(Bar::Column, false, 0);
        let ToolItem::Tool(tool) = items[VIEWS] else {
            panic!("the menu of the views is a tool");
        };
        assert_eq!(items[VIEWS - 1], ToolItem::Separator);
        assert_eq!(tool.icon, Icon::LayersSearch, "layers and a lens");
        assert_eq!(tool.modes.len(), ENGINE_VIEW_FAMILY_COUNT);
        // The family of one view is its view: the final image, drawn, ticked, playable.
        let MenuEntry::Item(lit) = tool.modes[0] else {
            panic!("a family of one view is a line");
        };
        assert_eq!(
            (lit.label, lit.tick, lit.disabled),
            ("Éclairé", Some(true), false)
        );
        // Every other family is a submenu of its views, in the order of the table, greyed.
        let mut seen = 1;
        for (family, entry) in tool.modes.iter().enumerate().skip(1) {
            let MenuEntry::Submenu(item, views) = entry else {
                panic!("family {family} is a submenu");
            };
            assert_eq!(
                item.label,
                Label::EngineViewFamily(family).text(Language::French)
            );
            assert_eq!(views.len(), VIEW_FAMILIES[family]);
            for view in *views {
                let MenuEntry::Item(view) = view else {
                    panic!("a view is a line");
                };
                assert_eq!(view.label, Label::EngineView(seen).text(Language::French));
                assert_eq!((view.tick, view.disabled), (Some(false), true));
                seen += 1;
            }
        }
        assert_eq!(seen, ENGINE_VIEW_COUNT);
        let MenuEntry::Submenu(geometry, views) = tool.modes[1] else {
            panic!("geometry is a submenu");
        };
        assert_eq!(geometry.label, "Géométrie");
        assert_eq!(views[0], line("Rayons X", Some(false), true));
        assert_eq!(ViewTools::tip_of(Bar::Column, VIEWS), Label::EngineViews);
    }

    #[test]
    fn a_family_of_the_views_opens_its_submenu_at_the_right_of_its_line_and_a_view_greyed_is_not_chosen()
     {
        use crate::widgets::test_kit::{center, click, text};
        use crate::widgets::{Mods, Rect};
        let (text, look) = (text(1.0), Look::chart(1.0));
        let (setup, state) = ((&text, &look), (false, Language::French));
        let work = Rect::new(0, 0, 4000, 4000);
        let mut tools = ViewTools::new();
        let Some(button) = tools.item_rect(Bar::Column, setup, state, VIEWS) else {
            panic!("the menu of the views is laid");
        };
        for event in click(center(button)) {
            tools.event(Bar::Column, event, setup, state);
        }
        let list = (Level::List, Rect::default());
        let Some(surface) = tools.surface(Bar::Column, list, setup, state) else {
            panic!("a click opens the menu of the views");
        };
        let placed = surface.place(work);
        let size = (placed.w, placed.h);
        // The pointer on the second line, geometry: its submenu opens at its right.
        let line_middle = |index: i64| {
            let top = look.menu_padding + index * (look.control + look.menu_gap);
            ((size.0 / 2) as f32, (top + look.control / 2) as f32)
        };
        let over = (Level::List, Event::Move(line_middle(1), Mods::NONE));
        tools.event_surface(Bar::Column, over, &look, (state, size));
        // Once the pointer has rested on it, by the clock the bar is given.
        let due = look.submenu_delay;
        assert_eq!(tools.due(Bar::Column), Some(due));
        let rested = (Level::List, Event::Tick(due));
        tools.event_surface(Bar::Column, rested, &look, (state, size));
        let Some(sub) = tools.surface(Bar::Column, (Level::Sub, placed), setup, state) else {
            panic!("the submenu of geometry opens");
        };
        let sub = sub.place(work);
        assert_eq!(sub.x, placed.right(), "at the right of the list");
        let sub_size = (sub.w, sub.h);
        let [down, up] = click(line_middle(0));
        tools.event_surface(Bar::Column, (Level::Sub, down), &look, (state, sub_size));
        let ask = tools.event_surface(Bar::Column, (Level::Sub, up), &look, (state, sub_size));
        assert_eq!(ask, ToolAsk::None);
        assert!(
            tools.surface(Bar::Column, list, setup, state).is_some(),
            "a view greyed is not chosen: the menu stays open"
        );
    }

    #[test]
    fn what_gives_way_leaves_no_rule_and_keeps_play_and_stop() {
        let words = Words::new();
        let chosen = ViewTools::new().chosen;
        let lines = Lines::new(&words, chosen, Language::French);
        for keep in 0..=ROW_ITEMS - ENDING {
            let (items, count) = lines.items(Bar::Row, false, keep);
            let kept = &items[..count - ENDING];
            assert!(kept.last() != Some(&ToolItem::Separator), "{keep}");
            assert!(matches!(items[count - 1], ToolItem::Tool(_)));
            assert!(matches!(items[count - 2], ToolItem::Tool(_)));
        }
    }
}
