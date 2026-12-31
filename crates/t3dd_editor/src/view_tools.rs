//! The bars of tools over the view of the scene: the column of tools at its top left and the
//! bar beside it, each the component of a bar of tools (`widgets::Toolbar`); here only what
//! they hold. The column: the tools that add (their kinds a list of modes), choose and move
//! (the one armed in the accent), and those the engine has not yet, greyed; while an entity is
//! chosen, the tools that act on it too (delete and frame play their commands), which leave it
//! while nothing is; in a view too low for it, it wraps into a second column. The bar: the mode
//! of the editor, the speed of the camera, the field of view, how what is moved lies on a
//! surface, the steps of the grid, of an angle and of a scale, each a list whose lines open in
//! a surface of its own; then play and stop, greyed (the engine plays no game yet). The lists
//! hold what is chosen while the engine does not. At the foot of the column, behind its own
//! rule, the menu of the views of the engine: each family of its views a submenu, a family of
//! one view a line of its own; the view drawn ticked, the views the engine does not draw yet
//! greyed.

use t3dd_ecs::EntityHandle;

use crate::command::Action;
use crate::labels::{ENGINE_VIEW_COUNT, ENGINE_VIEW_FAMILY_COUNT, Label, Language};
use crate::navigation_profile::{NavigationProfile, Scheme};
use crate::pose::PoseWay;
use crate::session::Editor;
use crate::theme;
use crate::ui::Rect;
use t3dd_base::saturated_u32;
use t3dd_controls::canvas::Canvas;
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{
    Event, Lay, Level, Look, MenuButton, MenuEntry, MenuItem, Surface, Tool, ToolHost, ToolIntent,
    ToolItem, ToolList, Toolbar, write_number,
};

/// The two bars: the column of tools, and the bar beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bar {
    Column,
    Row,
}

// Its place, or their count, in the group above.
t3dd_base::define_choice_table!(pub(crate) Bar { Column, Row });

/// What the bars know of the editor: the tool armed (none: the one that chooses), whether its
/// gestures go by steps, the entity chosen, if
/// one is, whether the scene is the document in front, the speed of the camera, in metres a
/// second, and why what edits the world is refused for now, if it is
/// ([`crate::session::Editor::edits_refused`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Held {
    pub(crate) tool: Option<PoseWay>,
    pub(crate) snapping: bool,
    pub(crate) chosen: Option<EntityHandle>,
    pub(crate) in_front: bool,
    pub(crate) speed: f32,
    pub(crate) refused: Option<Label>,
}

impl Held {
    /// What `editor` holds.
    pub(crate) fn of(editor: &Editor) -> Self {
        Self {
            tool: editor.kept().tool,
            snapping: editor.kept().snapping,
            chosen: editor.kept().selection.lead(),
            in_front: editor.history.in_front(),
            speed: editor.camera.speed(),
            refused: editor.edits_refused(),
        }
    }
}

/// A place of the column: a rule between two groups, or the tool it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Rule,
    AddShape,
    AddLight,
    AddObject,
    Choose,
    Navigate,
    Move,
    Turn,
    Size,
    Snap,
    HandleSpace,
    Duplicate,
    Group,
    Delete,
    Display,
    Quad,
    Frame,
    Isolate,
    Hide,
    Views,
}

/// Fixed (structure): the column with nothing chosen, in the web editor's order: what is added (shapes, lights,
/// objects; the figures, which nothing adds yet, are not shown, as a tool that does nothing is
/// not); choose, navigate, move, turn, size; snap and the space of the handles; the way the view
/// draws and the four views; the menu of the views of the engine at its foot.
const COLUMN_BARE: [Slot; 17] = [
    Slot::AddShape,
    Slot::AddLight,
    Slot::AddObject,
    Slot::Rule,
    Slot::Choose,
    Slot::Navigate,
    Slot::Move,
    Slot::Turn,
    Slot::Size,
    Slot::Rule,
    Slot::Snap,
    Slot::HandleSpace,
    Slot::Rule,
    Slot::Display,
    Slot::Quad,
    Slot::Rule,
    Slot::Views,
];
/// Fixed (structure): the column with an entity chosen: the same, and the tools that act on what is chosen, which
/// leave it while nothing is: duplicate, group and delete after the space of the handles; frame,
/// isolate and hide after the four views.
const COLUMN_CHOSEN: [Slot; 25] = [
    Slot::AddShape,
    Slot::AddLight,
    Slot::AddObject,
    Slot::Rule,
    Slot::Choose,
    Slot::Navigate,
    Slot::Move,
    Slot::Turn,
    Slot::Size,
    Slot::Rule,
    Slot::Snap,
    Slot::HandleSpace,
    Slot::Rule,
    Slot::Duplicate,
    Slot::Group,
    Slot::Delete,
    Slot::Rule,
    Slot::Display,
    Slot::Quad,
    Slot::Rule,
    Slot::Frame,
    Slot::Isolate,
    Slot::Hide,
    Slot::Rule,
    Slot::Views,
];

impl Slot {
    /// The command whose rule the tool of the place plays by, if it plays one: the rule its key
    /// and its row of a menu play by.
    fn rule(self) -> Option<Action> {
        match self {
            Self::AddShape => Some(Action::CreateBox),
            Self::Choose => Some(Action::ToolSelect),
            Self::Move => Some(Action::ToolMove),
            Self::Turn => Some(Action::ToolRotate),
            Self::Size => Some(Action::ToolScale),
            Self::Snap => Some(Action::ToggleSnapping),
            Self::Delete => Some(Action::Remove),
            Self::Frame => Some(Action::FrameChosen),
            Self::Hide => Some(Action::HideChosen),
            _ => None,
        }
    }

    /// Why its tool waits, greyed, as `held` holds, if it does: it edits the world while one is
    /// being made, which its command refuses ([`Action::waits_for`]).
    fn waits(self, held: Held) -> Option<Label> {
        self.rule()?.waits_for(held.refused)
    }
}

/// The places of the column, an entity `chosen` or not.
fn column(chosen: bool) -> &'static [Slot] {
    if chosen { &COLUMN_CHOSEN } else { &COLUMN_BARE }
}

/// The items of the column at most, of the bar, and the room for either.
const COLUMN_ITEMS: usize = COLUMN_CHOSEN.len();
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const ROW_ITEMS: usize = 13;
const ITEMS_MOST: usize = if COLUMN_ITEMS > ROW_ITEMS {
    COLUMN_ITEMS
} else {
    ROW_ITEMS
};
/// Fixed (structure): in the column, an entity chosen or not: the tool that adds a shape, the tool that chooses, the
/// tool that moves.
pub(crate) const ADD_SHAPE: usize = 0;
/// Fixed (structure): its place or its count, in the group above.
#[cfg(any(test, feature = "self-test"))]
pub(crate) const CHOOSE: usize = 4;
/// Fixed (structure): its place or its count, in the group above.
#[cfg(any(test, feature = "self-test"))]
pub(crate) const MOVE: usize = 6;

/// Fixed (structure): in the column, an entity chosen or not: the list of the profiles of the
/// navigation.
const NAVIGATE: usize = 5;
/// Fixed (structure): the most lines that list has: the profiles, a rule, and each press the
/// profile chosen reads (the table of `navigation_profile.rs` has seven at most).
const SCHEME_LINES: usize = NavigationProfile::ALL.len() + 1 + 8;

/// In the column, an entity `chosen` or not: the menu of the views of the engine, at its foot.
pub(crate) fn views(chosen: bool) -> usize {
    column(chosen).len() - 1
}

/// What the tooltip of an item of a bar says: its name, what it does, and the action whose
/// shortcut it writes (the session's shortcuts give its words).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ToolTip {
    pub(crate) name: Label,
    pub(crate) explains: Option<Label>,
    pub(crate) action: Option<Action>,
}
/// Fixed (structure): in the bar: the list of the mode, each list of numbers, the list of the surface, and the items
/// that always end the bar (the rule, play, stop).
const MODE: usize = 0;
/// Fixed (structure): its place or its count, in the group above.
const NUMBERS: [usize; NUMBER_LISTS] = [2, 3, 7, 8, 9];
/// Fixed (structure): its place or its count, in the group above.
const SURFACE: usize = 5;
/// Fixed (structure): its place or its count, in the group above.
const ENDING: usize = 3;
/// The list of the speed of the camera in the bar.
pub(crate) const SPEED: usize = NUMBERS[SPEED_LIST];
/// Fixed (structure): among the lists of numbers, the one of the speed of the camera, the one of
/// the field of view, the one of the step of the grid, those of the steps of an angle and of a
/// scale (see [`numbers`]).
const SPEED_LIST: usize = 0;
/// Fixed (structure): its place or its count, in the group above.
const FIELD_LIST: usize = 1;
/// Fixed (structure): its place or its count, in the group above.
const GRID_LIST: usize = 2;
/// Fixed (structure): its place or its count, in the group above.
const ANGLE_LIST: usize = 3;
/// Fixed (structure): its place or its count, in the group above.
const SCALE_LIST: usize = 4;

/// Fixed (structure): the lists of numbers of the bar: the speed of the camera, the field of view, the steps of the
/// grid, of an angle, of a scale.
const NUMBER_LISTS: usize = 5;
/// The most lines a list of numbers has: the most values its setting holds
/// (`editor.navigation.speed_choices`, `editor.chart.*_steps`, `editor.chart.fields_of_view`).
const LINES_MOST: usize = *crate::settings::NavigationSettings::SPEED_CHOICES_LENGTH.end() as usize;

// Every list of numbers fits the lines of a list: a bound of a setting raised past the speeds'
// stops the build here, not a list cut short (finding A10).
const _: () = {
    use crate::settings::ChartValues as Chart;
    let lists = [
        *Chart::FIELDS_OF_VIEW_LENGTH.end(),
        *Chart::GRID_STEPS_LENGTH.end(),
        *Chart::ANGLE_STEPS_LENGTH.end(),
        *Chart::SCALE_STEPS_LENGTH.end(),
    ];
    let mut list = 0;
    while list < lists.len() {
        assert!(
            lists[list] as usize <= LINES_MOST,
            "a list of numbers longer than its lines"
        );
        list += 1;
    }
};

/// Fixed (structure): the shapes the tool that adds offers; the engine adds the box alone.
const SHAPES: [Label; 7] = [
    Label::PlaceCube,
    Label::PlaceSphere,
    Label::PlaceCylinder,
    Label::PlaceCone,
    Label::PlaceTorus,
    Label::PlacePlane,
    Label::PlaceShapeCapsule,
];
/// Fixed (structure): the lights the tool that adds a light offers; the engine adds none yet.
const LIGHTS: [Label; 3] = [Label::PlacePoint, Label::PlaceSun, Label::PlaceSpot];
/// Fixed (structure): the objects the tool that places an object offers, every thing to place that is neither a
/// shape nor a light, in the order of the web editor's; the engine places none yet.
const OBJECTS: [Label; 13] = [
    Label::PlaceGroup,
    Label::PlaceStart,
    Label::PlaceTrigger,
    Label::PlaceCamera,
    Label::PlaceArm,
    Label::PlaceCapsule,
    Label::PlaceConstraint,
    Label::PlaceParticles,
    Label::PlaceAmbientSound,
    Label::PlaceAudioVolume,
    Label::PlaceSequencePlayer,
    Label::PlaceCameraRail,
    Label::PlaceCameraCrane,
];
/// Fixed (structure): the modes of the editor; the engine has the mode that chooses alone.
const MODES: [Label; 3] = [Label::ModeSelect, Label::ModeTerrain, Label::ModePlants];
/// Fixed (structure): how what is moved lies on a surface.
const SURFACES: [Label; 2] = [Label::Oriented, Label::SurfaceFlat];
/// Fixed (structure): the line the list of [`SURFACES`] shows: the first, the list greyed while nothing moved lies on
/// a surface.
const SURFACE_SHOWN: usize = 0;
/// Fixed (structure): the count of the views of the engine in each of its families, family after family in the order
/// of its table (their words: [`Label::EngineViewFamily`], [`Label::EngineView`]).
const VIEW_FAMILIES: [usize; ENGINE_VIEW_FAMILY_COUNT] = [1, 9, 4, 11, 6, 12, 4, 9, 8, 12, 7];
/// Fixed (structure): the one view the engine draws: the final image, the first of its table. Every other view is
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

/// The values of the list of numbers `list`, how they are written, and the one it starts on (the
/// default of its setting): the speeds of the camera are those of `speeds`, its settings
/// (`editor.navigation.speed_choices`, `editor.navigation.fly_speed`); the others the style's
/// (`theme.rs`).
fn numbers(list: usize, speeds: &Speeds) -> (&[f64], Unit, f64) {
    let unit = match list {
        SPEED_LIST => Unit::Speed,
        FIELD_LIST | ANGLE_LIST => Unit::Degrees,
        GRID_LIST => Unit::Metres,
        _ => Unit::Times,
    };
    if list == SPEED_LIST {
        return (&speeds.choices, unit, speeds.start);
    }
    let (values, start) = speeds
        .others
        .get(list - 1)
        .map_or((&[][..], 0.0), |(values, start)| (&values[..], *start));
    (values, unit, start)
}

/// Fixed (structure): the most decimals a number of a list of the bar is written with.
const MOST_PLACES: usize = 2;

/// The decimals `value` needs to be written whole, two at most.
fn places(value: f64) -> usize {
    let whole = |scaled: f64| (scaled - scaled.round()).abs() < theme::NUMBER_EPSILON;
    if whole(value) {
        0
    } else if whole(value * crate::readout::TENTHS) {
        1
    } else {
        MOST_PLACES
    }
}

/// The decimals `value` is written with in `unit`: those it needs, and one at least for a speed.
fn decimals(value: f64, unit: Unit) -> usize {
    match unit {
        Unit::Speed => places(value).max(theme::CAMERA_SPEED_DECIMALS),
        Unit::Degrees | Unit::Metres | Unit::Times => places(value),
    }
}

/// The words of the lists of numbers, written for a language (its decimal sign), and the lines of
/// the views of the engine in it: written again when the language changes, never on the path of
/// an image otherwise.
#[derive(Debug)]
struct Words {
    language: Option<Language>,
    speeds: Speeds,
    numbers: [Vec<String>; NUMBER_LISTS],
    /// The words of the value each list starts on, shown when no line of its list has it.
    starts: [String; NUMBER_LISTS],
    views: [MenuEntry<'static>; ENGINE_VIEW_COUNT],
    /// Each press the profile of the navigation reads, and what it does.
    presses: Vec<(String, &'static str)>,
}

impl Words {
    /// No word written yet, the speeds of the camera `speeds`.
    fn new(speeds: Speeds) -> Self {
        Self {
            language: None,
            speeds,
            numbers: std::array::from_fn(|_| Vec::new()),
            starts: std::array::from_fn(|_| String::new()),
            views: [MenuEntry::Separator; ENGINE_VIEW_COUNT],
            presses: Vec::new(),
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
        self.presses.clear();
        for (what, chord) in self.speeds.scheme.uses() {
            let mut press = String::new();
            chord.write_words(&mut press, language);
            self.presses.push((press, what.label().text(language)));
        }
        for (list, (words, start_word)) in self.numbers.iter_mut().zip(&mut self.starts).enumerate()
        {
            let (values, unit, start) = numbers(list, &self.speeds);
            start_word.clear();
            write_value(start_word, start, unit, language);
            words.clear();
            for value in values {
                let mut word = String::new();
                write_value(&mut word, *value, unit, language);
                words.push(word);
            }
        }
    }
}

/// Writes `value` in `unit` in `word`, as a line of a list of numbers of the bar writes it in
/// `language`.
fn write_value(word: &mut String, value: f64, unit: Unit, language: Language) {
    if matches!(unit, Unit::Times) {
        word.push('×');
    }
    let sign = crate::labels::decimal_sign();
    let _ = write_number(word, value, decimals(value, unit), sign);
    match unit {
        Unit::Speed => {
            word.push(' ');
            word.push_str(Label::MetresPerSecond.text(language));
        }
        Unit::Degrees => word.push('°'),
        Unit::Metres => {
            word.push(' ');
            word.push_str(Label::Metres.text(language));
        }
        Unit::Times => {}
    }
}

/// The speeds of the list « Speed » of the bar and the one it starts on, in metres a second: the
/// settings `editor.navigation.speed_choices` and `editor.navigation.fly_speed`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Speeds {
    pub(crate) choices: Vec<f64>,
    pub(crate) start: f64,
    /// The profile of the navigation, which the list of the column shows.
    scheme: Scheme,
    /// The other lists of numbers of the bar and the value each starts on, in their order (the
    /// fields of view, the steps of the grid, of an angle, of a scale): the chart's
    /// (`editor.chart.*`).
    others: [(Vec<f64>, f64); NUMBER_LISTS - 1],
}

impl Speeds {
    /// The speeds the settings `navigation` give, and the other lists the chart of the editor
    /// gives. Off the images: it allocates the lists.
    pub(crate) fn of(navigation: &crate::settings::NavigationSettings) -> Self {
        let chart = theme::chart();
        Self {
            choices: navigation.speed_choices.iter().collect(),
            start: navigation.fly_speed,
            scheme: Scheme::of(navigation),
            others: [
                (chart.fields_of_view.clone(), chart.field_of_view_degrees),
                (chart.grid_steps.clone(), chart.grid_step),
                (chart.angle_steps.clone(), chart.angle_step),
                (chart.scale_steps.clone(), chart.scale_step),
            ],
        }
    }
}

/// The line of the list of the speeds of the camera `speeds` that is `speed` metres a second, if
/// one is: the one it shows ticked.
fn speed_line(speed: f32, speeds: &[f64]) -> Option<usize> {
    speeds
        .iter()
        .position(|value| (value - f64::from(speed)).abs() < theme::NUMBER_EPSILON)
}

/// The line of the list of the speeds of the camera that has its speed ([`speed_line`]), and the
/// words of a speed no line has (one a terminal gave): both found again only when the speed or the
/// language changes, never at an image.
#[derive(Debug, Default)]
struct SpeedWord {
    written: Option<(f32, Language)>,
    line: Option<usize>,
    word: String,
}

impl SpeedWord {
    /// The line of `speed` and its words in `language`, found again only when either changed.
    /// The line is looked for among `speeds`.
    fn of(&mut self, speed: f32, language: Language, speeds: &[f64]) -> (Option<usize>, &str) {
        if self.written != Some((speed, language)) {
            self.written = Some((speed, language));
            self.line = speed_line(speed, speeds);
            self.word.clear();
            write_value(&mut self.word, f64::from(speed), Unit::Speed, language);
        }
        (self.line, &self.word)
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

/// What the editor keeps of the lists of the bar over the view (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md):
/// the mode, and the line of each list of numbers but the speeds (the
/// camera's, by its own command), none while it shows its setting's default. Written by
/// `editor.view_tool.set` alone; the bar shows a copy ([`ViewTools::follow`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct ViewChoices {
    mode: usize,
    lines: [Option<usize>; NUMBER_LISTS],
}

impl ViewChoices {
    /// The list `item` of the row bar (its rank among the items of the bar) on its line `line`;
    /// whether the list keeps a choice there (the mode, a list of numbers but the speeds, a line
    /// it has).
    pub(crate) fn set(&mut self, item: usize, line: usize) -> bool {
        let Some(count) = Self::lines_of(item) else {
            return false;
        };
        let fits = line < count;
        if fits {
            match NUMBERS.iter().position(|at| *at == item) {
                Some(list) => self.lines[list] = Some(line),
                None => self.mode = line,
            }
        }
        fits
    }

    /// How many lines the list `item` of the row bar keeps a choice among: the mode, a list of
    /// numbers but the speeds (the camera's); none for an item that keeps no line.
    pub(crate) fn lines_of(item: usize) -> Option<usize> {
        if item == MODE {
            return Some(MODES.len());
        }
        let list = NUMBERS
            .iter()
            .position(|at| *at == item)
            .filter(|list| *list != SPEED_LIST)?;
        let chart = theme::chart();
        Some(match list {
            FIELD_LIST => chart.fields_of_view.len(),
            GRID_LIST => chart.grid_steps.len(),
            ANGLE_LIST => chart.angle_steps.len(),
            _ => chart.scale_steps.len(),
        })
    }
}

/// What the lists chose (the list of the surface, greyed, chooses nothing: [`SURFACE_SHOWN`]).
#[derive(Debug, Clone, Copy)]
struct Chosen {
    mode: usize,
    numbers: [usize; NUMBER_LISTS],
}

impl Chosen {
    /// What the lists chose, the list of the speeds on `line`, that of the camera's speed (none
    /// when no line has it).
    fn with_speed(self, line: Option<usize>) -> Self {
        let mut numbers = self.numbers;
        numbers[SPEED_LIST] = line.unwrap_or(NO_LINE);
        Self { numbers, ..self }
    }
}

/// Fixed (structure): the place of no line of a list: the value it shows is in none of its lines,
/// written apart.
const NO_LINE: usize = usize::MAX;

/// The lines of every list of the bars, and the value each list shows.
struct Lines<'a> {
    shapes: [MenuEntry<'a>; SHAPES.len()],
    /// The same, all greyed: the list of the tool that adds while it waits ([`Slot::waits`]).
    shapes_waiting: [MenuEntry<'a>; SHAPES.len()],
    lights: [MenuEntry<'a>; LIGHTS.len()],
    objects: [MenuEntry<'a>; OBJECTS.len()],
    /// The profiles of the navigation, the one chosen ticked, then what each press does in it,
    /// shown only; and their count.
    schemes: ([MenuEntry<'a>; SCHEME_LINES], usize),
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
    /// The lines of the lists of `words` in `language`, those `chosen` ticked; the speed of the
    /// camera on the line of the list that has it, else none ticked and `speed` shown, the words
    /// of the speed no line has.
    fn new(words: &'a Words, chosen: Chosen, (language, speed): (Language, &'a str)) -> Self {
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
            let odd = if list == SPEED_LIST {
                speed
            } else {
                words.starts[list].as_str()
            };
            words.numbers[list]
                .get(chosen.numbers[list])
                .map_or(odd, String::as_str)
        };
        let profiles = NavigationProfile::ALL.into_iter().map(|profile| {
            let chosen = profile == words.speeds.scheme.profile;
            line(profile.shown(language), Some(chosen), false)
        });
        let presses = words.presses.iter().map(|(press, does)| {
            MenuEntry::Item(MenuItem {
                shortcut: press,
                disabled: true,
                ..MenuItem::new(does)
            })
        });
        let mut schemes = ([MenuEntry::Separator; SCHEME_LINES], 0);
        let entries = profiles.chain([MenuEntry::Separator]).chain(presses);
        for (slot, entry) in schemes.0.iter_mut().zip(entries) {
            *slot = entry;
            schemes.1 += 1;
        }
        let word = |labels: &[Label], at: usize| labels.get(at).map_or("", |l| l.text(language));
        Self {
            shapes: std::array::from_fn(|index| {
                line(SHAPES[index].text(language), None, index != 0)
            }),
            shapes_waiting: SHAPES.map(|label| line(label.text(language), None, true)),
            lights: LIGHTS.map(|label| line(label.text(language), None, true)),
            objects: OBJECTS.map(|label| line(label.text(language), None, true)),
            schemes,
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
                    tick(index, SURFACE_SHOWN),
                    false,
                )
            }),
            numbers,
            shown: (
                word(&MODES, chosen.mode),
                word(&SURFACES, SURFACE_SHOWN),
                std::array::from_fn(shown_number),
            ),
            views: view_families(&words.views, language),
        }
    }

    /// The lines of the lists of `words` in `language`, those `chosen` ticked, the camera at
    /// `speed`: on the line of its list that has it, else none ticked and its words written in
    /// `speed_word`.
    fn at_speed(
        words: &'a Words,
        chosen: Chosen,
        speed_word: &'a mut SpeedWord,
        (speed, language): (f32, Language),
    ) -> Self {
        let (line, speed) = speed_word.of(speed, language, &words.speeds.choices);
        Self::new(words, chosen.with_speed(line), (language, speed))
    }

    /// The item of the place `slot` of the column, as `held` holds (which tool is
    /// armed). The tools the engine has not yet are greyed: they do nothing; those that edit
    /// the world too, while one is being made ([`Slot::waits`]).
    fn column_item(&'a self, slot: Slot, held: Held) -> ToolItem<'a> {
        let armed = |icon, way| ToolItem::button(icon, held.tool == way, false);
        let waits = slot.waits(held).is_some();
        let off = |icon| ToolItem::button(icon, false, true);
        let with_modes = |icon, modes| {
            ToolItem::Tool(Tool {
                modes,
                disabled: waits,
                ..Tool::new(icon)
            })
        };
        match slot {
            Slot::Rule => ToolItem::Separator,
            Slot::AddShape if waits => with_modes(Icon::Shapes, &self.shapes_waiting),
            Slot::AddShape => with_modes(Icon::Shapes, &self.shapes),
            Slot::AddLight => with_modes(Icon::Bulb, &self.lights),
            Slot::AddObject => with_modes(Icon::PlaceShapes, &self.objects),
            Slot::Choose => armed(Icon::Select, None),
            Slot::Navigate => with_modes(Icon::ThreeD, &self.schemes.0[..self.schemes.1]),
            Slot::Move => armed(Icon::Move, Some(PoseWay::Move)),
            Slot::Turn => armed(Icon::Axes, Some(PoseWay::Turn)),
            Slot::Size => armed(Icon::Scale, Some(PoseWay::Scale)),
            Slot::Snap => ToolItem::button(Icon::Magnet, held.snapping, false),
            Slot::HandleSpace => off(Icon::AxesLocked),
            Slot::Duplicate => off(Icon::Copy),
            Slot::Group => off(Icon::FolderPlus),
            Slot::Delete => ToolItem::button(Icon::Trash, false, waits),
            Slot::Display => off(Icon::Hexagon),
            Slot::Quad => off(Icon::Grid),
            Slot::Frame => ToolItem::button(Icon::CropFree, false, false),
            Slot::Isolate => off(Icon::EyeCheck),
            Slot::Hide => ToolItem::button(Icon::EyeOff, false, waits),
            Slot::Views => with_modes(Icon::LayersSearch, &self.views),
        }
    }

    /// The items of `bar`, as `held` holds; the bar keeps its first `keep` items, then those that
    /// end it. With their count.
    fn items(&'a self, bar: Bar, held: Held, keep: usize) -> ([ToolItem<'a>; ITEMS_MOST], usize) {
        let mut items = [ToolItem::Separator; ITEMS_MOST];
        match bar {
            Bar::Column => {
                let slots = column(held.chosen.is_some());
                for (item, slot) in items.iter_mut().zip(slots) {
                    *item = self.column_item(*slot, held);
                }
                (items, slots.len())
            }
            Bar::Row => {
                // A list whose choice nothing uses yet is greyed, its tooltip says why: what is
                // moved does not lie on a surface.
                let list = |icon, value, lines: &'a [MenuEntry<'a>], disabled| {
                    ToolItem::List(ToolList {
                        icon: Some(icon),
                        value,
                        lines,
                        disabled,
                    })
                };
                let (mode, surface, numbers) = self.shown;
                let number = |at: usize, icon| {
                    let (lines, count) = &self.numbers[at];
                    list(icon, numbers[at], &lines[..*count], false)
                };
                let row: [ToolItem<'a>; ROW_ITEMS] = [
                    list(Icon::SelectBox, mode, &self.modes, false),
                    ToolItem::Separator,
                    number(SPEED_LIST, Icon::Walk),
                    number(FIELD_LIST, Icon::Aperture),
                    ToolItem::Separator,
                    list(Icon::Anchor, surface, &self.surfaces, true),
                    ToolItem::Separator,
                    number(GRID_LIST, Icon::Grid),
                    number(ANGLE_LIST, Icon::Angle),
                    number(SCALE_LIST, Icon::Scale),
                    ToolItem::Separator,
                    // Play in green, Stop in red, as the web editor's transport.
                    ToolItem::Tool(Tool {
                        tone: Some(theme::chart().success),
                        disabled: true,
                        ..Tool::new(Icon::Play)
                    }),
                    ToolItem::Tool(Tool {
                        tone: Some(theme::chart().danger),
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
    /// The profile of the navigation becomes this one (`editor.navigation.profile`).
    Profile(NavigationProfile),
}

/// The bars of tools over the view, where they lie, and what their lists chose.
#[derive(Debug)]
pub(crate) struct ViewTools {
    bars: [Toolbar; Bar::ALL.len()],
    /// The shadow of each bar, kept while the bar keeps its size.
    shadows: [t3dd_controls::widgets::Shadow; Bar::ALL.len()],
    words: Words,
    /// What the lists chose; the speed of the camera is the camera's, never kept here.
    chosen: Chosen,
    speed_word: SpeedWord,
    /// The top left of each bar's frame, and its size, where it was last drawn (none: not drawn).
    frames: [Option<Rect>; Bar::ALL.len()],
    /// The items of the bar kept before those that end it, where it was last drawn; and as many
    /// as are drawn (the rules a list that gave way leaves at their end dropped).
    keep: usize,
    kept: usize,
    /// Whether the column was last laid with an entity chosen (its tools that act on it).
    laid_chosen: bool,
    /// What the bars were last laid for: laid again only when it changes.
    laid_for: Option<LaidFor>,
    /// For the tests: the times the bars were laid (measured).
    #[cfg(test)]
    layings: u32,
}

/// What the places and sizes of the bars hang on: the view and its inset, whether an entity is
/// chosen (the tools that act on it), the language and the scales of the drawing and of the text.
/// What the lists chose does not: each list is as wide as its widest line.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LaidFor {
    view: Rect,
    inset: i64,
    chosen: bool,
    language: Language,
    scales: (f64, f32),
}

impl ViewTools {
    /// The bars, their lists on the defaults of their settings, the speeds of the camera
    /// `speeds`. Off the images.
    pub(crate) fn new(speeds: Speeds) -> Self {
        let numbers = std::array::from_fn(|list| {
            let (values, _, default) = numbers(list, &speeds);
            values
                .iter()
                .position(|value| (value - default).abs() < theme::NUMBER_EPSILON)
                .unwrap_or(NO_LINE)
        });
        Self {
            bars: [
                Toolbar::new(COLUMN_ITEMS, ToolHost::Bar, Lay::Column),
                Toolbar::new(ROW_ITEMS, ToolHost::Bar, Lay::Row),
            ],
            shadows: Default::default(),
            words: Words::new(speeds),
            chosen: Chosen { mode: 0, numbers },
            speed_word: SpeedWord::default(),
            frames: [None; Bar::ALL.len()],
            keep: ROW_ITEMS - ENDING,
            kept: ROW_ITEMS - ENDING,
            laid_chosen: false,
            laid_for: None,
            #[cfg(test)]
            layings: 0,
        }
    }

    /// Runs `with` on the bar `bar`, its items as `held` holds in `language`, and the top left of
    /// its frame. The column laid again with or without the tools that act on what is chosen
    /// closes its list open: its items moved under it.
    fn with<R>(
        &mut self,
        bar: Bar,
        (held, language): (Held, Language),
        with: impl FnOnce(&mut Toolbar, &[ToolItem<'_>], (i64, i64)) -> R,
    ) -> R {
        self.words.write(language);
        let laid_chosen = held.chosen.is_some();
        if bar == Bar::Column && laid_chosen != self.laid_chosen {
            self.laid_chosen = laid_chosen;
            self.bars[Bar::Column.rank()].close();
        }
        let Self {
            bars,
            words,
            chosen,
            speed_word,
            frames,
            keep,
            ..
        } = self;
        let lines = Lines::at_speed(words, *chosen, speed_word, (held.speed, language));
        let (items, count) = lines.items(bar, held, *keep);
        let at = frames[bar.rank()].map_or((0, 0), |frame| (frame.x, frame.y));
        with(&mut bars[bar.rank()], &items[..count], at)
    }

    /// The instant of the clock a submenu of the list open of the bar `bar` waited for opens at,
    /// if one waits.
    #[cfg(all(test, debug_assertions))]
    pub(crate) fn due(&self, bar: Bar) -> Option<u64> {
        self.bars[bar.rank()].due()
    }

    /// Whether the list open of the bar `bar`, if any, was asked for by a click or the keys: only
    /// then does it take the keys.
    pub(crate) fn asked(&self, bar: Bar) -> bool {
        self.bars[bar.rank()].asked()
    }

    /// The buttons of the items of the bar `bar` and their lists: what the window gives the clock
    /// to, and the pointer over the surface of the list open.
    pub(crate) fn menus_mut(&mut self, bar: Bar) -> impl Iterator<Item = &mut MenuButton> {
        self.bars[bar.rank()].menus_mut()
    }

    /// What is seen of the bar `bar`: its item open, lit, pressed ([`Toolbar::face`]).
    pub(crate) fn face(&self, bar: Bar) -> t3dd_controls::widgets::ToolbarFace {
        self.bars[bar.rank()].face()
    }

    /// The frame of the bar `bar` where it was last drawn, if it was.
    pub(crate) fn frame(&self, bar: Bar) -> Option<Rect> {
        self.frames[bar.rank()]
    }

    /// Takes `event` of the main window for the bar `bar`: what it asks of the editor.
    pub(crate) fn event(
        &mut self,
        bar: Bar,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        state: (Held, Language),
    ) -> ToolAsk {
        let intent = self.with(bar, state, |toolbar, items, at| {
            toolbar.event(event, (text, look), at, items)
        });
        self.chose(bar, intent, state.0)
    }

    /// What the list open of the bar `bar` opens over the content (`Level::List`), or the submenu
    /// open from it (`Level::Sub`, the list lying at `list`, where its surface was placed), if
    /// one is open.
    pub(crate) fn surface(
        &mut self,
        bar: Bar,
        (level, list): (Level, Rect),
        (text, look): (&Text, &Look),
        state: (Held, Language),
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
        (state, size): ((Held, Language), (i64, i64)),
    ) -> ToolAsk {
        let intent = self.with(bar, state, |toolbar, items, _| {
            toolbar.event_surface((level, event), look, items, size)
        });
        self.chose(bar, intent, state.0)
    }

    /// What the pointer looks like at `point` of the surface of `level` of the list open of the
    /// bar `bar`, `size` large.
    pub(crate) fn surface_cursor(
        &mut self,
        bar: Bar,
        (level, look): (Level, &Look),
        state: (Held, Language),
        at: ((i64, i64), (f32, f32)),
    ) -> t3dd_controls::widgets::Cursor {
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
        (state, size): ((Held, Language), (i64, i64)),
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
        state: (Held, Language),
    ) -> t3dd_controls::widgets::Cursor {
        use t3dd_controls::widgets::Cursor;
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
        state: (Held, Language),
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
        state: (Held, Language),
        index: usize,
    ) -> Option<Rect> {
        self.with(bar, state, |toolbar, items, at| {
            toolbar.item_rect((text, look), at, (items, index))
        })
    }

    /// What the tooltip of the item `drawn` of the bar `bar` as last drawn says, as `held` holds:
    /// its name, and for a tool that acts on what is chosen what it does (and the shortcut of its
    /// command, if it plays one); else that the engine has it not yet. A tool that waits while a
    /// world is being made says why instead of what it does ([`Slot::waits`]). An item that ends
    /// the bar is named by its place in the whole bar, whatever gave way before it.
    pub(crate) fn tip_of(&self, bar: Bar, drawn: usize, held: Held) -> ToolTip {
        let index = match bar {
            Bar::Row if drawn >= self.kept => drawn - self.kept + ROW_ITEMS - ENDING,
            _ => drawn,
        };
        let chosen = held.chosen.is_some();
        let said = Self::said(bar, index, chosen);
        let why = match bar {
            Bar::Column => column(chosen).get(index).and_then(|slot| slot.waits(held)),
            Bar::Row => None,
        };
        ToolTip {
            explains: why.or(said.explains),
            ..said
        }
    }

    /// What the tooltip of the item at `index` of the whole bar `bar` says, an entity `chosen` or
    /// not, whatever is refused for now ([`Self::tip_of`]).
    fn said(bar: Bar, index: usize, chosen: bool) -> ToolTip {
        let acts = |name, explains, action: Option<Action>| ToolTip {
            name,
            explains: Some(explains),
            action,
        };
        // A tool whose key plays it names that key, read from the shortcuts of the session.
        let keyed = |name, action| ToolTip {
            name,
            explains: None,
            action: Some(action),
        };
        let name = match (bar, index) {
            (Bar::Column, _) => match column(chosen).get(index) {
                Some(Slot::AddShape) => Label::GroupShapes,
                Some(Slot::Choose) => return keyed(Label::ToolSelect, Action::ToolSelect),
                Some(Slot::Move) => return keyed(Label::ToolMove, Action::ToolMove),
                Some(Slot::Turn) => return keyed(Label::ToolRotate, Action::ToolRotate),
                Some(Slot::Size) => return keyed(Label::FieldScale, Action::ToolScale),
                Some(Slot::Snap) => return keyed(Label::MenuSnapping, Action::ToggleSnapping),
                Some(Slot::Views) => Label::EngineViews,
                Some(Slot::Navigate) => Label::RowNavPreset,
                Some(Slot::Duplicate) => {
                    return acts(Label::ToolDuplicate, Label::ToolDuplicateHelp, None);
                }
                Some(Slot::Group) => return acts(Label::ToolGroup, Label::ToolGroupHelp, None),
                Some(Slot::Delete) => {
                    let remove = Some(Action::Remove);
                    return acts(Label::ToolDelete, Label::ToolDeleteHelp, remove);
                }
                Some(Slot::Frame) => {
                    let frame = Some(Action::FrameChosen);
                    return acts(Label::ToolFrame, Label::ToolFrameHelp, frame);
                }
                Some(Slot::Isolate) => {
                    return acts(Label::ToolIsolate, Label::ToolIsolateHelp, None);
                }
                Some(Slot::Hide) => {
                    let hide = Some(Action::HideChosen);
                    return acts(Label::ToolHide, Label::ToolHideHelp, hide);
                }
                _ => Label::NotYet,
            },
            (Bar::Row, MODE) => Label::ModeSelect,
            (Bar::Row, SPEED) => Label::RowFlySpeed,
            _ => Label::NotYet,
        };
        ToolTip {
            name,
            explains: None,
            action: None,
        }
    }

    /// What each bar draws where it lies, its shadow with it.
    pub(crate) fn reaches(&self, look: &Look) -> impl Iterator<Item = Rect> {
        let frames = self.frames.iter().flatten();
        frames.map(|frame| Toolbar::reach(look, *frame))
    }

    /// Whether what a bar draws meets one of `areas`.
    pub(crate) fn meets(&self, look: &Look, areas: &[Rect]) -> bool {
        self.reaches(look)
            .any(|reach| areas.iter().any(|area| reach.overlaps(area)))
    }

    /// Lays the bars over `view` (§4.11) without drawing them: the column at its top left, the bar
    /// beside it, each within the view (the lists of the bar give way first, the last first, when it
    /// is narrow).
    pub(crate) fn place(
        &mut self,
        (text, look): (&Text, &Look),
        (view, inset): (Rect, i64),
        state: (Held, Language),
    ) {
        // Measured again only when what their sizes hang on changed.
        let key = LaidFor {
            view,
            inset,
            chosen: state.0.chosen.is_some(),
            language: state.1,
            scales: (look.scale, text.text_scale()),
        };
        if self.laid_for != Some(key) {
            self.lay((text, look), (view, inset), state);
            self.laid_for = Some(key);
        }
    }

    /// Draws the bars over `view`, where [`Self::place`] lays them.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (view, inset): (Rect, i64),
        state: (Held, Language),
    ) {
        self.place((text, look), (view, inset), state);
        let (held, language) = state;
        self.words.write(language);
        let Self {
            bars,
            shadows,
            words,
            chosen,
            speed_word,
            frames,
            keep,
            ..
        } = self;
        let lines = Lines::at_speed(words, *chosen, speed_word, (held.speed, language));
        for bar in Bar::ALL {
            if let Some(frame) = frames[bar.rank()] {
                let (items, count) = lines.items(bar, held, *keep);
                let drawn = (&mut *canvas, &mut shadows[bar.rank()]);
                bars[bar.rank()].draw(drawn, (text, look), (frame.x, frame.y), &items[..count]);
            }
        }
    }

    /// Lays the bars over `view`: the column at its top left, wrapped if the view is too low, the
    /// bar beside it keeping as many of its items as the room holds; where each lies (none when
    /// it does not fit).
    fn lay(
        &mut self,
        (text, look): (&Text, &Look),
        (view, inset): (Rect, i64),
        state: (Held, Language),
    ) {
        #[cfg(test)]
        {
            self.layings += 1;
        }
        let column_at = (view.x + inset, view.y + inset);
        // A view too low for the column wraps it into a second column, within its inset.
        self.bars[Bar::Column.rank()].wrap_at(Some(view.h - crate::numbers::TWICE * inset));
        let (column_w, column_h) = self.with(Bar::Column, state, |toolbar, items, _| {
            toolbar.size((text, look), items)
        });
        let fits = column_h <= view.h - crate::numbers::TWICE * inset
            && column_w <= view.w - crate::numbers::TWICE * inset;
        self.frames[Bar::Column.rank()] =
            fits.then(|| Rect::new(column_at.0, column_at.1, column_w, column_h));
        let row_at = (column_at.0 + column_w + inset, column_at.1);
        let room = view.right() - inset - row_at.0;
        // The items kept: as many as the room holds; the size of the bar they make.
        let before = self.keep;
        self.keep = ROW_ITEMS - ENDING;
        let (row_w, row_h) = loop {
            let (size, count) = self.with(Bar::Row, state, |toolbar, items, _| {
                (toolbar.size((text, look), items), items.len())
            });
            if size.0 <= room || self.keep == 0 {
                self.kept = count.saturating_sub(ENDING);
                break size;
            }
            self.keep -= 1;
        };
        // A list that gave way while open closes.
        if self.keep != before {
            let _ = self.event(Bar::Row, Event::FocusLost, (text, look), state);
        }
        let row_fits = fits && row_w <= room && row_h <= view.h - crate::numbers::TWICE * inset;
        self.frames[Bar::Row.rank()] =
            row_fits.then(|| Rect::new(row_at.0, row_at.1, row_w, row_h));
    }

    /// What the intent `intent` of the bar `bar` asks, as `held` holds: a tool armed, a box
    /// added, what is chosen removed or framed, a line kept.
    fn chose(&mut self, bar: Bar, intent: ToolIntent, held: Held) -> ToolAsk {
        // A tool of the column plays by the rule its key and its row of a menu play by (the scene
        // in front, something chosen for what acts on it, the world not being made for what edits
        // it): one rule for the three.
        let by_rule = |action: Action, rule: Action| {
            if rule.key_heard(held.in_front, held.chosen.is_some())
                && rule.waits_for(held.refused).is_none()
            {
                ToolAsk::Play(action)
            } else {
                ToolAsk::None
            }
        };
        match (bar, intent) {
            // The tool that adds opens its list at a press: its line of the box plays.
            (Bar::Column, ToolIntent::Pressed(index)) => {
                let rule = column(held.chosen.is_some())
                    .get(index)
                    .and_then(|slot| slot.rule());
                match (rule, held.chosen) {
                    (Some(Action::CreateBox) | None, _) | (Some(Action::FrameChosen), None) => {
                        ToolAsk::None
                    }
                    (Some(rule), _) => by_rule(rule, rule),
                }
            }
            (Bar::Column, ToolIntent::Chosen(ADD_SHAPE, 0)) => {
                by_rule(Action::CreateBox, Action::CreateBox)
            }
            (Bar::Column, ToolIntent::Chosen(NAVIGATE, line)) => NavigationProfile::ALL
                .get(line)
                .map_or(ToolAsk::None, |profile| ToolAsk::Profile(*profile)),
            // What the lists keep is the editor's: by its command, the bar showing it after.
            (Bar::Row, ToolIntent::Chosen(MODE, line)) => {
                ToolAsk::Play(Action::ViewTool(saturated_u32(MODE), saturated_u32(line)))
            }
            // The speed is the camera's: its command sets it.
            (Bar::Row, ToolIntent::Chosen(SPEED, line)) => self
                .words
                .speeds
                .choices
                .get(line)
                .map_or(ToolAsk::None, |speed| {
                    ToolAsk::Play(Action::CameraSpeed(*speed as f32))
                }),
            (Bar::Row, ToolIntent::Chosen(item, line)) if NUMBERS.contains(&item) => {
                ToolAsk::Play(Action::ViewTool(saturated_u32(item), saturated_u32(line)))
            }
            _ => ToolAsk::None,
        }
    }

    /// The item of a bar named `name` (`--open view.<name>`): add, light, navigation, views, mode,
    /// speed, field, surface, grid, angle or scale; an entity `chosen` or not.
    pub(crate) fn item_named(name: &str, chosen: bool) -> Option<(Bar, usize)> {
        Some(match name {
            "add" => (Bar::Column, ADD_SHAPE),
            "light" => (Bar::Column, ADD_SHAPE + 1),
            "navigation" => (Bar::Column, NAVIGATE),
            "views" => (Bar::Column, views(chosen)),
            "mode" => (Bar::Row, MODE),
            "surface" => (Bar::Row, SURFACE),
            "speed" => (Bar::Row, SPEED),
            "field" => (Bar::Row, NUMBERS[FIELD_LIST]),
            "grid" => (Bar::Row, NUMBERS[GRID_LIST]),
            "angle" => (Bar::Row, NUMBERS[ANGLE_LIST]),
            "scale" => (Bar::Row, NUMBERS[SCALE_LIST]),
            _ => return None,
        })
    }

    /// The line of the list of the speeds that has the camera's `speed`, if one does, as the bar
    /// shows it in `language`: looked for again only when either changed.
    #[cfg(feature = "self-test")]
    pub(crate) fn speed_line(&mut self, speed: f32, language: Language) -> Option<usize> {
        self.speed_word
            .of(speed, language, &self.words.speeds.choices)
            .0
    }

    /// Takes the speeds of the camera `speeds` when they changed (their settings were written):
    /// the words of the list written again, the line of the speed looked for again. The speed the
    /// camera is to start at when it moved (`editor.navigation.fly_speed`), for the camera to take
    /// at once. Off the images.
    #[must_use]
    pub(crate) fn follow_speeds(&mut self, speeds: Speeds) -> Option<f64> {
        if speeds == self.words.speeds {
            return None;
        }
        let moved = ((speeds.start - self.words.speeds.start).abs() > theme::NUMBER_EPSILON)
            .then_some(speeds.start);
        // The value each list starts on, if it moved, is the one chosen now; else the value
        // chosen is kept, looked for in the list written again, its start when it is gone.
        for list in 0..NUMBER_LISTS {
            let (values, _, start) = numbers(list, &speeds);
            let (values_before, _, before) = numbers(list, &self.words.speeds);
            let moved = (start - before).abs() > theme::NUMBER_EPSILON;
            if !moved && values == values_before {
                continue;
            }
            let line_of = |wanted: f64| {
                values
                    .iter()
                    .position(|value| (value - wanted).abs() < theme::NUMBER_EPSILON)
            };
            let kept = if moved {
                None
            } else {
                line_of(self.value(list))
            };
            self.chosen.numbers[list] = kept.or_else(|| line_of(start)).unwrap_or(NO_LINE);
        }
        self.words.speeds = speeds;
        self.words.language = None;
        self.speed_word = SpeedWord::default();
        self.laid_for = None;
        moved
    }

    /// The look of the controls changed: the bars are laid again at their next drawing (their
    /// places hang on the sizes of the controls).
    pub(crate) fn relay(&mut self) {
        self.laid_for = None;
    }

    /// The value chosen in the list of numbers `list` (see [`numbers`]).
    fn value(&self, list: usize) -> f64 {
        let (values, _, start) = numbers(list, &self.words.speeds);
        values
            .get(self.chosen.numbers[list])
            .copied()
            .unwrap_or(start)
    }

    /// Shows what the editor keeps of the lists (`kept`, after a boundary): whether it changed.
    pub(crate) fn follow(&mut self, kept: &ViewChoices) -> bool {
        let mut chosen = self.chosen;
        chosen.mode = kept.mode;
        for (list, line) in kept.lines.iter().enumerate() {
            if let Some(line) = line {
                chosen.numbers[list] = *line;
            }
        }
        let changed = (chosen.mode, chosen.numbers) != (self.chosen.mode, self.chosen.numbers);
        self.chosen = chosen;
        changed
    }

    /// The step of the grid chosen in the bar, in metres: the finest cells the floor draws.
    pub(crate) fn grid_step(&self) -> f64 {
        self.value(GRID_LIST)
    }

    /// The step chosen in the bar for what `way` changes: metres, radians or a scale.
    pub(crate) fn step_of(&self, way: PoseWay) -> f32 {
        let step = match way {
            PoseWay::Move => self.grid_step(),
            PoseWay::Turn => self.value(ANGLE_LIST).to_radians(),
            PoseWay::Scale => self.value(SCALE_LIST),
        };
        step as f32
    }

    /// The field of view chosen in the bar, from the top of the view to its bottom, in radians:
    /// what the camera sees through.
    pub(crate) fn field_of_view(&self) -> f32 {
        self.value(FIELD_LIST).to_radians() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::NavigationSettings;
    use t3dd_controls::widgets::test_kit::canvas as sized_canvas;

    /// The speeds of the camera of the default settings.
    fn speeds() -> Speeds {
        Speeds::of(&NavigationSettings::default())
    }

    /// The text and the look of the editor at one pixel a point.
    fn text_and_look() -> (Text, Look) {
        (crate::test_kit::text(1.0), crate::test_kit::look(1.0))
    }

    /// The bars on the default settings.
    fn bars() -> ViewTools {
        ViewTools::new(speeds())
    }

    /// The words of the bars on the default settings, written in French.
    fn french_words() -> Words {
        let mut words = Words::new(speeds());
        words.write(Language::French);
        words
    }

    /// The lines of the lists of the bars on the default settings, in French, from `words`.
    fn bare_lines(words: &Words) -> Lines<'_> {
        Lines::new(words, bars().chosen, (Language::French, ""))
    }

    /// The lines of the lists of the bars on the default settings, in French, from `words`, the
    /// camera at a speed none of the lines of its list has, written in `odd`.
    fn odd_speed_lines<'a>(words: &'a Words, odd: &'a mut SpeedWord) -> Lines<'a> {
        Lines::at_speed(words, bars().chosen, odd, (3.0, Language::French))
    }

    /// The menu of the views of `tools` opened by a click on its button, laid as `state` holds:
    /// that button.
    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    fn open_views_menu(
        tools: &mut ViewTools,
        setup: (&Text, &Look),
        state: (Held, Language),
    ) -> Rect {
        let Some(button) = tools.item_rect(Bar::Column, setup, state, views(false)) else {
            panic!("the menu of the views is laid");
        };
        for event in t3dd_controls::widgets::test_kit::click(button.middle()) {
            tools.event(Bar::Column, event, setup, state);
        }
        button
    }

    /// The tool that chooses armed, nothing chosen.
    const BARE: Held = Held {
        tool: None,
        snapping: false,
        chosen: None,
        in_front: true,
        speed: NavigationSettings::FLY_SPEED_DEFAULT as f32,
        refused: None,
    };

    /// The tool that chooses armed, an entity chosen.
    const CHOSEN: Held = Held {
        tool: None,
        snapping: false,
        chosen: Some(EntityHandle::DANGLING),
        in_front: true,
        speed: NavigationSettings::FLY_SPEED_DEFAULT as f32,
        refused: None,
    };

    #[test]
    fn a_number_is_written_with_the_decimals_it_needs() {
        assert_eq!(places(4.0), 0);
        assert_eq!(places(0.5), 1);
        assert_eq!(places(0.25), 2);
    }

    /// The list « Speed » offers the twelve speeds of the web editor, rising, each one a speed the
    /// command of the speed takes (a setting to come, `editor.navigation.speed_choices`, at the lot
    /// E2).
    #[test]
    fn the_speeds_of_the_bar_are_the_twelve_of_the_web_rising_inside_the_bounds() {
        let web = [
            0.5, 1.0, 2.0, 4.0, 8.0, 12.0, 16.0, 20.0, 50.0, 75.0, 100.0, 200.0,
        ];
        let speeds = speeds().choices;
        assert_eq!(speeds.len(), web.len());
        for (speed, wanted) in speeds.iter().zip(web) {
            assert!((speed - wanted).abs() < theme::NUMBER_EPSILON, "{speed}");
        }
        let (least, most) = (
            *NavigationSettings::FLY_SPEED_RANGE.start(),
            *NavigationSettings::FLY_SPEED_RANGE.end(),
        );
        assert!(speeds.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(speeds.iter().all(|speed| (least..=most).contains(speed)));
    }

    #[test]
    fn a_speed_of_the_camera_is_written_with_one_decimal_as_the_web_bar_writes_it() {
        let words = french_words();
        let sign = crate::labels::decimal_sign();
        let start = speeds();
        let (speeds, _, _) = numbers(0, &start);
        let at = speeds
            .iter()
            .position(|speed| (*speed - start.start).abs() < theme::NUMBER_EPSILON)
            .unwrap_or(usize::MAX);
        assert_eq!(words.numbers[0].get(at), Some(&format!("4{sign}0 m/s")));
        // The other numbers keep the decimals they need alone.
        let (fields, _, _) = numbers(1, &start);
        assert_eq!(fields.first(), Some(&30.0));
        assert_eq!(words.numbers[1].first().map(String::as_str), Some("30°"));
    }

    #[test]
    fn the_transport_plays_in_green_and_stops_in_red_at_the_end_of_the_row() {
        let words = french_words();
        let lines = bare_lines(&words);
        let (items, count) = lines.items(Bar::Row, BARE, ROW_ITEMS);
        let tone = |item: ToolItem<'_>| match item {
            ToolItem::Tool(tool) => (tool.icon, tool.tone),
            _ => panic!("the transport is two buttons"),
        };
        assert_eq!(
            [tone(items[count - 2]), tone(items[count - 1])],
            [
                (Icon::Play, Some(theme::chart().success)),
                (Icon::Stop, Some(theme::chart().danger)),
            ]
        );
    }

    #[test]
    fn the_lists_start_on_the_defaults_of_their_settings() {
        let tools = bars();
        let speeds = speeds();
        for (list, at) in tools.chosen.numbers.into_iter().enumerate() {
            let (values, _, default) = numbers(list, &speeds);
            assert!(
                (values[at] - default).abs() < theme::NUMBER_EPSILON,
                "{list}"
            );
        }
    }

    /// The glyph of each item of the column as `held` holds (none: a rule), and whether it is
    /// greyed.
    fn column_glyphs(held: Held) -> Vec<Option<(Icon, bool)>> {
        let words = french_words();
        let lines = bare_lines(&words);
        let (items, count) = lines.items(Bar::Column, held, 0);
        items[..count]
            .iter()
            .map(|item| match item {
                ToolItem::Tool(tool) => Some((tool.icon, tool.disabled)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_column_wears_the_glyphs_of_the_web_editor_s_in_its_order() {
        let (on, off) = (|icon| Some((icon, false)), |icon| Some((icon, true)));
        let bare = [
            on(Icon::Shapes),
            on(Icon::Bulb),
            on(Icon::PlaceShapes),
            None,
            on(Icon::Select),
            on(Icon::ThreeD),
            on(Icon::Move),
            on(Icon::Axes),
            on(Icon::Scale),
            None,
            on(Icon::Magnet),
            off(Icon::AxesLocked),
            None,
            off(Icon::Hexagon),
            off(Icon::Grid),
            None,
            on(Icon::LayersSearch),
        ];
        assert_eq!(column_glyphs(BARE), bare);
        // An entity chosen: duplicate, group (greyed, the engine has them not) and delete after
        // the space of the handles; frame, isolate (greyed) and hide after the four views.
        assert!(
            !bare.contains(&off(Icon::Person)),
            "the figures, which nothing adds yet, are not shown"
        );
        let mut chosen = bare[..12].to_vec();
        chosen.extend([
            None,
            off(Icon::Copy),
            off(Icon::FolderPlus),
            on(Icon::Trash),
            None,
            off(Icon::Hexagon),
            off(Icon::Grid),
            None,
            on(Icon::CropFree),
            off(Icon::EyeCheck),
            on(Icon::EyeOff),
            None,
            on(Icon::LayersSearch),
        ]);
        assert_eq!(column_glyphs(CHOSEN), chosen);
        for held in [BARE, CHOSEN] {
            let glyphs = column_glyphs(held);
            assert_eq!(glyphs[ADD_SHAPE], on(Icon::Shapes));
            assert_eq!(glyphs[CHOOSE], on(Icon::Select));
            assert_eq!(glyphs[MOVE], on(Icon::Move));
            let last = views(held.chosen.is_some());
            assert_eq!(glyphs[last], on(Icon::LayersSearch));
        }
    }

    #[test]
    fn the_tool_that_places_an_object_lists_every_thing_to_place_but_shapes_and_lights() {
        // The web editor's `add:objects`: what the tool that places an object offers that is
        // neither a shape nor a light, in its order; greyed, the engine places none yet.
        let words = french_words();
        let lines = bare_lines(&words);
        let (items, _) = lines.items(Bar::Column, BARE, 0);
        let ToolItem::Tool(tool) = items[ADD_SHAPE + 2] else {
            panic!("the tool that places an object");
        };
        assert_eq!(tool.icon, Icon::PlaceShapes);
        let said: Vec<_> = tool
            .modes
            .iter()
            .map(|entry| match entry {
                MenuEntry::Item(item) => (item.label, item.disabled),
                _ => ("", false),
            })
            .collect();
        let wanted: Vec<_> = OBJECTS
            .iter()
            .map(|label| (label.text(Language::French), true))
            .collect();
        assert_eq!(said, wanted);
        assert_eq!(
            (OBJECTS[0], OBJECTS[1], OBJECTS[12]),
            (
                Label::PlaceGroup,
                Label::PlaceStart,
                Label::PlaceCameraCrane
            )
        );
    }

    #[test]
    fn the_step_of_the_grid_chosen_in_the_bar_is_the_one_the_view_draws() {
        let mut tools = bars();
        assert_eq!(tools.grid_step(), theme::chart().grid_step);
        for (line, step) in theme::chart().grid_steps.iter().enumerate() {
            let chose = ToolIntent::Chosen(NUMBERS[GRID_LIST], line);
            let (item, at) = (saturated_u32(NUMBERS[GRID_LIST]), saturated_u32(line));
            assert_eq!(
                tools.chose(Bar::Row, chose, BARE),
                ToolAsk::Play(Action::ViewTool(item, at)),
                "asked of its command"
            );
            // The command keeps it; the bar shows what is kept.
            let mut kept = ViewChoices::default();
            assert!(kept.set(NUMBERS[GRID_LIST], line));
            tools.follow(&kept);
            assert_eq!(tools.grid_step(), *step, "line {line}");
        }
    }

    #[test]
    fn the_field_of_view_chosen_in_the_bar_is_the_one_the_camera_sees_through() {
        let mut tools = bars();
        let degrees = |tools: &ViewTools| f64::from(tools.field_of_view()).to_degrees();
        assert!((degrees(&tools) - theme::chart().field_of_view_degrees).abs() < 1e-3);
        for (line, field) in theme::chart().fields_of_view.iter().enumerate() {
            let chose = ToolIntent::Chosen(NUMBERS[FIELD_LIST], line);
            let (item, at) = (saturated_u32(NUMBERS[FIELD_LIST]), saturated_u32(line));
            assert_eq!(
                tools.chose(Bar::Row, chose, BARE),
                ToolAsk::Play(Action::ViewTool(item, at)),
                "asked of its command"
            );
            // The command keeps it; the bar shows what is kept.
            let mut kept = ViewChoices::default();
            assert!(kept.set(NUMBERS[FIELD_LIST], line));
            tools.follow(&kept);
            assert!((degrees(&tools) - field).abs() < 1e-3, "line {line}");
        }
    }

    #[test]
    fn delete_frame_and_hide_play_their_commands_on_what_is_chosen_and_the_tools_greyed_nothing() {
        let mut tools = bars();
        let press = |tools: &mut ViewTools, index| {
            tools.chose(Bar::Column, ToolIntent::Pressed(index), CHOSEN)
        };
        let at = |slot| COLUMN_CHOSEN.iter().position(|s| *s == slot).unwrap_or(0);
        assert_eq!(
            press(&mut tools, at(Slot::Delete)),
            ToolAsk::Play(Action::Remove)
        );
        assert_eq!(
            press(&mut tools, at(Slot::Frame)),
            ToolAsk::Play(Action::FrameChosen)
        );
        assert_eq!(
            press(&mut tools, at(Slot::Hide)),
            ToolAsk::Play(Action::HideChosen),
            "as Window › Hide the selection and H"
        );
        for slot in [Slot::Duplicate, Slot::Group, Slot::Isolate] {
            assert_eq!(press(&mut tools, at(slot)), ToolAsk::None, "{slot:?}");
        }
        // The scene not in front: no tool plays, as neither its key nor its row of a menu does.
        let behind = Held {
            in_front: false,
            ..CHOSEN
        };
        for slot in [Slot::Delete, Slot::Frame, Slot::Hide, Slot::Move] {
            let ask = tools.chose(Bar::Column, ToolIntent::Pressed(at(slot)), behind);
            assert_eq!(ask, ToolAsk::None, "{slot:?} behind");
        }
        // While a world is being made, what edits it plays nothing, as neither its key nor its row
        // of a menu does; the rest plays.
        let making = Held {
            refused: Some(Label::RefusedMaking),
            ..CHOSEN
        };
        for slot in [Slot::Delete, Slot::Hide] {
            let ask = tools.chose(Bar::Column, ToolIntent::Pressed(at(slot)), making);
            assert_eq!(ask, ToolAsk::None, "{slot:?} while making");
        }
        let frame = tools.chose(Bar::Column, ToolIntent::Pressed(at(Slot::Frame)), making);
        assert_eq!(frame, ToolAsk::Play(Action::FrameChosen));
        let add = tools.chose(Bar::Column, ToolIntent::Chosen(ADD_SHAPE, 0), making);
        assert_eq!(add, ToolAsk::None, "a box added while making");
        // Nothing chosen, the same places are other tools: none plays the commands of a choice.
        for index in 0..COLUMN_BARE.len() {
            let ask = tools.chose(Bar::Column, ToolIntent::Pressed(index), BARE);
            assert!(
                !matches!(
                    ask,
                    ToolAsk::Play(Action::Remove | Action::FrameChosen | Action::HideChosen)
                ),
                "{index}"
            );
        }
    }

    /// The list of the navigation in the column gives the profile of its line; the presses the
    /// profile reads, listed under it, are shown only: chosen, they do nothing.
    #[test]
    fn the_list_of_the_navigation_chooses_a_profile_and_says_what_each_press_does() {
        let mut tools = bars();
        let words = french_words();
        let lines = Lines::new(&words, tools.chosen, (Language::French, ""));
        let (entries, count) = lines.schemes;
        let profiles = NavigationProfile::ALL.len();
        assert_eq!(count, profiles + 1 + words.speeds.scheme.uses().count());
        for (line, entry) in entries[..count].iter().enumerate() {
            let MenuEntry::Item(item) = entry else {
                assert_eq!(line, profiles, "one rule, after the profiles");
                continue;
            };
            let asked = tools.chose(Bar::Column, ToolIntent::Chosen(NAVIGATE, line), BARE);
            match NavigationProfile::ALL.get(line) {
                Some(profile) => {
                    assert_eq!(asked, ToolAsk::Profile(*profile));
                    assert_eq!(item.label, profile.shown(Language::French));
                    assert!(!item.disabled);
                    assert_eq!(item.tick, Some(*profile == NavigationProfile::Studio));
                }
                None => {
                    assert_eq!(asked, ToolAsk::None);
                    assert!(item.disabled && !item.shortcut.is_empty(), "{}", item.label);
                }
            }
        }
    }

    /// The list of the speeds plays the command of the speed of the camera, and shows the speed of
    /// the camera, ticked on its line, or written when no line has it; the lists whose choice
    /// nothing uses yet (how what is moved lies on a surface, the steps of an angle and of a
    /// scale) are greyed and say so.
    #[test]
    fn the_speed_plays_its_command_and_the_lists_nothing_uses_are_greyed_and_say_why() {
        let mut tools = bars();
        for (line, speed) in speeds().choices.iter().enumerate() {
            let chose = ToolIntent::Chosen(SPEED, line);
            assert_eq!(
                tools.chose(Bar::Row, chose, BARE),
                ToolAsk::Play(Action::CameraSpeed(*speed as f32))
            );
        }
        assert_eq!(speed_line(8.0, &speeds().choices), Some(4));
        assert_eq!(speed_line(3.0, &speeds().choices), None);
        let (words, mut odd) = (french_words(), SpeedWord::default());
        let lines = odd_speed_lines(&words, &mut odd);
        let (items, count) = lines.items(Bar::Row, BARE, ROW_ITEMS - ENDING);
        let list = |index: usize| match items[..count].get(index) {
            Some(ToolItem::List(list)) => *list,
            other => panic!("{index}: {other:?}"),
        };
        let mut three = String::new();
        write_value(&mut three, 3.0, Unit::Speed, Language::French);
        assert!(three.starts_with('3') && three.ends_with(" m/s"), "{three}");
        assert_eq!(list(SPEED).value, three);
        assert!(!list(SPEED).disabled);
        let ticked = list(SPEED).lines.iter().any(|line| {
            matches!(
                line,
                MenuEntry::Item(MenuItem {
                    tick: Some(true),
                    ..
                })
            )
        });
        assert!(!ticked, "no line is the speed of the camera");
        assert!(list(SURFACE).disabled, "nothing lies on a surface yet");
        assert_eq!(tools.tip_of(Bar::Row, SURFACE, BARE).name, Label::NotYet);
        for steps in [ANGLE_LIST, SCALE_LIST] {
            assert!(!list(NUMBERS[steps]).disabled, "the steps {steps} play");
        }
        assert!(!list(NUMBERS[FIELD_LIST]).disabled && !list(NUMBERS[GRID_LIST]).disabled);
        assert_eq!(tools.tip_of(Bar::Row, SPEED, BARE).name, Label::RowFlySpeed);
    }

    #[test]
    fn the_tools_that_act_on_what_is_chosen_say_their_name_and_what_they_do_in_their_bubbles() {
        let at = |slot| COLUMN_CHOSEN.iter().position(|s| *s == slot).unwrap_or(0);
        let tools = bars();
        let tip = |slot| tools.tip_of(Bar::Column, at(slot), CHOSEN);
        let french = |label: Option<Label>| label.map(|label| label.text(Language::French));
        let delete = tip(Slot::Delete);
        assert_eq!(
            (delete.name.text(Language::French), french(delete.explains)),
            (
                "Supprimer",
                Some("Retirer de la scène ce qui est sélectionné")
            )
        );
        assert_eq!(delete.action, Some(Action::Remove));
        let frame = tip(Slot::Frame);
        assert_eq!(
            (frame.name.text(Language::French), french(frame.explains)),
            (
                "Cadrer la sélection",
                Some("Recentrer la caméra sur l’objet sélectionné")
            )
        );
        for (slot, name) in [
            (Slot::Duplicate, "Dupliquer"),
            (Slot::Group, "Grouper"),
            (Slot::Isolate, "Isoler la sélection"),
            (Slot::Hide, "Masquer la sélection"),
        ] {
            let said = tip(slot);
            assert_eq!(said.name.text(Language::French), name);
            assert!(said.explains.is_some(), "{slot:?}");
        }
        // The menu of the views at the foot of either column.
        for chosen in [false, true] {
            let held = if chosen { CHOSEN } else { BARE };
            let foot = tools.tip_of(Bar::Column, views(chosen), held);
            assert_eq!(foot.name, Label::EngineViews);
        }
    }

    /// While a world is being made, the tools of the column that edit it (add a box, delete,
    /// hide) are greyed by the rule their keys and rows play by, their bubbles saying why; the
    /// others stay as they are.
    #[test]
    fn the_tools_that_edit_the_world_are_greyed_and_say_why_while_one_is_being_made() {
        let (words, mut odd) = (french_words(), SpeedWord::default());
        let lines = odd_speed_lines(&words, &mut odd);
        let at = |slot| COLUMN_CHOSEN.iter().position(|s| *s == slot).unwrap_or(0);
        // A tool greyed, and its list, if it has one, with no line played.
        let greyed = |held: Held, slot| {
            let (items, _) = lines.items(Bar::Column, held, ROW_ITEMS - ENDING);
            match items[at(slot)] {
                ToolItem::Tool(tool) => {
                    let lines_greyed = tool.modes.iter().all(|line| match line {
                        MenuEntry::Item(item) => item.disabled,
                        _ => true,
                    });
                    tool.disabled && lines_greyed
                }
                other => panic!("{slot:?}: {other:?}"),
            }
        };
        let making = Held {
            refused: Some(Label::RefusedMaking),
            ..CHOSEN
        };
        let tools = bars();
        for slot in [Slot::AddShape, Slot::Delete, Slot::Hide] {
            assert!(!greyed(CHOSEN, slot), "{slot:?} plays");
            assert!(greyed(making, slot), "{slot:?} greyed while making");
            let said = tools.tip_of(Bar::Column, at(slot), making);
            assert_eq!(said.explains, Some(Label::RefusedMaking), "{slot:?}");
            assert_ne!(
                tools.tip_of(Bar::Column, at(slot), CHOSEN).explains,
                said.explains
            );
        }
        for slot in [Slot::Choose, Slot::Move, Slot::Frame] {
            assert!(!greyed(making, slot), "{slot:?} plays while making");
            let said = tools.tip_of(Bar::Column, at(slot), making);
            assert_eq!(
                said,
                tools.tip_of(Bar::Column, at(slot), CHOSEN),
                "{slot:?}"
            );
        }
    }

    /// The bars are measured and laid again only when what their sizes hang on changes (the view,
    /// whether an entity is chosen, the language, the scales): never at each image.
    #[test]
    fn the_bars_are_laid_again_only_when_what_their_sizes_hang_on_changes() {
        let (text, look) = text_and_look();
        let mut tools = bars();
        let mut canvas = sized_canvas(1, 1);
        let view = Rect::new(0, 0, 1600, 900);
        let held = BARE;
        let mut draw = |tools: &mut ViewTools, view, state| {
            tools.draw(&mut canvas, (&text, &look), (view, 8), state);
        };
        for _ in 0..5 {
            draw(&mut tools, view, (held, Language::French));
        }
        // The tool that moves armed: drawn otherwise, the same sizes.
        let moving = Held {
            tool: Some(PoseWay::Move),
            ..held
        };
        draw(&mut tools, view, (moving, Language::French));
        assert_eq!(tools.layings, 1, "laid once");
        let narrower = Rect::new(0, 0, 900, 900);
        draw(&mut tools, narrower, (held, Language::French));
        draw(&mut tools, narrower, (CHOSEN, Language::French));
        draw(&mut tools, narrower, (CHOSEN, Language::English));
        assert_eq!(tools.layings, 4, "laid again at each change");
        // The look of the controls changed (finding 14): laid again at the next drawing.
        tools.relay();
        draw(&mut tools, narrower, (CHOSEN, Language::English));
        assert_eq!(tools.layings, 5, "laid again for another look");
    }

    /// Laid before they are drawn, the bars say where they will draw: what is under them is cleared
    /// there, and nowhere else. A view narrowed gives their new places. Fault to be seen: the places
    /// of the last drawing; the shadow left out.
    #[test]
    fn the_bars_placed_say_where_they_will_draw() {
        let (text, look) = text_and_look();
        let mut tools = bars();
        let state = (BARE, Language::French);
        let mut canvas = sized_canvas(1, 1);
        tools.draw(
            &mut canvas,
            (&text, &look),
            (Rect::new(0, 0, 1600, 900), 8),
            state,
        );
        let view = (Rect::new(300, 40, 900, 900), 8);
        tools.place((&text, &look), view, state);
        let placed: Vec<Rect> = tools.reaches(&look).collect();
        assert_eq!(placed.len(), Bar::ALL.len());
        assert!(placed.iter().all(|reach| reach.x >= view.0.x));
        tools.draw(&mut canvas, (&text, &look), view, state);
        assert!(
            tools.reaches(&look).eq(placed.iter().copied()),
            "drawn where it said"
        );
        // The shadow past the frame is of the bar: the pixels right under its frame.
        let frame = tools
            .frame(Bar::Column)
            .unwrap_or_else(|| panic!("the column placed"));
        let shadow = Rect::new(frame.x + frame.w / 2, frame.y + frame.h, 1, 1);
        assert!(tools.meets(&look, &[Rect::new(0, 0, 1, 1), shadow]));
        assert!(!tools.meets(&look, &[Rect::new(0, 0, 1, 1)]));
    }

    /// In a bar narrowed so that its lists give way, the items that end it (Play, Stop) say their
    /// own bubble, never that of the list whose place they took.
    #[test]
    fn the_items_that_end_a_narrowed_bar_say_their_own_bubble() {
        let (text, look) = text_and_look();
        let mut canvas = sized_canvas(1, 1);
        let mut narrowed = 0;
        for width in (200..1600).step_by(20) {
            let mut tools = bars();
            let view = Rect::new(0, 0, width, 900);
            let state = (CHOSEN, Language::French);
            tools.draw(&mut canvas, (&text, &look), (view, 8), state);
            if tools.frame(Bar::Row).is_none() {
                continue;
            }
            narrowed += usize::from(tools.kept <= SURFACE);
            for drawn in tools.kept..tools.kept + ENDING {
                assert_eq!(
                    tools.tip_of(Bar::Row, drawn, CHOSEN).name,
                    Label::NotYet,
                    "{width}: the item {drawn} that ends the bar"
                );
            }
            if tools.kept > MODE {
                assert_eq!(tools.tip_of(Bar::Row, MODE, CHOSEN).name, Label::ModeSelect);
            }
        }
        assert!(narrowed > 0, "a bar narrowed past the surface list");
    }

    #[test]
    fn a_view_too_low_for_the_column_wraps_it_into_a_second_column_beside_the_first() {
        let (text, look) = text_and_look();
        let state = (CHOSEN, Language::French);
        let inset = 8;
        let mut tall = bars();
        let mut canvas = sized_canvas(1, 1);
        let big = Rect::new(0, 0, 4000, 4000);
        tall.draw(&mut canvas, (&text, &look), (big, inset), state);
        let Some(one) = tall.frame(Bar::Column) else {
            panic!("the column is laid in a tall view");
        };
        // A view whose inside is a little more than half the column high: two columns.
        let low = Rect::new(0, 0, 4000, one.h / 2 + 2 * inset + look.control);
        let mut short = bars();
        short.draw(&mut canvas, (&text, &look), (low, inset), state);
        let Some(two) = short.frame(Bar::Column) else {
            panic!("the column is laid, wrapped, in a low view");
        };
        assert!(two.h <= low.h - 2 * inset, "within the view");
        assert!(two.w > one.w, "wider than one column");
        assert!(two.w < 2 * one.w, "two columns, no third");
        // The second column starts at the top, beside the first.
        let first = short.item_rect(Bar::Column, (&text, &look), state, 0);
        let last = short.item_rect(Bar::Column, (&text, &look), state, views(true));
        let (Some(first), Some(last)) = (first, last) else {
            panic!("the items are laid");
        };
        assert!(
            last.x > first.right(),
            "the foot of the column in the second column"
        );
        // The bar beside it moves past it.
        let (Some(row), Some(row_tall)) = (short.frame(Bar::Row), tall.frame(Bar::Row)) else {
            panic!("the bar is laid");
        };
        assert_eq!(row.x - row_tall.x, two.w - one.w);
    }

    #[test]
    fn the_menu_of_the_views_has_a_submenu_by_family_and_greys_what_the_engine_does_not_draw() {
        assert_eq!(VIEW_FAMILIES.iter().sum::<usize>(), ENGINE_VIEW_COUNT);
        let words = french_words();
        let lines = bare_lines(&words);
        let (items, _) = lines.items(Bar::Column, BARE, 0);
        let foot = views(false);
        let ToolItem::Tool(tool) = items[foot] else {
            panic!("the menu of the views is a tool");
        };
        assert_eq!(items[foot - 1], ToolItem::Separator);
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
    }

    /// The fault: the editor told whether the bars changed from what it guessed of them (the item
    /// under the pointer, the lists asked), and missed a list opened by the hover of another item
    /// while one was open. What is seen is read from the bar itself: a move along the same item
    /// changes nothing of it; a move to another item, its list open, changes it.
    #[cfg(debug_assertions)]
    #[test]
    fn the_face_of_a_bar_says_a_move_to_another_item_and_not_one_along_the_same() {
        use t3dd_controls::widgets::Mods;
        let (text, look) = text_and_look();
        let setup = (&text, &look);
        let mut tools = bars();
        let bare = (BARE, Language::French);
        let button = open_views_menu(&mut tools, setup, bare);
        tools.event(
            Bar::Column,
            Event::Move(button.middle(), Mods::NONE),
            setup,
            bare,
        );
        let open = tools.face(Bar::Column);
        assert_eq!(open.open, Some(views(false)), "the list of the views open");
        // Along the same item: the same face.
        let along = (button.x as f32 + 2.0, button.y as f32 + 2.0);
        tools.event(Bar::Column, Event::Move(along, Mods::NONE), setup, bare);
        assert_eq!(tools.face(Bar::Column), open);
        // To another item: another face.
        let other = (0..views(false))
            .find_map(|index| tools.item_rect(Bar::Column, setup, bare, index))
            .unwrap_or(button);
        let (x, y) = other.middle();
        tools.event(Bar::Column, Event::Move((x, y), Mods::NONE), setup, bare);
        assert_ne!(
            tools.face(Bar::Column),
            open,
            "another item under the pointer"
        );
    }

    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    #[test]
    fn the_menu_of_the_views_closes_when_a_choice_lays_the_column_again() {
        let (text, look) = text_and_look();
        let setup = (&text, &look);
        let mut tools = bars();
        let bare = (BARE, Language::French);
        open_views_menu(&mut tools, setup, bare);
        let list = (Level::List, Rect::default());
        let Some(surface) = tools.surface(Bar::Column, list, setup, bare) else {
            panic!("a click opens the menu of the views");
        };
        // The pointer resting on a family: its submenu waits to open.
        let placed = surface.place(Rect::new(0, 0, 4000, 4000));
        let top = look.menu_padding + look.control + look.menu_gap;
        let over = ((placed.w / 2) as f32, (top + look.control / 2) as f32);
        let moved = (
            Level::List,
            Event::Move(over, t3dd_controls::widgets::Mods::NONE),
        );
        tools.event_surface(Bar::Column, moved, &look, (bare, (placed.w, placed.h)));
        assert!(tools.due(Bar::Column).is_some());
        // An entity chosen lays the column again: the menu closes, nothing waits.
        let chosen = (CHOSEN, Language::French);
        assert!(tools.surface(Bar::Column, list, setup, chosen).is_none());
        assert_eq!(tools.due(Bar::Column), None);
    }

    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    #[test]
    fn a_family_of_the_views_opens_its_submenu_at_the_right_of_its_line_and_a_view_greyed_is_not_chosen()
     {
        use t3dd_controls::widgets::Mods;
        use t3dd_controls::widgets::test_kit::click;
        let (text, look) = text_and_look();
        let (setup, state) = ((&text, &look), (BARE, Language::French));
        let work = Rect::new(0, 0, 4000, 4000);
        let mut tools = bars();
        open_views_menu(&mut tools, setup, state);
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
        assert_eq!(
            sub.x,
            placed.right() - look.scroll_room + look.menu_gap,
            "past the end of its line"
        );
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
        let words = Words::new(speeds());
        let chosen = bars().chosen;
        let lines = Lines::new(&words, chosen, (Language::French, ""));
        for keep in 0..=ROW_ITEMS - ENDING {
            let (items, count) = lines.items(Bar::Row, BARE, keep);
            let kept = &items[..count - ENDING];
            assert!(kept.last() != Some(&ToolItem::Separator), "{keep}");
            assert!(matches!(items[count - 1], ToolItem::Tool(_)));
            assert!(matches!(items[count - 2], ToolItem::Tool(_)));
        }
    }

    /// Every value its setting offers is a line of its list, up to the most the setting holds; a
    /// start in none of its lines is the value the list gives, shown written, no line ticked
    /// (findings 30, 31).
    #[test]
    fn a_speed_to_start_at_written_live_is_given_to_the_camera() {
        let mut tools = ViewTools::new(speeds());
        let mut faster = speeds();
        faster.start *= 2.0;
        assert_eq!(
            tools.follow_speeds(faster.clone()),
            Some(faster.start),
            "finding 16"
        );
        assert_eq!(
            tools.follow_speeds(faster.clone()),
            None,
            "the same: nothing"
        );
        let mut other_list = faster;
        other_list.choices.push(500.0);
        assert_eq!(tools.follow_speeds(other_list), None, "the start kept");
    }

    /// A list whose values changed, its start kept, keeps the value chosen, on its new line, or
    /// falls back to its start when the value is no longer in it (finding A1).
    #[test]
    fn a_list_written_again_keeps_the_value_chosen_not_its_line() {
        let mut tools = ViewTools::new(speeds());
        let chosen = tools.words.speeds.others[GRID_LIST - 1].0[2];
        tools.chosen.numbers[GRID_LIST] = 2;
        let mut finer = speeds();
        finer.others[GRID_LIST - 1].0.insert(0, chosen / 4.0);
        let _ = tools.follow_speeds(finer.clone());
        assert_eq!(
            tools.value(GRID_LIST),
            chosen,
            "the same value, a line further"
        );
        let mut without = finer;
        without.others[GRID_LIST - 1]
            .0
            .retain(|value| *value != chosen);
        let _ = tools.follow_speeds(without.clone());
        assert_eq!(
            tools.value(GRID_LIST),
            without.others[GRID_LIST - 1].1,
            "its start"
        );
    }

    #[test]
    fn a_list_offers_every_value_of_its_setting_and_keeps_a_start_none_of_its_lines_has() {
        let mut list = speeds();
        list.choices = (1..=12).map(f64::from).collect();
        list.others[FIELD_LIST - 1].1 = 55.0;
        let tools = ViewTools::new(list);
        let mut words = Words::new(tools.words.speeds.clone());
        words.write(Language::English);
        let lines = Lines::new(&words, tools.chosen, (Language::English, ""));
        assert_eq!(lines.numbers[SPEED_LIST].1, 12, "every speed offered");
        assert_eq!(tools.chosen.numbers[FIELD_LIST], NO_LINE, "no line ticked");
        assert_eq!(
            tools.value(FIELD_LIST),
            55.0,
            "the start, not the first line"
        );
        assert_eq!(lines.shown.2[FIELD_LIST], "55°");
    }
}
