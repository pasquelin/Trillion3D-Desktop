//! The panels of the editor, drawn after the style (`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/031-etudes-trillion3d-interface-regles-des-panneaux.md`
//! §3, §4.4, §4.7): the palette of what to place (a list by category), the tree of the scene,
//! the properties of what is chosen (sections that fold), the files of the project (a tree of
//! folders and a list in columns) and the log of the commands. Each reads the session and draws
//! into the layer; what the engine has not yet is drawn as the style draws it, dim, and does
//! nothing.

use std::fmt::Write as _;

use t3dd_ecs::EntityHandle;

use crate::command::{Action, Log, LogLevel, LogTopic};
use crate::labels::{self, Label, Language};
use crate::sample_data::{
    CHARACTER_GROUPS, DOCUMENT_COUNT, GENERATION_DONE, GENERATION_FIELDS, MODELS, NEW_KIND_COUNT,
    NEW_KINDS, NEW_TILES_MOST, SampleField,
};
use crate::session::{PanelId, Session};
use crate::swarm::{self, EntityKind, Seen};
use crate::theme;
use crate::ui::{Fold, Hit, LibraryPlace, LibraryView, Paint, Rect, Tool};
use t3dd_controls::canvas::Pixel;
use t3dd_controls::icons::Icon;
use t3dd_controls::text::Style;
use t3dd_controls::widgets::holds;
use t3dd_controls::widgets::{
    Answer, BarLay, BarPart, BarTool, BarView, BarWords, BrowserBar, Button, ButtonKind,
    ButtonState, Catalog, Column, ColumnHead, FACETS, Facet, FoldShown, FormField, FormKind,
    FormValue, Intent, LogWords, Look, Models, Order, ScrolledTree, Small, TileIntent, TileLay,
    TileSpec, ToolHost, TreeSpec,
};

/// What a library keeps: the kind it looks at, or, for the welcome, its recent documents in front;
/// and the template chosen, by its rank among those of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LibraryChoice {
    pub(crate) kind: usize,
    pub(crate) recent: bool,
    pub(crate) template: Option<usize>,
}

impl LibraryChoice {
    /// What the library of `view` looks at.
    pub(crate) fn of(view: &crate::ui::LibraryView) -> Self {
        Self {
            kind: view.kind,
            recent: view.recent,
            template: view.template,
        }
    }

    /// Whether `view` shows it; else it is given to it (its tile chosen found again at its next
    /// event). Whether it changed.
    pub(crate) fn show_in(self, view: &mut crate::ui::LibraryView) -> bool {
        if Self::of(view) == self {
            return false;
        }
        (view.kind, view.recent, view.template) = (self.kind, self.recent, self.template);
        view.tiles.chosen = self.template;
        true
    }
}

/// The values the fields of the panels keep that carry no setting of the engine (data of example
/// until the engine has them): the lists, the fields of a file, the model of the generation, the
/// category of the palette, the libraries, the fields of the forms validated, the axes held by
/// entity. What the editor keeps (`009-editeur`, lines 9 to 14),
/// written by `editor.field.set` alone; the panels show a copy.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FieldValues {
    pub(crate) lists: [usize; LISTS],
    pub(crate) assets: [Option<usize>; crate::sample_data::ASSET_FIELDS],
    pub(crate) model: usize,
    pub(crate) palette: Option<usize>,
    /// By [`library_rank`]: the band's, the welcome's.
    pub(crate) libraries: [LibraryChoice; LIBRARY_PLACES],
    /// The words of each field of a form validated: its form, its field, its words.
    pub(crate) forms: Vec<(u8, usize, String)>,
    pub(crate) held_axes: HeldAxes,
}

/// The axes held by entity, as kept and as shown ([`FieldValues::held_axes`]).
pub(crate) type HeldAxes = Vec<(t3dd_ecs::EntityHandle, [bool; crate::numbers::AXES])>;

/// Holds the axis `axis` of `entity` in `held`, or lets it go (`on`): **the one writing** of an
/// axis held, of what is kept and of what the properties show at once.
pub(crate) fn hold_axis(
    held: &mut HeldAxes,
    (entity, axis): (t3dd_ecs::EntityHandle, usize),
    on: bool,
) {
    let place = held
        .iter()
        .position(|(known, _)| *known == entity)
        .unwrap_or_else(|| {
            held.push((entity, [false; crate::numbers::AXES]));
            held.len() - 1
        });
    if let Some(axis) = held.get_mut(place).and_then(|(_, axes)| axes.get_mut(axis)) {
        *axis = on;
    }
}

/// The axes held follow their entities: each entity named again by `renamed` (a world made again
/// carries it over with a new handle), or forgotten when it names none (removed).
pub(crate) fn carry_axes(
    held: &mut HeldAxes,
    renamed: impl Fn(t3dd_ecs::EntityHandle) -> Option<t3dd_ecs::EntityHandle>,
) {
    held.retain_mut(|(entity, _)| match renamed(*entity) {
        Some(now) => {
            *entity = now;
            true
        }
        None => false,
    });
}

/// Fixed (structure): the places a library is shown at.
pub(crate) const LIBRARY_PLACES: usize = 2;

/// The rank of `place` among the places of a library, and its name in a field.
pub(crate) fn library_rank(place: LibraryPlace) -> (usize, &'static str) {
    match place {
        LibraryPlace::Band => (0, "band"),
        LibraryPlace::Start => (1, "welcome"),
    }
}

/// Why a value is refused for a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldRefusal {
    /// No field has the name given (or it carries a setting of the engine: written by its own
    /// name).
    Unknown,
    /// The value does not fit the field.
    Unfit,
    /// An axis held is named for no entity.
    NoEntity,
}

/// Fixed (format): the word of a field that holds nothing chosen.
pub(crate) const NONE_WORD: &str = "none";
/// Fixed (format): the word of the recent documents in front of the welcome's library, and of all
/// the categories of the palette shown.
pub(crate) const RECENT_WORD: &str = "recent";
pub(crate) const ALL_WORD: &str = "all";

/// The words of a field that holds the rank `rank`, or `none` when it holds none: what
/// [`FieldValues::set`] reads back.
pub(crate) fn rank_words(rank: Option<usize>, none: &str) -> String {
    rank.map_or_else(|| none.to_owned(), |rank| rank.to_string())
}

impl FieldValues {
    /// The values at the opening: the first of each list, no file, the first model, every
    /// category, the band's library on its first kind, the welcome's on the scenes, no form
    /// written, no axis held.
    pub(crate) fn opening() -> Self {
        let welcome = crate::ui::LibraryView::scenes();
        Self {
            lists: [0; LISTS],
            assets: [None; crate::sample_data::ASSET_FIELDS],
            model: 0,
            palette: None,
            libraries: [
                LibraryChoice::of(&crate::ui::LibraryView::default()),
                LibraryChoice::of(&welcome),
            ],
            forms: Vec::new(),
            held_axes: Vec::new(),
        }
    }

    /// Gives the field named `field` the value `words` (`editor.field.set`), `entity` for an axis
    /// held: `list.<name>` (a rank), `asset.<rank>` (a rank, or `none`), `model` (a rank),
    /// `palette.category` (a rank, or `all`), `library.<band|welcome>.kind` (a rank, or `recent`
    /// for the welcome), `library.<band|welcome>.template` (a rank, or `none`),
    /// `form.<form>.<field>` (`true`, a number, a text, `#rrggbb`, or two numbers for a span),
    /// `axis_held.<axis>` (`true` or `false`).
    pub(crate) fn set(
        &mut self,
        field: &str,
        words: &str,
        entity: Option<t3dd_ecs::EntityHandle>,
    ) -> Result<(), FieldRefusal> {
        let rank = |most: usize| {
            words
                .parse::<usize>()
                .ok()
                .filter(|rank| *rank < most)
                .ok_or(FieldRefusal::Unfit)
        };
        let rank_or = |word: &str, most: usize| {
            if words == word {
                Ok(None)
            } else {
                rank(most).map(Some)
            }
        };
        let (head, rest) = field.split_once('.').unwrap_or((field, ""));
        match head {
            "list" => {
                let place = list_named(rest).filter(|place| list_setting(*place).is_none());
                let place = place.ok_or(FieldRefusal::Unknown)?;
                let count = kept_choices(place, Language::English, &self.lists).1;
                let line = rank(count)?;
                // Another family: its operations, the first chosen.
                if place == LIST_GEN_FAMILY && self.lists[usize::from(place)] != line {
                    self.lists[usize::from(LIST_GEN_OPERATION)] = 0;
                }
                self.lists[usize::from(place)] = line;
            }
            "asset" => {
                let place: usize = rest.parse().map_err(|_| FieldRefusal::Unknown)?;
                let files = crate::sample_data::ASSET_FILES
                    .get(place)
                    .ok_or(FieldRefusal::Unknown)?;
                self.assets[place] = rank_or(NONE_WORD, files.len())?;
            }
            "model" if rest.is_empty() => self.model = rank(SampleModels.count())?,
            "palette" if rest == "category" => {
                self.palette = rank_or(ALL_WORD, PALETTE_CATEGORIES)?;
            }
            "library" => {
                let (place, what) = rest.split_once('.').ok_or(FieldRefusal::Unknown)?;
                let welcome = match place {
                    "band" => false,
                    "welcome" => true,
                    _ => return Err(FieldRefusal::Unknown),
                };
                let choice = &mut self.libraries[usize::from(welcome)];
                match what {
                    "kind" if welcome && words == RECENT_WORD => {
                        (choice.recent, choice.template) = (true, None);
                    }
                    "kind" => {
                        let kind = rank(LIBRARY_KIND_COUNT)?;
                        *choice = LibraryChoice {
                            kind,
                            recent: false,
                            template: None,
                        };
                    }
                    "template" => {
                        let count = library_templates(choice.kind, "", Language::English).1;
                        choice.template = rank_or(NONE_WORD, count)?;
                    }
                    _ => return Err(FieldRefusal::Unknown),
                }
            }
            "form" => {
                let (form, index) = rest.split_once('.').ok_or(FieldRefusal::Unknown)?;
                let form: u8 = form.parse().map_err(|_| FieldRefusal::Unknown)?;
                let index: usize = index.parse().map_err(|_| FieldRefusal::Unknown)?;
                let (fields, count) = form_fields(form, Language::English);
                let kind = fields[..count]
                    .get(index)
                    .map(|field| field.kind)
                    .ok_or(FieldRefusal::Unknown)?;
                if form_value(kind, words).is_none() {
                    return Err(FieldRefusal::Unfit);
                }
                match self
                    .forms
                    .iter_mut()
                    .find(|(at, field, _)| (*at, *field) == (form, index))
                {
                    Some((_, _, kept)) => words.clone_into(kept),
                    None => self.forms.push((form, index, words.to_owned())),
                }
            }
            "axis_held" => {
                let axis: usize = rest.parse().map_err(|_| FieldRefusal::Unknown)?;
                if axis >= crate::numbers::AXES {
                    return Err(FieldRefusal::Unknown);
                }
                let held = words.parse::<bool>().map_err(|_| FieldRefusal::Unfit)?;
                let entity = entity.ok_or(FieldRefusal::NoEntity)?;
                hold_axis(&mut self.held_axes, (entity, axis), held);
            }
            _ => return Err(FieldRefusal::Unknown),
        }
        Ok(())
    }
}

/// The value of a field of a form of `kind` the words `words` write, as `editor.field.set` reads
/// them: `true` or `false`, a number, a text, a colour `#rrggbb`, a span as two numbers apart.
/// None for words that write no value of that kind.
pub(crate) fn form_value(
    kind: t3dd_controls::widgets::FormKind,
    words: &str,
) -> Option<FormValue<'_>> {
    use t3dd_controls::widgets::FormKind;
    let number = |words: &str| {
        words
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
    };
    Some(match kind {
        FormKind::Switch => FormValue::On(words.parse().ok()?),
        FormKind::Number(_) => FormValue::Number(number(words)?),
        FormKind::Text(..) => FormValue::Text(words),
        FormKind::Colour => {
            let hex = words
                .strip_prefix('#')
                .filter(|hex| hex.len() == HEX_DIGITS)?;
            FormValue::Colour(t3dd_controls::canvas::rgb_word(
                u32::from_str_radix(hex, HEX_BASE).ok()?,
            ))
        }
        FormKind::Span(..) => {
            let (from, to) = words.split_once(' ')?;
            FormValue::Span(number(from)?, number(to)?)
        }
    })
}

/// The words `editor.field.set` reads for `value` ([`form_value`] reads them back).
pub(crate) fn form_words(value: FormValue<'_>) -> String {
    match value {
        FormValue::On(on) => on.to_string(),
        FormValue::Number(number) => number.to_string(),
        FormValue::Text(text) => text.to_owned(),
        FormValue::Colour(colour) => {
            let mut words = String::new();
            write_colour(&mut words, colour);
            words
        }
        FormValue::Span(from, to) => format!("{from} {to}"),
    }
}

/// Writes after `out` the colour `colour` as a command carries it and a person reads it,
/// `#rrggbb` ([`form_value`] reads it back): the one writing of a colour in words.
pub(crate) fn write_colour(out: &mut String, [blue, green, red, _]: Pixel) {
    let _ = write!(out, "#{red:02x}{green:02x}{blue:02x}");
}

/// The name of the list of place `place` in a field of `editor.field.set` (`list.<name>`), if it
/// has one ([`list_named`] reads it back).
pub(crate) fn list_name(place: u8) -> Option<String> {
    let named = match place {
        LIST_BACKGROUND => "properties.background",
        LIST_GEN_FAMILY => "generation.family",
        LIST_GEN_OPERATION => "generation.operation",
        LIST_GAME_VIEW => "game_setup.view",
        LIST_SCENE_VIEW => "scene.view",
        LIST_QUALITY_SCOPE => "quality.scope",
        LIST_QUALITY_MODE => "quality.mode",
        LIST_SCENE_ORDER => "scene_tree.order",
        _ => {
            let rank = place.checked_sub(LIST_QUALITY_FIRST)?;
            return (place < LIST_QUALITY_END).then(|| format!("quality.{rank}"));
        }
    };
    Some(named.to_owned())
}

/// Fixed (format): the digits of a colour written `#rrggbb`.
const HEX_DIGITS: usize = 6;
/// Fixed (format): the base of the digits of a colour written `#rrggbb`.
const HEX_BASE: u32 = 16;

/// The sections folded, per panel, and the family of the recent documents of the welcome past
/// them ([`WELCOME_FOLDS`]): a bit per section, set when folded. What the editor keeps, written
/// by `editor.fold.set` alone (the categories of the palette are its sections).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Folds {
    folded: [u32; FOLD_PLACES],
}

/// Fixed (structure): the places that fold: each panel, then the welcome.
pub(crate) const FOLD_PLACES: usize = crate::session::PANEL_COUNT + 1;

/// Fixed (structure): the place of the welcome among the places that fold, past the panels: its
/// one section is the family of the recent documents.
pub(crate) const WELCOME_FOLDS: usize = crate::session::PANEL_COUNT;

/// Fixed (structure): the sections of the properties with no entity chosen that are folded at the
/// opening, as the web editor's: the five parts of the sky and the HLOD.
const PROPERTIES_FOLDED: u32 = 0b1111_1100;

/// Fixed (structure): the first section of the panel of the game setup that is a group of the
/// character: after the project and this scene.
const GAME_GROUPS_FIRST: u8 = 2;

/// The sections of the panel of the game setup folded at the opening: the groups of the character
/// a game is not tuned by first.
const GAME_SETUP_FOLDED: u32 = {
    let mut folded = 0;
    let mut group = 0;
    while group < CHARACTER_GROUPS.len() {
        if !CHARACTER_GROUPS[group].2 {
            folded |= 1 << (group + GAME_GROUPS_FIRST as usize);
        }
        group += 1;
    }
    folded
};

/// The sections of the debugging folded at the opening: the scene, the threads, the device, read
/// less often than what moves.
const DEBUG_FOLDED: u32 = {
    use crate::debug::rows::Section;
    1 << Section::Scene as u32 | 1 << Section::Threads as u32 | 1 << Section::Device as u32
};

impl Folds {
    pub(crate) const OPENING: Self = Self {
        folded: {
            let mut folded = [0; FOLD_PLACES];
            folded[PanelId::Properties.rank()] = PROPERTIES_FOLDED;
            folded[PanelId::GameSetup.rank()] = GAME_SETUP_FOLDED;
            folded[PanelId::Quality.rank()] = 1 << QUALITY_DIAGNOSTIC;
            folded[PanelId::Debug.rank()] = DEBUG_FOLDED;
            folded
        },
    };

    /// Whether the section `section` of `panel` is open.
    pub(crate) fn open(&self, panel: PanelId, section: u8) -> bool {
        self.folded[panel.rank()] & (1 << section) == 0
    }

    /// Folds or unfolds `fold`.
    #[cfg(test)]
    pub(crate) fn toggle(&mut self, fold: Fold) {
        self.folded[fold.panel.rank()] ^= 1 << fold.section;
    }

    /// Whether the section `section` of the place `place` ([`FOLD_PLACES`]) is open; none past
    /// the places or the bits.
    pub(crate) fn open_at(&self, place: usize, section: u32) -> Option<bool> {
        let bits = self.folded.get(place)?;
        Some(bits & 1_u32.checked_shl(section)? == 0)
    }

    /// The sections of the place `place` folded, a bit each.
    pub(crate) fn folded_at(&self, place: usize) -> u32 {
        self.folded.get(place).copied().unwrap_or_default()
    }

    /// Opens the section `section` of the place `place`, or folds it (`editor.fold.set`); whether
    /// there is such a section.
    pub(crate) fn set(&mut self, place: usize, section: u32, open: bool) -> bool {
        let (Some(bits), Some(bit)) = (self.folded.get_mut(place), 1_u32.checked_shl(section))
        else {
            return false;
        };
        if open {
            *bits &= !bit;
        } else {
            *bits |= bit;
        }
        true
    }

    /// What the sections `shown` (a bit each) of `panel` show as a whole: folded when none is
    /// open, none shown included (the button of a panel of sections is never greyed).
    pub(crate) fn shown(&self, panel: PanelId, shown: u32) -> FoldShown {
        if self.folded[panel.rank()] & shown == shown {
            FoldShown::Folded
        } else {
            FoldShown::Open
        }
    }
}

/// What the button of the head of a panel that folds everything asks of the commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FoldAsk {
    /// Nothing to fold.
    None,
    /// The root of the tree of the scene opened, or folded (`editor.scene_root.set`).
    SceneOpen(bool),
    /// The sections `sections` (a bit each) of the place `place` opened, or folded, one call of
    /// `editor.fold.set` each that changes.
    Sections {
        place: usize,
        sections: u32,
        open: bool,
    },
}

/// The first `count` sections from `first`, a bit each.
const fn sections(first: u8, count: usize) -> u32 {
    (((1_u64 << count) - 1) << first) as u32
}

/// The sections `panel` shows, a bit each, `chosen` when an entity is chosen: those the button of
/// its head folds and opens; none for a panel with no sections.
pub(crate) fn sections_of(panel: PanelId, chosen: bool) -> u32 {
    match panel {
        PanelId::Quality => sections(0, QUALITY_SECTIONS.len()),
        PanelId::Generation => sections(0, GENERATION_SECTIONS.len()),
        PanelId::Debug => sections(0, crate::debug::rows::Section::ALL.len()),
        // The project, this scene, the groups of the character, the sequence the game starts with
        // and its groups.
        PanelId::GameSetup => sections(
            0,
            GAME_START_SEQUENCE as usize + 1 + START_SEQUENCE_GROUPS.len(),
        ),
        PanelId::Properties if chosen => sections(ENTITY_FIRST, ENTITY_SECTIONS.len()),
        PanelId::Properties => sections(0, SCENE_SECTIONS.len()),
        _ => 0,
    }
}

/// What the button of the head of a panel that folds everything folds: what its bubble names, and
/// why it is greyed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoldRows {
    /// The sections of a panel of properties: never greyed, it opens them when none is open.
    Groups,
    /// The categories of the palette.
    Categories,
    /// The branches of the tree of the scene.
    Branches,
}

impl FoldRows {
    /// What `panel` folds.
    pub(crate) fn of(panel: PanelId) -> Self {
        match panel {
            PanelId::Palette => Self::Categories,
            PanelId::SceneTree => Self::Branches,
            _ => Self::Groups,
        }
    }

    /// What its bubble says it does, `folding` (else opening).
    pub(crate) fn hint(self, folding: bool) -> Label {
        match (self, folding) {
            (Self::Groups, true) => Label::FoldAllHint,
            (Self::Groups, false) => Label::UnfoldAllHint,
            (Self::Categories, true) => Label::FoldCategoriesHint,
            (Self::Categories, false) => Label::UnfoldCategoriesHint,
            (Self::Branches, true) => Label::FoldBranchesHint,
            (Self::Branches, false) => Label::UnfoldBranchesHint,
        }
    }

    /// Why it is greyed when nothing folds; none for the groups, whose button is never greyed.
    pub(crate) fn refusal(self) -> Option<Label> {
        match self {
            Self::Groups => None,
            Self::Categories => Some(Label::NothingFoldsCategories),
            Self::Branches => Some(Label::NothingFoldsBranches),
        }
    }
}

/// Where what `panel` folds is kept, one place a panel: the sections of the panels that have
/// some, the categories of the palette, the root of the tree of the scene.
pub(crate) struct FoldPlaces<'a> {
    pub(crate) folds: &'a Folds,
    pub(crate) shelves: &'a t3dd_controls::widgets::Shelves,
    pub(crate) editor: &'a crate::session::Editor,
    /// Whether the scene holds an entity: a branch under its root.
    pub(crate) entities: bool,
}

impl FoldPlaces<'_> {
    /// What the button of the head of `panel` that folds everything says.
    pub(crate) fn shown(&self, panel: PanelId) -> FoldShown {
        match panel {
            PanelId::Palette => self.shelves.fold_shown(),
            PanelId::SceneTree => scene_folds(self.editor, self.entities),
            _ => section_folds(self.folds, panel, self.editor),
        }
    }

    /// The button of the head of `panel` that folds everything, clicked: what folds is folded
    /// while one is open, else all is opened; asked of the commands (`editor.fold.set`, the root
    /// of the tree of the scene by `editor.scene_root.set`).
    pub(crate) fn fold_all(&self, panel: PanelId) -> FoldAsk {
        let shown = self.shown(panel);
        let open = shown == FoldShown::Folded;
        match panel {
            PanelId::SceneTree if shown == FoldShown::Bare => FoldAsk::None,
            PanelId::SceneTree => FoldAsk::SceneOpen(open),
            PanelId::Palette => FoldAsk::Sections {
                place: panel.rank(),
                sections: sections(0, self.shelves.categories().min(u32::BITS as usize)),
                open: shown != FoldShown::Open,
            },
            _ => FoldAsk::Sections {
                place: panel.rank(),
                sections: sections_of(panel, self.editor.kept().chosen.is_some()),
                open,
            },
        }
    }
}

/// What the sections `panel` shows show as a whole, by `folds`.
fn section_folds(folds: &Folds, panel: PanelId, editor: &crate::session::Editor) -> FoldShown {
    folds.shown(panel, sections_of(panel, editor.kept().chosen.is_some()))
}

/// What the tree of the scene shows: its root open or folded, nothing to fold without an entity
/// (`entities`) under it.
fn scene_folds(editor: &crate::session::Editor, entities: bool) -> FoldShown {
    if !entities {
        FoldShown::Bare
    } else if scene_open(editor) {
        FoldShown::Open
    } else {
        FoldShown::Folded
    }
}

/// A row of the palette: its title, its line of help, its icon and tint, and whether the engine
/// can place it.
struct Placeable {
    title: Label,
    help: Label,
    icon: Icon,
    tint: crate::theme::Ink,
    places: bool,
}

const fn placeable(title: Label, help: Label, icon: Icon, tint: crate::theme::Ink) -> Placeable {
    Placeable {
        title,
        help,
        icon,
        tint,
        places: false,
    }
}

/// The box, the one thing the engine places now.
const CUBE: Placeable = Placeable {
    title: Label::PlaceCube,
    help: Label::PlaceCubeHelp,
    icon: Icon::Cube,
    tint: crate::theme::Ink::Scene,
    places: true,
};

/// The rows that stand in more than one group, written once.
const SPHERE: Placeable = placeable(
    Label::PlaceSphere,
    Label::PlaceSphereHelp,
    Icon::Sphere,
    crate::theme::Ink::Scene,
);
const POINT: Placeable = placeable(
    Label::PlacePoint,
    Label::PlacePointHelp,
    Icon::Bulb,
    crate::theme::Ink::Light,
);
const SUN: Placeable = placeable(
    Label::PlaceSun,
    Label::PlaceSunHelp,
    Icon::Sun,
    crate::theme::Ink::Light,
);
const CAMERA: Placeable = placeable(
    Label::PlaceCamera,
    Label::PlaceCameraHelp,
    Icon::Camera,
    crate::theme::Ink::Camera,
);
const TRIGGER: Placeable = placeable(
    Label::PlaceTrigger,
    Label::PlaceTriggerHelp,
    Icon::Crosshair,
    crate::theme::Ink::Trigger,
);
const AUDIO_VOLUME: Placeable = placeable(
    Label::PlaceAudioVolume,
    Label::PlaceAudioVolumeHelp,
    Icon::Audio,
    crate::theme::Ink::Audio,
);

/// Fixed (structure): the groups of the palette and their rows: the box alone is placed by the
/// engine now.
const PALETTE: [(Label, &[Placeable]); 7] = [
    (
        Label::GroupBasic,
        &[
            placeable(
                Label::PlaceGroup,
                Label::PlaceGroupHelp,
                Icon::Folder,
                crate::theme::Ink::Group,
            ),
            placeable(
                Label::PlaceStart,
                Label::PlaceStartHelp,
                Icon::Person,
                crate::theme::Ink::Player,
            ),
            CAMERA,
            placeable(
                Label::PlaceArm,
                Label::PlaceArmHelp,
                Icon::ArrowDiagonal,
                crate::theme::Ink::Arm,
            ),
            placeable(
                Label::PlaceCapsule,
                Label::PlaceCapsuleHelp,
                Icon::Capsule,
                crate::theme::Ink::Body,
            ),
            TRIGGER,
            CUBE,
            SPHERE,
            POINT,
            SUN,
        ],
    ),
    (
        Label::GroupLights,
        &[
            SUN,
            POINT,
            placeable(
                Label::PlaceSpot,
                Label::PlaceSpotHelp,
                Icon::Spotlight,
                crate::theme::Ink::Light,
            ),
        ],
    ),
    (
        Label::GroupShapes,
        &[
            CUBE,
            SPHERE,
            placeable(
                Label::PlaceCylinder,
                Label::PlaceCylinderHelp,
                Icon::Hexagon,
                crate::theme::Ink::Scene,
            ),
            placeable(
                Label::PlaceCone,
                Label::PlaceConeHelp,
                Icon::Aperture,
                crate::theme::Ink::Scene,
            ),
            placeable(
                Label::PlaceTorus,
                Label::PlaceTorusHelp,
                Icon::Aperture,
                crate::theme::Ink::Scene,
            ),
            placeable(
                Label::PlacePlane,
                Label::PlacePlaneHelp,
                Icon::Ground,
                crate::theme::Ink::Scene,
            ),
            placeable(
                Label::PlaceShapeCapsule,
                Label::PlaceShapeCapsuleHelp,
                Icon::Capsule,
                crate::theme::Ink::Scene,
            ),
        ],
    ),
    (
        Label::GroupVolumes,
        &[
            TRIGGER,
            placeable(
                Label::PlaceConstraint,
                Label::PlaceConstraintHelp,
                Icon::Anchor,
                crate::theme::Ink::Trigger,
            ),
            AUDIO_VOLUME,
        ],
    ),
    (
        Label::GroupVisualEffects,
        &[placeable(
            Label::PlaceParticles,
            Label::PlaceParticlesHelp,
            Icon::Sparkle,
            crate::theme::Ink::Effects,
        )],
    ),
    (
        Label::GroupAudio,
        &[
            placeable(
                Label::PlaceAmbientSound,
                Label::PlaceAmbientSoundHelp,
                Icon::Audio,
                crate::theme::Ink::Audio,
            ),
            AUDIO_VOLUME,
        ],
    ),
    (
        Label::GroupCinematic,
        &[
            placeable(
                Label::PlaceSequencePlayer,
                Label::PlaceSequencePlayerHelp,
                Icon::Play,
                crate::theme::Ink::Animation,
            ),
            CAMERA,
            placeable(
                Label::PlaceCameraRail,
                Label::PlaceCameraRailHelp,
                Icon::Camera,
                crate::theme::Ink::Camera,
            ),
            placeable(
                Label::PlaceCameraCrane,
                Label::PlaceCameraCraneHelp,
                Icon::Camera,
                crate::theme::Ink::Camera,
            ),
        ],
    ),
];

/// The search of the panel `panel` (§3.1): a line under the title, the search across it, the places
/// of its `N` buttons after it; a rule under it. The body under it, then those places.
pub(crate) fn search_band<const N: usize>(
    paint: &mut Paint<'_>,
    panel: PanelId,
    body: Rect,
) -> (Rect, [Rect; N]) {
    let chart = theme::chart();
    let (inset, control) = (paint.p(chart.inset), paint.p(chart.control));
    let (bar, rest) = body.split_top(control + crate::numbers::TWICE * inset);
    let mut search = Rect {
        h: control,
        ..bar.inset(inset)
    };
    let gap = paint.inputs.look.gap;
    let mut buttons = [Rect::default(); N];
    for button in buttons.iter_mut().rev() {
        *button = search.square_at_end(control);
        search.w -= control + gap;
    }
    if let Some(index) = crate::ui::search_of(panel) {
        paint.search(search, index);
    }
    paint.rule(body.x, bar.bottom() - paint.edge(), body.w);
    (rest, buttons)
}

/// Paints the panel `panel` at `rect` titled `title`, holding only its empty state: `icon` and
/// `sentence` (what fills it, or what it waits for).
pub(crate) fn empty_panel(
    paint: &mut Paint<'_>,
    rect: Rect,
    (panel, title): (PanelId, Label),
    (icon, sentence): (Icon, Label),
) {
    let body = paint.panel(rect, (panel, title), None, None);
    empty(paint, body, icon, sentence);
}

/// Fixed (structure): the sections of the quality of the rendering, in the order of the editor of
/// the style: the preset, the resolution, the groups, the diagnostics (folded at the opening).
const QUALITY_SECTIONS: [Label; 4] = [
    Label::RowQualityPreset,
    Label::QualityResolution,
    Label::QualityGroups,
    Label::QualityDebug,
];
/// Fixed (structure): its place or its count, in the group above.
const QUALITY_PRESET: u8 = 0;
/// Fixed (structure): its place or its count, in the group above.
const QUALITY_RESOLUTION: u8 = 1;
/// Fixed (structure): its place or its count, in the group above.
const QUALITY_GROUPS: u8 = 2;
/// Fixed (structure): its place or its count, in the group above.
const QUALITY_DIAGNOSTIC: u8 = 3;

/// The lists of the settings of example each section of the quality shows: the preset in the
/// first, the groups in theirs.
fn quality_settings(section: u8) -> std::ops::Range<u8> {
    match section {
        QUALITY_PRESET => LIST_QUALITY_FIRST..LIST_QUALITY_FIRST + 1,
        QUALITY_GROUPS => LIST_QUALITY_FIRST + 1..LIST_QUALITY_END,
        _ => 0..0,
    }
}

/// Paints the quality of the rendering at `rect` (§3 « Qualité du rendu »), scrolled by the scroll
/// of `texts`: its sections that fold, its button that folds them all. The preset and the level
/// of each group, as the settings of example hold them, a choice written by the command of the
/// settings. What the engine does not hold yet is drawn as the editor of the style draws it, its
/// defaults shown, and does nothing: where the settings are written, the measure of the graphics
/// card (its button greyed, saying so; its note that nothing was measured), the mode, the scale
/// and the adaptation of the resolution, the diagnostics. The image drawn is the size of the view
/// `drawn` in pixels, if it is shown.
pub(crate) fn quality(
    paint: &mut Paint<'_>,
    rect: Rect,
    (samples, folds, texts): (&crate::sample_data::Samples, &Folds, &mut QualityTexts),
    drawn: Option<(i64, i64)>,
) {
    let panel = PanelId::Quality;
    let shown = folds.shown(panel, sections_of(panel, false));
    let body = paint.panel(rect, (panel, Label::PanelQuality), Some(shown), None);
    let area = lines_area(paint, body);
    let QualityTexts { scroll, value } = texts;
    scroll.end_seen = false;
    let mut lines = Lines::new(paint, (panel, area), scroll.offset, "");
    for (section, title) in (0..).zip(QUALITY_SECTIONS) {
        let open = folds.open(panel, section);
        if !lines.head(paint, (section, title, ""), open, None) {
            return;
        }
        if !open {
            continue;
        }
        // The groups say first what following the preset or not means.
        if section == QUALITY_GROUPS && !lines.note(paint, Label::QualityGroupsHint) {
            return;
        }
        for place in quality_settings(section) {
            lines.setting(paint, place, samples);
        }
        let ended = match section {
            QUALITY_PRESET => {
                lines.choice(paint, Label::QualityScope, LIST_QUALITY_SCOPE);
                lines.waiting_button(paint, Label::QualityBenchmark, Label::QualityMeasure);
                // Only « Auto » reads the measure kept for this card: under a preset named, none
                // read does not mean none kept, and nothing is said.
                let chosen = &paint.inputs.list_chosen;
                let (words, _, preset) =
                    list_choices(LIST_QUALITY_FIRST, paint.language, (samples, chosen));
                let auto = words.get(preset) == Some(&Label::LevelAuto.text(paint.language));
                !auto || lines.note(paint, Label::QualityMeasuredNone)
            }
            QUALITY_RESOLUTION => {
                value.clear();
                mode_words(paint, value);
                lines.list(paint, Label::QualityMode, LIST_QUALITY_MODE, value);
                let ended = lines.form(paint, FORM_RESOLUTION);
                value.clear();
                match drawn {
                    Some((width, height)) => crate::labels::fill(
                        value,
                        paint.word(Label::QualityDrawnValue),
                        &[Small::of(&width).as_str(), Small::of(&height).as_str()],
                    ),
                    None => value.push_str(paint.word(Label::QualityDrawnNone)),
                }
                lines.text(paint, Label::QualityDrawn, value, false);
                ended
            }
            QUALITY_DIAGNOSTIC => lines.form(paint, FORM_DIAGNOSTIC),
            _ => true,
        };
        if !ended {
            return;
        }
    }
    lines.finish(scroll, &mut paint.inputs.scroll_ends);
}

/// Writes in `out` what the field of the mode of the resolution reads: the mode chosen and its
/// share of the view per side (« Native · 100 % »), the mode alone when its share follows the view;
/// « Custom · N % » when the scale of the line under it is not the mode's share.
fn mode_words(paint: &Paint<'_>, out: &mut String) {
    let scale = paint
        .inputs
        .forms
        .get(usize::from(FORM_RESOLUTION))
        .and_then(|form| form.value(0));
    let scale = match scale {
        Some(FormValue::Number(scale)) => Some(scale),
        _ => None,
    };
    write_mode_words(paint.language, &paint.inputs.list_chosen, scale, out);
}

/// [`mode_words`] in `language`, the mode chosen read in `chosen`, the scale `scale` in percent.
fn write_mode_words(
    language: Language,
    chosen: &[usize; LISTS],
    scale: Option<f64>,
    out: &mut String,
) {
    let (words, _, chosen) = kept_choices(LIST_QUALITY_MODE, language, chosen);
    let mode = words.get(chosen).copied().unwrap_or("");
    let share = RESOLUTION_SHARES.get(chosen).copied().flatten();
    let scale = scale.map(|scale| scale.round() as i64);
    let share_words = Label::QualityModeShare.text(language);
    // A scale on the share of a mode is that mode, recorded with no scale of its own, as the web
    // editor records it; « Custom » only for a scale on no share.
    let named = scale.and_then(|scale| {
        RESOLUTION_SHARES
            .iter()
            .position(|share| *share == Some(scale))
    });
    match (share, scale, named) {
        (Some(_), Some(scale), None) => crate::labels::fill(
            out,
            share_words,
            &[
                Label::QualityModeCustom.text(language),
                Small::of(&scale).as_str(),
            ],
        ),
        (Some(_), Some(scale), Some(at)) => crate::labels::fill(
            out,
            share_words,
            &[
                words.get(at).copied().unwrap_or(mode),
                Small::of(&scale).as_str(),
            ],
        ),
        (Some(share), None, _) => {
            crate::labels::fill(out, share_words, &[mode, Small::of(&share).as_str()]);
        }
        (None, ..) => out.push_str(mode),
    }
}

/// The tool of the head of the history, `empty` or not: it clears it, or, with nothing to clear,
/// is greyed and says so.
fn history_clear(empty: bool) -> (Icon, Hit) {
    let hit = if empty {
        Hit::Refused(Label::HistoryClearNone)
    } else {
        Hit::Act(Action::ClearHistory)
    };
    (Icon::Sweep, hit)
}

/// Paints the steps of undo at `rect` (§3 « Historique d'annulation »): in its head, the button
/// that clears it; each edit a row of a list named by what it did, the oldest first, the step the
/// scene stands on chosen, those undone muted, as the web editor's; the newest in view.
pub(crate) fn history(paint: &mut Paint<'_>, rect: Rect, editor: &crate::session::Editor) {
    use crate::history::Edit;
    let history = &editor.history;
    let (done, undone) = history.depths();
    let tool = history_clear(done + undone == 0);
    let (_, body, _) = band_card(
        paint,
        rect,
        (PanelId::History, Label::PanelHistory),
        Some(tool),
    );
    if done + undone == 0 {
        // Nothing to scroll: its end is its top.
        paint.inputs.scroll_ends[PanelId::History.rank()] = 0.0;
        empty(paint, body, Icon::History, Label::HistoryEmpty);
        return;
    }
    let row = paint.p(theme::chart().control);
    let area = lines_area(paint, body);
    let shown = usize::try_from((area.h / row).max(0)).unwrap_or(0);
    // The first row, before every edit: the scene as it opened, or, once older steps were
    // forgotten, the oldest step kept, as the web editor says it.
    let first = if history.trimmed() {
        Label::HistoryTrimmed
    } else {
        Label::HistoryStart
    };
    let rows = std::iter::once((first, true)).chain(history.steps().map(|(edit, is_done)| {
        let label = match edit {
            Edit::Made(..) => Label::NewCube,
            Edit::Removed(..) => Label::Delete,
            Edit::Moved(..) => Label::MoveAlong,
            Edit::Recoloured(..) => Label::FieldColour,
            Edit::Shown(..) => Label::ToggleShown,
            Edit::Renamed(..) => Label::RenameObject,
        };
        (label, is_done)
    }));
    // Scrolled back from its end by the lines kept (`editor.scroll.move`), no further than its
    // first row.
    let back = editor.kept().scrolls[PanelId::History.rank()].round() as usize;
    let most = (done + undone + 1).saturating_sub(shown);
    paint.inputs.scroll_ends[PanelId::History.rank()] = most as f32;
    let skip = most.saturating_sub(back);
    let look = paint.inputs.look;
    for (rank, (label, is_done)) in (0..).zip(rows.skip(skip)) {
        // The row of the edits done that many: the scene stands on the row of all of them.
        let step = skip + usize::try_from(rank).unwrap_or(0);
        let spec = TreeSpec {
            depth: 0,
            branch: None,
            icon: None,
            name: paint.word(label),
            suffix: "",
            chosen: step == done,
            shown: None,
            greyed: !is_done,
        };
        let line = Rect::new(area.x, area.y + rank * row, area.w, row);
        // A click on a row brings the scene back, or forward, to it; not while a world is being
        // made, which its command refuses.
        if let Some(why) = editor.edits_refused() {
            paint.note(line, Hit::Refused(why));
        } else if let Ok(step) = u32::try_from(step) {
            paint.note(line, Hit::Act(Action::HistoryGo(step)));
        }
        t3dd_controls::widgets::TreeRow::default().draw_with(
            paint.canvas,
            (paint.text, &look),
            line,
            (&spec, None),
            None,
        );
    }
}

/// The models of example of the panel of generation, as the choice of a model reads them.
pub(crate) struct SampleModels;

impl Models for SampleModels {
    fn count(&self) -> usize {
        MODELS.len()
    }

    fn model(&self, index: usize) -> TileSpec<'_> {
        let model = MODELS.get(index);
        TileSpec {
            kind: (Icon::Sparkle, theme::chart().tint_effects),
            title: model.map_or("", |model| model.name),
            sentence: model.map_or("", |model| model.runs_on),
        }
    }

    fn refusal(&self, _: usize) -> Option<&str> {
        None
    }
}

/// Fixed (structure): the place of the list of the background of the scene in
/// [`crate::ui::Inputs::lists`]; those of the quality of the rendering follow it, a line of the
/// settings of the quality each.
pub(crate) const LIST_BACKGROUND: u8 = 0;
/// Fixed (structure): its place or its count, in the group above.
const LIST_QUALITY_FIRST: u8 = 1;
/// Fixed (structure): the place past the lists of the quality.
const LIST_QUALITY_END: u8 = 10;
/// Fixed (structure): the places of the lists the engine does not hold yet, whose choice the list
/// keeps: the order of the tree of the scene (chosen in the bar of the tree, [`BAR_SCENE`]), the
/// family and the operation of a generation, the view of the game of the project, then the view of
/// the scene.
pub(crate) const LIST_SCENE_ORDER: u8 = 10;
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const LIST_GEN_FAMILY: u8 = 11;
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const LIST_GEN_OPERATION: u8 = 12;
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const LIST_GAME_VIEW: u8 = 13;
/// Fixed (structure): its place or its count, in the group above.
const LIST_SCENE_VIEW: u8 = 14;
/// Fixed (structure): the places of the lists of the quality of the rendering the engine does not
/// hold yet: where its settings are written, the mode of its resolution.
const LIST_QUALITY_SCOPE: u8 = 15;
/// Fixed (structure): its place or its count, in the group above.
const LIST_QUALITY_MODE: u8 = 16;
/// Fixed (structure): the place of the list of the curve of display of the grading of the scene.
const LIST_TONE_MAPPING: u8 = 17;
/// Fixed (structure): the place of the list of what follows the end of the sequence the game starts
/// with.
const LIST_SEQUENCE_THEN: u8 = 18;

/// Fixed (structure): the names of the fields of a colour of the properties, by their places in
/// [`crate::ui::Inputs::colours`]: the colour of the entity chosen, the colour of the background of
/// the scene. The title of the window of the picker of each too.
pub(crate) const COLOUR_LABELS: [Label; 2] = [Label::FieldColour, Label::FieldBackgroundColour];

/// Fixed (structure): the default of each field of a colour of the properties, by the same places,
/// when it has one: the colour of an entity is its own and has none; the background's is the ground
/// of the view.
const COLOUR_DEFAULTS: [Option<crate::theme::Ink>; 2] = [None, Some(crate::theme::Ink::Viewport)];

/// Fixed (structure): the places of the colour of the entity chosen and of that of the viewport
/// among the fields of colour ([`COLOUR_LABELS`]).
pub(crate) const ENTITY_COLOUR: u8 = 0;
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const VIEWPORT_COLOUR: u8 = 1;

/// The count of the lists of the panels: the background, the preset and the eight groups of the
/// quality, then the lists the engine does not hold yet.
pub(crate) const LISTS: usize = LIST_SEQUENCE_THEN as usize + 1;

/// Fixed (structure): the most choices a list of a panel offers.
pub(crate) const LIST_CHOICES_MOST: usize = 8;

/// Fixed (structure): the backgrounds of example of a scene.
const BACKGROUNDS: [Label; 2] = [Label::PhysicalSky, Label::FieldBackgroundColour];

/// Fixed (structure): the orders of the tree of the scene.
const SCENE_ORDERS: [Label; 3] = [
    Label::SceneOrder,
    Label::SortAscending,
    Label::SortDescending,
];

/// Fixed (structure): the families of a generation, with what each makes (as the editor of the
/// style names them).
const GEN_FAMILIES: [(Label, &[Label]); 7] = [
    (
        Label::GenFamilyImage,
        &[
            Label::GenTextToImage,
            Label::GenImageToImage,
            Label::GenInpaint,
            Label::GenOutpaint,
            Label::GenGuided,
            Label::GenReference,
        ],
    ),
    (
        Label::GenFamilyVideo,
        &[
            Label::GenTextToVideo,
            Label::GenImageToVideo,
            Label::GenVideoToVideo,
        ],
    ),
    (
        Label::GenFamily3d,
        &[
            Label::GenTextTo3d,
            Label::GenImageTo3d,
            Label::Gen3dTo3d,
            Label::GenRig,
            Label::GenMotion,
        ],
    ),
    (
        Label::GenFamilyAudio,
        &[
            Label::GenTextToAudio,
            Label::GenAudioToAudio,
            Label::GenVideoToAudio,
        ],
    ),
    (
        Label::GenFamilyTexture,
        &[
            Label::GenTextToTexture,
            Label::GenImageToTexture,
            Label::GenGuidedTexture,
            Label::GenReferenceTexture,
        ],
    ),
    (
        Label::GenFamilySky,
        &[Label::GenTextToPanorama, Label::GenImageToPanorama],
    ),
    (
        Label::GenFamilyRetouch,
        &[Label::GenUpscale, Label::GenCutout, Label::GenVectorize],
    ),
];

/// Fixed (structure): where the settings of the quality are written.
const QUALITY_SCOPES: [Label; 2] = [Label::ScopeProject, Label::ScopeThisScene];

/// Fixed (structure): the modes of the resolution, the engine's own first, in the order of the
/// editor of the style.
const RESOLUTION_MODES: [Label; 6] = [
    Label::ModeStandard,
    Label::ModeNative,
    Label::ModeSharp,
    Label::ModeMixed,
    Label::ModeFast,
    Label::ModeTurbo,
];

/// Fixed (structure): the share of the view per side, in whole percent, each mode of
/// [`RESOLUTION_MODES`] draws, in their order: none for the engine's own, which follows the size of
/// the view; then the web editor's fractions, native 1, then 1/1.5, 1/1.7, 1/2 and 1/3, rounded to
/// the whole percent it compares a scale in.
const RESOLUTION_SHARES: [Option<i64>; 6] =
    [None, Some(100), Some(67), Some(59), Some(50), Some(33)];

/// Fixed (structure): the curves of display of the grading of a scene, the engine's own first.
const TONE_MAPPINGS: [Label; 2] = [Label::PostFilmic, Label::PostToneNone];

/// Fixed (structure): what may follow the end of a sequence played: nothing, a scene opened,
/// another sequence.
const SEQUENCE_ENDS: [Label; 3] = [
    Label::SeqEndNothing,
    Label::SeqEndOpenScene,
    Label::SeqEndPlaySequence,
];

/// Fixed (structure): the views a game is played in.
const GAME_VIEWS: [Label; 5] = [
    Label::SetupFirstPerson,
    Label::SetupThirdPerson,
    Label::SetupTopDown,
    Label::SetupVehicle,
    Label::SetupAircraft,
];

/// Fixed (structure): the glyph of each mode of [`GAME_VIEWS`], in their order, worn wherever a
/// mode is drawn: one glyph a mode, worn by no other control nor kind of file.
const MODE_GLYPHS: [Icon; 5] = [
    Icon::PersonEye,
    Icon::CameraPerson,
    Icon::MapFolded,
    Icon::Car,
    Icon::AirplaneTakeoff,
];

/// The glyph of the mode the list of place `place` holds at its choice `chosen`, when it is a list
/// of the modes of play: the project's, or the scene's after its first choice (what the project
/// plays, which names no mode of its own).
fn mode_glyph(place: u8, chosen: usize) -> Option<Icon> {
    let mode = match place {
        LIST_GAME_VIEW => Some(chosen),
        LIST_SCENE_VIEW => chosen.checked_sub(1),
        _ => None,
    }?;
    MODE_GLYPHS.get(mode).copied()
}

/// The place of the list of a panel named `name` (`--open`): properties.background,
/// `quality.<rank>`, quality.scope, quality.mode, generation.family, generation.operation,
/// game_setup.view or scene.view.
pub(crate) fn list_named(name: &str) -> Option<u8> {
    Some(match name {
        "properties.background" => LIST_BACKGROUND,
        "generation.family" => LIST_GEN_FAMILY,
        "generation.operation" => LIST_GEN_OPERATION,
        "game_setup.view" => LIST_GAME_VIEW,
        "scene.view" => LIST_SCENE_VIEW,
        "quality.scope" => LIST_QUALITY_SCOPE,
        "quality.mode" => LIST_QUALITY_MODE,
        "scene_tree.order" => LIST_SCENE_ORDER,
        _ => {
            let rank: u8 = name.strip_prefix("quality.")?.parse().ok()?;
            let place = LIST_QUALITY_FIRST.checked_add(rank)?;
            return (place < LIST_QUALITY_END).then_some(place);
        }
    })
}

/// The line of the settings of example the list of place `place` sets, if it sets one (a list of
/// the quality of the rendering), and its rank among the lines.
pub(crate) fn list_setting(place: u8) -> Option<(usize, &'static str)> {
    use crate::sample_data::{PageId, ROWS};
    if place >= LIST_QUALITY_END {
        return None;
    }
    let rank = usize::from(place.checked_sub(LIST_QUALITY_FIRST)?);
    ROWS.iter()
        .enumerate()
        .filter(|(_, row)| row.page == PageId::Quality)
        .nth(rank)
        .map(|(index, row)| (index, row.name))
}

/// The choices of the list of place `place` the list keeps itself (none of the settings), in
/// `language`, their count, and the one chosen, read in `chosen` (the choices of every list: the
/// operations follow the family chosen). No list is built for them.
pub(crate) fn kept_choices(
    place: u8,
    language: Language,
    chosen: &[usize; LISTS],
) -> ([&'static str; LIST_CHOICES_MOST], usize, usize) {
    let mut words = [""; LIST_CHOICES_MOST];
    let family = chosen
        .get(usize::from(LIST_GEN_FAMILY))
        .and_then(|family| GEN_FAMILIES.get(*family))
        .unwrap_or(&GEN_FAMILIES[0]);
    // A list of the scene offers first to keep what the project chose.
    let (first, rest): (Option<Label>, &[Label]) = match place {
        LIST_SCENE_ORDER => (None, &SCENE_ORDERS),
        LIST_GEN_OPERATION => (None, family.1),
        LIST_GAME_VIEW => (None, &GAME_VIEWS),
        LIST_SCENE_VIEW => (Some(Label::SetupFromProject), &GAME_VIEWS),
        LIST_QUALITY_SCOPE => (None, &QUALITY_SCOPES),
        LIST_QUALITY_MODE => (None, &RESOLUTION_MODES),
        LIST_TONE_MAPPING => (None, &TONE_MAPPINGS),
        LIST_SEQUENCE_THEN => (None, &SEQUENCE_ENDS),
        _ => (None, &BACKGROUNDS),
    };
    let mut count = 0;
    let mut put = |label: Label| {
        if let Some(slot) = words.get_mut(count) {
            *slot = label.text(language);
            count += 1;
        }
    };
    if place == LIST_GEN_FAMILY {
        GEN_FAMILIES.iter().for_each(|(family, _)| put(*family));
    } else {
        first.into_iter().chain(rest.iter().copied()).for_each(put);
    }
    let chosen = chosen.get(usize::from(place)).copied().unwrap_or(0);
    (words, count, chosen.min(count.saturating_sub(1)))
}

/// The choices of the list of place `place` in `language`, their count, and the one chosen:
/// read from the settings of example `samples` for a line of the quality, else kept by the list
/// in `chosen`. No list is built for them.
pub(crate) fn list_choices(
    place: u8,
    language: Language,
    (samples, chosen): (&crate::sample_data::Samples, &[usize; LISTS]),
) -> ([&'static str; LIST_CHOICES_MOST], usize, usize) {
    use crate::sample_data::{Kind, ROWS, Value};
    let mut words = [""; LIST_CHOICES_MOST];
    let Some((rank, _)) = list_setting(place) else {
        return kept_choices(place, language, chosen);
    };
    let options = match ROWS.get(rank).map(|row| row.kind) {
        Some(Kind::Choice(options)) => options,
        _ => &[],
    };
    for (slot, option) in words.iter_mut().zip(options) {
        *slot = option.text(language);
    }
    let chosen = match samples.value(rank) {
        Some(Value::Choice(chosen)) => usize::from(*chosen),
        _ => 0,
    };
    (words, options.len().min(LIST_CHOICES_MOST), chosen)
}

/// What a field of a file shows: the glyph and tint of the kind of its file, the word it shows
/// when empty and the glyph of that empty when it means something, the file of example it holds
/// at the opening.
type AssetKind = (
    (Icon, crate::theme::Ink),
    Label,
    Option<Icon>,
    Option<usize>,
);

/// What each field of a file shows, by its place.
const ASSET_KINDS: [AssetKind; crate::sample_data::ASSET_FIELDS] = [
    (
        (Icon::Cloud, crate::theme::Ink::Data),
        Label::NoneChosen,
        None,
        None,
    ),
    (
        (Icon::Scene, crate::theme::Ink::Scene),
        Label::NoneChosen,
        None,
        Some(0),
    ),
    (
        (Icon::Person, crate::theme::Ink::Player),
        Label::SetupAvatarNone,
        None,
        None,
    ),
    (
        (Icon::Square, crate::theme::Ink::Controls),
        Label::NoneChosen,
        None,
        None,
    ),
    (
        (Icon::Controls, crate::theme::Ink::Controls),
        Label::SetupBuiltInKeys,
        None,
        None,
    ),
    // Left empty, the editor opens the scene opened last: a choice of its own, with its glyph.
    (
        (Icon::Scene, crate::theme::Ink::Scene),
        Label::SetupLastOpened,
        Some(Icon::FileClock),
        None,
    ),
    (
        (Icon::Play, crate::theme::Ink::Sequence),
        Label::SetupStartSequenceNone,
        None,
        None,
    ),
    // This scene plays its project's avatar and keys until it names its own.
    (
        (Icon::Person, crate::theme::Ink::Player),
        Label::SetupAvatarNone,
        None,
        Some(0),
    ),
    (
        (Icon::Controls, crate::theme::Ink::Controls),
        Label::SetupBuiltInKeys,
        None,
        None,
    ),
    // This scene shows its project's interface until it names its own, as the web editor's file.
    (
        (Icon::Square, crate::theme::Ink::Controls),
        Label::NoneChosen,
        None,
        None,
    ),
];

/// Fixed (structure): the place of the field of the sky of the scene, then those of the game setup:
/// the scene the game starts on, the avatar, the interface, the keys, the scene the editor opens,
/// the sequence the game starts with, the avatar, the keys and the interface of this scene.
const ASSET_SKY: u8 = 0;
/// Fixed (structure): its place or its count, in the group above.
const ASSET_GAME_FIRST: u8 = 1;
/// Fixed (structure): its place or its count, in the group above.
const ASSET_EDITOR_START: u8 = 5;
/// Fixed (structure): the place of the field of the interface of the game.
const ASSET_GAME_INTERFACE: u8 = ASSET_GAME_FIRST + 2;
/// Fixed (structure): the place of the field of the controls of the game.
const ASSET_GAME_CONTROLS: u8 = ASSET_GAME_FIRST + 3;
/// Fixed (structure): the fields of the game that play (a sequence, a scene, a level).
const ASSET_PLAYABLE: usize = 3;
/// Fixed (structure): its place or its count, in the group above.
const ASSET_START_SEQUENCE: u8 = 6;
/// Fixed (structure): its place or its count, in the group above.
const ASSET_SCENE_AVATAR: u8 = 7;
/// Fixed (structure): its place or its count, in the group above.
const ASSET_SCENE_CONTROLS: u8 = 8;
/// Fixed (structure): its place or its count, in the group above.
const ASSET_SCENE_INTERFACE: u8 = 9;

/// What the field of a file of place `place` shows in `language`, `chosen` the file of example it
/// was given (none: the one of the opening).
pub(crate) fn asset_spec(
    place: u8,
    language: Language,
    chosen: Option<usize>,
) -> t3dd_controls::widgets::AssetSpec<'static> {
    let (kind, empty, empty_glyph, opening) =
        ASSET_KINDS.get(usize::from(place)).copied().unwrap_or((
            (Icon::File, crate::theme::Ink::Group),
            Label::NoneChosen,
            None,
            None,
        ));
    let files = crate::sample_data::ASSET_FILES
        .get(usize::from(place))
        .copied()
        .unwrap_or(&[]);
    t3dd_controls::widgets::AssetSpec {
        kind: (kind.0, kind.1.pixel()),
        name: chosen
            .or(opening)
            .and_then(|index| files.get(index).copied()),
        missing: false,
        empty: empty.text(language),
        empty_glyph,
        missing_word: "",
        playable: [false; ASSET_PLAYABLE],
    }
}

/// Fixed (structure): the most fields a form of example has.
pub(crate) const FORM_FIELDS_MOST: usize = 12;

/// Fixed (structure): the place of the form of the panel of generation in
/// [`crate::ui::Inputs::forms`].
pub(crate) const FORM_GENERATION: u8 = 0;

/// Fixed (structure): the place of the form of the first group of the character of the panel of the
/// game setup in [`crate::ui::Inputs::forms`]; the others follow it.
const FORM_CHARACTER_FIRST: u8 = 1;

/// The places of the forms of the quality of the rendering, after those of the character: its
/// resolution, its diagnostics.
const FORM_RESOLUTION: u8 =
    FORM_CHARACTER_FIRST + t3dd_base::exact_u8_of_usize(CHARACTER_GROUPS.len());
const FORM_DIAGNOSTIC: u8 = FORM_RESOLUTION + 1;

/// The places of the forms of the properties of the scene, after those of the quality: its world,
/// then the grading, the vignette, the sharpening, the bloom and the depth of field of its image.
const FORM_WORLD: u8 = FORM_DIAGNOSTIC + 1;
const FORM_GRADING: u8 = FORM_WORLD + 1;
/// Fixed (structure): its place or its count, in the group above.
const FORM_VIGNETTE: u8 = FORM_WORLD + 2;
/// Fixed (structure): its place or its count, in the group above.
const FORM_SHARPEN: u8 = FORM_WORLD + 3;
/// Fixed (structure): its place or its count, in the group above.
const FORM_BLOOM: u8 = FORM_WORLD + 4;
/// Fixed (structure): its place or its count, in the group above.
const FORM_FOCUS: u8 = FORM_WORLD + 5;

/// The places of the forms of the five parts of the sky of the scene and of its HLOD, after those
/// of its image: the atmosphere, the sun, the light of the sky, the fog of height, the clouds.
const FORM_ATMOSPHERE: u8 = FORM_FOCUS + 1;
const FORM_SUN: u8 = FORM_ATMOSPHERE + 1;
/// Fixed (structure): its place or its count, in the group above.
const FORM_SKY_LIGHT: u8 = FORM_ATMOSPHERE + 2;
/// Fixed (structure): its place or its count, in the group above.
const FORM_FOG: u8 = FORM_ATMOSPHERE + 3;
/// Fixed (structure): its place or its count, in the group above.
const FORM_CLOUDS: u8 = FORM_ATMOSPHERE + 4;
/// Fixed (structure): its place or its count, in the group above.
const FORM_HLOD: u8 = FORM_ATMOSPHERE + 5;

/// The places of the forms of the sequence the game starts with, after the HLOD: how it plays,
/// what it does to the game while it plays.
const FORM_PLAYBACK: u8 = FORM_HLOD + 1;
const FORM_WHILE_PLAYING: u8 = FORM_PLAYBACK + 1;

/// How many forms the panels hold: the last is what the start sequence does while it plays.
pub(crate) const FORM_COUNT: usize = FORM_WHILE_PLAYING as usize + 1;
/// Fixed (structure): the groups of each part of the sky, after its lines, folded, in the web
/// editor's order: the form of the part, the title of each of its groups and what the group holds.
/// The editor has none of their lines yet: each is greyed and cannot open (`unbuilt`), and the
/// sentence the web editor writes under its open head is said by its tooltip, after « Not developed
/// yet ».
const SKY_GROUPS: [(u8, &[(Label, Label)]); 5] = [
    (
        FORM_ATMOSPHERE,
        &[
            (Label::SkyGroupAir, Label::SkyGroupAirHelp),
            (Label::SkyGroupPlanet, Label::SkyGroupPlanetHelp),
            (Label::SkyGroupRender, Label::SkyGroupRenderHelp),
        ],
    ),
    (
        FORM_SUN,
        &[
            (Label::SkyGroupShafts, Label::SkyGroupShaftsHelp),
            (Label::SkyGroupSunClouds, Label::SkyGroupSunCloudsHelp),
            (Label::SkyGroupAdvanced, Label::SkyGroupAdvancedHelp),
        ],
    ),
    (
        FORM_SKY_LIGHT,
        &[
            (Label::SkyGroupSource, Label::SkyGroupSourceHelp),
            (Label::SkyGroupOcclusion, Label::SkyGroupOcclusionHelp),
            (Label::SkyGroupUnderClouds, Label::SkyGroupUnderCloudsHelp),
            (Label::SkyGroupRays, Label::SkyGroupRaysHelp),
        ],
    ),
    (
        FORM_FOG,
        &[
            (Label::SkyGroupFogLight, Label::SkyGroupFogLightHelp),
            (Label::SkyGroupFogReach, Label::SkyGroupFogReachHelp),
            (Label::SkyGroupViews, Label::SkyGroupViewsHelp),
        ],
    ),
    (
        FORM_CLOUDS,
        &[
            (Label::SkyGroupStorm, Label::SkyGroupStormHelp),
            (Label::SkyGroupLayout, Label::SkyGroupLayoutHelp),
            (Label::SkyGroupShape, Label::SkyGroupShapeHelp),
            (Label::SkyGroupCloudLight, Label::SkyGroupCloudLightHelp),
            (Label::SkyGroupCloudReach, Label::SkyGroupCloudReachHelp),
            (Label::SkyGroupHaze, Label::SkyGroupHazeHelp),
            (Label::SkyGroupVisibility, Label::SkyGroupVisibilityHelp),
        ],
    ),
];

/// The folded groups that follow the form of place `form`, each its title and what it holds: none
/// for a form that is not a part of the sky.
fn sky_groups(form: u8) -> &'static [(Label, Label)] {
    SKY_GROUPS
        .iter()
        .find(|(place, _)| *place == form)
        .map_or(&[], |(_, titles)| titles)
}

/// Fixed (structure): the fields of the HLOD: its switch « At any distance », and its last stage,
/// whose far end that switch opens.
const HLOD_FOREVER: usize = 6;
/// Fixed (structure): its place or its count, in the group above.
const HLOD_LAST_STAGE: usize = 5;

/// The fields of the form of example of place `place`, as its schema would declare them.
pub(crate) fn form_rows(place: u8) -> &'static [SampleField] {
    use crate::sample_data as data;
    match place {
        FORM_GENERATION => &GENERATION_FIELDS,
        FORM_RESOLUTION => &data::RESOLUTION_FIELDS,
        FORM_DIAGNOSTIC => &data::DIAGNOSTIC_FIELDS,
        FORM_WORLD => &data::WORLD_FIELDS,
        FORM_GRADING => &data::GRADING_FIELDS,
        FORM_VIGNETTE => &data::VIGNETTE_FIELDS,
        FORM_SHARPEN => &data::SHARPEN_FIELDS,
        FORM_BLOOM => &data::BLOOM_FIELDS,
        FORM_FOCUS => &data::FOCUS_FIELDS,
        FORM_ATMOSPHERE => &data::ATMOSPHERE_FIELDS,
        FORM_SUN => &data::SUN_FIELDS,
        FORM_SKY_LIGHT => &data::SKY_LIGHT_FIELDS,
        FORM_FOG => &data::FOG_FIELDS,
        FORM_CLOUDS => &data::CLOUD_FIELDS,
        FORM_HLOD => &data::HLOD_FIELDS,
        FORM_PLAYBACK => &data::PLAYBACK_FIELDS,
        FORM_WHILE_PLAYING => &data::WHILE_PLAYING_FIELDS,
        _ => place
            .checked_sub(FORM_CHARACTER_FIRST)
            .and_then(|group| CHARACTER_GROUPS.get(usize::from(group)))
            .map_or(&[], |(_, _, _, fields)| fields),
    }
}

/// The panel and the section the form of place `place` lies in, and whether the editor cannot
/// apply its fields yet (`unbuilt`). The parameters of the generation are typed and kept in their
/// form, as a person writes a prompt before generating; the other forms of example act on
/// nothing the editor has yet.
fn form_section(place: u8) -> Option<(PanelId, Label, bool)> {
    Some(match place {
        FORM_GENERATION => (PanelId::Generation, Label::GenParameters, false),
        FORM_RESOLUTION => (PanelId::Quality, Label::QualityResolution, true),
        FORM_DIAGNOSTIC => (PanelId::Quality, Label::QualityDebug, true),
        FORM_WORLD..=FORM_HLOD => {
            let (title, ..) = SCENE_SECTIONS
                .iter()
                .find(|(.., form, _)| *form == Some(place))?;
            (PanelId::Properties, *title, true)
        }
        FORM_PLAYBACK => (PanelId::GameSetup, Label::SeqPlayback, true),
        FORM_WHILE_PLAYING => (PanelId::GameSetup, Label::SeqWhilePlaying, true),
        _ => {
            let group = place.checked_sub(FORM_CHARACTER_FIRST)?;
            let (title, _, _, _) = CHARACTER_GROUPS.get(usize::from(group))?;
            (PanelId::GameSetup, *title, true)
        }
    })
}

/// A line drawn outside a form that the editor cannot apply yet (`unbuilt`): its panel, its
/// section, its name, and what the setting does, when the line has words for it.
type UnbuiltLine = (PanelId, Label, Label, Option<Label>);

/// Fixed (structure): the lines drawn outside a form that the editor cannot apply yet (`unbuilt`):
/// a setting is applied only when changing it has an effect in the editor today. A line of a list,
/// a file or a colour here is drawn greyed at its place and played by nothing, its tooltip saying
/// so first, then what the setting does; the others are greyed by their own control.
const UNBUILT_LINES: [UnbuiltLine; 24] = [
    (
        PanelId::Properties,
        Label::SectionScene,
        Label::FieldFile,
        None,
    ),
    (
        PanelId::Properties,
        Label::SectionBackground,
        Label::FieldBackground,
        None,
    ),
    (
        PanelId::Properties,
        Label::SectionBackground,
        Label::FieldSky,
        None,
    ),
    (
        PanelId::Properties,
        Label::SectionBackground,
        Label::FieldBackgroundColour,
        None,
    ),
    (
        PanelId::Properties,
        Label::SectionTransform,
        Label::FieldRotation,
        None,
    ),
    (
        PanelId::Properties,
        Label::SectionTransform,
        Label::FieldScale,
        None,
    ),
    (
        PanelId::Properties,
        Label::SectionMotion,
        Label::FieldVelocity,
        None,
    ),
    (
        PanelId::Quality,
        Label::RowQualityPreset,
        Label::QualityScope,
        Some(Label::QualityScopeHelp),
    ),
    (
        PanelId::Quality,
        Label::RowQualityPreset,
        Label::QualityBenchmark,
        Some(Label::QualityBenchmarkHelp),
    ),
    (
        PanelId::Quality,
        Label::QualityResolution,
        Label::QualityMode,
        Some(Label::QualityModeHelp),
    ),
    (
        PanelId::GameSetup,
        Label::SetupProject,
        Label::SetupStartScene,
        Some(Label::SetupStartSceneHelp),
    ),
    (
        PanelId::GameSetup,
        Label::SetupProject,
        Label::SetupEditorStart,
        Some(Label::SetupEditorStartHelp),
    ),
    (
        PanelId::GameSetup,
        Label::SetupProject,
        Label::SetupPlayer,
        Some(Label::SetupPlayerHelp),
    ),
    (
        PanelId::GameSetup,
        Label::SetupProject,
        Label::SetupAvatar,
        None,
    ),
    (
        PanelId::GameSetup,
        Label::SetupProject,
        Label::SetupInterface,
        Some(Label::SetupInterfaceHelp),
    ),
    (
        PanelId::GameSetup,
        Label::SetupProject,
        Label::SetupControls,
        Some(Label::SetupControlsHelp),
    ),
    (
        PanelId::GameSetup,
        Label::SetupProject,
        Label::SetupSave,
        None,
    ),
    (
        PanelId::GameSetup,
        Label::SetupStartSequence,
        Label::DocumentSequence,
        Some(Label::SetupStartSequenceHelp),
    ),
    (
        PanelId::GameSetup,
        Label::SetupStartSequence,
        Label::SeqThen,
        Some(Label::SeqThenHelp),
    ),
    (
        PanelId::GameSetup,
        Label::SetupThisScene,
        Label::SetupPlayer,
        None,
    ),
    (
        PanelId::GameSetup,
        Label::SetupThisScene,
        Label::SetupAvatar,
        None,
    ),
    (
        PanelId::GameSetup,
        Label::SetupThisScene,
        Label::SetupInterface,
        None,
    ),
    (
        PanelId::GameSetup,
        Label::SetupThisScene,
        Label::SetupControls,
        None,
    ),
    (
        PanelId::Properties,
        Label::PostGrading,
        Label::PostToneMapping,
        None,
    ),
];

/// Whether the line `name` of the section `section` of `panel` is one the editor cannot apply
/// yet (`unbuilt`), and then what the setting does, when the line has words for it.
fn unbuilt_line(panel: PanelId, section: Label, name: Label) -> Option<Option<Label>> {
    UNBUILT_LINES
        .iter()
        .find(|(at, within, named, _)| *at == panel && *within == section && *named == name)
        .map(|(.., help)| *help)
}

/// Every field the editor shows but cannot apply yet (`unbuilt`), in `language`: its panel, its
/// section, its name; the lines of the forms first, then the others.
pub(crate) fn unbuilt_fields(
    language: Language,
) -> impl Iterator<Item = (PanelId, &'static str, &'static str)> {
    let forms = (0..u8::try_from(crate::ui::FORMS).unwrap_or(u8::MAX)).flat_map(move |place| {
        let section = form_section(place).filter(|(_, _, unbuilt)| *unbuilt);
        form_rows(place).iter().filter_map(move |(name, ..)| {
            section.map(|(panel, title, _)| (panel, title.text(language), name.text(language)))
        })
    });
    let lines = UNBUILT_LINES.iter().map(move |(panel, section, name, _)| {
        (*panel, section.text(language), name.text(language))
    });
    // The folded groups of the parts of the sky, under the title of their part.
    let groups = SKY_GROUPS.iter().flat_map(move |(form, groups)| {
        let part = form_section(*form).map_or("", |(_, title, _)| title.text(language));
        groups
            .iter()
            .map(move |(title, _)| (PanelId::Properties, part, title.text(language)))
    });
    // The groups of the character of this scene, whose own values are not developed yet.
    let scene = Label::SetupThisScene.text(language);
    let character = CHARACTER_HEADS
        .iter()
        .map(move |(title, _)| (PanelId::GameSetup, scene, title.text(language)));
    forms.chain(lines).chain(groups).chain(character)
}

/// The fields of the form of example of place `place`, named in `language`, and their count: no
/// list is built for them.
pub(crate) fn form_fields(
    place: u8,
    language: Language,
) -> ([FormField<'static>; FORM_FIELDS_MOST], usize) {
    let rows = form_rows(place);
    let unbuilt = form_section(place).is_some_and(|(_, _, unbuilt)| unbuilt);
    let fields = std::array::from_fn(|index| {
        rows.get(index).map_or(
            FormField {
                name: "",
                kind: FormKind::Switch,
                required: false,
                default: FormValue::On(false),
                unbuilt: false,
                tool: None,
            },
            |(name, kind, required, default)| FormField {
                name: name.text(language),
                // A span says where it starts, where it ends and its unit in the language of the
                // window; a number holds the symbol of its unit already, the same in every
                // language (`sample_data::measured`).
                kind: match *kind {
                    FormKind::Span(spec, _) => FormKind::Span(
                        spec,
                        [
                            Label::HlodFrom.text(language),
                            Label::HlodTo.text(language),
                            Label::Metres.text(language),
                        ],
                    ),
                    other => other,
                },
                required: *required,
                default: *default,
                unbuilt,
                // Each stage of the HLOD has its eye, which shows it at any distance.
                tool: (place == FORM_HLOD && matches!(kind, FormKind::Span(..)))
                    .then_some(Icon::Eye),
            },
        )
    });
    (fields, rows.len().min(FORM_FIELDS_MOST))
}

/// The form of place `place` as [`form`] last laid it: its fields named in `language`, their
/// count, and the pixels its lines were scrolled up.
pub(crate) fn form_laid(
    inputs: &crate::ui::Inputs,
    place: u8,
    language: Language,
) -> ([FormField<'static>; FORM_FIELDS_MOST], usize, i64) {
    let (fields, count) = form_fields(place, language);
    let offset = inputs
        .form_offsets
        .get(usize::from(place))
        .copied()
        .unwrap_or_default();
    (fields, count, offset)
}

/// Plays `event` on the form of place `place` noted at `rect`, its fields named in `language`:
/// what is typed or dragged stays in the form, which the layer shows again. Nothing is sent: the
/// button that would send the generation is greyed. What the form says it did: only when a value
/// moved, was made final or was given back is there anything to keep ([`form_to_keep`]); one given
/// back (`Cancelled`) shows what is kept ([`form_show_kept`]).
pub(crate) fn give_form(
    inputs: &mut crate::ui::Inputs,
    text: &t3dd_controls::text::Text,
    (place, language): (u8, Language),
    (event, rect): (t3dd_controls::widgets::Event<'_>, Rect),
) -> t3dd_controls::widgets::FormIntent {
    let (fields, count, offset) = form_laid(inputs, place, language);
    let crate::ui::Inputs { forms, look, .. } = inputs;
    forms
        .get_mut(usize::from(place))
        .map_or(t3dd_controls::widgets::FormIntent::None, |form| {
            form.event_form(event, (text, look), (rect, offset), &fields[..count])
        })
}

/// The value `kept` holds for the field at `index` of `field`'s form of place `place`, its default
/// when it holds none: the one reading of what is kept of a field.
fn kept_value<'k>(
    kept: &'k [(u8, usize, String)],
    (place, index): (u8, usize),
    field: &FormField<'k>,
) -> FormValue<'k> {
    kept.iter()
        .find(|(at, known, _)| (*at, *known) == (place, index))
        .and_then(|(.., words)| form_value(field.kind, words))
        .unwrap_or_else(|| field.default_value())
}

/// The field at `index` of the form of place `place`, its edit given up, shows the value `kept`
/// holds for it (its default when none): what a command from elsewhere wrote while it was edited
/// is shown, not the value of before the edit.
pub(crate) fn form_show_kept(
    inputs: &mut crate::ui::Inputs,
    place: u8,
    (index, kept): (usize, &[(u8, usize, String)]),
) {
    let (fields, count) = form_fields(place, Language::English);
    let (Some(field), Some(form)) = (
        fields[..count].get(index),
        inputs.forms.get_mut(usize::from(place)),
    ) else {
        return;
    };
    form.set(index, kept_value(kept, (place, index), field));
}

/// The fields of the form of place `place` whose value is final and differs from what `kept`
/// holds for them (their default when it holds nothing), each by its name and its words, for
/// `editor.field.set`: whatever ended an edit (Tab, Enter, a press on another control that acts
/// at once, Escape), the value the form holds once it is no longer given is kept. The field still
/// being given is left (`Form::editing`). Read after each event the form takes that moved it.
pub(crate) fn form_to_keep(
    inputs: &crate::ui::Inputs,
    place: u8,
    kept: &[(u8, usize, String)],
) -> Vec<(String, String)> {
    let Some(form) = inputs.forms.get(usize::from(place)) else {
        return Vec::new();
    };
    let (fields, count) = form_fields(place, Language::English);
    let editing = form.editing();
    let mut to_keep = Vec::new();
    for (index, field) in fields[..count].iter().enumerate() {
        let Some(value) = form.value(index).filter(|_| editing != Some(index)) else {
            continue;
        };
        if value != kept_value(kept, (place, index), field) {
            to_keep.push((format!("form.{place}.{index}"), form_words(value)));
        }
    }
    to_keep
}

/// The control of the field at `index` of the form of place `place` noted at `rect`, its fields
/// named in `language`: where a press plays it.
#[cfg(any(test, feature = "self-test"))]
pub(crate) fn form_control(
    inputs: &crate::ui::Inputs,
    text: &t3dd_controls::text::Text,
    (place, language): (u8, Language),
    (rect, index): (Rect, usize),
) -> Option<Rect> {
    let (fields, count, offset) = form_laid(inputs, place, language);
    inputs.forms.get(usize::from(place))?.control_of(
        (text, &inputs.look),
        (rect, offset),
        (&fields[..count], index),
    )
}

/// The height of the form of place `place`, its fields `fields` ([`form_fields`]): a line per
/// field, and a line of alert under each field it refuses.
fn form_height(paint: &Paint<'_>, place: u8, fields: &[FormField<'_>]) -> i64 {
    paint
        .inputs
        .forms
        .get(usize::from(place))
        .map_or(0, |form| {
            form.height((paint.text, &paint.inputs.look), fields)
        })
}

/// Draws the form of place `place`, its fields `fields` ([`form_fields`]), in `block`, its lines
/// scrolled up by `offset` (those above the block are not drawn); the block takes the pointer and
/// the keys.
fn form(paint: &mut Paint<'_>, (block, offset): (Rect, i64), place: u8, fields: &[FormField<'_>]) {
    let look = paint.inputs.look;
    if let Some(kept) = paint.inputs.form_offsets.get_mut(usize::from(place)) {
        *kept = offset;
    }
    let refusal = Label::InvalidValue.text(paint.language);
    let Some(form) = paint.inputs.forms.get_mut(usize::from(place)) else {
        return;
    };
    // « At any distance » on, the last stage of the HLOD reaches « infinite ».
    let infinite = Label::HlodInfinite.text(paint.language);
    form.set_open_end((place == FORM_HLOD).then_some((HLOD_FOREVER, HLOD_LAST_STAGE, infinite)));
    form.draw(
        paint.canvas,
        (paint.text, &look),
        (block, offset),
        (fields, refusal),
    );
    // A form the editor cannot apply yet (`unbuilt`) takes nothing: each of its lines says so in
    // its own tooltip.
    if !form_section(place).is_some_and(|(_, _, unbuilt)| unbuilt) {
        paint.note(block, Hit::Form(place));
        return;
    }
    let mut seen = [(0, Rect::default()); FORM_FIELDS_MOST];
    let count = form.lines_seen((paint.text, &look), (block, offset), fields, &mut seen);
    let rows = form_rows(place);
    for (index, line) in &seen[..count] {
        // After « Not developed yet », what the setting does, when the web editor says it.
        let help = rows
            .get(*index)
            .and_then(|(name, ..)| form_help(place, *name));
        paint.note_unbuilt(*line, help);
    }
}

/// What the field `name` of the form of place `place` does, as the web editor's tooltip of its
/// line says it, when it is written here.
fn form_help(place: u8, name: Label) -> Option<Label> {
    if (FORM_CHARACTER_FIRST..FORM_RESOLUTION).contains(&place) {
        return character_help(name);
    }
    // A line per number of a group of numbers (the gains of the sky and of the air, the wind)
    // says what the whole group does, as the web editor's lines of its channels.
    Some(match (place, name) {
        (FORM_RESOLUTION, Label::QualityScale) => Label::QualityScaleHelp,
        (FORM_RESOLUTION, Label::QualityDynamic) => Label::QualityDynamicHelp,
        (FORM_ATMOSPHERE, Label::SkyHazeFar) => Label::SkyHazeFarHelp,
        (FORM_ATMOSPHERE, Label::SkyHazeStart) => Label::SkyHazeStartHelp,
        (FORM_ATMOSPHERE, Label::SkyRed | Label::SkyGreen | Label::SkyBlue) => Label::SkyGainHelp,
        (FORM_ATMOSPHERE, Label::SkyAirRed | Label::SkyAirGreen | Label::SkyAirBlue) => {
            Label::SkyAirGainHelp
        }
        (FORM_ATMOSPHERE, Label::SkyInFog) => Label::SkyInFogHelp,
        (FORM_ATMOSPHERE, Label::SkySunLeast) => Label::SkySunLeastHelp,
        (FORM_ATMOSPHERE, Label::SkySunHalo) => Label::SkySunHaloHelp,
        (FORM_ATMOSPHERE, Label::SkyGroundColour) => Label::SkyGroundColourHelp,
        (FORM_SUN, Label::SkySunHeight | Label::SkySunHeading) => Label::SkySunPlaceHelp,
        (FORM_SUN, Label::SkySunIntensity) => Label::SkySunIntensityHelp,
        (FORM_SUN, Label::SkyNaturalTint) => Label::SkyNaturalTintHelp,
        (FORM_SUN, Label::SkyTemperature) => Label::SkyTemperatureHelp,
        (FORM_SUN, Label::SkyColour) => Label::SkySunColourHelp,
        (FORM_SUN, Label::SkyDiskSize) => Label::SkyDiskSizeHelp,
        (FORM_SUN, Label::SkyCastsShadows) => Label::SkyCastsShadowsHelp,
        (FORM_SUN, Label::SkyDiskTint) => Label::SkyDiskTintHelp,
        (FORM_SUN, Label::SkyShadowsInAir) => Label::SkyShadowsInAirHelp,
        (FORM_SKY_LIGHT, Label::SkyIntensity) => Label::SkyLightIntensityHelp,
        (FORM_SKY_LIGHT, Label::SkyColour) => Label::SkyLightColourHelp,
        (FORM_SKY_LIGHT, Label::SkySolidBelow) => Label::SkySolidBelowHelp,
        (FORM_SKY_LIGHT, Label::SkyColourBelow) => Label::SkyColourBelowHelp,
        (FORM_SKY_LIGHT, Label::SkyBelowShare) => Label::SkyBelowShareHelp,
        (FORM_SKY_LIGHT, Label::SkyLiveCapture) => Label::SkyLiveCaptureHelp,
        (FORM_SKY_LIGHT, Label::SkyCaptureSize) => Label::SkyCaptureSizeHelp,
        (FORM_FOG, Label::SkyDensity) => Label::SkyFogDensityHelp,
        (FORM_FOG, Label::SkyColour) => Label::SkyFogColourHelp,
        (FORM_FOG, Label::SkyFalloff) => Label::SkyFalloffHelp,
        (FORM_FOG, Label::SkyBaseHeight) => Label::SkyBaseHeightHelp,
        (FORM_FOG, Label::SkyMaxOpacity) => Label::SkyMaxOpacityHelp,
        (FORM_FOG, Label::SkyFogStart) => Label::SkyFogStartHelp,
        (FORM_CLOUDS, Label::SkyCoverage) => Label::SkyCoverageHelp,
        (FORM_CLOUDS, Label::SkyDensity) => Label::SkyCloudDensityHelp,
        (FORM_CLOUDS, Label::SkyAltitude) => Label::SkyAltitudeHelp,
        (FORM_CLOUDS, Label::SkyThickness) => Label::SkyThicknessHelp,
        (FORM_CLOUDS, Label::SkyPatternSize) => Label::SkyPatternSizeHelp,
        (
            FORM_CLOUDS,
            Label::SkyWindX | Label::SkyWindZ | Label::SkyWindUp | Label::SkyWindSpeed,
        ) => Label::SkyWindHelp,
        (FORM_CLOUDS, Label::SkyColour) => Label::SkyCloudColourHelp,
        (FORM_CLOUDS, Label::SkyCloudSkyLight) => Label::SkyCloudSkyLightHelp,
        (FORM_CLOUDS, Label::SkyStorm) => Label::SkyStormHelp,
        (FORM_HLOD, Label::HlodExpert) => Label::HlodExpertHelp,
        (FORM_HLOD, Label::HlodObject) => Label::HlodObjectHelp,
        (FORM_HLOD, Label::HlodGrouped) => Label::HlodGroupedHelp,
        (FORM_HLOD, Label::HlodNear) => Label::HlodNearHelp,
        (FORM_HLOD, Label::HlodMedium) => Label::HlodMediumHelp,
        (FORM_HLOD, Label::HlodFar) => Label::HlodFarHelp,
        (FORM_HLOD, Label::HlodForever) => Label::HlodForeverHelp,
        (FORM_PLAYBACK, Label::SeqLoop) => Label::SeqLoopHelp,
        (FORM_PLAYBACK, Label::SeqPlayRate) => Label::SeqPlayRateHelp,
        (FORM_PLAYBACK, Label::SeqHoldLast) => Label::SeqHoldLastHelp,
        (FORM_WHILE_PLAYING, Label::SeqLockControls) => Label::SeqLockControlsHelp,
        (FORM_WHILE_PLAYING, Label::SeqHidePlayer) => Label::SeqHidePlayerHelp,
        (FORM_WHILE_PLAYING, Label::SeqHideHud) => Label::SeqHideHudHelp,
        (FORM_WHILE_PLAYING, Label::SeqCarryOver) => Label::SeqCarryOverHelp,
        (FORM_WHILE_PLAYING, Label::SeqSkipKey) => Label::SeqSkipKeyHelp,
        _ => return None,
    })
}

/// What the setting `name` of the character does, as the web editor's tooltip of its line says it.
fn character_help(name: Label) -> Option<Label> {
    Some(match name {
        Label::SetupWalkSpeed => Label::SetupWalkSpeedHelp,
        Label::SetupAcceleration => Label::SetupAccelerationHelp,
        Label::SetupFootFriction => Label::SetupFootFrictionHelp,
        Label::SetupGroundBraking => Label::SetupGroundBrakingHelp,
        Label::SetupBrakeMultiplier => Label::SetupBrakeMultiplierHelp,
        Label::SetupStickLeastSpeed => Label::SetupStickLeastSpeedHelp,
        Label::SetupStepHeight => Label::SetupStepHeightHelp,
        Label::SetupMaxSlope => Label::SetupMaxSlopeHelp,
        Label::SetupTurnSpeed => Label::SetupTurnSpeedHelp,
        Label::SetupJumpSpeed => Label::SetupJumpSpeedHelp,
        Label::SetupJumps => Label::SetupJumpsHelp,
        Label::SetupJumpHoldTime => Label::SetupJumpHoldTimeHelp,
        Label::SetupHeldJumpGravity => Label::SetupHeldJumpGravityHelp,
        Label::SetupKeepJumpSpeed => Label::SetupKeepJumpSpeedHelp,
        Label::SetupSteerInAir => Label::SetupSteerInAirHelp,
        Label::SetupAirBoost => Label::SetupAirBoostHelp,
        Label::SetupAirBoostBelow => Label::SetupAirBoostBelowHelp,
        Label::SetupGravityShare => Label::SetupGravityShareHelp,
        Label::SetupAirBraking => Label::SetupAirBrakingHelp,
        Label::SetupAirSideFriction => Label::SetupAirSideFrictionHelp,
        Label::SetupFallSpeedMost => Label::SetupFallSpeedMostHelp,
        Label::SetupEyeHeight => Label::SetupEyeHeightHelp,
        Label::SetupMass => Label::SetupMassHelp,
        Label::SetupPushStrength => Label::SetupPushStrengthHelp,
        Label::SetupLookSpeed => Label::SetupLookSpeedHelp,
        Label::SetupLookDown => Label::SetupLookDownHelp,
        Label::SetupLookUp => Label::SetupLookUpHelp,
        Label::SetupHeadBob => Label::SetupHeadBobHelp,
        Label::SetupLandingDip => Label::SetupLandingDipHelp,
        Label::SetupCanCrouch => Label::SetupCanCrouchHelp,
        Label::SetupCrouchHeight => Label::SetupCrouchHeightHelp,
        Label::SetupCrouchSpeed => Label::SetupCrouchSpeedHelp,
        Label::SetupCrouchFromFeet => Label::SetupCrouchFromFeetHelp,
        Label::SetupCanSwim => Label::SetupCanSwimHelp,
        Label::SetupSwimSpeed => Label::SetupSwimSpeedHelp,
        Label::SetupSwimBraking => Label::SetupSwimBrakingHelp,
        Label::SetupBuoyancy => Label::SetupBuoyancyHelp,
        Label::SetupFluidFriction => Label::SetupFluidFrictionHelp,
        Label::SetupFlying => Label::SetupFlyingHelp,
        Label::SetupFlySpeed => Label::SetupFlySpeedHelp,
        Label::SetupFlyBraking => Label::SetupFlyBrakingHelp,
        Label::SetupBrakingStep => Label::SetupBrakingStepHelp,
        Label::SetupLongestStep => Label::SetupLongestStepHelp,
        Label::SetupSubsteps => Label::SetupSubstepsHelp,
        Label::SetupApexTries => Label::SetupApexTriesHelp,
        _ => return None,
    })
}

/// Fixed (structure): the sections of the panel of generation.
const GENERATION_SECTIONS: [Label; 2] = [Label::GenModel, Label::GenParameters];

/// Paints the panel of generation at `rect` (§7.6bis « Génération par IA cloud »), as the
/// editor of the style lays it for a project with a key: the section of the model (what it
/// makes, the operation, the model in use), the section of the parameters (the form the model's
/// schema declares, here of example), the generation launched from the panel and how far it has
/// got; at the foot, the button that generates. The engine generates nothing yet: the lists, the
/// model and the button do nothing, and their tooltips say so.
pub(crate) fn generation(paint: &mut Paint<'_>, rect: Rect, folds: &Folds, scroll: &mut Scroll) {
    let panel = PanelId::Generation;
    // Without a key in use, what stands in the way is said first, and nothing else is drawn.
    if !crate::sample_data::ACCOUNTS
        .iter()
        .any(|account| account.active)
    {
        empty_panel(
            paint,
            rect,
            (panel, Label::PanelGeneration),
            (Icon::Sparkle, Label::GenerationEmpty),
        );
        return;
    }
    let shown = folds.shown(panel, sections_of(panel, false));
    let body = paint.panel(rect, (panel, Label::PanelGeneration), Some(shown), None);
    let control = paint.p(theme::chart().control);
    let inset = paint.p(theme::chart().inset);
    let look = paint.inputs.look;
    // The foot keeps the button in view under the sections (§3.1, rule 7).
    let foot_height = control + crate::numbers::TWICE * inset;
    let (area, foot) = body.split_bottom(foot_height);
    scroll.end_seen = false;
    let mut lines = Lines::new(paint, (panel, area), scroll.offset, "");
    for (section, title) in (0..).zip(GENERATION_SECTIONS) {
        let open = folds.open(panel, section);
        if !lines.head(paint, (section, title, ""), open, None) {
            break;
        }
        if !open {
            continue;
        }
        if section == 0 {
            lines.choice(paint, Label::GenFamily, LIST_GEN_FAMILY);
            lines.choice(paint, Label::GenOperation, LIST_GEN_OPERATION);
            let height = t3dd_controls::widgets::ModelChoice::height(&look);
            if let Some(row) = lines.next_high(paint, Label::GenModel, height) {
                // Its list, with its search, opens in a surface of its own.
                paint.note(row, Hit::Model);
                let none = paint.word(Label::GenChooseModel);
                let chosen = paint.inputs.model_chosen;
                paint.inputs.model.draw(
                    paint.canvas,
                    (paint.text, &look),
                    row,
                    (&SampleModels, Some(chosen)),
                    none,
                );
            }
            continue;
        }
        lines.form(paint, FORM_GENERATION);
        // The generation of example launched from the panel, and how far it has got.
        if let (Some(row), Some(model)) = (lines.block(control), MODELS.first()) {
            t3dd_controls::widgets::draw_task(
                paint.canvas,
                (paint.text, &look),
                row,
                (model.name, GENERATION_DONE),
            );
        }
    }
    lines.finish(scroll, &mut paint.inputs.scroll_ends);
    // The button that generates fills the foot, as the web editor's.
    let words = paint.word(Label::Generate);
    let button = Rect {
        h: control,
        ..foot.inset(inset)
    };
    paint.note_inert(button);
    let state = greyed();
    Button::draw(
        paint.canvas,
        paint.text,
        &look,
        button,
        (words, ButtonKind::Primary),
        &state,
    );
}

/// `offset`, the pixels `count` tiles `side` large laid in `rect` are scrolled down, kept within
/// their end (no further than the last line of tiles shows at the foot of `rect`), and that end, in lines of the wheel for `place` among the places that scroll.
fn tiles_within(
    paint: &mut Paint<'_>,
    (rect, side): (Rect, i64),
    (count, place): (usize, usize),
    offset: i64,
) -> i64 {
    let look = paint.inputs.look;
    let content = count.checked_sub(1).map_or(0, |last| {
        t3dd_controls::widgets::Tiles::place(
            paint.text,
            &look,
            (rect, 0),
            TileLay::Grid(side),
            last,
        )
        .bottom()
            - rect.y
    });
    note_end(
        paint,
        place,
        t3dd_controls::widgets::scroll_most(content, rect.h),
    );
    t3dd_controls::widgets::scroll_bounded(offset, content, rect.h)
}

/// Notes `pixels`, the most the place `place` among the places that scroll goes down as just
/// drawn, as its end in lines of the wheel ([`crate::session::Editor::scroll_ends`]): every place
/// that scrolls notes it at each drawing.
fn note_end(paint: &mut Paint<'_>, place: usize, pixels: i64) {
    let control = paint.inputs.look.control;
    if let Some(end) = paint.inputs.scroll_ends.get_mut(place) {
        *end = crate::session::pixels_to_lines(pixels, control);
    }
}

/// Draws the tiles `specs`, `side` large, of the library shown at `place` in `rect`: scrolled as
/// far as its view asks, kept within their end (the offset kept in the view).
fn library_tiles(
    paint: &mut Paint<'_>,
    place: LibraryPlace,
    (rect, side): (Rect, i64),
    specs: &[TileSpec<'_>],
) {
    let look = paint.inputs.look;
    let wanted = paint.inputs.library_at(place).offset;
    let scroll = (specs.len(), library_scroll(place));
    let offset = tiles_within(paint, (rect, side), scroll, wanted);
    paint.inputs.library_at_mut(place).offset = offset;
    paint.inputs.library_at(place).tiles.draw(
        paint.canvas,
        (paint.text, &look),
        (rect, offset),
        (TileLay::Grid(side), specs),
        None,
    );
}

/// The place among the places that scroll of the library shown at `place`.
fn library_scroll(place: LibraryPlace) -> usize {
    match place {
        LibraryPlace::Band => PanelId::Library.rank(),
        LibraryPlace::Start => crate::session::WELCOME_SCROLL,
    }
}

/// The state of a button the engine cannot play yet: greyed, its bubble saying why.
fn greyed() -> ButtonState {
    let mut state = ButtonState::default();
    state.set_disabled(true);
    state
}

/// How far a panel that scrolls is scrolled down, in pixels, and whether its end was in view when
/// it was last painted (it scrolls no further down).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Scroll {
    pub(crate) offset: i64,
    pub(crate) end_seen: bool,
}

/// What the quality keeps from one painting to the next: how far it is scrolled, and the room of
/// the words of a value it writes (the mode of the resolution, the size drawn), written again at
/// each painting without an allocation once grown.
#[derive(Debug, Default)]
pub(crate) struct QualityTexts {
    pub(crate) scroll: Scroll,
    value: String,
}

impl Scroll {
    /// Scrolls by `step` pixels (up when positive), no further down than its end; whether it
    /// moved.
    pub(crate) fn by(&mut self, step: i64) -> bool {
        if step > 0 || !self.end_seen {
            let offset = (self.offset - step).max(0);
            let moved = offset != self.offset;
            self.offset = offset;
            return moved;
        }
        false
    }
}

/// Paints the panel of the game setup at `rect` (§7.5): what every scene of the project plays
/// (the scene it starts on, the avatar played, the view, the interface shown at the start, the
/// map of keys, the game save), what this scene changes of it, then the settings of the
/// character by group (walking, jumping and falling, body, view, crouching, swimming and flying,
/// simulation), each a form of example as the engine's schema would declare it, the groups a game
/// is not tuned by first folded. The engine plays no game yet: the files and lists do nothing,
/// and their tooltips say so; the forms keep what is typed. It scrolls by `scroll`.
pub(crate) fn game_setup(
    paint: &mut Paint<'_>,
    rect: Rect,
    (folds, scene): (&Folds, &str),
    scroll: &mut Scroll,
) {
    let panel = PanelId::GameSetup;
    let shown = folds.shown(panel, sections_of(panel, false));
    let body = paint.panel(rect, (panel, Label::PanelGameSetup), Some(shown), None);
    let area = lines_area(paint, body);
    scroll.end_seen = false;
    let mut lines = Lines::new(paint, (panel, area), scroll.offset, "");
    if !lines.head(
        paint,
        (0, Label::SetupProject, ""),
        folds.open(panel, 0),
        None,
    ) {
        return;
    }
    if folds.open(panel, 0) {
        // In the web editor's order: the scenes the game and the editor open on, the player and
        // its avatar, the groups of its character, the interface and the keys, what the game
        // saved.
        lines.asset(paint, Label::SetupStartScene, ASSET_GAME_FIRST);
        lines.asset(paint, Label::SetupEditorStart, ASSET_EDITOR_START);
        lines.choice(paint, Label::SetupPlayer, LIST_GAME_VIEW);
        lines.asset(paint, Label::SetupAvatar, ASSET_GAME_FIRST + 1);
        // The groups stand in the body of the project, lined up with its lines, a rule between
        // two and under the last; an open one says what it holds over its lines.
        for (group, (title, help, _, _)) in (0..).zip(CHARACTER_GROUPS.iter()) {
            let section = GAME_GROUPS_FIRST + group;
            let open = folds.open(panel, section);
            if !lines.group_head(paint, (section, *title), open, group > 0) {
                return;
            }
            if open
                && !(lines.note(paint, *help) && lines.form(paint, FORM_CHARACTER_FIRST + group))
            {
                return;
            }
        }
        lines.close_groups(paint);
        lines.asset(paint, Label::SetupInterface, ASSET_GAME_INTERFACE);
        lines.asset(paint, Label::SetupControls, ASSET_GAME_CONTROLS);
        // No game has saved anything yet: nothing to clear.
        lines.waiting_button(paint, Label::SetupSave, Label::SetupClearSave);
    }
    // The sequence the game starts with, then what this scene plays over its project.
    let open = folds.open(panel, GAME_START_SEQUENCE);
    let head = (GAME_START_SEQUENCE, Label::SetupStartSequence, "");
    if !lines.head(paint, head, open, None) {
        return;
    }
    if open {
        lines.asset(paint, Label::DocumentSequence, ASSET_START_SEQUENCE);
        // Then how it plays, what it does while it plays, what follows its end, each a group
        // standing in its body, as the web editor's settings of a sequence played.
        for (group, title) in (0..).zip(START_SEQUENCE_GROUPS) {
            let section = GAME_START_SEQUENCE + 1 + group;
            let open = folds.open(panel, section);
            if !lines.group_head(paint, (section, title), open, true) {
                return;
            }
            if !open {
                continue;
            }
            match title {
                Label::SeqPlayback => lines.form(paint, FORM_PLAYBACK),
                Label::SeqWhilePlaying => lines.form(paint, FORM_WHILE_PLAYING),
                _ => {
                    lines.choice(paint, Label::SeqThen, LIST_SEQUENCE_THEN);
                    true
                }
            };
        }
        lines.close_groups(paint);
    }
    let open = folds.open(panel, 1);
    if !lines.head(paint, (1, Label::SetupThisScene, scene), open, None) {
        return;
    }
    if open {
        lines.choice(paint, Label::SetupPlayer, LIST_SCENE_VIEW);
        lines.asset(paint, Label::SetupAvatar, ASSET_SCENE_AVATAR);
        if !lines.groups(paint, &CHARACTER_HEADS) {
            return;
        }
        lines.close_groups(paint);
        lines.asset(paint, Label::SetupInterface, ASSET_SCENE_INTERFACE);
        lines.asset(paint, Label::SetupControls, ASSET_SCENE_CONTROLS);
    }
    lines.finish(scroll, &mut paint.inputs.scroll_ends);
}

/// The section of the panel of the game setup that names the sequence the game starts with: after
/// the project, its groups and this scene.
const GAME_START_SEQUENCE: u8 =
    GAME_GROUPS_FIRST + t3dd_base::exact_u8_of_usize(CHARACTER_HEADS.len());

/// Fixed (structure): the groups of the sequence the game starts with, after its line, each folding
/// as the section after the one before: how it plays, what it does while it plays, what follows its
/// end.
const START_SEQUENCE_GROUPS: [Label; 3] =
    [Label::SeqPlayback, Label::SeqWhilePlaying, Label::SeqAtEnd];

/// The groups of the settings of the character, in order, each its title and what it holds: this
/// scene shows them folded, its own values not developed yet.
const CHARACTER_HEADS: [(Label, Label); CHARACTER_GROUPS.len()] = {
    let mut heads = [(Label::SetupWalking, Label::SetupWalkingHelp); CHARACTER_GROUPS.len()];
    let mut group = 0;
    while group < heads.len() {
        heads[group] = (CHARACTER_GROUPS[group].0, CHARACTER_GROUPS[group].1);
        group += 1;
    }
    heads
};

/// The card of the panel `panel` of the low band at `rect`, titled `title` (§3.1 rule 2: its bar
/// in the line of its title), its head the component of a head, with its one tool `tool` playing
/// `hit` (fold all, waiting for the engine, when `None`): the head, the body, and the room of its
/// bar, from after its title to before its tools.
fn band_card(
    paint: &mut Paint<'_>,
    rect: Rect,
    (panel, title): (PanelId, Label),
    tool: Option<(Icon, Hit)>,
) -> (Rect, Rect, (i64, i64)) {
    paint.card(rect);
    let look = paint.inputs.look;
    let (head, body) = rect.split_top(t3dd_controls::widgets::PanelHead::height(&look));
    let (tool, hit) = match tool {
        // A tool refused for now is greyed; its bubble says why.
        Some((icon, hit)) => (
            t3dd_controls::widgets::Tool {
                disabled: matches!(hit, Hit::Refused(_)),
                ..t3dd_controls::widgets::Tool::new(icon)
            },
            hit,
        ),
        None => (
            t3dd_controls::widgets::Tool {
                disabled: true,
                ..t3dd_controls::widgets::Tool::new(Icon::Collapse)
            },
            Hit::Inert(0),
        ),
    };
    let (title_end, tools) = paint.head(head, (panel, title), (&[tool], &[hit]));
    let inset = paint.p(theme::chart().inset);
    (head, body, (title_end + inset, tools - inset))
}

/// The kinds of document the library offers templates of: those of a new document but the
/// project, in its order.
pub(crate) const LIBRARY_KIND_COUNT: usize = NEW_KIND_COUNT;

/// The kinds of the library, a glyph and a name each, in `language`.
pub(crate) fn library_kinds(language: Language) -> [Answer<'static>; LIBRARY_KIND_COUNT] {
    std::array::from_fn(|index| {
        (
            Some(NEW_KINDS[index].icon),
            NEW_KINDS[index].name.text(language),
        )
    })
}

/// The lines of the column of a library: at the welcome with recent documents, their family
/// first, then the kinds; elsewhere the kinds alone. Each a glyph and a name, the color of its
/// kind (the ink of text for the recent documents) and how many things it holds.
pub(crate) struct LibraryColumn {
    answers: [Answer<'static>; LIBRARY_KIND_COUNT + 1],
    tints: [Pixel; LIBRARY_KIND_COUNT + 1],
    counts: [usize; LIBRARY_KIND_COUNT + 1],
    /// The first of them shown: 0 with the recent documents, 1 without.
    first: usize,
}

impl LibraryColumn {
    /// The column, in `language`, with `recent` documents at its head (none: no family of them),
    /// `ink` the ink of text.
    pub(crate) fn new(language: Language, recent: usize, ink: Pixel) -> Self {
        let kinds = library_kinds(language);
        let kind = |line: usize| &NEW_KINDS[line - 1];
        Self {
            answers: std::array::from_fn(|line| match line {
                0 => (Some(Icon::History), Label::HomeRecent.text(language)),
                _ => kinds[line - 1],
            }),
            tints: std::array::from_fn(|line| match line {
                0 => ink,
                _ => kind(line).tint.pixel(),
            }),
            counts: std::array::from_fn(|line| match line {
                0 => recent,
                _ => kind(line).templates.len(),
            }),
            first: usize::from(recent == 0),
        }
    }

    /// Its lines shown: their glyphs and names, then their colors and their counts.
    pub(crate) fn lines(&self) -> (&[Answer<'static>], (&[Pixel], &[usize])) {
        let first = self.first;
        (
            &self.answers[first..],
            (&self.tints[first..], &self.counts[first..]),
        )
    }

    /// The line of what `view` has in front: its recent documents, or its kind.
    pub(crate) fn line_of(&self, view: &LibraryView) -> usize {
        if self.first == 0 && view.recent {
            0
        } else {
            view.kind.min(LIBRARY_KIND_COUNT - 1) + 1 - self.first
        }
    }

    /// The kind the line `line` shows; none for the recent documents.
    pub(crate) fn kind_at(&self, line: usize) -> Option<usize> {
        (line + self.first).checked_sub(1)
    }
}

/// The documents the library at `place` holds at the head of its column, by their places in
/// [`crate::sample_data::DOCUMENTS`], the most recent first, and their count: the welcome's
/// recent documents; none elsewhere. No allocation.
pub(crate) fn library_recent(
    inputs: &crate::ui::Inputs,
    place: LibraryPlace,
) -> ([usize; DOCUMENT_COUNT], usize) {
    crate::documents::held(match place {
        LibraryPlace::Start => inputs.documents.recent(),
        LibraryPlace::Band => &[],
    })
}

/// Whether `view`, over `recent` documents ([`library_recent`]), shows them in the place of the
/// templates of a kind: their family in front, and documents in it.
fn recent_in_front(view: &LibraryView, recent: usize) -> bool {
    view.recent && recent > 0
}

/// Takes `event` for the column of the library at `place`, laid at `rect`: a kind chosen shows
/// its templates, none chosen; the recent documents chosen show theirs. Whether it changed what
/// the library shows.
pub(crate) fn library_column_event(
    inputs: &mut crate::ui::Inputs,
    (place, rect): (LibraryPlace, Rect),
    event: t3dd_controls::widgets::Event<'_>,
    language: Language,
) -> bool {
    let recent = library_recent(inputs, place).1;
    let look = inputs.look;
    let column = LibraryColumn::new(language, recent, look.text);
    let view = inputs.library_at_mut(place);
    let before = *view;
    let (answers, _) = column.lines();
    let chosen = column.line_of(view);
    if let Intent::Chosen(line) = view.kinds.event(event, &look, rect, (answers, chosen)) {
        match column.kind_at(line) {
            Some(kind) => {
                view.recent = false;
                view.kind = kind;
                view.template = None;
                view.tiles.chosen = None;
            }
            None => view.recent = true,
        }
    }
    *view != before
}

/// The count of the tiles the library at `place` shows: its recent documents in front, theirs;
/// else the templates of its kind chosen whose name holds `searched`.
pub(crate) fn library_tile_count(
    inputs: &crate::ui::Inputs,
    place: LibraryPlace,
    (searched, language): (&str, Language),
) -> usize {
    let recent = library_recent(inputs, place).1;
    let view = inputs.library_at(place);
    if recent_in_front(view, recent) {
        recent
    } else {
        library_templates(view.kind, searched, language).1
    }
}

/// Takes `event` for the tiles of the library at `place`, laid at `rect`, `side` large: a click
/// chooses a template, or picks a recent document when they are in front (never both), which a
/// second click or Enter opens again. Whether it changed what is shown: a document opened changes
/// the one in front, which the caller tells the session.
pub(crate) fn library_tiles_event(
    inputs: &mut crate::ui::Inputs,
    (place, (rect, side)): (LibraryPlace, (Rect, i64)),
    (event, text): (
        t3dd_controls::widgets::Event<'_>,
        &t3dd_controls::text::Text,
    ),
    found: (&str, Language),
) -> crate::documents::DocumentAsk {
    use crate::documents::DocumentAsk;
    let look = inputs.look;
    let count = library_tile_count(inputs, place, found);
    let (recent, shown) = library_recent(inputs, place);
    let view = inputs.library_at_mut(place);
    let before = *view;
    let lay = (TileLay::Grid(side), count);
    if recent_in_front(view, shown) {
        let recent = &recent[..shown];
        view.tiles.chosen = view
            .picked
            .and_then(|document| recent.iter().position(|one| *one == document));
        let intent = view
            .tiles
            .event(event, (text, &look), (rect, view.offset), lay);
        view.picked = view.tiles.chosen.and_then(|rank| recent.get(rank).copied());
        if view.picked.is_some() {
            view.template = None;
        }
        if let TileIntent::Open(rank) = intent
            && let Some(document) = recent.get(rank)
        {
            return DocumentAsk::Open(*document);
        }
    } else {
        view.tiles.chosen = library_tile(view, found.0, found.1);
        let _ = view
            .tiles
            .event(event, (text, &look), (rect, view.offset), lay);
        view.template = library_template(view, view.tiles.chosen, found);
        if view.template.is_some() {
            view.picked = None;
        }
    }
    if *view == before {
        DocumentAsk::None
    } else {
        DocumentAsk::Changed
    }
}

/// The templates of the kind of place `kind` of the library whose name holds `searched`, as
/// tiles in the glyph and the tint of their kind, in `language`, and their count: no list is built
/// for them.
pub(crate) fn library_templates(
    kind: usize,
    searched: &str,
    language: Language,
) -> ([TileSpec<'static>; NEW_TILES_MOST], usize) {
    let templates = library_found(kind, searched, language);
    let kind = &NEW_KINDS[kind.min(LIBRARY_KIND_COUNT - 1)];
    let (icon, tint) = (kind.icon, kind.tint.pixel());
    let mut found = templates.map(|(_, name)| name);
    let mut count = 0;
    let specs = std::array::from_fn(|_| {
        let title = found.next().inspect(|_| count += 1).unwrap_or("");
        TileSpec {
            kind: (icon, tint),
            title,
            sentence: "",
        }
    });
    (specs, count)
}

/// The templates of the kind `kind` whose name holds `searched`, in the order of their tiles: each
/// its rank among the templates of its kind, and its name in `language`.
fn library_found(
    kind: usize,
    searched: &str,
    language: Language,
) -> impl Iterator<Item = (usize, &'static str)> + '_ {
    NEW_KINDS[kind.min(LIBRARY_KIND_COUNT - 1)]
        .templates
        .iter()
        .map(move |label| label.text(language))
        .enumerate()
        .filter(move |(_, name)| holds(name, searched))
}

/// The tile of the template `view` has chosen among those `searched` shows, if it shows it: what
/// its tiles mark, and what a click on them starts from.
pub(crate) fn library_tile(
    view: &LibraryView,
    searched: &str,
    language: Language,
) -> Option<usize> {
    let template = view.template?;
    library_found(view.kind, searched, language).position(|(rank, _)| rank == template)
}

/// The template of the tile `tile` among those `searched` shows of the kind `view` looks at: the
/// one a click on the tiles chose.
pub(crate) fn library_template(
    view: &LibraryView,
    tile: Option<usize>,
    (searched, language): (&str, Language),
) -> Option<usize> {
    library_found(view.kind, searched, language)
        .nth(tile?)
        .map(|(rank, _)| rank)
}

/// What the search of `panel` holds, as `editor` keeps it: nothing for a panel without one.
pub(crate) fn searched(editor: &crate::session::Editor, panel: PanelId) -> &str {
    crate::ui::search_of(panel)
        .and_then(|place| editor.kept().filters.get(usize::from(place)))
        .map_or("", String::as_str)
}

/// What the search of the library at `place` holds: the band's, its search; the welcome's has none.
pub(crate) fn library_searched(session: &Session, place: LibraryPlace) -> &str {
    match place {
        LibraryPlace::Band => searched(&session.editor, PanelId::Library),
        LibraryPlace::Start => "",
    }
}

/// Paints the library at `rect` (§7.4): in its head, its title, the bar of its collection (its
/// search of the templates alone), the button that closes; under it, the library itself
/// ([`library_browser`]).
pub(crate) fn library(paint: &mut Paint<'_>, rect: Rect, session: &Session) {
    let (head, body, (x, right)) =
        band_card(paint, rect, (PanelId::Library, Label::PanelLibrary), None);
    let inset = paint.p(theme::chart().inset);
    let bar = Rect::new(x, head.y, (right - x).max(0), head.h);
    draw_bar(paint, bar, BAR_LIBRARY, false);
    let (area, _) = body.split_bottom(inset);
    let place = LibraryPlace::Band;
    library_browser(paint, area, (place, library_searched(session, place)));
}

/// Paints the library shown at `place` in `area`, its templates those whose name holds `searched`:
/// three columns as in the files, the kinds of document (at the welcome, its recent documents
/// first), the templates of the kind chosen as tiles, and the template chosen (its picture, its
/// name, its kind, the button that creates it, inert while the engine creates no document) or
/// what to do to see one. The recent documents in front, their tiles under their head, which
/// folds them; the one picked shows its card, whose button opens it again, and with none picked
/// the column of what is chosen says to pick one, never showing a template. The templates are
/// those of a new document, of example.
pub(crate) fn library_browser(
    paint: &mut Paint<'_>,
    area: Rect,
    (place, searched): (LibraryPlace, &str),
) {
    let inset = paint.p(theme::chart().inset);
    let (share, least, most) = theme::chart().library_kinds;
    let kinds_width = ((area.w as f64 * share) as i64).clamp(paint.p(least), paint.p(most));
    let look = paint.inputs.look;
    let language = paint.language;
    let kinds = library_kinds(language);
    let kind = paint
        .inputs
        .library_at(place)
        .kind
        .min(LIBRARY_KIND_COUNT - 1);
    let (recent, recent_count) = library_recent(paint.inputs, place);
    let on_recent = recent_in_front(paint.inputs.library_at(place), recent_count);
    let column = Rect::new(area.x, area.y, kinds_width, area.h);
    paint.note(column, Hit::LibraryKinds(place));
    let lines = LibraryColumn::new(language, recent_count, look.text);
    let (answers, marks) = lines.lines();
    let view = paint.inputs.library_at(place);
    view.kinds.draw_tinted(
        paint.canvas,
        (paint.text, &look),
        column,
        (answers, lines.line_of(view)),
        marks,
    );
    // The column of what is chosen, at the end, a rule at its start; in a band too narrow for it
    // and two tiles, it gives way to the tiles.
    let side = paint.p(theme::chart().library_tile);
    let chosen_width = paint.p(theme::chart().library_chosen);
    let shows_chosen = area.right() - chosen_width - column.right()
        >= crate::numbers::TWICE * side + crate::numbers::QUADRUPLE * inset;
    let chosen_column = Rect::new(
        area.right() - if shows_chosen { chosen_width } else { 0 },
        area.y,
        if shows_chosen { chosen_width } else { 0 },
        area.h,
    );
    if shows_chosen {
        let look = paint.inputs.look;
        t3dd_controls::widgets::Rule::down(
            paint.canvas,
            &look,
            (chosen_column.x, chosen_column.y),
            chosen_column.h,
        );
    }
    let (specs, count) = library_templates(kind, searched, language);
    // No tiles drawn (folded, or none found): nothing to scroll, its end is its top; tiles drawn
    // note theirs.
    note_end(paint, library_scroll(place), 0);
    let tiles = Rect::new(
        column.right() + inset,
        area.y + inset,
        chosen_column.x - column.right() - crate::numbers::TWICE * inset,
        area.h - inset,
    );
    if on_recent {
        // Their head on the line of their family in the column, their tiles under it.
        let head = Rect::new(
            column.right(),
            area.y + look.nav.1,
            chosen_column.x - column.right(),
            look.control,
        );
        let open = !paint.inputs.library_at(place).recent_folded;
        paint.section(head, Hit::RecentFold, (Label::HomeRecent, ""), open, None);
        let tiles = Rect::new(
            tiles.x,
            head.bottom(),
            tiles.w,
            area.bottom() - head.bottom(),
        );
        if open {
            paint.note(tiles, Hit::LibraryTiles(place));
            let recent = &recent[..recent_count];
            let (specs, shown) = crate::documents::recent_tiles(recent);
            let view = paint.inputs.library_at_mut(place);
            view.tiles.chosen = view
                .picked
                .and_then(|document| recent.iter().position(|one| *one == document));
            library_tiles(paint, place, (tiles, side), &specs[..shown]);
        }
    } else if count == 0 {
        empty(paint, tiles, Icon::Search, Label::LibraryNoMatch);
    } else {
        paint.note(tiles, Hit::LibraryTiles(place));
        let view = paint.inputs.library_at_mut(place);
        view.tiles.chosen = library_tile(view, searched, language);
        library_tiles(paint, place, (tiles, side), &specs[..count]);
    }
    if !shows_chosen {
        return;
    }
    let inner = chosen_column.inset(inset);
    // The recent documents in front: the card of the one picked among them, never a template's.
    if on_recent {
        let picked = paint
            .inputs
            .library_at(place)
            .picked
            .filter(|document| recent[..recent_count].contains(document));
        match picked {
            Some(document) => recent_card(paint, inner, document),
            None => empty(paint, inner, Icon::History, Label::RecentPick),
        }
        return;
    }
    let chosen = library_tile(paint.inputs.library_at(place), searched, language)
        .and_then(|index| specs[..count].get(index));
    let Some(chosen) = chosen else {
        empty(paint, inner, Icon::Library, Label::LibraryPick);
        return;
    };
    // Its card: its picture, its name, its kind; the button that creates it, greyed.
    let kind_name = kinds.get(kind).map_or("", |(_, name)| name);
    let words = paint.word(Label::NewDocumentCreate);
    let button = t3dd_controls::widgets::TileCard::draw(
        paint.canvas,
        (paint.text, &look),
        inner,
        (chosen, kind_name, ""),
        (words, ButtonKind::Primary, &greyed()),
    );
    if let Some(button) = button {
        paint.note_inert(button);
    }
}

/// Paints in `rect` the card of the recent document of place `document` in
/// [`crate::sample_data::DOCUMENTS`]: its picture, its name, its kind in its folder, what a double
/// click on its tile does, and the button that opens it again.
fn recent_card(paint: &mut Paint<'_>, rect: Rect, document: usize) {
    let Some(spec) = crate::documents::document_tile(document) else {
        return;
    };
    let look = paint.inputs.look;
    let note = paint.word(Label::RecentReopen);
    let words = paint.word(Label::FileToolOpen);
    let state = ButtonState::hovering(paint.ui.look(Hit::RecentOpen) != crate::ui::Look::Resting);
    let button = t3dd_controls::widgets::TileCard::draw(
        paint.canvas,
        (paint.text, &look),
        rect,
        (&spec, paint.inputs.documents.hint(document), note),
        (words, ButtonKind::Primary, &state),
    );
    if let Some(button) = button {
        paint.note(button, Hit::RecentOpen);
    }
}

/// The things to place, by category, as the panel of categories reads them, in a language, and
/// why what places one waits for now, if it does ([`crate::session::Editor::edits_refused`]).
pub(crate) struct Palette {
    language: Language,
    refused: Option<Label>,
}

impl Palette {
    /// The things to place in `language`, as `editor` stands.
    pub(crate) fn new(language: Language, editor: &crate::session::Editor) -> Self {
        Self {
            language,
            refused: editor.edits_refused(),
        }
    }

    /// Why the thing at `category`, `index` cannot be placed now, if it is the one the engine
    /// places and it waits, by the rule its key and its row of a menu play by
    /// ([`Action::waits_for`]).
    pub(crate) fn waits(&self, category: usize, index: usize) -> Option<Label> {
        placed(category, index)?.waits_for(self.refused)
    }
}

impl Catalog for Palette {
    fn categories(&self) -> usize {
        PALETTE.len()
    }

    fn title(&self, category: usize) -> &str {
        PALETTE
            .get(category)
            .map_or("", |(title, _)| title.text(self.language))
    }

    fn count(&self, category: usize) -> usize {
        PALETTE.get(category).map_or(0, |(_, rows)| rows.len())
    }

    fn item(&self, category: usize, index: usize) -> TileSpec<'_> {
        let entry = PALETTE.get(category).and_then(|(_, rows)| rows.get(index));
        entry.map_or(
            TileSpec {
                kind: (Icon::Cube, theme::chart().tint_group),
                title: "",
                sentence: "",
            },
            |entry| TileSpec {
                kind: (entry.icon, entry.tint.pixel()),
                title: entry.title.text(self.language),
                sentence: entry.help.text(self.language),
            },
        )
    }

    /// The thing the engine places waits, greyed, while a world is being made ([`Self::waits`]).
    fn playable(&self, category: usize, index: usize) -> bool {
        self.waits(category, index).is_none()
    }
}

/// What taking the thing at `category`, `index` of the palette plays, if the engine places it.
pub(crate) fn placed(category: usize, index: usize) -> Option<Action> {
    PALETTE
        .get(category)
        .and_then(|(_, rows)| rows.get(index))
        .filter(|entry| entry.places)
        .map(|_| Action::CreateBox)
}

/// The count of the categories of the palette.
pub(crate) const PALETTE_CATEGORIES: usize = PALETTE.len();

/// Paints the palette of what to place (§3.1 rule 5, `CategoryPanel`) at `rect`: its head, then
/// the panel of categories (its search, a section per category, a line per thing), as `editor`
/// stands: what places a thing greyed while a world is being made.
pub(crate) fn palette(paint: &mut Paint<'_>, rect: Rect, editor: &crate::session::Editor) {
    let shown = paint.inputs.shelves.fold_shown();
    let body = paint.panel(
        rect,
        (PanelId::Palette, Label::PanelPlace),
        Some(shown),
        None,
    );
    paint.note(body, Hit::Shelves);
    let look = paint.inputs.look;
    let placeholder = paint.word(Label::Search);
    let catalog = Palette::new(paint.language, editor);
    let all = paint.word(Label::PlaceCategory);
    let end = paint.inputs.shelves.draw_listed(
        paint.canvas,
        (paint.text, &look),
        body,
        (&catalog, all),
        placeholder,
    );
    note_end(paint, PanelId::Palette.rank(), end);
}

/// The icon and the tint of an entity of `kind`: a shape in the tint of 3D, a light in the
/// warning's, as the web editor's.
fn kind_icon(kind: EntityKind) -> (Icon, Pixel) {
    match kind {
        EntityKind::Plane => (Icon::Square, theme::chart().tint_scene),
        EntityKind::Cube => (Icon::Cube, theme::chart().tint_scene),
        EntityKind::Sun => (Icon::Sun, theme::chart().tint_light),
        EntityKind::Ambient => (Icon::AmbientLight, theme::chart().tint_light),
        EntityKind::Camera => (Icon::Camera, theme::chart().tint_camera),
    }
}

/// Fixed (structure): the rows of the tree read at most: a column taller shows this many.
pub(crate) const TREE_ROWS: usize = 256;

/// What the tree keeps between two paintings: the entities read (those in view) and their names,
/// the entity they start at, the count of the rows of the tree, and a room for a name.
pub(crate) struct TreeRows {
    rows: Vec<(EntityHandle, Seen)>,
    names: Vec<String>,
    /// The rank of the first entity read among the entities the tree shows.
    first: usize,
    /// The rows of the tree: its root, then every entity it shows.
    count: usize,
    name: String,
    /// The words searched when the world was last walked for them, and what that walk read:
    /// walked again only when the words, the world, a name or the rows in view changed.
    searched: String,
    walked: Option<TreeWalk>,
}

/// What a walk of the world for the words of a search read: which world it was (a world made
/// again holds others, even as many under the same counts), its entities, its edits and the names
/// given then, and the rows of the tree in view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TreeWalk {
    birth: u64,
    entities: u64,
    changes: u64,
    renames: u64,
    view: (usize, usize),
}

/// The room of a name, in bytes: the longest a rename gives, and the room of a number after it.
const NAME_BYTES: usize = swarm::NAME_BYTES + NUMBER_BYTES;

/// Fixed (structure): the room of a number after a name, in bytes: a space and the ten digits of
/// the largest.
const NUMBER_BYTES: usize = 11;

impl TreeRows {
    /// The rooms of the rows, made once. Off the images: it allocates.
    pub(crate) fn new() -> Self {
        Self {
            rows: Vec::with_capacity(TREE_ROWS),
            names: (0..TREE_ROWS)
                .map(|_| String::with_capacity(NAME_BYTES))
                .collect(),
            first: 0,
            count: 1,
            name: String::with_capacity(NAME_BYTES),
            searched: String::with_capacity(NAME_BYTES),
            walked: None,
        }
    }

    /// The count of the rows of the tree: its root and its entities.
    pub(crate) fn count(&self) -> usize {
        self.count
    }

    /// The entity of the row `index` of the tree, if it is one that was read.
    pub(crate) fn entity(&self, index: usize) -> Option<EntityHandle> {
        let at = index.checked_sub(1)?.checked_sub(self.first)?;
        self.rows.get(at).map(|(entity, _)| *entity)
    }

    /// Whether the view draws `entity`, if its row was read.
    pub(crate) fn shown(&self, entity: EntityHandle) -> Option<bool> {
        self.rows
            .iter()
            .find(|(read, _)| *read == entity)
            .map(|(_, seen)| seen.shown)
    }

    /// The rows of the tree read: their indices in the tree, and their entities.
    pub(crate) fn read(&self) -> impl Iterator<Item = (usize, EntityHandle)> + '_ {
        (self.first + 1..).zip(self.rows.iter().map(|(entity, _)| *entity))
    }
}

/// The rows of the tree of the scene as the tree reads them: its root « Scène », a branch open,
/// then a row per entity read, with the icon of its kind, its name and its eye; the entity
/// chosen chosen.
pub(crate) struct SceneBranches<'a> {
    pub(crate) rows: &'a TreeRows,
    /// The name of the root.
    pub(crate) root: &'a str,
    pub(crate) chosen: Option<EntityHandle>,
    /// Whether the root is open ([`scene_open`]).
    pub(crate) open: bool,
}

/// Whether the root of the tree of the scene shows its entities: open, or searched (a search
/// opens the branch above what it finds).
pub(crate) fn scene_open(editor: &crate::session::Editor) -> bool {
    editor.kept().scene_open || !searched(editor, PanelId::SceneTree).is_empty()
}

impl t3dd_controls::widgets::Branches for SceneBranches<'_> {
    fn count(&self) -> usize {
        if self.open { self.rows.count } else { 1 }
    }

    fn row(&self, index: usize) -> TreeSpec<'_> {
        let blank = TreeSpec {
            depth: 1,
            branch: None,
            icon: None,
            name: "",
            suffix: "",
            chosen: false,
            shown: None,
            greyed: false,
        };
        if index == 0 {
            return TreeSpec {
                depth: 0,
                branch: Some(self.open),
                icon: Some((Icon::Scene, Some(theme::chart().text))),
                name: self.root,
                ..blank
            };
        }
        let at = (index - 1).checked_sub(self.rows.first);
        let (Some((entity, seen)), Some(name)) = (
            at.and_then(|at| self.rows.rows.get(at)),
            at.and_then(|at| self.rows.names.get(at)),
        ) else {
            return blank;
        };
        let (icon, tint) = kind_icon(seen.kind);
        TreeSpec {
            icon: Some((icon, Some(tint))),
            name,
            chosen: Some(*entity) == self.chosen,
            shown: Some(seen.shown),
            ..blank
        }
    }

    /// Every entity lies under the root.
    fn parent(&self, index: usize) -> Option<usize> {
        (index > 0).then_some(0)
    }
}

/// Reads into `rows` the entities of the tree at `list` that its rows in view show, as `tree`
/// lays them: only those, and only the words of the search when it has some (the count of the
/// rows of the tree is then known once they are walked: read again if it changed what is in
/// view). One walk of the world, and none while the words, the world, its names and the rows in
/// view stay as they were; no allocation.
fn read_tree(
    session: &mut Session,
    rows: &mut TreeRows,
    (look, tree): (&Look, &ScrolledTree),
    list: Rect,
) -> Result<(), String> {
    if !scene_open(&session.editor) {
        // Folded: its root alone, no entity read.
        rows.count = 1;
        rows.first = 0;
        rows.rows.clear();
        rows.walked = None;
        return Ok(());
    }
    let filter = searched(&session.editor, PanelId::SceneTree);
    let walk = |swarm: &swarm::Swarm, count: usize| {
        let seen = tree.in_view(look, list, count);
        TreeWalk {
            birth: swarm.birth(),
            entities: swarm.entities(),
            changes: swarm.changes(),
            renames: swarm.renames(),
            view: (seen.start, seen.end),
        }
    };
    if filter.is_empty() {
        rows.walked = None;
        rows.count = usize::try_from(session.swarm.entities())
            .unwrap_or(usize::MAX)
            .saturating_add(1);
    } else if rows.searched == filter && rows.walked == Some(walk(&session.swarm, rows.count)) {
        return Ok(());
    }
    loop {
        let seen = tree.in_view(look, list, rows.count);
        let first = seen.start.saturating_sub(1);
        let wanted = seen.end.saturating_sub(seen.start.max(1)).min(TREE_ROWS);
        rows.first = first;
        rows.rows.clear();
        rows.rows
            .resize(wanted, (EntityHandle::DANGLING, empty_seen()));
        let count = if filter.is_empty() {
            let filled = session.swarm.rows(first, &mut rows.rows)?;
            rows.rows.truncate(filled);
            rows.count
        } else {
            // Only the entities whose name holds the words of the search.
            let (mut matched, mut filled) = (0_usize, 0_usize);
            let name = &mut rows.name;
            let out = &mut rows.rows;
            let given = session.names.all();
            session.swarm.visit(|entity, look| {
                write_name(name, look.naming, given);
                if holds(name, filter) {
                    if matched >= first && filled < out.len() {
                        out[filled] = (entity, look);
                        filled += 1;
                    }
                    matched += 1;
                }
            })?;
            rows.rows.truncate(filled);
            matched.saturating_add(1)
        };
        if count == rows.count {
            break;
        }
        rows.count = count;
    }
    for ((_, seen), name) in rows.rows.iter().zip(rows.names.iter_mut()) {
        write_name(name, seen.naming, session.names.all());
    }
    if !filter.is_empty() {
        rows.searched.clear();
        rows.searched.push_str(filter);
        rows.walked = Some(walk(&session.swarm, rows.count));
    }
    Ok(())
}

/// Writes the name `naming` into `out`, `given` the names given by a rename.
pub(crate) fn write_name(out: &mut String, naming: swarm::Naming, given: &[String]) {
    out.clear();
    out.push_str(naming.stem(given));
    if naming.number > 0 {
        let _ = write!(out, "{}{}", swarm::NUMBER_SPACE, naming.number);
    }
}

/// Paints the tree of the scene (§4.7) at `rect`: its bar (filter, search, order), the root
/// « Scène », a row per entity with the icon of its kind, its name, and its eye at the end; the
/// row chosen in the soft accent.
pub(crate) fn tree(
    paint: &mut Paint<'_>,
    rect: Rect,
    session: &mut Session,
    rows: &mut TreeRows,
) -> Result<(), String> {
    let shown = scene_folds(&session.editor, session.swarm.entities() > 0);
    let body = paint.panel(
        rect,
        (PanelId::SceneTree, Label::PanelOutline),
        Some(shown),
        Some(Icon::FolderPlus),
    );
    let body = inline_bar(paint, body, BAR_SCENE, Icon::Filter);
    let list = tree_list(paint, body);
    paint.note(list, Hit::Tree);
    // The place a command asked (the wheel of the terminal, a search that starts again from the
    // top): the tree goes there.
    let first = session.editor.kept().tree_first;
    let inputs = &mut *paint.inputs;
    if first != inputs.tree_first {
        let pitch = inputs.look.control;
        inputs.tree.scroll_to(
            i64::try_from(first)
                .unwrap_or(i64::MAX)
                .saturating_mul(pitch),
        );
        inputs.tree_first = first;
    }
    read_tree(session, rows, (&inputs.look, &inputs.tree), list)?;
    let branches = SceneBranches {
        rows,
        root: Label::SceneRoot.text(paint.language),
        chosen: session.editor.kept().chosen,
        open: scene_open(&session.editor),
    };
    // The row whose name is typed over shows the field of the rename, if it is in view.
    let inputs = &mut *paint.inputs;
    let renamed = inputs
        .renaming
        .and_then(|entity| rows.read().find(|(_, read)| *read == entity))
        .map(|(index, _)| (index, inputs.rename.field()));
    // While a world is being made, the eyes show and hide nothing: greyed, their bubble says why,
    // where each is drawn.
    let refused = session.editor.edits_refused();
    inputs.tree.grey_eyes(refused.is_some());
    let setup = (paint.text, &inputs.look);
    match refused {
        Some(why) => {
            let ui = &mut *paint.ui;
            let mut tell = |eye: Rect| {
                ui.note(eye, Hit::Refused(why));
            };
            let source: (_, &dyn t3dd_controls::widgets::Branches) = (list, &branches);
            inputs
                .tree
                .draw_telling_eyes(paint.canvas, setup, source, renamed, &mut tell)
        }
        None => inputs
            .tree
            .draw(paint.canvas, setup, list, &branches, renamed),
    };
    Ok(())
}

/// Where the rows of the tree of the scene lie in the body `body` of its panel, under its bar: the
/// room of the panel around them (`p-2`).
fn tree_list(paint: &Paint<'_>, body: Rect) -> Rect {
    let inset = paint.p(theme::chart().inset);
    body.inset_x(inset)
        .split_top(inset)
        .1
        .split_bottom(paint.p(theme::chart().radius_large))
        .0
}

/// A row of no entity, to fill the room of the rows.
fn empty_seen() -> Seen {
    Seen {
        at: t3dd_math::Vec3::ZERO,
        tint: swarm::Tint::default(),
        kind: EntityKind::Cube,
        half: t3dd_math::Vec3::ZERO,
        naming: swarm::Naming::default(),
        shown: true,
        moves: false,
    }
}

/// Fixed (structure): the texts of the entity chosen the properties keep: its name and its colour.
const ENTITY_TEXTS: usize = 2;

/// Fixed (structure): the decimals of a velocity in its field.
const VELOCITY_DECIMALS: usize = 3;

/// Fixed (structure): the orders of the files: by name, then by date.
const FILE_ORDERS: usize = 2;

/// Fixed (structure): the widths of the columns of the files the style gives: the modified, the
/// size, the name.
pub(crate) const FILE_WIDTHS: usize = 3;

/// Fixed (structure): the column of the type of a file gives way third when the panel narrows.
const DROPS_TYPE: u8 = 3;

/// Fixed (structure): the column of the modified gives way second.
const DROPS_MODIFIED: u8 = 2;

/// The texts of the properties, written in their rooms when they change.
pub(crate) struct PropertyTexts {
    /// The counts of the entities and of the lights of the scene; the name and the colour of the
    /// entity chosen.
    values: [String; ENTITY_TEXTS],
    /// How far the properties are scrolled down.
    pub(crate) scroll: Scroll,
}

/// Fixed (structure): the room of a value, in bytes.
const VALUE_BYTES: usize = 32;

impl PropertyTexts {
    pub(crate) fn new() -> Self {
        Self {
            values: std::array::from_fn(|_| String::with_capacity(VALUE_BYTES)),
            scroll: Scroll {
                offset: 0,
                end_seen: true,
            },
        }
    }
}

/// A section of the properties with no entity chosen: its title, its switch if it has one (on or
/// off at the opening), the place of the form of example of its lines if it has one, the sentence
/// that says what it does.
type SceneSection = (Label, Option<bool>, Option<u8>, Option<Label>);

/// The parts of the scene on at the opening: a bit per section of [`SCENE_SECTIONS`] whose switch
/// is on.
pub(crate) const PARTS_ON: u32 = {
    let mut on = 0;
    let mut section = 0;
    while section < SCENE_SECTIONS.len() {
        if let Some(true) = SCENE_SECTIONS[section].1 {
            on |= 1 << section;
        }
        section += 1;
    }
    on
};

/// The title of the part of the scene at `part`, the section of [`SCENE_SECTIONS`] at that place,
/// if it is one with a switch.
pub(crate) fn part_title(part: u32) -> Option<Label> {
    let section = SCENE_SECTIONS.get(usize::try_from(part).ok()?)?;
    section.1.map(|_| section.0)
}

/// Fixed (structure): the sections of the properties with no entity chosen, in the order of the web
/// editor's, each with its switch if it has one, and the form of example of its lines if it has
/// one: the scene, its background, the five parts of the sky, the HLOD, the world, then the image
/// (its grading, its vignette, its sharpening, its bloom, its depth of field), with the sentence
/// that says what the section does, when it has one.
const SCENE_SECTIONS: [SceneSection; 14] = [
    (Label::SectionScene, None, None, None),
    (Label::SectionBackground, None, None, None),
    (
        Label::SectionAtmosphere,
        Some(true),
        Some(FORM_ATMOSPHERE),
        None,
    ),
    (Label::SectionSun, Some(false), Some(FORM_SUN), None),
    (
        Label::SectionSkyLight,
        Some(true),
        Some(FORM_SKY_LIGHT),
        None,
    ),
    (Label::SectionFog, Some(false), Some(FORM_FOG), None),
    (Label::SectionClouds, Some(false), Some(FORM_CLOUDS), None),
    (Label::SectionHlod, None, Some(FORM_HLOD), None),
    (Label::SectionWorld, None, Some(FORM_WORLD), None),
    (Label::PostGrading, None, Some(FORM_GRADING), None),
    (
        Label::PostVignette,
        None,
        Some(FORM_VIGNETTE),
        Some(Label::PostVignetteAbout),
    ),
    (
        Label::PostSharpen,
        None,
        Some(FORM_SHARPEN),
        Some(Label::PostSharpenAbout),
    ),
    (
        Label::PostBloom,
        None,
        Some(FORM_BLOOM),
        Some(Label::PostBloomAbout),
    ),
    (
        Label::PostDepthOfField,
        None,
        Some(FORM_FOCUS),
        Some(Label::PostDepthOfFieldAbout),
    ),
];

/// Fixed (structure): the place of the first section of the properties of an entity among the
/// sections of the properties, after those of the scene.
const ENTITY_FIRST: u8 = 16;

/// Fixed (structure): the sections of the properties of an entity, in order, as the web editor's:
/// the transform first, its name heading it; no line of its kind nor of its visibility (the eye of
/// the scene tree says it).
const ENTITY_SECTIONS: [Label; 3] = [
    Label::SectionTransform,
    Label::SectionLook,
    Label::SectionMotion,
];

/// The name of the scene.
pub(crate) const SCENE_NAME: &str = "Main";

/// The file the scene of example shows before it is saved under a name: a file of the engine's
/// format of the scenes.
pub(crate) const SCENE_FILE: &str = "Scenes/Main.scene.toml";

/// Paints the properties (§3.3, §4.4) at `rect`: of the entity chosen, else of the scene.
pub(crate) fn properties(
    paint: &mut Paint<'_>,
    rect: Rect,
    session: &mut Session,
    folds: &Folds,
    texts: &mut PropertyTexts,
) {
    let shown = section_folds(folds, PanelId::Properties, &session.editor);
    let body = paint.panel(
        rect,
        (PanelId::Properties, Label::PanelProperties),
        Some(shown),
        None,
    );
    let (body, []) = search_band(paint, PanelId::Properties, body);
    let area = lines_area(paint, body);
    texts.scroll.end_seen = false;
    let mut lines = Lines::new(
        paint,
        (PanelId::Properties, area),
        texts.scroll.offset,
        searched(&session.editor, PanelId::Properties),
    );
    // The calibrator in front, a view chosen: the details of its test scene.
    let calibrator = &session.editor.kept().calibrator;
    if paint.inputs.documents.calibrator_shown()
        && let Some(view) = calibrator.chosen().and_then(|id| calibrator.view(id))
    {
        let open = folds.open(PanelId::Properties, TEST_SCENE_SECTION);
        test_scene_details(paint, &mut lines, view.subject, open);
        lines.finish(&mut texts.scroll, &mut paint.inputs.scroll_ends);
        return;
    }
    let chosen = session
        .editor
        .kept()
        .chosen
        .and_then(|entity| session.swarm.read(entity));
    let Some(values) = chosen else {
        let counts = [session.swarm.entities(), session.swarm.lights()];
        for (text, count) in texts.values.iter_mut().zip(counts) {
            text.clear();
            let _ = write!(text, "{count}");
        }
        for (section, (title, switch, form, about)) in (0..).zip(SCENE_SECTIONS) {
            let open = folds.open(PanelId::Properties, section);
            // A part of the scene is on or off as its command left it; its switch plays it.
            let switch = switch.map(|_| {
                let on = session.editor.kept().parts & (1 << section) != 0;
                (on, Hit::Act(Action::Part(u32::from(section), !on)))
            });
            if !lines.head(paint, (section, title, ""), open, switch) {
                return;
            }
            let switch = switch.map(|(on, _)| on);
            if !open {
                continue;
            }
            // Open while off, a part says what to turn on; what it does, when it says so.
            let ended = match (switch, about) {
                (Some(false), _) => lines.note(paint, Label::SectionOffHelp),
                (_, Some(about)) => lines.note(paint, about),
                _ => true,
            };
            if !ended {
                return;
            }
            // A part switched off shows no line: the sentence says how to see them.
            if switch == Some(false) {
                continue;
            }
            if let Some(form) = form {
                if !lines.form(paint, form) || !lines.groups(paint, sky_groups(form)) {
                    return;
                }
                // The curve of display of the grading follows its form.
                if title == Label::PostGrading {
                    lines.choice(paint, Label::PostToneMapping, LIST_TONE_MAPPING);
                }
                continue;
            }
            match section {
                0 => {
                    let scene = &session.editor.scene;
                    lines.text(paint, Label::FieldName, &scene.name, false);
                    lines.text(paint, Label::FieldFile, &scene.file_words, true);
                    lines.text(paint, Label::FieldEntities, &texts.values[0], false);
                    lines.text(paint, Label::FieldLights, &texts.values[1], false);
                }
                1 => {
                    let chosen = paint
                        .inputs
                        .list_chosen
                        .get(usize::from(LIST_BACKGROUND))
                        .copied()
                        .unwrap_or(0);
                    let background = BACKGROUNDS
                        .get(chosen)
                        .map_or("", |label| paint.word(*label));
                    lines.list(paint, Label::FieldBackground, LIST_BACKGROUND, background);
                    lines.asset(paint, Label::FieldSky, ASSET_SKY);
                    lines.colour(paint, theme::chart().viewport, (VIEWPORT_COLOUR, None));
                }
                _ => {}
            }
        }
        lines.finish(&mut texts.scroll, &mut paint.inputs.scroll_ends);
        return;
    };
    let [name, hex] = &mut texts.values;
    write_name(name, values.naming, session.names.all());
    // While a world is being made, what edits the entity is greyed, an edit under way undone:
    // its command would refuse it.
    let refused = session.editor.edits_refused();
    if let Some(field) = paint.inputs.colours.get_mut(usize::from(ENTITY_COLOUR)) {
        field.disabled = refused.is_some();
    }
    let at = values.position.at;
    let step = values.velocity.per_step;
    let half = values.extent.half;
    let three = |v: t3dd_math::Vec3, by: f32| [v.x, v.y, v.z].map(|value| f64::from(value * by));
    let tint = values.tint;
    hex.clear();
    let _ = write!(hex, "#{:02X}{:02X}{:02X}", tint.red, tint.green, tint.blue);
    let kind = EntityKind::of(values.kind);
    let entity = session.editor.kept().chosen;
    for (section, title) in (0..).zip(ENTITY_SECTIONS) {
        let open = folds.open(PanelId::Properties, section + ENTITY_FIRST);
        if !lines.head(paint, (section + ENTITY_FIRST, title, ""), open, None) {
            return;
        }
        if !open {
            continue;
        }
        match section {
            0 => {
                if let Some(row) = lines.next(paint, Label::FieldName) {
                    paint.entity_name(row, name, refused);
                }
                // Only the position of an entity with a shape is moved by the engine.
                let live = kind.has_shape();
                hold_axes_of(paint, entity, live && refused.is_none());
                let decimals = theme::POSITION_DECIMALS;
                let position = (Label::FieldPosition, VECTOR_POSITION);
                lines.transform(paint, position, three(at, 1.0), (decimals, live, refused));
                let rotation = (Label::FieldRotation, VECTOR_ROTATION);
                lines.transform(
                    paint,
                    rotation,
                    [0.0; crate::numbers::AXES],
                    (0, false, None),
                );
                let scale = (Label::FieldScale, VECTOR_SCALE);
                lines.transform(
                    paint,
                    scale,
                    three(half, crate::numbers::TWICE_F32),
                    (decimals, false, None),
                );
            }
            1 => {
                if kind.has_shape() {
                    lines.colour(paint, tint.pixel(), (ENTITY_COLOUR, refused));
                } else {
                    lines.text(paint, Label::FieldColour, hex, true);
                }
            }
            _ => {
                let velocity = (Label::FieldVelocity, VECTOR_VELOCITY);
                lines.vector(paint, velocity, three(step, 1.0), VELOCITY_DECIMALS);
            }
        }
    }
    lines.finish(&mut texts.scroll, &mut paint.inputs.scroll_ends);
}

/// Fixed (structure): the places of the vectors of the entity chosen in
/// [`crate::ui::Inputs::vectors`].
pub(crate) const VECTOR_POSITION: u8 = 0;
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const VECTOR_ROTATION: u8 = 1;
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const VECTOR_SCALE: u8 = 2;
/// Fixed (structure): its place or its count, in the group above.
const VECTOR_VELOCITY: usize = 3;

/// Fixed (format): the transform that leaves an entity as it is: where its parent is, not
/// turned, at its size.
const STILL_PLACE: [f64; 3] = [0.0; 3];
/// Fixed (format): the scale that leaves an entity at its size.
const STILL_SCALE: [f64; 3] = [1.0; 3];

/// Fixed (structure): the section of the details of a test scene among those of the properties:
/// past the sections of the scene, so that its fold is its own.
const TEST_SCENE_SECTION: u8 = SCENE_SECTIONS.len() as u8;

/// The details of the test scene `subject` of the view chosen in the calibrator
/// (`011-affichage-a-l-ecran-et-latence`, A1.3, time 0): its name, its family, what it waits for,
/// its two sentences and what it measures, then a line per domain of settings it judges and one
/// for its own settings, each opening the window of settings on its page. Nothing allocated: the
/// words are the catalogue's and the labels'.
fn test_scene_details(
    paint: &mut Paint<'_>,
    lines: &mut Lines<'_>,
    subject: crate::calibrator::Subject,
    open: bool,
) {
    if !lines.head(
        paint,
        (TEST_SCENE_SECTION, Label::SectionTestScene, ""),
        open,
        None,
    ) || !open
    {
        return;
    }
    let language = paint.language;
    let scene = match subject {
        crate::calibrator::Subject::Scene(place) => crate::sample_data::SCENES
            .get(place)
            .map(|scene| (scene, crate::sample_data::scene_words(place, language))),
        crate::calibrator::Subject::TestImage(_) => None,
    };
    lines.text(paint, Label::FieldName, subject.name(), false);
    if let Some((scene, [shows, right, measures])) = scene {
        let family = crate::calibrator::family_label(scene.family).text(language);
        lines.text(paint, Label::ColumnFamily, family, false);
        lines.text(paint, Label::ColumnWaitsFor, scene.waits_for, false);
        for (name, words) in [
            (Label::FieldShows, shows),
            (Label::FieldRight, right),
            (Label::FieldMeasures, measures),
        ] {
            lines.text(paint, name, "", false);
            if !lines.sentence(paint, words) {
                return;
            }
        }
    }
    let own = std::iter::once(crate::calibrator::OWN_DOMAIN);
    for domain in subject.concerns().iter().copied().chain(own) {
        let Some(row) = lines.next(paint, Label::FieldConcerns) else {
            continue;
        };
        let page = crate::config::domain_page(domain);
        paint.note(row, Hit::Act(Action::SettingsPage(page)));
        let look = paint.inputs.look;
        t3dd_controls::widgets::draw_value(
            paint.canvas,
            (paint.text, &look),
            row,
            (Style::Label, domain),
        );
    }
}

/// The vector of place `place` of [`crate::ui::Inputs::vectors`]: a line of the transform puts
/// back the transform that leaves the entity as it is and unfolds into a line per axis, each with
/// its padlock; the scale alone keeps its proportions on demand. The velocity is a row of three.
pub(crate) fn vector_field(place: usize) -> t3dd_controls::widgets::VectorField {
    use t3dd_controls::widgets::VectorField;
    let line = |still: [f64; crate::numbers::AXES], link: bool| {
        VectorField::new(still, link)
            .with_defaults(still)
            .with_holds()
    };
    if place == usize::from(VECTOR_SCALE) {
        line(STILL_SCALE, true)
    } else if place < VECTOR_VELOCITY {
        line(STILL_PLACE, false)
    } else {
        VectorField::new(STILL_PLACE, false)
    }
}

/// The number of each value of a vector of the properties, written with `decimals`: the step of
/// a position (`editor.chart.position_step`).
pub(crate) fn position_spec(decimals: usize) -> t3dd_controls::widgets::NumberSpec {
    t3dd_controls::widgets::NumberSpec::new(theme::chart().position_step, decimals)
}

/// The first line of the vector noted at `block` (as [`Lines::transform`] notes it): its row
/// is the block less the reach of its column of actions past it, a control high.
pub(crate) fn vector_line(
    look: &t3dd_controls::widgets::Look,
    block: Rect,
) -> t3dd_controls::widgets::PropertyLine {
    let reach = t3dd_controls::widgets::PropertyLine::bleed(look);
    let row = Rect::new(block.x, block.y, block.w - reach, look.control);
    t3dd_controls::widgets::PropertyLine::at(look, row)
}

/// Gives the position the axes held of `entity`, and says whether the engine moves it (`live`).
fn hold_axes_of(paint: &mut Paint<'_>, entity: Option<EntityHandle>, live: bool) {
    let inputs = &mut *paint.inputs;
    inputs.position_live = live;
    let held = entity
        .and_then(|entity| {
            inputs
                .held_axes
                .iter()
                .find(|(known, _)| *known == entity)
                .map(|(_, held)| *held)
        })
        .unwrap_or_default();
    if let Some(position) = inputs.vectors.get_mut(usize::from(VECTOR_POSITION)) {
        for (axis, held) in held.into_iter().enumerate() {
            position.set_held(axis, held);
        }
    }
}

/// The lines of the properties, laid one under the other; with words searched, a line whose
/// name does not hold them is not drawn, unless the title of its section does (§3.4).
pub(crate) struct Lines<'f> {
    /// The panel whose sections fold.
    panel: PanelId,
    area: Rect,
    pub(crate) y: i64,
    pub(crate) control: i64,
    inset: i64,
    gap: i64,
    filter: &'f str,
    title_holds: bool,
    /// Whether a head of a section was laid already (a rule goes above the next).
    headed: bool,
    /// The title of the section laid last.
    section: Label,
    /// Whether a line of the section laid last wears a glyph of its own (a file, a list of the
    /// modes of play): every chooser of it then keeps the columns of its glyph
    /// ([`t3dd_controls::widgets::ChooserColumns`]). The section decides, each for itself.
    columns: bool,
    /// Whether a line shown did not fit above the bottom of the area: the end of the lines was
    /// not in view, and the panel still scrolls down.
    cut: bool,
}

/// Fixed (structure): the sections a line of which wears a glyph of its own (a field of a file, a
/// list of the modes of play): each list of them keeps the column of the glyph, so that all start
/// at the same place; in any other, a list fills its control.
const GLYPH_SECTIONS: [Label; 4] = [
    Label::SectionBackground,
    Label::SetupProject,
    Label::SetupStartSequence,
    Label::SetupThisScene,
];

/// The room of the lines of a panel in its body `body`: all of it but the round of its bottom
/// corners.
pub(crate) fn lines_area(paint: &Paint<'_>, body: Rect) -> Rect {
    Rect::new(
        body.x,
        body.y,
        body.w,
        body.h - paint.p(theme::chart().radius_large),
    )
}

impl<'f> Lines<'f> {
    /// The lines of `panel` laid in `area` from its top, scrolled down by `offset`; with words
    /// in `filter`, only those whose name, or whose section's title, holds them. Each head sets
    /// the title and the columns of its section. The end of the panel is not known until the lines
    /// are laid whole ([`Self::finish`]): a panel whose lines stop at one that does not fit keeps
    /// none.
    pub(crate) fn new(
        paint: &mut Paint<'_>,
        (panel, area): (PanelId, Rect),
        offset: i64,
        filter: &'f str,
    ) -> Self {
        paint.inputs.scroll_ends[panel.rank()] = f32::INFINITY;
        Self {
            panel,
            area,
            y: area.y + paint.p(theme::chart().lines_top) - offset,
            control: paint.p(theme::chart().control),
            inset: paint.p(theme::chart().inset),
            gap: paint.p(theme::chart().gap),
            filter,
            title_holds: true,
            headed: false,
            section: Label::SectionScene,
            columns: false,
            cut: false,
        }
    }
}

impl Lines<'_> {
    /// Whether a line `height` pixels high fits where the next line starts, above the bottom of
    /// the area; one that does not is remembered: the end of the lines is not in view.
    fn fits(&mut self, height: i64) -> bool {
        let fits = self.y + height <= self.area.bottom();
        self.cut |= !fits;
        fits
    }

    /// The lines laid, ended: `scroll` says whether their end was in view, and `ends`, for its
    /// panel, the most lines of the wheel it scrolls down to (its last line at the foot of its
    /// area, when it was laid whole; else no end known). Every panel that scrolls ends this way.
    /// The end is where the last line stands at the foot of the area, above the offset when the
    /// lines laid end higher than that foot (a section folded): the window then shows the panel at
    /// its end ([`crate::session::scroll_shown`]).
    pub(crate) fn finish(
        &self,
        scroll: &mut Scroll,
        ends: &mut [f32; crate::session::SCROLL_PLACES],
    ) {
        scroll.end_seen = !self.cut;
        ends[self.panel.rank()] = if self.cut {
            f32::INFINITY
        } else {
            crate::session::pixels_to_lines(
                scroll.offset + self.y - self.area.bottom(),
                self.control,
            )
        };
    }

    /// The width of a line of property: the room of a section.
    fn row_width(&self) -> i64 {
        self.area.inset_x(self.inset).w
    }

    /// The room of a line of property at `y`, `height` pixels high: across the section, inside
    /// its insets.
    pub(crate) fn row_at(&self, y: i64, height: i64) -> Rect {
        Rect {
            y,
            h: height,
            ..self.area.inset_x(self.inset)
        }
    }

    /// The head of a section, `aside` its short value at its end, its switch on or off and what
    /// it plays if it has one, a rule above it but for the first; whether there was room.
    pub(crate) fn head(
        &mut self,
        paint: &mut Paint<'_>,
        (section, title, aside): (u8, Label, &str),
        open: bool,
        switch: Option<(bool, Hit)>,
    ) -> bool {
        if !self.fits(self.control) {
            return false;
        }
        self.title_holds = holds(paint.word(title), self.filter);
        self.section = title;
        self.columns = GLYPH_SECTIONS.contains(&title);
        let first = !self.headed;
        self.headed = true;
        // A head scrolled above the top of the panel is passed, not drawn.
        if self.y >= self.area.y {
            if !first {
                paint.rule(self.area.x, self.y, self.area.w);
            }
            let fold = Fold {
                panel: self.panel,
                section,
            };
            paint.section(
                Rect::new(self.area.x, self.y, self.area.w, self.control),
                Hit::Fold(fold),
                (title, aside),
                open,
                switch,
            );
        }
        self.y += self.control;
        true
    }

    /// The next line of property named `name`: the room of its control, if it fits.
    fn next(&mut self, paint: &mut Paint<'_>, name: Label) -> Option<Rect> {
        self.next_high(paint, name, self.control)
    }

    /// The next line of property named `name`, `height` pixels high (a control that is higher
    /// than a field): the room of its control, if it fits.
    fn next_high(&mut self, paint: &mut Paint<'_>, name: Label, height: i64) -> Option<Rect> {
        // A line the search leaves out is not shown: it cuts nothing.
        if !(self.title_holds || holds(paint.word(name), self.filter)) || !self.fits(height) {
            return None;
        }
        let line = self.row_at(self.y, height);
        self.y += height + self.gap;
        // A line scrolled above the top of the panel is passed, not drawn.
        if line.y < self.area.y {
            return None;
        }
        Some(paint.property(line, name))
    }

    /// The room of a block `height` pixels high, as wide as the lines, if it fits whole; passed
    /// when scrolled above the top of the panel.
    pub(crate) fn block(&mut self, height: i64) -> Option<Rect> {
        if !self.fits(height) {
            return None;
        }
        let block = self.row_at(self.y, height);
        self.y += height;
        (block.y >= self.area.y).then_some(block)
    }

    /// The room of a piece `height` pixels high laid next, and the part of it in view: a tall one
    /// passes under the edges of the panel instead of coming and going whole. What follows is laid
    /// under it.
    pub(crate) fn part(&mut self, height: i64) -> Option<(Rect, Rect)> {
        self.fits(height);
        let whole = self.row_at(self.y, height);
        self.y += height;
        let top = whole.y.max(self.area.y);
        let seen = Rect {
            y: top,
            h: whole.bottom().min(self.area.bottom()) - top,
            ..whole
        };
        (seen.h > 0).then_some((whole, seen))
    }

    /// The form of place `place`, a line per field: the part of it within the panel is drawn,
    /// what is scrolled above its top passed. Whether it ended within the panel.
    fn form(&mut self, paint: &mut Paint<'_>, place: u8) -> bool {
        let (fields, count) = form_fields(place, paint.language);
        let fields = &fields[..count];
        let top = self.y;
        let height = form_height(paint, place, fields);
        let ended = self.fits(height);
        let bottom = top + height;
        self.y = bottom;
        let shown = (top.max(self.area.y), bottom.min(self.area.bottom()));
        if shown.1 > shown.0 {
            let block = self.row_at(shown.0, shown.1 - shown.0);
            form(paint, (block, shown.0 - top), place, fields);
        }
        ended
    }

    /// The folded groups `groups` of the section laid last, after its lines, each its title and
    /// what it holds: each a head standing in its body, lined up with its lines, a rule between
    /// two. The editor has none of their lines yet: each is greyed, cannot open, and its tooltip
    /// says so, then what it holds (`unbuilt`). With words searched, a group is kept when its title
    /// or its section's holds them. Whether they ended within the panel.
    fn groups(&mut self, paint: &mut Paint<'_>, groups: &[(Label, Label)]) -> bool {
        let mut first = true;
        for &(title, help) in groups {
            if !(self.title_holds || holds(paint.word(title), self.filter)) {
                continue;
            }
            if !self.fits(self.control) {
                return false;
            }
            if !first {
                self.rule_within(paint);
            }
            // A head scrolled above the top of the panel is passed, not drawn.
            if self.y >= self.area.y {
                let row = Rect::new(self.area.x, self.y, self.area.w, self.control);
                paint.section_unbuilt(row, title, help);
            }
            first = false;
            self.y += self.control;
        }
        true
    }

    /// The head of the group `title` standing in the body of the section laid last, lined up with
    /// its lines, folding as section `section`, a rule across the lines above it when `ruled`;
    /// whether there was room. The section around it still names its lines.
    fn group_head(
        &mut self,
        paint: &mut Paint<'_>,
        (section, title): (u8, Label),
        open: bool,
        ruled: bool,
    ) -> bool {
        if !self.fits(self.control) {
            return false;
        }
        if ruled {
            self.rule_within(paint);
        }
        // A head scrolled above the top of the panel is passed, not drawn.
        if self.y >= self.area.y {
            let fold = Fold {
                panel: self.panel,
                section,
            };
            paint.section(
                Rect::new(self.area.x, self.y, self.area.w, self.control),
                Hit::Fold(fold),
                (title, ""),
                open,
                None,
            );
        }
        self.y += self.control;
        true
    }

    /// A rule across the lines of the section laid last, where the next line starts: between two
    /// groups standing in its body.
    fn rule_within(&self, paint: &mut Paint<'_>) {
        if self.y >= self.area.y && self.y < self.area.bottom() {
            paint.rule(self.area.x + self.inset, self.y, self.row_width());
        }
    }

    /// The rule under the last group standing in the body of the section laid last, when lines of
    /// that section follow it, and the gap of a line before them.
    fn close_groups(&mut self, paint: &mut Paint<'_>) {
        self.rule_within(paint);
        self.y += self.gap;
    }

    /// A line whose value is a file of the project: its field, its three buttons; inert while
    /// the field of place `place` of [`crate::ui::Inputs::assets`]: its list of the files of
    /// example opens in a surface of its own; its three buttons wait for the browser.
    fn asset(&mut self, paint: &mut Paint<'_>, name: Label, place: u8) {
        let Some(row) = self.next(paint, name) else {
            return;
        };
        paint.note(row, Hit::Asset(place));
        let chosen = paint
            .inputs
            .asset_chosen
            .get(usize::from(place))
            .copied()
            .flatten();
        let spec = asset_spec(place, paint.language, chosen);
        // A section too narrow for three tools beside the name of a file folds them into « ⋯ ».
        let folded = self.row_width() < paint.inputs.look.field_narrow.0;
        let language = paint.language;
        let tools = [
            Label::FileToolTake,
            Label::FileToolShow,
            Label::FileToolOpen,
        ]
        .map(|label| label.text(language));
        if let Some(field) = paint.inputs.assets.get_mut(usize::from(place)) {
            // The line at the foot of its list that asks the system's box of files, in the
            // language of the window.
            field.set_browse(Some(Label::BrowseFile.text(language)));
            field.set_tools(folded, tools);
            field.draw(paint.canvas, paint.text, &paint.inputs.look, row, &spec);
        }
        self.grey_unbuilt(paint, row, name);
    }

    /// Greys the line of control `row` named `name` when the editor cannot apply it yet
    /// (`unbuilt`): its control and its end under the grey, the whole line noted over what it
    /// drew, so that nothing of it plays and its tooltip says why, then what the setting does.
    fn grey_unbuilt(&self, paint: &mut Paint<'_>, row: Rect, name: Label) {
        let Some(help) = unbuilt_line(self.panel, self.section, name) else {
            return;
        };
        let look = paint.inputs.look;
        let whole = self.row_at(row.y, row.h);
        let line = t3dd_controls::widgets::PropertyLine::at(&look, whole);
        line.grey(paint.canvas, &look, look.panel);
        let whole = line.whole();
        paint.note_unbuilt(whole, help);
    }

    /// A line whose value is the list of place `place` of [`crate::ui::Inputs::lists`].
    fn list(&mut self, paint: &mut Paint<'_>, name: Label, place: u8, value: &str) {
        if let Some(row) = self.next(paint, name) {
            self.chooser(paint, row, place, value);
            self.grey_unbuilt(paint, row, name);
        }
    }

    /// The list of place `place` showing `value` in the control `row` of its line: the whole
    /// control, or, in a section where a line wears a glyph of its own, the columns of a chooser,
    /// so that every list of the section starts where its fields of a file do; a list has no
    /// tools, so it ends where every other control ends. A list of the modes of play wears the
    /// glyph of the mode held; any other, quiet, the glyph of a choice in a list, which it gives
    /// way of in a section too narrow for its choice to be read beside it.
    fn chooser(&self, paint: &mut Paint<'_>, row: Rect, place: u8, value: &str) {
        let look = paint.inputs.look;
        let modes = matches!(place, LIST_GAME_VIEW | LIST_SCENE_VIEW);
        let yields = !modes && self.row_width() < look.field_narrow.1;
        if !self.columns || yields {
            paint.list(row, place, value);
            return;
        }
        let columns = t3dd_controls::widgets::ChooserColumns::of(&look, row).without_tools();
        let chosen = paint.inputs.list_chosen.get(usize::from(place)).copied();
        let (glyph, ink) = match mode_glyph(place, chosen.unwrap_or(0)) {
            Some(glyph) => (glyph, look.text),
            None => (Icon::ListChoice, look.muted),
        };
        columns.draw_glyph(paint.canvas, (paint.text, &look), glyph, ink);
        let control = columns.control;
        paint.list(control, place, value);
    }

    /// A line named `name` whose value is a button saying `words` that the engine cannot play
    /// yet: greyed, its bubble saying so.
    fn waiting_button(&mut self, paint: &mut Paint<'_>, name: Label, words: Label) {
        let Some(row) = self.next(paint, name) else {
            return;
        };
        let words = paint.word(words);
        let look = paint.inputs.look;
        let width = Button::width(paint.text, &look, words).min(row.w);
        let button = Rect::new(row.x, row.y, width, row.h);
        paint.note_inert(button);
        let state = greyed();
        Button::draw(
            paint.canvas,
            paint.text,
            &look,
            button,
            (words, ButtonKind::Neutral),
            &state,
        );
        // Listed as not developed yet, the line says so, then what the button does.
        self.grey_unbuilt(paint, row, name);
    }

    /// A quiet note across the panel, muted, wrapped on as many lines as it needs: what a section
    /// says of itself, the gap of a line under it wherever it lies. Scrolled partly above the top
    /// of the panel, what is left of it is drawn. Whether it ended within the panel.
    pub(crate) fn note(&mut self, paint: &mut Paint<'_>, words: Label) -> bool {
        let words = paint.word(words);
        self.sentence(paint, words)
    }

    /// A text of a few lines, wrapped, under the lines: `words`. Whether the next line fits.
    pub(crate) fn sentence(&mut self, paint: &mut Paint<'_>, words: &str) -> bool {
        let height = t3dd_controls::widgets::about_height(paint.text, self.row_width(), words);
        if !self.fits(height) {
            return false;
        }
        let block = self.row_at(self.y, height);
        self.y += height + self.gap;
        if block.bottom() <= self.area.y {
            return true;
        }
        let area = self.area;
        let whole = paint.canvas.clip_to((area.x, area.y, area.w, area.h));
        let look = paint.inputs.look;
        t3dd_controls::widgets::draw_about(
            paint.canvas,
            (paint.text, &look),
            ((block.x, block.y), block.w),
            words,
        );
        paint.canvas.restore(whole);
        true
    }

    /// A line whose value is a text; dim when not in the engine yet.
    fn text(&mut self, paint: &mut Paint<'_>, name: Label, value: &str, inert: bool) {
        let Some(row) = self.next(paint, name) else {
            return;
        };
        // A value the engine cannot change yet is still read in the colour of the text.
        if inert {
            paint.note_inert(row);
        }
        // A path is cut at its start: the name of the file stays (§2.6).
        let look = paint.inputs.look;
        t3dd_controls::widgets::draw_value(
            paint.canvas,
            (paint.text, &look),
            row,
            (Style::Label, value),
        );
    }

    /// A line of a setting of example chosen in the list of place `place`: named as the setting,
    /// showing the choice `samples` hold.
    fn setting(&mut self, paint: &mut Paint<'_>, place: u8, samples: &crate::sample_data::Samples) {
        let Some(name) = list_setting(place)
            .and_then(|(rank, _)| crate::sample_data::ROWS.get(rank))
            .map(|row| row.title)
        else {
            return;
        };
        let chosen = &paint.inputs.list_chosen;
        let (words, count, chosen) = list_choices(place, paint.language, (samples, chosen));
        let shown = words[..count].get(chosen).copied().unwrap_or("");
        if let Some(row) = self.next(paint, name) {
            self.chooser(paint, row, place, shown);
            self.grey_unbuilt(paint, row, name);
        }
    }

    /// A line named `name` whose value is the list of place `place` the list keeps itself.
    fn choice(&mut self, paint: &mut Paint<'_>, name: Label, place: u8) {
        let (words, count, chosen) = kept_choices(place, paint.language, &paint.inputs.list_chosen);
        let shown = words[..count].get(chosen).copied().unwrap_or("");
        if let Some(row) = self.next(paint, name) {
            self.chooser(paint, row, place, shown);
            self.grey_unbuilt(paint, row, name);
        }
    }

    /// A line whose value is a colour: the field of the colour `place` of the controls, named by
    /// [`COLOUR_LABELS`]; greyed, `refused` says why, if for now.
    fn colour(
        &mut self,
        paint: &mut Paint<'_>,
        colour: Pixel,
        (place, refused): (u8, Option<Label>),
    ) {
        let Some(name) = COLOUR_LABELS.get(usize::from(place)).copied() else {
            return;
        };
        let line = self.row_at(self.y, self.control);
        if let Some(row) = self.next(paint, name) {
            paint.colour(row, place, colour, refused);
            // The button that puts back the default, at the end of the line, only where there is
            // a default: played only when the colour is not it.
            if let Some(default) = COLOUR_DEFAULTS.get(usize::from(place)).copied().flatten() {
                paint.reset(line, colour != default.pixel());
            }
            self.grey_unbuilt(paint, row, name);
        }
    }

    /// A line of the transform of the entity chosen (§4.3): the vector of place `place` in
    /// [`crate::ui::Inputs::vectors`] named `name`, showing `values` with `decimals`; its name
    /// unfolds it into a line per axis under it, its buttons put back its defaults (and hold an
    /// axis, unfolded). When the engine does not move it (not `live`), or the edit is `refused`
    /// for now (why), only its name plays; the rest does nothing and its tooltip says why.
    fn transform(
        &mut self,
        paint: &mut Paint<'_>,
        (name, place): (Label, u8),
        values: [f64; crate::numbers::AXES],
        (decimals, live, refused): (usize, bool, Option<Label>),
    ) {
        let look = paint.inputs.look;
        let Some(height) = paint
            .inputs
            .vectors
            .get(usize::from(place))
            .map(|field| field.height(&look, self.control))
        else {
            return;
        };
        if !(self.title_holds || holds(paint.word(name), self.filter)) || !self.fits(height) {
            return;
        }
        let row = self.row_at(self.y, self.control);
        self.y += height + self.gap;
        // A line scrolled above the top of the panel is passed, not drawn.
        if row.y < self.area.y {
            return;
        }
        let reach = t3dd_controls::widgets::PropertyLine::bleed(&look);
        let block = Rect::new(row.x, row.y, row.w + reach, height);
        let line = vector_line(&look, block);
        paint.note(block, Hit::Vector(place));
        let control = line.control.x;
        let controls = Rect::new(control, block.y, block.right() - control, block.h);
        match (live, refused) {
            (false, _) => paint.note_inert(controls),
            (true, Some(why)) => paint.note(controls, Hit::Refused(why)),
            (true, None) => {}
        }
        let spec = position_spec(decimals);
        let words = paint.word(name);
        if let Some(field) = paint.inputs.vectors.get_mut(usize::from(place)) {
            field.set(values);
            field.draw_line(paint.canvas, (paint.text, &look), (words, &spec), &line);
        }
    }

    /// A row of three values, one per axis (§4.3): the component of a vector, its place `place`
    /// in [`crate::ui::Inputs::vectors`], showing `values` with `decimals`; the engine cannot
    /// change it yet, so it does nothing and its tooltip says why.
    fn vector(
        &mut self,
        paint: &mut Paint<'_>,
        (name, place): (Label, usize),
        values: [f64; crate::numbers::AXES],
        decimals: usize,
    ) {
        let Some(row) = self.next(paint, name) else {
            return;
        };
        paint.note_inert(row);
        let spec = position_spec(decimals);
        if let Some(field) = paint.inputs.vectors.get_mut(place) {
            field.set(values);
            field.draw(paint.canvas, paint.text, &paint.inputs.look, &spec, row);
        }
    }
}

/// The folders of the project the files show: its name, where it lies, the names of its folders,
/// and its files of scenes (their paths in it, `/` between folders), read once at the opening from
/// the disk (`009-editeur`).
pub(crate) struct Project {
    pub(crate) name: String,
    pub(crate) root: std::path::PathBuf,
    pub(crate) folders: Vec<String>,
    pub(crate) scenes: Vec<SceneEntry>,
    /// A number of its lists, another each time they change: what shows them gathers its rows
    /// again only when it moved.
    pub(crate) revision: u64,
}

/// A file of a scene of the project: its path in it (`/` between folders), and where in it lies
/// the name it shows (its file's, without the end of a scene), found once when it is listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SceneEntry {
    pub(crate) path: String,
    name: std::ops::Range<usize>,
}

impl SceneEntry {
    /// The file of a scene at `path` in the project.
    pub(crate) fn of(path: String) -> Self {
        let start = path.rfind('/').map_or(0, |slash| slash + 1);
        let end = start + crate::scene_file::scene_stem(&path[start..]).len();
        Self {
            path,
            name: start..end,
        }
    }

    /// The name it shows.
    pub(crate) fn name(&self) -> &str {
        self.path.get(self.name.clone()).unwrap_or_default()
    }
}

/// Fixed (structure): the last number given to the lists of a project ([`Project::revision`]).
static PROJECT_REVISIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A number of the lists of a project that no other has had.
fn project_revision() -> u64 {
    // Relaxed: only that two numbers differ counts, not an order with other memory.
    PROJECT_REVISIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

/// How far the walk of a project for its scenes goes: the most files of scenes it lists
/// (`editor.scene_file.most_listed`) and the most entries it visits
/// (`editor.scene_file.most_walked`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SceneWalk {
    pub(crate) most_listed: usize,
    pub(crate) most_walked: usize,
}

/// What a row of the file browser shows, by its place: a folder of the project, or a file of a
/// scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileEntry<'a> {
    Folder(&'a str),
    Scene(&'a str),
}

/// How the row `entry` of the file browser shows (none: an empty folder's): its name, its glyph
/// and tint, and its kind among `kind` (a folder's, a scene's).
fn file_look<'a>(
    entry: Option<FileEntry<'a>>,
    kind: (&'a str, &'a str),
) -> (&'a str, (Icon, Pixel), &'a str) {
    match entry {
        Some(FileEntry::Scene(name)) => (name, (Icon::Scene, theme::chart().tint_scene), kind.1),
        Some(FileEntry::Folder(name)) => (name, folder_icon(name), kind.0),
        None => ("", folder_icon(""), kind.0),
    }
}

/// The names of the folders in the folder at `path`, sorted by name; none if it cannot be read.
pub(crate) fn folders_in(path: &std::path::Path) -> Vec<String> {
    folders_listed(std::fs::read_dir(path))
}

/// The names of the folders among `entries`, sorted by name; none if the folder cannot be read.
fn folders_listed(entries: std::io::Result<std::fs::ReadDir>) -> Vec<String> {
    let mut folders: Vec<String> = entries
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    folders.sort();
    folders
}

/// The project at `path`, read off the images (at the launch, and by `editor.project.open`), its
/// scenes walked as far as `walk` goes: refused, with what the system says, when `path` is no
/// folder that can be read.
pub(crate) fn project_found(path: &std::path::Path, walk: SceneWalk) -> Result<Project, String> {
    let entries =
        std::fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut project = Project::named(path);
    project.folders = folders_listed(Ok(entries));
    project.scenes = scenes_under(path, walk)
        .into_iter()
        .map(SceneEntry::of)
        .collect();
    Ok(project)
}

impl Project {
    /// The project at `path`, its lists empty until it is read off the images ([`project_found`]).
    pub(crate) fn named(path: &std::path::Path) -> Self {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        Self {
            name,
            root: path.to_path_buf(),
            folders: Vec::new(),
            scenes: Vec::new(),
            revision: project_revision(),
        }
    }

    /// The row of place `place`: a folder, then past the folders a file of a scene, by the name it
    /// shows (a scene's file, without the end of a scene).
    pub(crate) fn entry(&self, place: usize) -> Option<FileEntry<'_>> {
        if let Some(folder) = self.folders.get(place) {
            return Some(FileEntry::Folder(folder));
        }
        let scene = self.scenes.get(place - self.folders.len())?;
        Some(FileEntry::Scene(scene.name()))
    }

    /// The file of the scene of place `place` (past the folders), as a command names it: its path
    /// in the project.
    pub(crate) fn scene_at(&self, place: usize) -> Option<&str> {
        self.scenes
            .get(place.checked_sub(self.folders.len())?)
            .map(|scene| scene.path.as_str())
    }

    /// The file of a scene at `path` written: listed at its place when it lies in the project
    /// and is not listed yet. Whether it was added.
    /// The list holds `most_listed` scenes at most (`editor.scene_file.most_listed`), as the walk
    /// does: a scene past it is not added.
    pub(crate) fn note_scene(&mut self, path: &std::path::Path, most_listed: usize) -> bool {
        if self.scenes.len() >= most_listed {
            return false;
        }
        let Ok(inside) = path.strip_prefix(&self.root) else {
            return false;
        };
        let parts: Option<Vec<&str>> = inside.iter().map(|part| part.to_str()).collect();
        let Some(parts) = parts else {
            return false;
        };
        let relative = parts.join("/");
        match self
            .scenes
            .binary_search_by(|known| known.path.as_str().cmp(&relative))
        {
            Ok(_) => false,
            Err(at) => {
                self.scenes.insert(at, SceneEntry::of(relative));
                self.revision = project_revision();
                true
            }
        }
    }
}

/// The files of scenes under the folder `root`, their paths in it (`/` between folders), sorted:
/// its folders walked in the order of their names, the same on every machine, those whose name
/// begins with a point (hidden) passed over; the walk stops at the `walk.most_listed`-th scene, or
/// once it visited `walk.most_walked` entries. Off the images.
fn scenes_under(root: &std::path::Path, walk: SceneWalk) -> Vec<String> {
    // A folder is read whole, its names sorted, before the cut at the most visited falls in it:
    // the price of a cut at the same place on every machine (`editor.scene_file.most_walked`).
    let mut found = Vec::new();
    let mut visited = 0_usize;
    // Each folder to walk by its path in the project, `/` after each of its folders; the next to
    // walk last.
    let mut folders = vec![String::new()];
    // The entries of a folder, by their names, and whether each is a folder: sorted before any is
    // counted, so that the cut at the most visited falls at the same place on every machine.
    let mut entries: Vec<(String, bool)> = Vec::new();
    'walk: while let Some(folder) = folders.pop() {
        // The most visited reached: the folders left are never read.
        if visited >= walk.most_walked {
            break;
        }
        #[cfg(test)]
        FOLDERS_READ.with(|read| read.set(read.get() + 1));
        let Ok(listed) = std::fs::read_dir(root.join(&folder)) else {
            continue;
        };
        entries.clear();
        for entry in listed.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            entries.push((name, is_folder));
        }
        // Only the first `left` names are sorted: the names of a folder are unique, so its order
        // is theirs.
        let left = walk.most_walked.saturating_sub(visited);
        if entries.len() > left {
            entries.select_nth_unstable(left);
            entries.truncate(left);
        }
        entries.sort_unstable();
        visited += entries.len();
        entries.retain(|(name, is_folder)| {
            !name.starts_with('.')
                && (*is_folder || crate::scene_file::is_scene(std::path::Path::new(name)))
        });
        for (name, _) in entries.iter().filter(|(_, is_folder)| !is_folder) {
            if found.len() == walk.most_listed {
                break 'walk;
            }
            found.push(format!("{folder}{name}"));
        }
        let start = folders.len();
        folders.extend(
            entries
                .iter()
                .filter(|(_, is_folder)| *is_folder)
                .map(|(name, _)| format!("{folder}{name}/")),
        );
        folders[start..].reverse();
    }
    found.sort();
    found
}

// For the tests: the folders the walk of the scenes read, on this thread.
#[cfg(test)]
thread_local! {
    pub(crate) static FOLDERS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The icon and the tint of a folder, by its name: the sorts of files the style tints.
pub(crate) fn folder_icon(name: &str) -> (Icon, Pixel) {
    match name {
        "Animations" => (Icon::Walk, theme::chart().tint_animation),
        "Audio" => (Icon::Audio, theme::chart().tint_audio),
        "Controls" => (Icon::Controls, theme::chart().tint_controls),
        "Data" => (Icon::Code, theme::chart().tint_data),
        "Effects" => (Icon::Effects, theme::chart().tint_effects),
        "Scenes" | "Models" => (Icon::Scene, theme::chart().tint_scene),
        // A folder of a kind of document wears the glyph and the tint of its kind.
        "GUI" => (Icon::GridView, theme::chart().tint_interface),
        "HLOD" => (Icon::Collections, theme::chart().tint_distant),
        "Images" => (Icon::Picture, theme::chart().tint_image),
        "Materials" => (Icon::Hexagon, theme::chart().tint_material),
        "Sequences" => (Icon::Play, theme::chart().tint_sequence),
        "Scripts" => (Icon::Code, theme::chart().tint_code),
        "Skyboxes" => (Icon::Cloud, theme::chart().tint_sky),
        "Avatars" => (Icon::Person, theme::chart().tint_controls),
        _ => (Icon::Folder, theme::chart().muted),
    }
}

/// Fixed (structure): the row of the collections in the column of folders of the file browser: its
/// « + » makes one.
pub(crate) const FOLDER_COLLECTIONS: usize = 1;

/// Whether a list of the file browser (its folders, its files) took an event: it changed, or
/// it asks something it plays. It removes nothing yet: Delete asked of it goes on to the editor,
/// as any key it does not move with (Command and Z).
pub(crate) fn browser_took(changed: bool, intent: t3dd_controls::widgets::TreeIntent) -> bool {
    use t3dd_controls::widgets::TreeIntent;
    changed || !matches!(intent, TreeIntent::None | TreeIntent::Remove)
}

/// The rows of the column of folders of the file browser, as the tree reads them: the library,
/// the collections (greyed while there is none, its « + » at its end, those made under it while
/// it is open), the favourites (greyed: none yet), then the project under the glyph of the folder
/// of the home, chosen (the folder shown), its folders under it while it is open.
pub(crate) struct FolderBranches<'a> {
    pub(crate) language: Language,
    pub(crate) project: &'a Project,
    /// The names of the collections made.
    pub(crate) collections: &'a [String],
    /// The branches open: the collections, the project.
    pub(crate) open: [bool; crate::session::FOLDER_BRANCHES],
}

/// Fixed (structure): the number of the branch of the collections, and of the project, among the
/// branches of the column of folders.
const BRANCH_COLLECTIONS: u32 = 0;
/// Fixed (structure): its place or its count, in the group above.
const BRANCH_PROJECT: u32 = 1;

impl FolderBranches<'_> {
    /// Whether the branch `branch` is open.
    fn opens(&self, branch: u32) -> bool {
        usize::try_from(branch)
            .ok()
            .and_then(|place| self.open.get(place))
            .copied()
            .unwrap_or(true)
    }

    /// The collections shown under their row: none while it is folded.
    fn collections_shown(&self) -> usize {
        if self.opens(BRANCH_COLLECTIONS) {
            self.collections.len()
        } else {
            0
        }
    }

    /// The row of the favourites.
    fn favourites(&self) -> usize {
        FOLDER_COLLECTIONS + 1 + self.collections_shown()
    }

    /// The row of the project.
    fn project_row(&self) -> usize {
        self.favourites() + 1
    }

    /// The number of the branch the row `index` heads, if it heads one that folds: the
    /// collections while there are some, the project.
    pub(crate) fn branch_of(&self, index: usize) -> Option<u32> {
        if index == FOLDER_COLLECTIONS && !self.collections.is_empty() {
            Some(BRANCH_COLLECTIONS)
        } else if index == self.project_row() {
            Some(BRANCH_PROJECT)
        } else {
            None
        }
    }
}

impl t3dd_controls::widgets::Branches for FolderBranches<'_> {
    fn count(&self) -> usize {
        let folders = if self.opens(BRANCH_PROJECT) {
            self.project.folders.len()
        } else {
            0
        };
        self.project_row() + 1 + folders
    }

    fn row(&self, index: usize) -> TreeSpec<'_> {
        let row = |depth, icon: Icon, tint: Pixel, name| TreeSpec {
            depth,
            branch: None,
            icon: Some((icon, Some(tint))),
            name,
            suffix: "",
            chosen: false,
            shown: None,
            greyed: false,
        };
        let words = |label: Label| label.text(self.language);
        let project = self.project_row();
        if index == 0 {
            row(0, Icon::Cloud, theme::chart().text, words(Label::MyLibrary))
        } else if index == FOLDER_COLLECTIONS {
            let holds = !self.collections.is_empty();
            TreeSpec {
                branch: holds.then_some(self.opens(BRANCH_COLLECTIONS)),
                greyed: !holds,
                ..row(
                    0,
                    Icon::Collections,
                    theme::chart().text,
                    words(Label::Collections),
                )
            }
        } else if index < self.favourites() {
            let name = &self.collections[index - FOLDER_COLLECTIONS - 1];
            row(1, Icon::Collections, theme::chart().muted, name)
        } else if index == self.favourites() {
            TreeSpec {
                greyed: true,
                ..row(0, Icon::Star, theme::chart().text, words(Label::Favourites))
            }
        } else if index == project {
            TreeSpec {
                branch: Some(self.opens(BRANCH_PROJECT)),
                chosen: true,
                ..row(0, Icon::FolderHome, theme::chart().text, &self.project.name)
            }
        } else {
            let name = &self.project.folders[index - project - 1];
            let (icon, tint) = folder_icon(name);
            row(1, icon, tint, name)
        }
    }

    fn parent(&self, index: usize) -> Option<usize> {
        if index > self.project_row() {
            Some(self.project_row())
        } else if index > FOLDER_COLLECTIONS && index < self.favourites() {
            Some(FOLDER_COLLECTIONS)
        } else {
            None
        }
    }

    fn action(&self, index: usize) -> Option<Icon> {
        (index == FOLDER_COLLECTIONS).then_some(Icon::Plus)
    }
}

/// The rows the list of the file browser shows, in its order: their places among the folders of
/// the project, then past them among its files of scenes ([`Project::entry`]). Kept between two
/// paintings; filled again without allocating once it has held as many.
#[derive(Default)]
pub(crate) struct FileRows {
    places: Vec<u32>,
    /// What they were gathered for: the number of the lists of the project, the order, and the
    /// words searched; gathered again only when one changes.
    gathered: Option<(u64, bool)>,
    filter: String,
}

impl FileRows {
    /// The folders, then the files of scenes, of `project` found by `filter`, each from Z to A if
    /// `descending`.
    pub(crate) fn gather(&mut self, project: &Project, filter: &str, descending: bool) {
        if self.gathered == Some((project.revision, descending)) && self.filter == filter {
            return;
        }
        self.gathered = Some((project.revision, descending));
        self.filter.clear();
        self.filter.push_str(filter);
        self.places.clear();
        let folders = project.folders.len();
        for (first, total) in [(0, folders), (folders, project.scenes.len())] {
            for rank in 0..total {
                let place = first + if descending { total - 1 - rank } else { rank };
                let name = match project.entry(place) {
                    Some(FileEntry::Folder(name) | FileEntry::Scene(name)) => name,
                    None => continue,
                };
                if holds(name, filter) {
                    self.places.push(t3dd_base::saturated_u32(place));
                }
            }
        }
    }

    /// The place among the folders of the project of the row `index` of the list.
    pub(crate) fn place(&self, index: usize) -> Option<u32> {
        self.places.get(index).copied()
    }

    /// How many of them the browser shows as tiles.
    pub(crate) fn tiles(&self) -> usize {
        self.places.len().min(FILE_TILES_MOST)
    }
}

/// The rows of the list of the file browser, as the tree reads them under its head of
/// columns: a folder or a scene each, its glyph and tint, its name, its kind (« Dossier »,
/// « Scène »), and a dash for its size and its date; the folder chosen chosen.
pub(crate) struct FileBranches<'a> {
    pub(crate) project: &'a Project,
    pub(crate) rows: &'a FileRows,
    /// The words of the kind of a folder, and of a scene.
    pub(crate) kind: (&'a str, &'a str),
    /// The place of the folder chosen, if one.
    pub(crate) chosen: Option<u32>,
}

/// What the list of the file browser writes for a value a folder has not (its size, its date).
const NO_VALUE: &str = "—";

impl t3dd_controls::widgets::Branches for FileBranches<'_> {
    fn count(&self) -> usize {
        self.rows.places.len()
    }

    fn row(&self, index: usize) -> TreeSpec<'_> {
        let place = self.rows.place(index);
        let (name, (icon, tint), _) = file_look(self.entry(index), self.kind);
        TreeSpec {
            depth: 0,
            branch: None,
            icon: Some((icon, Some(tint))),
            name,
            suffix: "",
            chosen: place.is_some() && place == self.chosen,
            shown: None,
            greyed: false,
        }
    }

    fn parent(&self, _: usize) -> Option<usize> {
        None
    }

    fn cell(&self, index: usize, column: usize) -> &str {
        if column == 1 {
            file_look(self.entry(index), self.kind).2
        } else {
            NO_VALUE
        }
    }
}

impl FileBranches<'_> {
    /// What the row `index` shows.
    fn entry(&self, index: usize) -> Option<FileEntry<'_>> {
        let place = usize::try_from(self.rows.place(index)?).ok()?;
        self.project.entry(place)
    }
}

/// Fixed (structure): the most tiles the file browser shows as icons.
const FILE_TILES_MOST: usize = 64;

/// Paints the folders and the scenes of `project` at `rows` as tiles in `list` (the browser shows
/// icons): each its glyph and tint, its name, its kind under it (`kind`: a folder's, a scene's);
/// in the order asked.
fn files_as_tiles(
    paint: &mut Paint<'_>,
    list: Rect,
    (project, rows): (&Project, &FileRows),
    kind: (&str, &str),
) {
    let mut specs = [TileSpec {
        kind: (Icon::Folder, theme::chart().muted),
        title: "",
        sentence: "",
    }; FILE_TILES_MOST];
    let count = rows.tiles();
    for (slot, place) in specs.iter_mut().zip(&rows.places) {
        let entry = usize::try_from(*place)
            .ok()
            .and_then(|place| project.entry(place));
        let (title, look, sentence) = file_look(entry, kind);
        *slot = TileSpec {
            kind: look,
            title,
            sentence,
        };
    }
    paint.note(list, Hit::FileTiles);
    let look = paint.inputs.look;
    let side = paint.inputs.files_tile.unwrap_or(look.tile.0);
    let wanted = paint.inputs.files_tiles_offset;
    let offset = tiles_within(paint, (list, side), (count, PanelId::Files.rank()), wanted);
    paint.inputs.files_tiles_offset = offset;
    paint.inputs.files_tiles.draw(
        paint.canvas,
        (paint.text, &look),
        (list, offset),
        (TileLay::Grid(side), &specs[..count]),
        None,
    );
}

/// Fixed (structure): the places of the bars of the collections in [`crate::ui::Inputs::bars`]: the
/// file browser's, in its line of title; the tree of the scene's, on a line of its own; the
/// library's, in its line of title.
pub(crate) const BAR_FILES: u8 = 0;
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const BAR_SCENE: u8 = 1;
/// Fixed (structure): its place or its count, in the group above.
pub(crate) const BAR_LIBRARY: u8 = 2;
/// Fixed (structure): the count of the bars of the collections.
pub(crate) const BARS: usize = 3;

/// The panel whose search the bar of place `place` holds.
pub(crate) fn bar_panel(place: u8) -> PanelId {
    match place {
        BAR_SCENE => PanelId::SceneTree,
        BAR_LIBRARY => PanelId::Library,
        _ => PanelId::Files,
    }
}

/// What the search of the bar of place `place` finds, as its bubble says it under its name: in
/// the whole project for the file browser, the entities and what holds them for the tree of
/// the scene, the templates for the library.
pub(crate) fn search_help(place: u8) -> Label {
    match place {
        BAR_SCENE => Label::SceneSearchHelp,
        BAR_LIBRARY => Label::LibrarySearchHelp,
        _ => Label::FilesSearchHelp,
    }
}

/// What the bar of a collection shows and says, read for one draw or one event: where it lies,
/// its words, its orders and the one in force, its view and the side of its tiles. On the stack:
/// nothing is built for it.
pub(crate) struct BarSetup {
    /// Where the bar lies.
    pub(crate) lay: BarLay,
    /// Its words, in the language of the window.
    pub(crate) words: BarWords<'static>,
    /// Its orders, their count, and the one in force.
    orders: [&'static str; LIST_CHOICES_MOST],
    count: usize,
    order: usize,
    /// Whether it switches between icons and list, whether it shows icons, the side of its tiles.
    display: bool,
    grid: bool,
    tile: i64,
    /// Its own tools on the bar ([`BROWSER_TOOLS`] for the file browser), and their count.
    tools: [BarTool<'static>; BROWSER_TOOLS.len()],
    tool_count: usize,
}

impl BarSetup {
    /// The bar of place `place` as `inputs` hold it, in `language`; `descending`, the order of the
    /// file browser its command keeps. The tree of the scene shows one way only: by the order
    /// of the scene, by name from A, from Z (its choice kept by its list).
    pub(crate) fn of(
        place: u8,
        inputs: &crate::ui::Inputs,
        descending: bool,
        language: Language,
    ) -> Self {
        let words = BarWords {
            search: Label::Search.text(language),
            views: (
                Label::ViewIcons.text(language),
                Label::ViewList.text(language),
            ),
            sizes: (
                Label::TilesSmaller.text(language),
                Label::TilesLarger.text(language),
            ),
        };
        let tile = inputs.files_tile.unwrap_or(inputs.look.tile.0);
        // Every tool does nothing yet: greyed in « ⋯ » as on the bar.
        let tools = BROWSER_TOOLS.map(|(icon, name, end, folds, tick)| BarTool {
            icon,
            label: name.map_or("", |name| name.text(language)),
            end,
            folds,
            tick,
            disabled: true,
        });
        // The tree of the scene: its search and its order, on a line of its own; the library: its
        // search alone, in its line of title, as the web's. Neither shows its display nor tools.
        if place == BAR_SCENE || place == BAR_LIBRARY {
            let (lay, (orders, count, order)) = if place == BAR_SCENE {
                let kept = kept_choices(LIST_SCENE_ORDER, language, &inputs.list_chosen);
                (BarLay::Inline, kept)
            } else {
                (BarLay::Header, ([""; LIST_CHOICES_MOST], 0, 0))
            };
            return Self {
                lay,
                words,
                orders,
                count,
                order,
                display: false,
                grid: false,
                tile,
                tools,
                tool_count: 0,
            };
        }
        let mut orders = [""; LIST_CHOICES_MOST];
        orders[0] = Label::SortAscending.text(language);
        orders[1] = Label::SortDescending.text(language);
        Self {
            lay: BarLay::Header,
            words,
            orders,
            count: FILE_ORDERS,
            order: usize::from(descending),
            display: true,
            grid: inputs.files_grid,
            tile,
            tools,
            tool_count: BROWSER_TOOLS.len(),
        }
    }

    /// What the bar shows of its collection.
    pub(crate) fn view(&self) -> BarView<'_> {
        BarView {
            display: self.display,
            grid: self.grid,
            tile: self.tile,
            orders: &self.orders[..self.count],
            order: self.order,
            tools: &self.tools[..self.tool_count],
        }
    }
}

/// The bar of the collection of place `place` on a line of its own under the title of a side
/// panel (§3.1, rule 2; `px-2 py-1.5`, a gap of 8): `leading` first (a tool the engine has not
/// yet), then the bar, its search taking the room left, its order at the end; a rule under it.
/// The body under it.
fn inline_bar(paint: &mut Paint<'_>, body: Rect, place: u8, leading: Icon) -> Rect {
    let (sides, ends) = theme::chart().bar_inline;
    let sizes = (
        paint.p(theme::chart().control),
        (paint.p(sides), paint.p(ends)),
        paint.p(theme::chart().gap),
        paint.edge(),
    );
    let line = InlineLine::at(body, sizes);
    paint.tool(
        line.leading,
        Hit::Inert(0),
        leading,
        ToolHost::Header,
        Tool {
            inert: true,
            ..Tool::default()
        },
    );
    draw_bar(paint, line.bar, place, false);
    paint.rule(line.rule.x, line.rule.y, line.rule.w);
    line.rest
}

/// Where the parts of the line of the bar of a collection under the title of a side panel lie.
#[derive(Debug, Clone, Copy, PartialEq)]
struct InlineLine {
    /// The tool before the bar.
    leading: Rect,
    /// The bar: its search, its order.
    bar: Rect,
    /// The rule under the line, across the panel.
    rule: Rect,
    /// The body left under the line.
    rest: Rect,
}

impl InlineLine {
    /// The line at the top of `body`, its controls `control` high, `sides` from its sides and
    /// `ends` from its top and its bottom, `gap` between the tool and the bar; the rule under them,
    /// `edge` high.
    fn at(body: Rect, (control, (sides, ends), gap, edge): (i64, (i64, i64), i64, i64)) -> Self {
        let (line, rest) = body.split_top(control + crate::numbers::TWICE * ends + edge);
        let (x, y) = (line.x + sides, line.y + ends);
        let start = x + control + gap;
        Self {
            leading: Rect::new(x, y, control, control),
            bar: Rect::new(start, y, (line.right() - sides - start).max(0), control),
            rule: Rect::new(body.x, line.bottom() - edge, body.w, edge),
            rest,
        }
    }
}

/// Paints the bar of the collection of place `place` at `rect`; `descending`, the order of the
/// file browser its command keeps. What it showed is given back.
fn draw_bar(paint: &mut Paint<'_>, rect: Rect, place: u8, descending: bool) -> BarSetup {
    paint.note(rect, Hit::Bar(place));
    let setup = BarSetup::of(place, paint.inputs, descending, paint.language);
    let look = paint.inputs.look;
    if let Some(bar) = paint.inputs.bars.get_mut(usize::from(place)) {
        bar.draw(
            paint.canvas,
            (paint.text, &look),
            (rect, setup.lay),
            (&setup.view(), &setup.words),
        );
    }
    setup
}

/// A tool of the file browser on its bar: its glyph; its name as « ⋯ » writes it once folded
/// (none for a tool that never folds); whether it stands after the search; the rank at which it
/// folds as the bar narrows (none: never); whether it is a switch, and on.
type BrowserTool = (Icon, Option<Label>, bool, Option<u8>, Option<bool>);

/// Fixed (structure): the file browser's own tools on its bar, as the web editor's: add, throw
/// away, back, forward, up and the filters before the search, the eye of the trash (the trash
/// hidden) after it. Throw away folds at 4, the steps back and forward at 3, the eye at 2 (the
/// order and the sizes at 1, the views last); add, up and the filters never leave the bar.
const BROWSER_TOOLS: [BrowserTool; 7] = [
    (Icon::Plus, None, false, None, None),
    (Icon::Trash, Some(Label::BrowserTrash), false, Some(4), None),
    (
        Icon::ArrowLeft,
        Some(Label::BrowserBack),
        false,
        Some(3),
        None,
    ),
    (
        Icon::ArrowRight,
        Some(Label::BrowserForward),
        false,
        Some(3),
        None,
    ),
    (Icon::ArrowUp, None, false, None, None),
    (Icon::Filter, None, false, None, None),
    (
        Icon::EyeOff,
        Some(Label::BrowserShowTrash),
        true,
        Some(2),
        Some(false),
    ),
];

/// Paints the files of the project (§7.4) at `rect`: the bar in its line of title, the tree of
/// the folders on the left, the list of the folder in columns on the right, its count at the
/// foot.
pub(crate) fn files(
    paint: &mut Paint<'_>,
    rect: Rect,
    (project, rows): (&Project, &mut FileRows),
    session: &Session,
    count: &mut String,
) {
    let (head, body, (x, right)) =
        band_card(paint, rect, (PanelId::Files, Label::PanelFiles), None);
    let control = paint.p(theme::chart().control);
    let inset = paint.p(theme::chart().inset);
    let inert = Tool {
        inert: true,
        ..Tool::default()
    };
    // Before the tools of the head (fold, close): the bar of the collection (the tools of the
    // browser, its search, its order, the switch between icons and list, the sizes of the tiles;
    // what does not fit folds into its menu « ⋯ », rank after rank).
    let bar = Rect::new(x, head.y, (right - x).max(0), head.h);
    let descending = session.editor.kept().descending;
    let setup = draw_bar(paint, bar, BAR_FILES, descending);
    // Its own tools, where the bar keeps their places, over it.
    let look = paint.inputs.look;
    let view = setup.view();
    for (index, tool) in view.tools.iter().enumerate() {
        let Some(at) = BrowserBar::part_rect(
            (paint.text, &look),
            (bar, setup.lay),
            &view,
            BarPart::Tool(index),
        ) else {
            continue;
        };
        paint.tool(at, Hit::Inert(0), tool.icon, ToolHost::Header, inert);
    }
    // The tree of the folders, over the foot and its rule.
    let foot = paint.p(theme::chart().control);
    let edge = paint.edge();
    let (rule, foot_rect) = browser_foot(body, (foot, edge));
    let (area, _) = body.split_top(rule.y - body.y);
    // The column of the folders yields its room to a browser narrower than it: it keeps within
    // the area, its margins at both ends, and the list takes what is left, empty at the least.
    let column_room = (area.w - crate::numbers::TWICE * inset).max(0);
    let folders = Rect::new(
        area.x + inset,
        area.y,
        paint.p(theme::chart().folder_column).min(column_room),
        area.h,
    );
    let look = paint.inputs.look;
    t3dd_controls::widgets::Rule::down(paint.canvas, &look, (folders.right(), area.y), area.h);
    let tree = Rect::new(folders.x, folders.y, (folders.w - inset).max(0), folders.h);
    paint.note(tree, Hit::Folders);
    let branches = FolderBranches {
        language: paint.language,
        project,
        collections: &paint.inputs.collections,
        open: session.editor.kept().folders_open,
    };
    let end = paint.inputs.folders.draw(
        paint.canvas,
        (paint.text, &paint.inputs.look),
        tree,
        &branches,
        None,
    );
    note_end(paint, crate::session::FOLDERS_SCROLL, end);
    // The list in columns: the head of the columns, then a row per folder, its name a row of the
    // tree under the first column.
    let list = Rect::new(
        folders.right() + inset,
        area.y,
        (area.right() - folders.right() - crate::numbers::TWICE * inset).max(0),
        area.h,
    );
    let kinds = (paint.word(Label::Folder), paint.word(Label::SceneRoot));
    let filter = searched(&session.editor, PanelId::Files);
    let total = project.folders.len() + project.scenes.len();
    rows.gather(project, filter, descending);
    if paint.inputs.files_grid {
        files_as_tiles(paint, list, (project, rows), kinds);
    } else {
        let widths: [i64; FILE_WIDTHS] = theme::chart().file_columns.map(|points| paint.p(points));
        let column = |title, width, drops| Column {
            title,
            width,
            drops,
            numeric: false,
        };
        let columns = [
            column(paint.word(Label::ColumnName), widths[2], 0),
            column(
                paint.word(Label::ColumnType),
                widths[0] + widths[1],
                DROPS_TYPE,
            ),
            column(paint.word(Label::ColumnSize), widths[1], 1),
            column(paint.word(Label::ColumnModified), widths[0], DROPS_MODIFIED),
        ];
        let mut head = ColumnHead::default();
        head.sort = Some((0, if descending { Order::Down } else { Order::Up }));
        let look = paint.inputs.look;
        // The head stands over the rows, not over the room of their bar: one lay of the columns
        // for both.
        let head_rect = Rect::new(list.x, list.y, list.w - look.scroll_room, control);
        let spans = ColumnHead::spans(&columns, head_rect);
        head.draw_spans(
            paint.canvas,
            (paint.text, &look),
            head_rect,
            (&columns, &spans),
        );
        let lines = list.split_top(control).1;
        paint.note(lines, Hit::FileList);
        let branches = FileBranches {
            project,
            rows,
            kind: kinds,
            chosen: session.editor.kept().folder,
        };
        // The list notes its own end on the place it shares with the tiles.
        let end = paint.inputs.files_list.draw_columns(
            paint.canvas,
            (paint.text, &look),
            lines,
            &branches,
            (&columns, &spans),
        );
        note_end(paint, PanelId::Files.rank(), end);
    }
    // The foot: where the browser is (the trail of its folders: the project's alone, the folder
    // shown), and how many items.
    // Its rule above it, across the panel.
    paint.rule(rule.x, rule.y, rule.w);
    let trail = crumbs_rect(paint, foot_rect);
    paint.note(trail, Hit::Crumbs);
    let look = paint.inputs.look;
    paint.inputs.crumbs.draw(
        paint.canvas,
        paint.text,
        &look,
        trail,
        &[project.name.as_str()],
    );
    count.clear();
    let template = paint.word(if total == 1 {
        Label::ItemOne
    } else {
        Label::Items
    });
    labels::fill(count, template, &[Small::of(&total).as_str()]);
    paint.write_right(
        (
            foot_rect.right() - inset * crate::numbers::TWICE,
            foot_rect.y,
            foot,
        ),
        Style::Label,
        theme::chart().muted,
        count,
    );
}

/// The rule, `edge` pixels high, and the foot, `foot` pixels high, at the end of the body `body`
/// of the file browser: the rule across the panel right above the foot, the foot at its
/// bottom.
fn browser_foot(body: Rect, (foot, edge): (i64, i64)) -> (Rect, Rect) {
    let (above, foot) = body.split_bottom(foot);
    let (_, rule) = above.split_bottom(edge);
    (rule, foot)
}

/// Where the trail of folders lies in the foot `foot` of the file browser: from its start, a
/// gutter in, over the half of the foot.
fn crumbs_rect(paint: &Paint<'_>, foot: Rect) -> Rect {
    let inset = paint.p(theme::chart().inset);
    let from = foot.x + inset * crate::numbers::TWICE;
    foot.span_x(from, foot.x + foot.w / crate::numbers::HALVES - from)
}

/// A value of a family of filters: its words, and its glyph if it has one.
type FilterValue = (&'static str, Option<Icon>);

/// The values of the two families of filters of the log: its levels, its subjects.
pub(crate) type LogValues = (
    [FilterValue; crate::command::LogLevel::ALL.len()],
    [FilterValue; crate::command::LogTopic::ALL.len()],
);

/// The values of the two families of filters of the log in `language`: its levels, each with its
/// glyph, and its subjects, in the order of their bits.
pub(crate) fn log_values(language: Language) -> LogValues {
    (
        LogLevel::ALL.map(|level| (level.label().text(language), Some(level_glyph(level)))),
        LogTopic::ALL.map(|topic| (topic.label().text(language), None)),
    )
}

/// The two families of filters of the log, `values` theirs, as `editor` keeps them.
pub(crate) fn log_facets<'a>(
    language: Language,
    values: &'a LogValues,
    editor: &crate::session::Editor,
) -> [Facet<'a>; FACETS] {
    [
        Facet {
            name: Label::LogLevels.text(language),
            values: &values.0,
            chosen: editor.kept().log_levels,
        },
        Facet {
            name: Label::LogTopics.text(language),
            values: &values.1,
            chosen: editor.kept().log_topics,
        },
    ]
}

/// The words of the bar of the log in `language`.
pub(crate) fn log_words(language: Language) -> LogWords<'static> {
    LogWords {
        search: Label::Search.text(language),
        all: Label::FilterAll.text(language),
        summary: Label::FilterSummary.text(language),
        comma: Label::ListComma.text(language),
        or: Label::ListOr.text(language),
    }
}

/// The glyph of a line of `level`.
fn level_glyph(level: LogLevel) -> Icon {
    match level {
        LogLevel::Info => Icon::Done,
        LogLevel::Warning => Icon::Warning,
        LogLevel::Error => Icon::Alert,
    }
}

/// The ink of the glyph of a line of `level`: muted, the warning's, the danger's.
fn level_ink(look: &t3dd_controls::widgets::Look, level: LogLevel) -> t3dd_controls::canvas::Pixel {
    match level {
        LogLevel::Info => look.muted,
        LogLevel::Warning => look.warning,
        LogLevel::Error => look.danger,
    }
}

/// Paints the log of the commands (§4.13) at `rect`: in its line of title, its menus of filters
/// (the levels, the subjects), its search and its button that clears it; then a line per command
/// played that they keep, the newest first, each with the glyph of its level in its tone. An
/// empty log says there is nothing to report; a log whose filters keep nothing says so, with the
/// button that shows every line again.
pub(crate) fn log(paint: &mut Paint<'_>, rect: Rect, log: &Log, editor: &crate::session::Editor) {
    let clear = (Icon::Sweep, Hit::Act(Action::ClearLog));
    let (head, body, (start, end)) =
        band_card(paint, rect, (PanelId::Log, Label::PanelLog), Some(clear));
    let look = paint.inputs.look;
    let gap = paint.p(theme::chart().gap);
    let bar = Rect::new(start, head.y, (end - start).max(0), head.h);
    paint.note(bar, Hit::LogBar);
    let values = log_values(paint.language);
    let facets = log_facets(paint.language, &values, editor);
    let words = log_words(paint.language);
    paint
        .inputs
        .log_bar
        .draw(paint.canvas, (paint.text, &look), bar, (&facets, &words));
    let row = paint.p(theme::chart().control);
    let inset = paint.p(theme::chart().inset);
    let area = lines_area(paint, body);
    let search = searched(editor, PanelId::Log);
    let filter = (editor.kept().log_levels, editor.kept().log_topics);
    // Empty, or nothing kept by its filter: nothing to scroll, its end is its top.
    paint.inputs.scroll_ends[PanelId::Log.rank()] = 0.0;
    if log.last().is_none() {
        empty(paint, area, Icon::History, Label::LogEmpty);
        return;
    }
    // The lines kept, counted again only once the log, its filter or its search changed.
    let kept = log.kept_count(filter, search);
    if kept == 0 {
        let words = paint.word(Label::LogNoMatch);
        let under = t3dd_controls::widgets::EmptyState::draw(
            paint.canvas,
            paint.text,
            &look,
            area,
            (Icon::History, words, None),
        );
        let words = paint.word(Label::LogShowAll);
        let width = Button::width(paint.text, &look, words);
        let button = Rect::new(area.centred_x(width), under, width, row);
        paint.note(button, Hit::LogShowAll);
        let state =
            ButtonState::hovering(paint.ui.look(Hit::LogShowAll) != crate::ui::Look::Resting);
        Button::draw(
            paint.canvas,
            paint.text,
            &look,
            button,
            (words, ButtonKind::Neutral),
            &state,
        );
        return;
    }
    // The newest first, as many as the panel holds.
    let shown = usize::try_from((area.h / row).max(0)).unwrap_or(0);
    let glyph = look.glyph_row;
    let newest = log.lines().rev().filter(|line| line.shown(filter, search));
    // Scrolled down to older lines by the lines kept (`editor.scroll.move`), the oldest last,
    // no further than its end (the oldest at the foot).
    let most = kept.saturating_sub(shown);
    paint.inputs.scroll_ends[PanelId::Log.rank()] = most as f32;
    let down = (editor.kept().scrolls[PanelId::Log.rank()].round() as usize).min(most);
    for (rank, line) in (0..).zip(newest.skip(down).take(shown)) {
        let y = area.y + rank * row;
        let x = area.x + inset;
        let tagged = t3dd_controls::widgets::Tagged {
            glyph: (level_glyph(line.level), level_ink(&look, line.level)),
            words: (&line.text, Style::Label, theme::chart().text),
            sizes: (glyph, gap),
        };
        paint.tagged(&tagged, (x, y, row), area.right() - inset - x);
    }
}

/// An empty panel (§3.1 rule 6): its icon of 32 points in `muted` at 40 %, its phrase under it.
fn empty(paint: &mut Paint<'_>, area: Rect, icon: Icon, phrase: Label) {
    let look = paint.inputs.look;
    let words = paint.word(phrase);
    t3dd_controls::widgets::EmptyState::draw(
        paint.canvas,
        paint.text,
        &look,
        area,
        (icon, words, None),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_controls::widgets::test_kit::canvas as sized_canvas;

    /// While a world is being made, the thing the engine places waits, greyed by the rule its key
    /// and its row of a menu play by: a double click takes it no more, and its bubble says why,
    /// hung from where its line lies as last drawn; after, it is taken again.
    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    #[test]
    fn the_thing_that_places_waits_greyed_while_a_world_is_being_made_and_says_why() {
        use crate::ui::Rect;
        use t3dd_controls::widgets::{
            Event, Key, Mods, ShelfIntent, ShelfPart, Shelves, WALKS, test_kit,
        };
        let (look, text) = (crate::test_kit::look(1.0), crate::test_kit::text(1.0));
        let rect = Rect::new(0, 0, 400, 4000);
        let Some(thing) = (0..PALETTE_CATEGORIES)
            .flat_map(|category| (0..PALETTE[category].1.len()).map(move |at| (category, at)))
            .find(|(category, index)| placed(*category, *index).is_some())
        else {
            panic!("the engine places a thing");
        };
        let mut editor = crate::session::Editor::new(crate::history::DEPTH);
        editor.making = Some(1);
        let mut shelves = Shelves::new(PALETTE_CATEGORIES, 64);
        let all = "Toutes";
        let making = Palette::new(Language::French, &editor);
        let part = ShelfPart::Thing(thing.0, thing.1);
        let Some(at) = shelves.part_rect(&look, (rect, true), &making, part) else {
            panic!("the thing is laid");
        };
        let play = |shelves: &mut Shelves, catalog: &Palette| {
            let middle = Rect::middle(at);
            let mut taken = false;
            let moved = Event::Move(middle, Mods::NONE);
            shelves.event_listed(moved, (&text, &look), rect, (catalog, all));
            for _ in 0..2 {
                for event in test_kit::click(middle) {
                    let intent = shelves.event_listed(event, (&text, &look), rect, (catalog, all));
                    taken |= intent == ShelfIntent::Take(thing.0, thing.1);
                }
            }
            taken
        };
        assert!(!play(&mut shelves, &making), "taken while a world is made");
        assert_eq!(making.waits(thing.0, thing.1), Some(Label::RefusedMaking));
        // Asked at each image while the pointer rests: the places are not walked again, and
        // nothing is made for it.
        WALKS.with(|walks| walks.set(0));
        let counted = allocation_counter::measure(|| {
            for _ in 0..3 {
                let greyed = shelves.greyed_under(&making);
                assert_eq!(greyed, Some((thing, at)), "its bubble hangs from it");
            }
        });
        let walks = WALKS.with(std::cell::Cell::get);
        assert_eq!(walks, 0, "nothing laid again while nothing changes");
        assert_eq!(counted.count_total, 0, "nothing made while nothing changes");
        // A panel short enough to scroll: scrolled a little under the pointer that stays, then
        // drawn, its bubble hangs from where the line lies now; scrolled out of view by the arrows,
        // from nowhere: a bubble then hangs only from a line come under the pointer.
        let short = Rect::new(0, 0, 400, at.bottom() + at.h);
        let draw = |shelves: &mut Shelves| {
            let mut canvas = t3dd_controls::canvas::Canvas::with_capacity(0);
            canvas.resize(400, u32::try_from(short.h).unwrap_or(u32::MAX));
            shelves.draw_listed(&mut canvas, (&text, &look), short, (&making, all), "");
        };
        let middle = Rect::middle(at);
        let short_play = |shelves: &mut Shelves, event| {
            shelves.event_listed(event, (&text, &look), short, (&making, all))
        };
        short_play(&mut shelves, Event::Move(middle, Mods::NONE));
        let nudge = 2;
        short_play(&mut shelves, Event::Wheel(middle, nudge as f32));
        let Some(scrolled) = shelves.part_rect(&look, (short, true), &making, part) else {
            panic!("the thing still in view");
        };
        assert_eq!(
            scrolled,
            Rect::new(at.x, at.y - nudge, at.w, at.h),
            "scrolled"
        );
        draw(&mut shelves);
        assert_eq!(
            shelves.greyed_under(&making),
            Some((thing, scrolled)),
            "where it lies"
        );
        while shelves
            .part_rect(&look, (short, true), &making, part)
            .is_some()
        {
            let lit = short_play(&mut shelves, Event::Key(Key::Down, Mods::NONE));
            assert_ne!(lit, ShelfIntent::None, "a line lit further down");
        }
        draw(&mut shelves);
        let come = shelves.greyed_under(&making);
        assert!(
            come.is_none_or(|(other, lies)| other != thing && lies.contains(middle)),
            "out of view: {come:?}"
        );
        editor.making = None;
        let idle = Palette::new(Language::French, &editor);
        assert_eq!(shelves.greyed_under(&idle), None);
        assert!(play(&mut shelves, &idle), "taken once the world is made");
    }

    #[test]
    fn the_head_of_the_history_clears_it_or_greyed_says_there_is_nothing_to_clear() {
        assert_eq!(
            history_clear(false),
            (Icon::Sweep, Hit::Act(Action::ClearHistory))
        );
        assert_eq!(
            history_clear(true),
            (Icon::Sweep, Hit::Refused(Label::HistoryClearNone))
        );
        assert_eq!(
            Action::ClearHistory.label().text(Language::French),
            "Effacer l’historique"
        );
    }

    #[test]
    fn the_quality_folds_in_the_web_editor_s_sections_the_preset_then_the_groups() {
        let titles: Vec<&str> = QUALITY_SECTIONS
            .iter()
            .map(|title| title.text(Language::French))
            .collect();
        assert_eq!(
            titles,
            [
                "Préréglage",
                "Résolution",
                "Groupes de qualité",
                "Diagnostic"
            ]
        );
        let names = |section: u8| -> Vec<&str> {
            quality_settings(section)
                .filter_map(list_setting)
                .map(|(_, name)| name)
                .collect()
        };
        assert_eq!(names(QUALITY_PRESET), ["quality.preset"]);
        let groups = names(QUALITY_GROUPS);
        assert_eq!(groups.len(), 8, "every group in its section: {groups:?}");
        assert_eq!(groups[0], "quality.view_distance");
        assert_eq!(groups[7], "quality.indirect_light");
        assert!(names(QUALITY_RESOLUTION).is_empty() && names(QUALITY_DIAGNOSTIC).is_empty());
        // Every list of the quality in one section, once.
        let all: usize = (0..)
            .zip(QUALITY_SECTIONS)
            .map(|(section, _)| quality_settings(section).len())
            .sum();
        assert_eq!(all, usize::from(LIST_QUALITY_END - LIST_QUALITY_FIRST));
        // The diagnostics are folded at the opening, as the web editor's; the others open.
        let mut folds = Folds::OPENING;
        assert!(!folds.open(PanelId::Quality, QUALITY_DIAGNOSTIC));
        // The button of the head folds them all, then unfolds them.
        assert!(folds.open(PanelId::Quality, 0) && folds.open(PanelId::Quality, 1));
        click_fold_all(&mut folds, PanelId::Quality);
        assert!(!folds.open(PanelId::Quality, 0) && !folds.open(PanelId::Quality, 1));
        click_fold_all(&mut folds, PanelId::Quality);
        assert!(folds.open(PanelId::Quality, 1));
    }

    /// The button of the head of `panel` that folds everything, clicked: what it asks of the
    /// commands (`FoldPlaces::fold_all`), applied to `folds` as `editor.fold.set` applies it, the
    /// one rule.
    fn click_fold_all(folds: &mut Folds, panel: PanelId) {
        let editor = crate::session::Editor::new(crate::history::DEPTH);
        let shelves = crate::ui::Inputs::new().shelves;
        let places = FoldPlaces {
            folds,
            shelves: &shelves,
            editor: &editor,
            entities: false,
        };
        if let FoldAsk::Sections {
            place,
            sections,
            open,
        } = places.fold_all(panel)
        {
            for section in (0..u32::BITS).filter(|section| sections & (1 << section) != 0) {
                assert!(folds.set(place, section, open));
            }
        }
    }

    #[test]
    fn the_resolution_and_the_diagnostics_of_the_quality_are_the_web_editor_s_with_its_defaults() {
        let french = Language::French;
        let (words, count, chosen) = kept_choices(LIST_QUALITY_MODE, french, &[0; LISTS]);
        assert_eq!(
            &words[..count],
            [
                "Selon la vue",
                "Native",
                "Qualité",
                "Équilibrée",
                "Performance",
                "Ultra performance"
            ]
        );
        assert_eq!(chosen, 0, "the engine's own mode first");
        let (words, count, _) = kept_choices(LIST_QUALITY_SCOPE, french, &[0; LISTS]);
        assert_eq!(&words[..count], ["Tout le projet", "Cette scène seulement"]);
        assert_eq!(list_named("quality.mode"), Some(LIST_QUALITY_MODE));
        assert_eq!(list_named("quality.scope"), Some(LIST_QUALITY_SCOPE));
        // The forms follow those of the character, each with its fields and its defaults.
        assert_eq!(
            usize::from(FORM_RESOLUTION),
            usize::from(FORM_CHARACTER_FIRST) + CHARACTER_GROUPS.len()
        );
        let (fields, count) = form_fields(FORM_RESOLUTION, french);
        let said: Vec<(&str, t3dd_controls::widgets::FormValue<'_>)> = fields[..count]
            .iter()
            .map(|field| (field.name, field.default))
            .collect();
        assert_eq!(
            said,
            [
                ("Échelle", t3dd_controls::widgets::FormValue::Number(100.0)),
                ("Adaptative", t3dd_controls::widgets::FormValue::On(false)),
            ]
        );
        let t3dd_controls::widgets::FormKind::Number(scale) = fields[0].kind else {
            panic!("the scale is a number");
        };
        assert_eq!((scale.min, scale.max, scale.step), (33.0, 100.0, 1.0));
        let (fields, count) = form_fields(FORM_DIAGNOSTIC, french);
        let names: Vec<&str> = fields[..count].iter().map(|field| field.name).collect();
        assert_eq!(names, ["Statistiques", "Profilage"]);
        assert_eq!(
            Label::QualityDrawnValue.text(Language::English),
            "{} × {} drawn"
        );
    }

    /// The quality says as the web editor's: its groups what following the preset means, the
    /// measure that nothing was measured only under « Auto », the mode its share of the view, and
    /// a scale on the share of a mode that mode, « Personnalisée · N % » for a scale on no share.
    #[test]
    fn the_quality_says_its_groups_its_measure_under_auto_only_and_a_scale_of_its_own() {
        let french = Language::French;
        let mut chosen = [0; LISTS];
        let mode = |chosen: &[usize; LISTS], scale| {
            let mut out = String::new();
            write_mode_words(french, chosen, scale, &mut out);
            out
        };
        assert_eq!(mode(&chosen, Some(100.0)), "Selon la vue");
        chosen[usize::from(LIST_QUALITY_MODE)] = 1;
        assert_eq!(mode(&chosen, Some(100.0)), "Native · 100 %");
        assert_eq!(mode(&chosen, Some(69.0)), "Personnalisée · 69 %");
        chosen[usize::from(LIST_QUALITY_MODE)] = 2;
        assert_eq!(mode(&chosen, Some(67.0)), "Qualité · 67 %");
        // A scale on the share of another mode is that mode, never « Custom ».
        assert_eq!(mode(&chosen, Some(50.0)), "Performance · 50 %");
        assert_eq!(mode(&chosen, Some(33.4)), "Ultra performance · 33 %");
        // The shares are the web editor's fractions in whole percent.
        let fractions = [1.0, 1.5, 1.7, 2.0, 3.0].map(|of: f64| Some((100.0 / of).round() as i64));
        assert_eq!(RESOLUTION_SHARES[1..], fractions);
        // The sentence of the groups lies between their head and their first list.
        let mut bench = FoldBench::new();
        let panel = PanelId::Quality;
        bench.paint(panel);
        let place = |bench: &FoldBench, hit: Hit| match bench.ui.rect_of(hit) {
            Some(rect) => rect,
            None => panic!("{hit:?} drawn"),
        };
        let head = place(
            &bench,
            Hit::Fold(Fold {
                panel,
                section: QUALITY_GROUPS,
            }),
        );
        let first = place(&bench, Hit::List(LIST_QUALITY_FIRST + 1));
        let words = Label::QualityGroupsHint.text(french);
        let width = head.w - 2 * theme::px(theme::chart().inset, 2.0);
        let said = t3dd_controls::widgets::about_height(&bench.text, width, words);
        assert!(
            said > bench.text.line_height(Style::Label),
            "on two lines at least"
        );
        assert!(first.y - head.bottom() >= said, "{head:?} {first:?}");
        // Under « Auto » the measure says nothing was measured; under « Fine », nothing.
        let resolution = Hit::Fold(Fold {
            panel,
            section: QUALITY_RESOLUTION,
        });
        let under_auto = place(&bench, resolution).y;
        let Some(rank) = crate::sample_data::Samples::rank("quality.preset") else {
            panic!("the preset is a setting");
        };
        // « Fine », the fourth preset.
        if let Err(error) = bench.session.samples.set(rank, "3") {
            panic!("the preset set: {error}");
        }
        bench.paint(panel);
        let under_fine = place(&bench, resolution).y;
        let none = Label::QualityMeasuredNone.text(french);
        let note = t3dd_controls::widgets::about_height(&bench.text, width, none);
        assert_eq!(under_auto - under_fine, note + bench.inputs.look.gap);
    }

    /// The project's part of the game setup lays its lines in the web editor's order — the scene
    /// the game starts on, the scene the editor opens (« Dernière ouverte », its own glyph in full
    /// ink), the player, its avatar — the player wearing the glyph of its mode, each line its
    /// explanation in its tooltip; the groups of the character stand in it between the avatar and
    /// the interface; then the sequence the game starts with, then this scene.
    #[test]
    fn the_game_setup_lays_its_project_as_the_web_editor_s_and_the_player_wears_its_mode() {
        let mut bench = FoldBench::new();
        let panel = PanelId::GameSetup;
        // Every group folded, that the whole panel is seen.
        for (group, (_, _, open, _)) in (0..).zip(CHARACTER_GROUPS.iter()) {
            if *open {
                bench.folds.toggle(Fold {
                    panel,
                    section: GAME_GROUPS_FIRST + group,
                });
            }
        }
        bench.paint(panel);
        let top = |hit: Hit| match bench.ui.rect_of(hit) {
            Some(rect) => rect.y,
            None => panic!("{hit:?} drawn"),
        };
        let head = |section| Hit::Fold(Fold { panel, section });
        let mut order = vec![
            top(Hit::Asset(ASSET_GAME_FIRST)),
            top(Hit::Asset(ASSET_EDITOR_START)),
            top(Hit::List(LIST_GAME_VIEW)),
            top(Hit::Asset(ASSET_GAME_FIRST + 1)),
        ];
        order.extend(
            (0..)
                .take(CHARACTER_GROUPS.len())
                .map(|group| top(head(GAME_GROUPS_FIRST + group))),
        );
        order.extend([
            top(Hit::Asset(ASSET_GAME_FIRST + 2)),
            top(Hit::Asset(ASSET_GAME_FIRST + 3)),
            top(head(GAME_START_SEQUENCE)),
        ]);
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
        // The project and the groups of the sequence folded, the sequence and this scene seen
        // whole: its line, then its groups, how it plays, while it plays, at its end.
        bench.folds.toggle(Fold { panel, section: 0 });
        let groups = (GAME_START_SEQUENCE + 1..).take(START_SEQUENCE_GROUPS.len());
        for section in groups.clone() {
            bench.folds.toggle(Fold { panel, section });
        }
        bench.paint(panel);
        let top = |hit: Hit| match bench.ui.rect_of(hit) {
            Some(rect) => rect.y,
            None => panic!("{hit:?} drawn"),
        };
        let mut order = vec![
            top(head(GAME_START_SEQUENCE)),
            top(Hit::Asset(ASSET_START_SEQUENCE)),
        ];
        order.extend(groups.map(|section| top(head(section))));
        order.extend([
            top(head(1)),
            top(Hit::List(LIST_SCENE_VIEW)),
            top(Hit::Asset(ASSET_SCENE_AVATAR)),
            top(Hit::Asset(ASSET_SCENE_INTERFACE)),
            top(Hit::Asset(ASSET_SCENE_CONTROLS)),
        ]);
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
        // The groups of this scene between its avatar and its interface, greyed and shut, the
        // first saying what it holds.
        let avatar = top(Hit::Asset(ASSET_SCENE_AVATAR));
        let control = bench.inputs.look.control;
        let gap = bench.inputs.look.gap;
        let middle = f64::from(BENCH.0) / 2.0;
        let first = avatar + control + gap + control / 2;
        assert!(matches!(
            bench.ui.at((middle, first as f64)),
            Some(Hit::Unbuilt(_, Some(Label::SetupWalkingHelp)))
        ));
        let Some(sequence) = bench.ui.rect_of(Hit::Asset(ASSET_START_SEQUENCE)) else {
            panic!("the sequence the game starts with drawn");
        };
        assert!(matches!(
            bench.ui.at(sequence.centre()),
            Some(Hit::Unbuilt(_, Some(Label::SetupStartSequenceHelp)))
        ));
        bench.folds.toggle(Fold { panel, section: 0 });
        bench.paint(panel);
        let spec = asset_spec(ASSET_EDITOR_START, Language::French, None);
        assert_eq!(
            (spec.name, spec.empty, spec.empty_glyph),
            (None, "Dernière ouverte", Some(Icon::FileClock))
        );
        let Some(field) = bench.ui.rect_of(Hit::Asset(ASSET_EDITOR_START)) else {
            panic!("the scene the editor opens drawn");
        };
        assert!(matches!(
            bench.ui.at(field.centre()),
            Some(Hit::Unbuilt(_, Some(Label::SetupEditorStartHelp)))
        ));
        // Each mode its glyph, the scene's first choice (the project's) none of them.
        assert_eq!(mode_glyph(LIST_GAME_VIEW, 0), Some(Icon::PersonEye));
        assert_eq!(mode_glyph(LIST_GAME_VIEW, 4), Some(Icon::AirplaneTakeoff));
        assert_eq!(mode_glyph(LIST_SCENE_VIEW, 0), None);
        assert_eq!(mode_glyph(LIST_SCENE_VIEW, 2), Some(Icon::CameraPerson));
        assert_eq!(mode_glyph(LIST_GEN_FAMILY, 0), None);
        assert_eq!(MODE_GLYPHS.len(), GAME_VIEWS.len());
    }

    #[test]
    fn a_light_wears_the_warning_s_ink_and_the_floor_the_tint_of_3d() {
        // The web editor's icons of the kinds of entities: a light `text-warning`
        // (rgb(224,163,80)), a shape `text-domain-3d` (rgb(202,159,71)), the floor being a plane.
        assert_eq!(
            theme::chart().tint_light,
            t3dd_controls::canvas::rgb(224, 163, 80)
        );
        assert_eq!(kind_icon(EntityKind::Sun).1, theme::chart().tint_light);
        assert_eq!(kind_icon(EntityKind::Ambient).1, theme::chart().tint_light);
        assert_eq!(
            kind_icon(EntityKind::Plane).1,
            t3dd_controls::canvas::rgb(202, 159, 71)
        );
        assert_eq!(kind_icon(EntityKind::Cube).1, theme::chart().tint_scene);
    }

    #[test]
    fn the_rows_of_the_basic_group_wear_the_tints_the_web_editor_s_show() {
        // Measured on the web editor's « Placer des acteurs »: the group grey, the start of the
        // player light blue, the camera pink, its arm red-orange, the capsule the accent, the
        // trigger sea green, the shapes ochre.
        use t3dd_controls::canvas::rgb;
        let (_, rows) = PALETTE[0];
        let tints: Vec<_> = rows.iter().take(8).map(|row| row.tint.pixel()).collect();
        assert_eq!(
            tints,
            [
                rgb(145, 149, 155),
                rgb(97, 147, 243),
                rgb(222, 146, 138),
                rgb(255, 113, 91),
                rgb(52, 110, 242),
                rgb(54, 185, 152),
                rgb(202, 159, 71),
                rgb(202, 159, 71),
            ]
        );
    }

    /// A project of three folders.
    fn sample_project() -> Project {
        Project {
            name: "sample-project".to_owned(),
            root: std::path::PathBuf::new(),
            folders: ["Animations", "Audio", "Controls"]
                .map(str::to_owned)
                .to_vec(),
            scenes: Vec::new(),
            revision: 0,
        }
    }

    #[test]
    fn the_tree_of_the_folders_greys_its_empty_groups_keeps_its_plus_and_hangs_the_folders_under_the_project()
     {
        use t3dd_controls::widgets::Branches;
        let project = sample_project();
        let none = FolderBranches {
            language: Language::French,
            project: &project,
            collections: &[],
            open: [true; crate::session::FOLDER_BRANCHES],
        };
        // The library, the collections, the favourites, the project, its three folders.
        assert_eq!(none.count(), 7);
        let collections = none.row(FOLDER_COLLECTIONS);
        assert!(
            collections.greyed && collections.branch.is_none(),
            "no collection: greyed, no chevron"
        );
        assert_eq!(none.action(FOLDER_COLLECTIONS), Some(Icon::Plus));
        assert_eq!(none.action(0), None);
        assert!(none.row(2).greyed, "no favourite: greyed");
        assert!(!none.row(0).greyed);
        let root = none.row(3);
        assert_eq!(root.name, "sample-project");
        assert!(root.chosen && root.branch == Some(true), "the folder shown");
        assert_eq!((none.row(4).name, none.row(4).depth), ("Animations", 1));
        assert_eq!(none.parent(6), Some(3));
        // Two collections made: the group holds them, open, under it.
        let made = ["Ma collection".to_owned(), "Autre".to_owned()];
        let some = FolderBranches {
            collections: &made,
            ..none
        };
        assert_eq!(some.count(), 9);
        let collections = some.row(FOLDER_COLLECTIONS);
        assert!(!collections.greyed && collections.branch == Some(true));
        assert_eq!((some.row(3).name, some.row(3).depth), ("Autre", 1));
        assert_eq!(some.parent(3), Some(FOLDER_COLLECTIONS));
        assert!(some.row(4).greyed, "the favourites after them");
        assert!(some.row(5).chosen);
        assert_eq!(some.parent(8), Some(5));
    }

    /// The tree of the folders, focused, takes the keys it moves with and no other: Command and
    /// Z, Delete change nothing in it, and go on to the editor (undo, remove).
    #[test]
    fn the_tree_of_the_folders_leaves_the_keys_it_does_not_move_with_to_the_editor() {
        use t3dd_controls::widgets::{Event, Key, Mods, ScrolledTree};
        let project = sample_project();
        let branches = FolderBranches {
            language: Language::French,
            project: &project,
            collections: &[],
            open: [true; crate::session::FOLDER_BRANCHES],
        };
        let look = crate::test_kit::look(2.0);
        let rect = Rect::new(0, 0, 400, 600);
        let mut tree = ScrolledTree::default();
        let mut used = |event| {
            let before = tree;
            let intent = tree.event(event, &look, rect, &branches);
            browser_took(tree != before, intent)
        };
        let command = Mods::NONE.with_command(true);
        assert!(
            !used(Event::Key(Key::Letter('z'), command)),
            "Command and Z"
        );
        assert!(!used(Event::Key(Key::Delete, Mods::NONE)), "Delete");
        assert!(used(Event::Key(Key::Down, Mods::NONE)), "Down moves in it");
    }

    #[test]
    fn the_project_in_the_tree_of_the_folders_wears_the_folder_of_the_home_and_its_branches_fold() {
        use t3dd_controls::widgets::Branches;
        let project = sample_project();
        let made = ["Ma collection".to_owned(), "Autre".to_owned()];
        let open = FolderBranches {
            language: Language::French,
            project: &project,
            collections: &made,
            open: [true; crate::session::FOLDER_BRANCHES],
        };
        // The project's row under the glyph of the folder of the home, as the web editor's.
        assert_eq!(
            open.row(5).icon,
            Some((Icon::FolderHome, Some(theme::chart().text)))
        );
        assert_eq!(open.branch_of(FOLDER_COLLECTIONS), Some(BRANCH_COLLECTIONS));
        assert_eq!(open.branch_of(5), Some(BRANCH_PROJECT));
        assert_eq!(
            (open.branch_of(0), open.branch_of(4), open.branch_of(6)),
            (None, None, None)
        );
        // The project folded: its folders gone, its chevron closed.
        let project_folded = FolderBranches {
            open: [true, false],
            ..open
        };
        assert_eq!(project_folded.count(), 6);
        assert_eq!(project_folded.row(5).branch, Some(false));
        // The collections folded: theirs gone, the favourites and the project up under them.
        let collections_folded = FolderBranches {
            open: [false, true],
            ..open
        };
        assert_eq!(collections_folded.count(), 7);
        assert_eq!(
            collections_folded.row(FOLDER_COLLECTIONS).branch,
            Some(false)
        );
        assert_eq!(collections_folded.row(2).name, "Favoris");
        assert!(collections_folded.row(3).chosen);
        assert_eq!(collections_folded.branch_of(3), Some(BRANCH_PROJECT));
        // No collection: nothing to fold on their row.
        let none = FolderBranches {
            collections: &[],
            ..open
        };
        assert_eq!(none.branch_of(FOLDER_COLLECTIONS), None);
    }

    #[test]
    fn the_command_of_a_branch_of_the_folders_opens_and_folds_it_and_refuses_one_it_has_not() {
        let (mut host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
        assert_eq!(
            session.editor.kept().folders_open,
            [true, true],
            "open at the opening"
        );
        for (branch, on) in [(1, false), (0, false), (1, true)] {
            let _ = host.play(Action::FolderBranch(branch, on), false);
            host.boundary(&mut session);
            let place = usize::try_from(branch).unwrap_or(usize::MAX);
            assert_eq!(
                session.editor.kept().folders_open[place],
                on,
                "{branch} {on}"
            );
        }
        // A branch it has not: refused, nothing changes.
        let _ = host.play(Action::FolderBranch(2, true), false);
        host.boundary(&mut session);
        assert_eq!(session.editor.kept().folders_open, [false, true]);
    }

    #[test]
    fn the_list_of_the_browser_shows_the_folders_found_in_their_order_and_writes_their_kind() {
        use t3dd_controls::widgets::Branches;
        let project = sample_project();
        let mut rows = FileRows::default();
        rows.gather(&project, "", true);
        let list = FileBranches {
            project: &project,
            rows: &rows,
            kind: ("Dossier", "Scène"),
            chosen: Some(1),
        };
        assert_eq!(list.count(), 3);
        assert_eq!(list.row(0).name, "Controls", "from Z to A");
        assert_eq!(rows.place(0), Some(2));
        assert!(list.row(1).chosen, "Audio, chosen");
        assert!(!list.row(0).chosen);
        assert_eq!((list.cell(0, 1), list.cell(0, 2)), ("Dossier", NO_VALUE));
        rows.gather(&project, "au", false);
        let found = FileBranches {
            project: &project,
            rows: &rows,
            kind: ("Dossier", "Scène"),
            chosen: None,
        };
        assert_eq!(found.count(), 1);
        assert_eq!(found.row(0).name, "Audio");
        assert_eq!(rows.place(0), Some(1));
        // Filled again, it allocates nothing.
        let counted = allocation_counter::measure(|| rows.gather(&project, "", false));
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    #[test]
    fn the_bar_of_the_tree_lies_on_a_line_of_its_own_its_filter_first_its_rule_under_it() {
        // The body of the tree of the web, under its title: 460 wide at 932, 92.
        let body = Rect::new(932, 92, 460, 300);
        let line = InlineLine::at(body, (28, (8, 6), 8, 1));
        // `px-2 py-1.5`: the filter 8 from the side and 6 from the top, the bar 8 after it to 8
        // from the other side (the search of the properties of the web starts at 976, 98 too).
        assert_eq!(line.leading, Rect::new(940, 98, 28, 28));
        assert_eq!(line.bar, Rect::new(976, 98, 1392 - 8 - 976, 28));
        // The rule under them (`border-b`, one point), across the panel; the body after it.
        assert_eq!(line.rule, Rect::new(932, 132, 460, 1));
        assert_eq!((line.rest.y, line.rest.h), (133, 300 - 41));
        // At two pixels to the point, the rule is two pixels high.
        let sharp = InlineLine::at(Rect::new(0, 0, 920, 600), (56, (16, 12), 16, 2));
        assert_eq!((sharp.rule.y, sharp.rule.h), (80, 2));
        // The bar of a panel too narrow for it takes no room past its end.
        let narrow = InlineLine::at(Rect::new(0, 0, 40, 300), (28, (8, 6), 8, 1));
        assert_eq!(narrow.bar.w, 0);
    }

    #[test]
    fn the_bar_of_the_tree_shows_one_way_its_orders_and_the_one_its_list_keeps() {
        let mut inputs = crate::ui::Inputs::new();
        let scene = BarSetup::of(BAR_SCENE, &inputs, true, Language::French);
        let view = scene.view();
        assert_eq!(scene.lay, BarLay::Inline);
        assert!(!view.display, "no switch, no sizes");
        assert_eq!(
            view.orders,
            [
                Label::SceneOrder.text(Language::French),
                Label::SortAscending.text(Language::French),
                Label::SortDescending.text(Language::French),
            ]
        );
        assert_eq!(view.order, 0, "the order of the browser is not the tree's");
        inputs.list_chosen[usize::from(LIST_SCENE_ORDER)] = 2;
        assert_eq!(
            BarSetup::of(BAR_SCENE, &inputs, false, Language::French)
                .view()
                .order,
            2
        );
        // The file browser's: in its title, shown as icons or a list, its order its command's.
        let files = BarSetup::of(BAR_FILES, &inputs, true, Language::French);
        let view = files.view();
        assert_eq!((files.lay, view.display), (BarLay::Header, true));
        assert_eq!((view.orders.len(), view.order), (2, 1));
        // Its own tools on its bar; none in the tree's.
        assert_eq!(view.tools.len(), BROWSER_TOOLS.len());
        assert!(
            BarSetup::of(BAR_SCENE, &inputs, false, Language::French)
                .view()
                .tools
                .is_empty()
        );
    }

    /// What an image of the library cost, in milliseconds: the work of its thread, and the time of
    /// the wall clock, which also holds its waits.
    #[derive(Debug)]
    struct ImageCost {
        work: f64,
        wall: f64,
    }

    /// Fixed (test): the times each image of the library is drawn, each setup made anew (text,
    /// canvas, `Ui`, inputs); only the first run is cold for the process, the least keeps the cost
    /// of the drawing on a warm process, without what a loaded machine adds to it.
    const LIBRARY_RUNS: usize = 5;

    /// Fixed (test): the most milliseconds of the wall clock an image of the library may take, its
    /// least of [`LIBRARY_RUNS`]: far above its work (a few milliseconds), so that only a drawing
    /// that waits (a disk, a lock, another process) reaches it, which the work of the thread does
    /// not see.
    const LIBRARY_WALL_MOST_MS: f64 = 100.0;

    /// The cost of each image of the library at the size of a window of 1 440 by 900 points at 2
    /// pixels a point: the first, the second, then the first of each kind chosen; each the least of
    /// [`LIBRARY_RUNS`] setups made anew, its work and its wall clock each the least of their own.
    fn library_images() -> Vec<ImageCost> {
        let scale = 2.0;
        let (_, session) = crate::test_kit::opened(0);
        let rect = Rect::new(0, 1100, 1800, 480);
        let mut least: Vec<ImageCost> = Vec::new();
        for _ in 0..LIBRARY_RUNS {
            let text = crate::test_kit::text(scale);
            let mut canvas = sized_canvas(2880, 1800);
            let mut ui = crate::ui::Ui::new();
            let mut inputs = crate::ui::Inputs::new();
            inputs.look = crate::test_kit::look(scale);
            let mut image = |inputs: &mut crate::ui::Inputs, ui: &mut crate::ui::Ui| {
                let started = std::time::Instant::now();
                let work = crate::test_kit::thread_work_ms(|| {
                    let mut paint = Paint {
                        canvas: &mut canvas,
                        text: &text,
                        scale,
                        language: Language::French,
                        ui,
                        inputs,
                    };
                    library(&mut paint, rect, &session);
                });
                let wall = started.elapsed().as_secs_f64() * crate::readout::MILLI;
                ImageCost { work, wall }
            };
            let mut costs = vec![image(&mut inputs, &mut ui), image(&mut inputs, &mut ui)];
            for kind in 1..LIBRARY_KIND_COUNT {
                inputs.library.kind = kind;
                costs.push(image(&mut inputs, &mut ui));
            }
            if least.is_empty() {
                least = costs;
            } else {
                for (kept, cost) in least.iter_mut().zip(costs) {
                    kept.work = kept.work.min(cost.work);
                    kept.wall = kept.wall.min(cost.wall);
                }
            }
        }
        least
    }

    /// A panel that carries the button that folds everything, and all it is painted with, at 2
    /// pixels a point.
    struct FoldBench {
        text: t3dd_controls::text::Text,
        canvas: t3dd_controls::canvas::Canvas,
        ui: crate::ui::Ui,
        inputs: crate::ui::Inputs,
        host: crate::session::Host,
        session: Session,
        folds: Folds,
        texts: PropertyTexts,
        quality: QualityTexts,
        /// The size of the view the quality says is drawn, if it is shown.
        drawn: Option<(i64, i64)>,
        /// The project the file browser shows, its rows, and the words of its count.
        files: (Project, FileRows, String),
        scroll: Scroll,
        rows: TreeRows,
        /// The width of the panel, in pixels (the room's, unless a test narrows it).
        width: i64,
        /// The height of the panel, in pixels (the room's, unless a test lowers it).
        height: i64,
    }

    /// The room of the panel, in pixels.
    const BENCH: (u32, u32) = (900, 1500);

    impl FoldBench {
        fn new() -> Self {
            let scale = 2.0;
            let canvas = sized_canvas(BENCH.0, BENCH.1);
            let mut inputs = crate::ui::Inputs::new();
            inputs.look = crate::test_kit::look(scale);
            let (host, session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
            Self {
                text: crate::test_kit::text(scale),
                canvas,
                ui: crate::ui::Ui::new(),
                inputs,
                host,
                session,
                folds: Folds::OPENING,
                texts: PropertyTexts::new(),
                quality: QualityTexts::default(),
                drawn: None,
                files: (
                    Project {
                        name: "sample-project".to_owned(),
                        root: std::path::PathBuf::from("/sample-project"),
                        folders: vec!["Audio".to_owned(), "Materials".to_owned()],
                        scenes: Vec::new(),
                        revision: 0,
                    },
                    FileRows::default(),
                    String::new(),
                ),
                scroll: Scroll::default(),
                rows: TreeRows::new(),
                width: i64::from(BENCH.0),
                height: i64::from(BENCH.1),
            }
        }

        /// How far `panel` is scrolled.
        fn scroll_of(&mut self, panel: PanelId) -> &mut Scroll {
            match panel {
                PanelId::Properties => &mut self.texts.scroll,
                PanelId::Quality => &mut self.quality.scroll,
                _ => &mut self.scroll,
            }
        }

        /// The panel of the generation painted: the rectangle of its form, that of its prompt, and
        /// the place of the form, in French.
        fn generation_prompt(&mut self) -> (Rect, Rect, (u8, Language)) {
            self.paint(PanelId::Generation);
            let Some(rect) = self.ui.rect_of(Hit::Form(FORM_GENERATION)) else {
                panic!("the form of the generation noted");
            };
            let place = (FORM_GENERATION, Language::French);
            let Some(prompt) = form_control(&self.inputs, &self.text, place, (rect, 0)) else {
                panic!("the prompt laid");
            };
            (rect, prompt, place)
        }

        /// The first entity with a shape of the world chosen, every section of its properties
        /// open: that entity.
        fn choose_shaped(&mut self) -> EntityHandle {
            let (shaped, _) = crate::test_kit::first_entity(
                &mut self.session,
                "an entity with a shape",
                |seen| seen.kind.has_shape(),
            );
            self.session
                .editor
                .kept_mut(crate::command::Writ::for_tests())
                .chosen = Some(shaped);
            let panel = PanelId::Properties;
            for section in (ENTITY_FIRST..).take(ENTITY_SECTIONS.len()) {
                if !self.folds.open(panel, section) {
                    self.folds.toggle(Fold { panel, section });
                }
            }
            shaped
        }

        /// Paints `panel` again, whole, as the window paints its layer: its pieces noted again.
        fn paint(&mut self, panel: PanelId) {
            self.ui.begin_under();
            let rect = Rect::new(0, 0, self.width, self.height);
            let mut paint = Paint {
                canvas: &mut self.canvas,
                text: &self.text,
                scale: 2.0,
                language: Language::French,
                ui: &mut self.ui,
                inputs: &mut self.inputs,
            };
            match panel {
                PanelId::Palette => palette(&mut paint, rect, &self.session.editor),
                PanelId::SceneTree => {
                    if let Err(error) = tree(&mut paint, rect, &mut self.session, &mut self.rows) {
                        panic!("the tree: {error}");
                    }
                }
                PanelId::Quality => {
                    let state = (&self.session.samples, &self.folds, &mut self.quality);
                    quality(&mut paint, rect, state, self.drawn);
                }
                PanelId::Generation => generation(&mut paint, rect, &self.folds, &mut self.scroll),
                PanelId::Files => {
                    let (project, rows, count) = &mut self.files;
                    files(&mut paint, rect, (project, rows), &self.session, count);
                }
                PanelId::GameSetup => game_setup(
                    &mut paint,
                    rect,
                    (&self.folds, SCENE_NAME),
                    &mut self.scroll,
                ),
                PanelId::History => history(&mut paint, rect, &self.session.editor),
                PanelId::Debug => {
                    crate::debug::view::paint(&mut paint, rect, &mut self.session, &self.folds);
                }
                _ => properties(
                    &mut paint,
                    rect,
                    &mut self.session,
                    &self.folds,
                    &mut self.texts,
                ),
            }
        }

        /// Where the folds of the panels are kept.
        fn places(&self) -> FoldPlaces<'_> {
            FoldPlaces {
                folds: &self.folds,
                shelves: &self.inputs.shelves,
                editor: &self.session.editor,
                entities: self.session.swarm.entities() > 0,
            }
        }

        /// The pointer brought to the middle of the button of the head of `panel` that folds
        /// everything (`hit`), pressed, the layer painted again while it is held, then released
        /// there, by the path of the window; what it plays applied as the window applies it (the
        /// command of the root of the tree called and applied at the boundary), and the panel
        /// painted again.
        fn click(&mut self, panel: PanelId, hit: Hit) {
            let Some(button) = self.ui.rect_of(hit) else {
                panic!("{panel:?} shows {hit:?}");
            };
            let middle = button.centre();
            self.ui.hovered = self.ui.at(middle);
            assert_eq!(self.ui.press(middle), Some(hit), "{panel:?}");
            self.paint(panel);
            assert_eq!(self.ui.release(), Some(hit), "{panel:?}");
            match self.places().fold_all(panel) {
                FoldAsk::None => {}
                FoldAsk::SceneOpen(open) => {
                    let _ = self.host.play(Action::SceneOpen(open), false);
                    self.host.boundary(&mut self.session);
                }
                // The palette's categories are its sections: the panel shows what is kept.
                FoldAsk::Sections {
                    place,
                    sections,
                    open,
                } => {
                    for section in 0..u32::BITS {
                        if sections & (1 << section) != 0 {
                            self.folds.set(place, section, open);
                        }
                    }
                    if place == PanelId::Palette.rank() {
                        self.inputs.shelves.set_folded(self.folds.folded_at(place));
                    }
                }
            }
            self.paint(panel);
        }
    }

    /// In each panel that carries it, the button of the head that folds everything: a press and
    /// a release in its middle leave nothing open (the sections, the categories of the palette,
    /// the root of the tree of the scene) and change the image of the panel; its glyph and its
    /// word turn to opening; a second click opens everything again.
    #[test]
    fn the_button_that_folds_everything_folds_then_opens_each_panel() {
        for panel in [
            PanelId::Palette,
            PanelId::SceneTree,
            PanelId::Quality,
            PanelId::Generation,
            PanelId::GameSetup,
            PanelId::Properties,
        ] {
            let mut bench = FoldBench::new();
            bench.paint(panel);
            assert_eq!(bench.places().shown(panel), FoldShown::Open, "{panel:?}");
            let before = bench.canvas.bytes().to_vec();
            bench.click(panel, Hit::FoldAll(panel, true));
            assert_eq!(bench.places().shown(panel), FoldShown::Folded, "{panel:?}");
            let sections = sections_of(panel, false);
            assert!(
                (0..16)
                    .all(|section| sections & (1 << section) == 0
                        || !bench.folds.open(panel, section)),
                "{panel:?}: a section open"
            );
            assert!(bench.canvas.bytes() != before, "{panel:?}: the same image");
            assert!(bench.ui.rect_of(Hit::FoldAll(panel, true)).is_none());
            bench.click(panel, Hit::FoldAll(panel, false));
            assert_eq!(bench.places().shown(panel), FoldShown::Open, "{panel:?}");
            assert!(
                (0..16)
                    .all(|section| sections & (1 << section) == 0
                        || bench.folds.open(panel, section)),
                "{panel:?}: a section still folded"
            );
        }
    }

    /// Sections folded one by one until none is open: the button opens them all at one click.
    #[test]
    fn sections_folded_one_by_one_open_again_at_one_click() {
        let mut folds = Folds::OPENING;
        let panel = PanelId::Properties;
        let shown = sections_of(panel, false);
        for section in (0..).take(SCENE_SECTIONS.len()) {
            if folds.open(panel, section) {
                folds.toggle(Fold { panel, section });
            }
        }
        assert_eq!(folds.shown(panel, shown), FoldShown::Folded);
        click_fold_all(&mut folds, panel);
        assert!((0..SCENE_SECTIONS.len() as u8).all(|section| folds.open(panel, section)));
    }

    /// The work of the thread of each image stays within an image of the screen at the default of
    /// `editor.present.assumed_rate_hz` (60 Hz; docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9, §3.15: the rate assumed
    /// when the screen tells none), the bound chosen for this test; its wall clock stays under
    /// [`LIBRARY_WALL_MOST_MS`], so that a drawing that waits fails too.
    #[test]
    fn the_library_draws_its_first_image_and_each_kind_within_an_image_of_the_screen() {
        let costs = library_images();
        let image = f64::from(crate::presenter::period_at(
            crate::settings::PresentSettings::ASSUMED_RATE_HZ_DEFAULT,
        ));
        eprintln!(
            "library images (ms, least of {LIBRARY_RUNS}, an image {image:.1} ms): {costs:?}"
        );
        assert!(
            costs.iter().all(|cost| cost.work < image),
            "work: {costs:?}"
        );
        assert!(
            costs.iter().all(|cost| cost.wall < LIBRARY_WALL_MOST_MS),
            "wall clock: {costs:?}"
        );
    }

    #[test]
    fn the_search_of_the_library_is_as_wide_as_the_search_of_a_bar_in_a_line_of_title() {
        let scale = 1.0;
        let text = crate::test_kit::text(scale);
        let mut canvas = sized_canvas(1800, 600);
        let mut inputs = crate::ui::Inputs::new();
        inputs.look = crate::test_kit::look(scale);
        let (wide, least) = inputs.look.header_search;
        let (_, session) = crate::test_kit::opened(0);
        let mut search_at = |width: i64| {
            let mut ui = crate::ui::Ui::new();
            let mut paint = Paint {
                canvas: &mut canvas,
                text: &text,
                scale,
                language: Language::French,
                ui: &mut ui,
                inputs: &mut inputs,
            };
            library(&mut paint, Rect::new(0, 100, width, 480), &session);
            let bar = ui.rect_of(Hit::Bar(BAR_LIBRARY))?;
            let setup = BarSetup::of(BAR_LIBRARY, &inputs, false, Language::French);
            let view = setup.view();
            assert!(view.orders.is_empty() && view.tools.is_empty() && !view.display);
            let part = |part| {
                t3dd_controls::widgets::BrowserBar::part_rect(
                    (&text, &inputs.look),
                    (bar, setup.lay),
                    &view,
                    part,
                )
            };
            assert_eq!(
                part(t3dd_controls::widgets::BarPart::Order),
                None,
                "no order"
            );
            part(t3dd_controls::widgets::BarPart::Search).map(|rect| rect.w)
        };
        assert_eq!(search_at(1800), Some(wide), "wide in a wide band");
        let narrow = search_at(least + 200);
        assert!(
            narrow.is_some_and(|width| width >= least && width < wide),
            "shrunk to the room: {narrow:?}"
        );
    }

    #[test]
    fn the_tools_of_the_browser_fold_each_at_its_rank_as_the_web_editor_s() {
        let inputs = crate::ui::Inputs::new();
        let files = BarSetup::of(BAR_FILES, &inputs, true, Language::French);
        let view = files.view();
        let said: Vec<_> = view
            .tools
            .iter()
            .map(|tool| (tool.icon, tool.end, tool.folds, tool.label))
            .collect();
        // Add, up and the filters never leave; throw away at 4, the steps at 3, the eye at 2,
        // after the search; each folded one named as « ⋯ » writes it.
        assert_eq!(
            said,
            [
                (Icon::Plus, false, None, ""),
                (Icon::Trash, false, Some(4), "Mettre à la corbeille"),
                (Icon::ArrowLeft, false, Some(3), "Précédent"),
                (Icon::ArrowRight, false, Some(3), "Suivant"),
                (Icon::ArrowUp, false, None, ""),
                (Icon::Filter, false, None, ""),
                (Icon::EyeOff, true, Some(2), "Corbeille"),
            ]
        );
        assert!(
            view.tools.iter().all(|tool| tool.disabled),
            "none plays yet"
        );
    }

    #[test]
    fn the_foot_of_the_browser_lies_at_its_end_under_its_rule_across_the_panel() {
        let body = Rect::new(10, 20, 400, 300);
        let (rule, foot) = browser_foot(body, (28, 1));
        assert_eq!((foot.y + foot.h, foot.h), (body.bottom(), 28));
        assert_eq!((rule.x, rule.w), (body.x, body.w));
        assert_eq!((rule.y + rule.h, rule.h), (foot.y, 1));
    }

    #[test]
    fn the_tree_of_the_scene_reads_its_rows_in_view_its_root_first_and_follows_its_search() {
        use t3dd_controls::widgets::Branches;
        let (_host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
        let look = crate::test_kit::look(1.0);
        // Ten rows in view.
        let list = Rect::new(0, 0, 444, 10 * look.control);
        let mut tree = ScrolledTree::default();
        let mut rows = TreeRows::new();
        let read = |session: &mut Session, rows: &mut TreeRows, tree: &ScrolledTree| {
            if let Err(error) = read_tree(session, rows, (&look, tree), list) {
                panic!("the tree: {error}");
            }
        };
        read(&mut session, &mut rows, &tree);
        let entities = usize::try_from(session.swarm.entities()).unwrap_or_default();
        assert_eq!(rows.count(), entities + 1, "the root, then every entity");
        assert_eq!(rows.read().count(), 9, "the root and nine entities in view");
        let mut first = [(EntityHandle::DANGLING, empty_seen()); 1];
        if let Err(error) = session.swarm.rows(0, &mut first) {
            panic!("the world: {error}");
        }
        let branches = SceneBranches {
            rows: &rows,
            root: "Scène",
            chosen: Some(first[0].0),
            open: true,
        };
        let root = branches.row(0);
        assert_eq!(
            (root.depth, root.branch, root.name),
            (0, Some(true), "Scène")
        );
        let row = branches.row(1);
        assert_eq!((row.depth, row.branch), (1, None));
        assert!(row.chosen && row.shown.is_some() && !row.name.is_empty());
        assert_eq!(rows.entity(1), Some(first[0].0));
        assert_eq!(branches.parent(7), Some(0));
        assert_eq!(branches.parent(0), None);
        // Scrolled a hundred rows down: the entities from the hundredth are read, no other.
        tree.scroll_to(100 * look.control);
        read(&mut session, &mut rows, &tree);
        assert_eq!(rows.read().next().map(|(index, _)| index), Some(100));
        assert_eq!(rows.read().count(), 10);
        assert_eq!(rows.entity(1), None, "the first entity is no longer read");
        let scrolled = SceneBranches {
            rows: &rows,
            root: "Scène",
            chosen: None,
            open: true,
        };
        assert_eq!(scrolled.row(1).name, "", "a row not read is blank");
        assert!(!scrolled.row(100).name.is_empty());
        // A search keeps the rows whose names hold its words, and counts them.
        let words = "Cube";
        session
            .editor
            .kept_mut(crate::command::Writ::for_tests())
            .filters[1]
            .push_str(words);
        let mut matched = 0;
        let mut name = String::new();
        let walked = session.swarm.visit(|_, seen| {
            write_name(&mut name, seen.naming, &[]);
            matched += usize::from(holds(&name, words));
        });
        if let Err(error) = walked {
            panic!("the world: {error}");
        }
        tree.scroll_to(0);
        read(&mut session, &mut rows, &tree);
        assert_eq!(rows.count(), matched + 1);
        // The root folded: its chevron closed, its root alone, no entity read; a search opens it.
        session
            .editor
            .kept_mut(crate::command::Writ::for_tests())
            .scene_open = false;
        assert!(
            scene_open(&session.editor),
            "searched, it shows what it finds"
        );
        session
            .editor
            .kept_mut(crate::command::Writ::for_tests())
            .filters[1]
            .clear();
        assert!(!scene_open(&session.editor));
        read(&mut session, &mut rows, &tree);
        let folded = SceneBranches {
            rows: &rows,
            root: "Scène",
            chosen: None,
            open: scene_open(&session.editor),
        };
        assert_eq!((folded.count(), rows.read().count()), (1, 0));
        assert_eq!(folded.row(0).branch, Some(false));
    }

    /// A world made again with as many entities, made in the same order, and neither edited nor
    /// renamed: a search under way reads it again. Fault caught: the walk was known by the counts
    /// of the world alone, and the rows of the world before stayed.
    #[test]
    fn a_world_made_again_with_as_many_entities_is_read_again_by_a_search() {
        let (_host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
        let look = crate::test_kit::look(1.0);
        let list = Rect::new(0, 0, 444, 10 * look.control);
        let tree = ScrolledTree::default();
        let mut rows = TreeRows::new();
        let boxes = session.swarm.swarm();
        let world =
            |values: &[swarm::EntityValues]| match swarm::Swarm::carrying(values, boxes, None) {
                Ok((world, _)) => world,
                Err(error) => panic!("a world: {error}"),
            };
        session
            .editor
            .kept_mut(crate::command::Writ::for_tests())
            .filters[1]
            .push_str("Box");
        let mut values = swarm::EntityValues::example();
        session.swarm = world(&values);
        if let Err(error) = read_tree(&mut session, &mut rows, (&look, &tree), list) {
            panic!("the tree: {error}");
        }
        let Some((_, entity)) = rows.read().next() else {
            panic!("a row found");
        };
        let Some(before) = rows.shown(entity) else {
            panic!("its row read");
        };
        for one in &mut values {
            one.visibility.shown = !one.visibility.shown;
        }
        session.swarm = world(&values);
        if let Err(error) = read_tree(&mut session, &mut rows, (&look, &tree), list) {
            panic!("the tree: {error}");
        }
        assert_eq!(
            rows.shown(entity),
            Some(!before),
            "the rows of the world before"
        );
    }

    #[test]
    fn the_root_of_the_tree_of_the_scene_folds_by_its_command_and_its_tree_starts_again_at_its_top()
    {
        let (mut host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
        session
            .editor
            .kept_mut(crate::command::Writ::for_tests())
            .tree_first = 40;
        for (open, name) in [(false, "folded"), (true, "opened")] {
            let _ = host.play(Action::SceneOpen(open), false);
            host.boundary(&mut session);
            assert_eq!(session.editor.kept().scene_open, open, "{name}");
            assert_eq!(session.editor.kept().tree_first, 0, "{name}");
        }
    }

    #[test]
    fn the_properties_of_an_entity_open_on_its_transform_with_no_line_of_kind_nor_of_visibility() {
        // Its name heads the transform; its visibility is the eye of the scene tree.
        assert_eq!(
            ENTITY_SECTIONS,
            [
                Label::SectionTransform,
                Label::SectionLook,
                Label::SectionMotion
            ]
        );
    }

    #[test]
    fn the_lines_of_the_transform_put_back_their_defaults_and_only_the_scale_keeps_its_proportions()
    {
        use t3dd_controls::widgets::{Cursor, PropertyLine};
        let look = crate::test_kit::look(1.0);
        let row = Rect::new(10, 20, 436, look.control);
        // The block a line notes reaches past its row by its column of actions: the line read
        // back from it is the line drawn.
        let block = Rect::new(
            row.x,
            row.y,
            row.w + PropertyLine::bleed(&look),
            look.control,
        );
        let line = vector_line(&look, block);
        assert_eq!(line, PropertyLine::at(&look, row));
        let (link, reset) = (line.action(&look, 0), line.action(&look, 1));
        let spec = position_spec(theme::POSITION_DECIMALS);
        let over = |field: &t3dd_controls::widgets::VectorField, rect: Rect| {
            field.cursor_line(&look, (&line, &spec), rect.middle())
        };
        for place in [VECTOR_POSITION, VECTOR_ROTATION, VECTOR_SCALE] {
            let mut field = vector_field(usize::from(place));
            let scale = place == VECTOR_SCALE;
            // The link of the proportions, on the scale only.
            assert_eq!(
                over(&field, link) == Cursor::Pointer,
                scale,
                "place {place}"
            );
            // At the transform that leaves the entity as it is, the reset cannot play; moved, it
            // can.
            assert_eq!(over(&field, reset), Cursor::NotAllowed);
            field.set([2.0, 3.0, 4.0]);
            assert_eq!(over(&field, reset), Cursor::Pointer);
        }
        // The velocity is a row of three values: no buttons of a line.
        let velocity = vector_field(VECTOR_VELOCITY);
        assert_eq!(
            over(&velocity, reset),
            Cursor::NotAllowed,
            "no defaults to put back"
        );
    }

    #[test]
    fn the_folds_of_the_opening_are_those_of_their_panels() {
        let folds = Folds::OPENING;
        assert!(folds.open(PanelId::GameSetup, 0));
        assert!(folds.open(PanelId::GameSetup, 1));
        for (group, (_, _, open, _)) in (0..).zip(CHARACTER_GROUPS.iter()) {
            assert_eq!(
                folds.open(PanelId::GameSetup, GAME_GROUPS_FIRST + group),
                *open
            );
        }
        assert!(!folds.open(PanelId::Properties, 2));
    }

    #[test]
    fn a_panel_scrolls_no_higher_than_its_top_and_no_lower_than_its_end() {
        let mut scroll = Scroll::default();
        assert!(scroll.by(-30));
        assert_eq!(scroll.offset, 30);
        scroll.end_seen = true;
        assert!(!scroll.by(-30));
        assert!(scroll.by(100));
        assert_eq!(scroll.offset, 0);
        assert!(!scroll.by(10));
    }

    /// In every panel with lists, each list starts and ends where the others do and, in a panel
    /// where a line holds a file, starts where the field of each file does; there, every list shows
    /// a glyph in the box the files show theirs in: no hole. A list has no tools: it ends where
    /// every other control of the lines ends (a number, the last tool of a file), never short of it.
    #[test]
    fn every_chooser_of_a_panel_shares_its_edges_and_none_leaves_a_hole() {
        use t3dd_controls::widgets::ChooserColumns;
        let panels = [
            (PanelId::Properties, true),
            (PanelId::GameSetup, true),
            (PanelId::Quality, false),
            (PanelId::Generation, false),
        ];
        for (panel, files) in panels {
            let mut bench = FoldBench::new();
            bench.paint(panel);
            let look = bench.inputs.look;
            let lists: Vec<Rect> = (0..u8::try_from(LISTS).unwrap_or(u8::MAX))
                .filter_map(|place| bench.ui.rect_of(Hit::List(place)))
                .collect();
            let fields: Vec<Rect> = (0..u8::try_from(crate::sample_data::ASSET_FIELDS)
                .unwrap_or(u8::MAX))
                .filter_map(|place| bench.ui.rect_of(Hit::Asset(place)))
                .collect();
            assert!(!lists.is_empty(), "{panel:?} shows lists");
            assert_eq!(!fields.is_empty(), files, "{panel:?}");
            let edges = |rect: Rect| (rect.x, rect.right());
            let first = edges(lists[0]);
            for list in &lists {
                assert_eq!(edges(*list), first, "{panel:?}: a list of another width");
            }
            for row in &fields {
                // The field starts after the box of its glyph, its tools folded or not.
                let field = ChooserColumns::of(&look, *row).control;
                assert_eq!(field.x, first.0, "{panel:?}: a file starts with the lists");
                // The control of every line (a number's, a file's with its tools) ends there.
                assert_eq!(
                    row.right(),
                    first.1,
                    "{panel:?}: a list ends with the controls"
                );
                // Each list keeps the box of a glyph where the files show theirs, and draws one.
                let span = Rect::new(row.x, lists[0].y, row.w, row.h);
                let glyph = ChooserColumns::of(&look, span).glyph;
                let ground = bench.canvas.pixel(glyph.x, glyph.y);
                let drawn = (glyph.y..glyph.bottom())
                    .any(|y| (glyph.x..glyph.right()).any(|x| bench.canvas.pixel(x, y) != ground));
                assert!(drawn, "{panel:?}: a hole where a glyph goes");
            }
        }
    }

    /// The section decides the columns of its lists, as the web editor's: in the properties, the
    /// list of the background (whose section holds the sky, a file) keeps the box of a glyph and
    /// draws the glyph of a choice in a list there, quiet; the curve of display of the grading (no
    /// glyph in its section) fills its control. Narrow, the plain lists give way of their glyph and
    /// fill their control, a list of the modes of play keeps its own, and each field of a file
    /// keeps the room of one tool, « ⋯ ».
    #[test]
    fn the_section_decides_the_columns_of_its_lists_and_a_narrow_one_folds_and_gives_way() {
        use t3dd_controls::widgets::ChooserColumns;
        let list = |bench: &FoldBench, place: u8| match bench.ui.rect_of(Hit::List(place)) {
            Some(rect) => rect,
            None => panic!("the list {place} shown"),
        };
        let file = |bench: &FoldBench, place: u8| {
            let Some(row) = bench.ui.rect_of(Hit::Asset(place)) else {
                panic!("the file {place} shown");
            };
            let look = bench.inputs.look;
            let field = bench.inputs.assets[usize::from(place)].field_in(&look, row);
            (field, row)
        };
        let mut bench = FoldBench::new();
        let look = bench.inputs.look;
        let (glyph, gap, ..) = look.field_columns;
        // The scene and the world folded: the grading in view under the background.
        for section in [0, 8] {
            bench.folds.toggle(Fold {
                panel: PanelId::Properties,
                section,
            });
        }
        bench.paint(PanelId::Properties);
        let background = list(&bench, LIST_BACKGROUND);
        let curve = list(&bench, LIST_TONE_MAPPING);
        assert_eq!(
            background.x - curve.x,
            glyph + gap,
            "only the background keeps a glyph"
        );
        assert_eq!(background.right(), curve.right());
        let box_of = Rect::new(curve.x, background.y, glyph, background.h);
        let ground = bench.canvas.pixel(box_of.x, box_of.y);
        let quiet = (box_of.y..box_of.bottom())
            .any(|y| (box_of.x..box_of.right()).any(|x| bench.canvas.pixel(x, y) != ground));
        assert!(quiet, "the glyph of a choice in its box");
        let (field, span) = file(&bench, ASSET_SKY);
        assert_eq!(field, ChooserColumns::of(&look, span).control);
        // A panel whose lines are under the two widths of the web editor's rules.
        bench.width = 2 * 250;
        bench.paint(PanelId::Properties);
        let background = list(&bench, LIST_BACKGROUND);
        let curve = list(&bench, LIST_TONE_MAPPING);
        assert_eq!(
            background.x, curve.x,
            "the plain list gives way of its glyph"
        );
        let (field, span) = file(&bench, ASSET_SKY);
        assert_eq!(field, ChooserColumns::keeping(&look, span, 1).control);
        assert!(field.right() > ChooserColumns::of(&look, span).control.right());
        bench.paint(PanelId::GameSetup);
        let (field, _) = file(&bench, ASSET_GAME_FIRST);
        assert_eq!(
            list(&bench, LIST_GAME_VIEW).x,
            field.x,
            "a list of the modes keeps its own"
        );
    }

    /// The switch « At any distance » opens the far end of the last stage of the HLOD, farthest.
    #[test]
    fn at_any_distance_opens_the_last_stage_of_the_hlod() {
        let fields = &crate::sample_data::HLOD_FIELDS;
        let name = |index: usize| fields.get(index).map(|field| field.0);
        assert_eq!(name(HLOD_FOREVER), Some(Label::HlodForever));
        assert_eq!(name(HLOD_LAST_STAGE), Some(Label::HlodFar));
    }

    /// Every field not developed yet is listed by its panel and its section, and a form of them
    /// shown in its panel takes nothing.
    /// The quality painted again writes its values (the mode of the resolution, the size drawn)
    /// in the room it keeps: no allocation, the size drawn changing between two paintings (once
    /// each size was written: the text keeps what it laid out).
    #[test]
    fn the_quality_painted_again_allocates_nothing() {
        let mut bench = FoldBench::new();
        let sizes = [Some((3840, 2160)), Some((1280, 720)), None];
        for drawn in sizes {
            bench.drawn = drawn;
            bench.paint(PanelId::Quality);
        }
        for drawn in sizes {
            bench.drawn = drawn;
            let counted = allocation_counter::measure(|| bench.paint(PanelId::Quality));
            assert_eq!(counted.count_total, 0, "{drawn:?}: {counted:?}");
        }
    }

    /// The file browser painted again writes its count of items in the room it keeps: no
    /// allocation.
    #[test]
    fn the_file_browser_painted_again_allocates_nothing() {
        let mut bench = FoldBench::new();
        bench.paint(PanelId::Files);
        assert!(bench.files.2.contains('2'), "{}", bench.files.2);
        let counted = allocation_counter::measure(|| bench.paint(PanelId::Files));
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    /// A click on the switch of a part of the scene (its sun, its light of the sky, its fog…)
    /// plays the command that switches it, never the fold of its section; the rest of its head
    /// folds or unfolds it.
    #[test]
    fn the_switch_of_a_part_plays_its_command_and_the_rest_of_its_head_folds_it() {
        let mut bench = FoldBench::new();
        let mut parts = 0;
        for sun_on in [false, true] {
            if sun_on {
                bench
                    .session
                    .editor
                    .kept_mut(crate::command::Writ::for_tests())
                    .parts |= 1 << 3;
            }
            bench.paint(PanelId::Properties);
            // The scene, its background, then the five parts of the sky.
            for (section, (title, switch, ..)) in (0..).zip(SCENE_SECTIONS).take(7) {
                let fold = Hit::Fold(Fold {
                    panel: PanelId::Properties,
                    section,
                });
                let Some(head) = bench.ui.rect_of(fold) else {
                    panic!("the head of {title:?} drawn");
                };
                let left = ((head.x + head.w / 4) as f64, (head.y + head.h / 2) as f64);
                assert_eq!(bench.ui.at(left), Some(fold), "{title:?}");
                if switch.is_none() {
                    continue;
                }
                parts += 1;
                let on = bench.session.editor.kept().parts & (1 << section) != 0;
                let at = t3dd_controls::widgets::SectionHead::switch(&bench.inputs.look, head);
                let plays = Hit::Act(Action::Part(u32::from(section), !on));
                assert_eq!(bench.ui.at(at.centre()), Some(plays), "{title:?}");
            }
        }
        assert_eq!(parts, 2 * 5, "the five parts of the sky, twice");
    }

    #[test]
    fn every_field_not_developed_yet_is_listed_and_takes_nothing() {
        let listed: Vec<_> = unbuilt_fields(Language::French).collect();
        // Every form but the parameters of the generation, which are typed.
        let forms: usize = (0..u8::try_from(crate::ui::FORMS).unwrap_or(u8::MAX))
            .filter(|place| *place != FORM_GENERATION)
            .map(|place| form_rows(place).len())
            .sum();
        let groups: usize = SKY_GROUPS
            .iter()
            .map(|(_, groups)| groups.len())
            .sum::<usize>()
            + CHARACTER_HEADS.len();
        assert_eq!(listed.len(), forms + UNBUILT_LINES.len() + groups);
        let resolution = Label::QualityResolution.text(Language::French);
        assert!(
            listed
                .iter()
                .any(|(panel, section, _)| *panel == PanelId::Quality && *section == resolution)
        );
        let mut bench = FoldBench::new();
        bench.paint(PanelId::Quality);
        assert_eq!(bench.ui.rect_of(Hit::Form(FORM_RESOLUTION)), None);
    }

    /// Each group of the character says what it holds, as the web editor's: open in the project,
    /// its sentence between its head and its first line; folded and greyed in this scene, its
    /// tooltip after « Not developed yet ».
    #[test]
    fn each_group_of_the_character_says_what_it_holds() {
        let panel = PanelId::GameSetup;
        let mut bench = FoldBench::new();
        bench.paint(panel);
        let walking = Fold {
            panel,
            section: GAME_GROUPS_FIRST,
        };
        assert!(bench.folds.open(panel, GAME_GROUPS_FIRST), "walking open");
        let Some(head) = bench.ui.rect_of(Hit::Fold(walking)) else {
            panic!("the head of the walking drawn");
        };
        let middle = f64::from(BENCH.0) / 2.0;
        let Some(first) = (head.bottom()..i64::from(BENCH.1))
            .find(|y| matches!(bench.ui.at((middle, *y as f64)), Some(Hit::Unbuilt(..))))
        else {
            panic!("a line of the walking drawn");
        };
        let width = head.w - 2 * theme::px(theme::chart().inset, 2.0);
        let words = Label::SetupWalkingHelp.text(Language::French);
        let said = t3dd_controls::widgets::about_height(&bench.text, width, words);
        assert!(first - head.bottom() >= said, "{head:?} {first}");
        // The project and the start sequence folded, this scene's groups are seen: each says what
        // it holds.
        bench.folds.toggle(Fold { panel, section: 0 });
        bench.folds.toggle(Fold {
            panel,
            section: GAME_START_SEQUENCE,
        });
        bench.paint(panel);
        let mut helps = Vec::new();
        for y in 0..i64::from(BENCH.1) {
            if let Some(Hit::Unbuilt(_, Some(help))) = bench.ui.at((middle, y as f64))
                && helps.last() != Some(&help)
            {
                helps.push(help);
            }
        }
        let wanted: Vec<_> = CHARACTER_HEADS.iter().map(|(_, help)| *help).collect();
        assert!(
            helps
                .windows(wanted.len())
                .any(|run| run == wanted.as_slice()),
            "{helps:?}"
        );
        for language in (0..).map_while(Language::from_rank) {
            for help in &wanted {
                assert!(!help.text(language).is_empty(), "{help:?} in {language:?}");
            }
        }
    }

    /// The sequence the game starts with lays the web editor's settings of a sequence played under
    /// its line, each group open: how it plays, what it does while it plays, what follows its end.
    #[test]
    fn the_start_sequence_lays_how_it_plays_under_its_line() {
        let panel = PanelId::GameSetup;
        let mut bench = FoldBench::new();
        bench.folds.toggle(Fold { panel, section: 0 });
        bench.paint(panel);
        let top = |hit: Hit| match bench.ui.rect_of(hit) {
            Some(rect) => rect.y,
            None => panic!("{hit:?} drawn"),
        };
        let head = |section| Hit::Fold(Fold { panel, section });
        let order = [
            top(Hit::Asset(ASSET_START_SEQUENCE)),
            top(head(GAME_START_SEQUENCE + 1)),
            top(head(GAME_START_SEQUENCE + 2)),
            top(head(GAME_START_SEQUENCE + 3)),
            top(head(1)),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
        // Each open group holds its lines under its head: the playback three, the play five, the
        // end one.
        let control = bench.inputs.look.control;
        for (pair, lines) in order[1..].windows(2).zip([3, 5, 1]) {
            assert!(pair[1] - pair[0] > lines * control, "{order:?}");
        }
        let (words, count, chosen) =
            kept_choices(LIST_SEQUENCE_THEN, Language::French, &[0; LISTS]);
        assert_eq!(
            (&words[..count], chosen),
            (
                &["Rien", "Ouvrir une scène", "Jouer une autre séquence"][..],
                0
            )
        );
        for language in (0..).map_while(Language::from_rank) {
            let names = form_rows(FORM_PLAYBACK)
                .iter()
                .chain(form_rows(FORM_WHILE_PLAYING))
                .map(|field| field.0)
                .chain(START_SEQUENCE_GROUPS)
                .chain(SEQUENCE_ENDS)
                .chain([Label::SeqThen]);
            for name in names {
                assert!(!name.text(language).is_empty(), "{name:?} in {language:?}");
            }
            // Each setting, and what follows the end, says what it does in its own words.
            let then = unbuilt_line(
                PanelId::GameSetup,
                Label::SetupStartSequence,
                Label::SeqThen,
            );
            let mut helps: Vec<_> = [FORM_PLAYBACK, FORM_WHILE_PLAYING]
                .into_iter()
                .flat_map(|place| form_rows(place).iter().map(move |field| (place, field.0)))
                .map(|(place, name)| form_help(place, name))
                .chain(then)
                .map(|help| match help {
                    Some(help) => help.text(language),
                    None => panic!("a setting of the sequence says nothing"),
                })
                .collect();
            let count = helps.len();
            assert!(helps.iter().all(|help| !help.is_empty()), "{language:?}");
            helps.sort_unstable();
            helps.dedup();
            assert_eq!((helps.len(), count), (9, 9), "{language:?}");
        }
    }

    /// The character's settings are the web editor's, group by group: its eight groups in its
    /// order (the weight and the push between the body and the view), each with as many fields,
    /// and the walking ending on how fast the body turns, whose tooltip says what it does.
    #[test]
    fn the_character_holds_the_web_editor_s_groups_and_fields() {
        let groups: Vec<_> = CHARACTER_GROUPS
            .iter()
            .map(|(title, _, _, fields)| (*title, fields.len()))
            .collect();
        assert_eq!(
            groups,
            [
                (Label::SetupWalking, 9),
                (Label::SetupJumping, 12),
                (Label::SetupBody, 1),
                (Label::SetupWeight, 2),
                (Label::SetupView, 5),
                (Label::SetupCrouching, 4),
                (Label::SetupSwimming, 8),
                (Label::SetupSimulation, 4),
            ]
        );
        for language in (0..).map_while(Language::from_rank) {
            for (title, help, _, fields) in &CHARACTER_GROUPS {
                let mut names: Vec<_> = fields.iter().map(|field| field.0.text(language)).collect();
                assert!(names.iter().all(|name| !name.is_empty()), "{title:?}");
                names.sort_unstable();
                names.dedup();
                assert_eq!(names.len(), fields.len(), "{title:?} in {language:?}");
                assert!(!title.text(language).is_empty() && !help.text(language).is_empty());
            }
            // Each field says what it does, in its own words: never empty, never another's.
            let mut helps: Vec<_> = (FORM_CHARACTER_FIRST..FORM_RESOLUTION)
                .flat_map(|place| form_rows(place).iter().map(move |field| (place, field.0)))
                .map(|(place, name)| match form_help(place, name) {
                    Some(help) => help.text(language),
                    None => panic!("{name:?} says nothing"),
                })
                .collect();
            let count = helps.len();
            assert!(helps.iter().all(|help| !help.is_empty()), "{language:?}");
            helps.sort_unstable();
            helps.dedup();
            assert_eq!(helps.len(), count, "{language:?}");
        }
        // Painted, the walking open shows its last line, the turn, saying what it does.
        let panel = PanelId::GameSetup;
        let mut bench = FoldBench::new();
        bench.paint(panel);
        let turn = (0..i64::from(BENCH.1)).any(|y| {
            (0..i64::from(BENCH.0)).step_by(10).any(|x| {
                matches!(
                    bench.ui.at((x as f64, y as f64)),
                    Some(Hit::Unbuilt(_, Some(Label::SetupTurnSpeedHelp)))
                )
            })
        });
        assert!(turn, "the turn of the body says what it does");
    }

    /// A list, a file or a colour that has no effect in the editor today is greyed whole and
    /// played by nothing: what lies over its middle is the line not developed yet, its tooltip the
    /// reason then what the setting does; a list that writes a setting still opens. Each line of a
    /// form not developed yet has its own tooltip.
    #[test]
    fn a_line_not_developed_yet_is_covered_whole_and_a_live_one_still_plays() {
        let mut bench = FoldBench::new();
        let over = |bench: &FoldBench, hit: Hit| {
            let Some(rect) = bench.ui.rect_of(hit) else {
                panic!("{hit:?} drawn");
            };
            bench.ui.at(rect.centre())
        };
        let unbuilt = |at: Option<Hit>| matches!(at, Some(Hit::Unbuilt(..)));
        bench.paint(PanelId::Properties);
        assert!(unbuilt(over(&bench, Hit::List(LIST_BACKGROUND))));
        assert!(unbuilt(over(&bench, Hit::Asset(ASSET_SKY))));
        // The groups of the character folded, that the keys under them are seen.
        for section in (GAME_GROUPS_FIRST..).take(CHARACTER_GROUPS.len()) {
            if bench.folds.open(PanelId::GameSetup, section) {
                bench.folds.toggle(Fold {
                    panel: PanelId::GameSetup,
                    section,
                });
            }
        }
        bench.paint(PanelId::GameSetup);
        assert!(unbuilt(over(&bench, Hit::List(LIST_GAME_VIEW))));
        assert!(unbuilt(over(&bench, Hit::Asset(ASSET_GAME_FIRST))));
        assert!(matches!(
            over(&bench, Hit::Asset(ASSET_GAME_FIRST + 3)),
            Some(Hit::Unbuilt(_, Some(Label::SetupControlsHelp)))
        ));
        bench.paint(PanelId::Quality);
        let preset = Hit::List(LIST_QUALITY_FIRST);
        assert_eq!(over(&bench, preset), Some(preset));
        assert!(unbuilt(over(&bench, Hit::List(LIST_QUALITY_SCOPE))));
        assert!(unbuilt(over(&bench, Hit::List(LIST_QUALITY_MODE))));
        // Down the middle of the panel, a line not developed yet each: where the setting is
        // written, the measure of the graphics card (its button and its name, the whole line),
        // the mode, then each line of the form of the resolution.
        let mut lines: Vec<Hit> = Vec::new();
        let middle = f64::from(BENCH.0) / 2.0;
        for y in 0..BENCH.1 {
            if let Some(hit @ Hit::Unbuilt(..)) = bench.ui.at((middle, f64::from(y)))
                && lines.last() != Some(&hit)
            {
                lines.push(hit);
            }
        }
        let resolution = crate::sample_data::RESOLUTION_FIELDS.len();
        assert_eq!(lines.len(), 3 + resolution, "{lines:?}");
    }

    /// The properties of the scene lay their sections in the order of the web editor's, the world
    /// and the effects of the image after the sky and the HLOD, each with its lines and their
    /// defaults, greyed, not developed yet; a part of the sky open while off says what to do.
    #[test]
    fn the_properties_of_the_scene_follow_the_web_editor_s_sections_to_the_image() {
        let mut bench = FoldBench::new();
        let panel = PanelId::Properties;
        // The scene, its background and three effects folded, the part of the sun (off) opened.
        for section in [0, 1, 3, 10, 11, 12] {
            bench.folds.toggle(Fold { panel, section });
        }
        bench.paint(panel);
        let mut last = i64::MIN;
        for section in (0..).take(SCENE_SECTIONS.len()) {
            let Some(head) = bench.ui.rect_of(Hit::Fold(Fold { panel, section })) else {
                panic!("section {section} drawn");
            };
            assert!(head.y > last, "section {section} in its order");
            last = head.y;
        }
        let world = &bench.inputs.forms[usize::from(FORM_WORLD)];
        assert_eq!(world.value(0), Some(FormValue::Number(9.81)));
        assert_eq!(world.value(1), Some(FormValue::Number(-30.0)));
        let tone = Hit::List(LIST_TONE_MAPPING);
        let Some(curve) = bench.ui.rect_of(tone) else {
            panic!("the curve of display drawn");
        };
        assert!(matches!(
            bench.ui.at(curve.centre()),
            Some(Hit::Unbuilt(..))
        ));
        // The forms of the scene are all listed as not developed yet.
        let listed: Vec<_> = unbuilt_fields(Language::English).collect();
        let world = Label::SectionWorld.text(Language::English);
        assert_eq!(
            listed
                .iter()
                .filter(|(_, section, _)| *section == world)
                .count(),
            2
        );
    }

    /// Each part of the sky switched on and the HLOD, opened, show their lines in the web
    /// editor's order, each greyed with its own tooltip (not developed yet), never a sentence in
    /// their place; a part switched off says how to see them and shows none.
    #[test]
    fn an_open_part_of_the_sky_and_the_hlod_show_their_lines_not_a_sentence() {
        let panel = PanelId::Properties;
        // The unbuilt lines down the middle of the panel between the heads of `section` and of
        // the section after it.
        let lines_of = |bench: &FoldBench, section: u8| {
            let head = |section| {
                bench
                    .ui
                    .rect_of(Hit::Fold(Fold { panel, section }))
                    .map(|rect| rect.y)
            };
            let (Some(top), Some(bottom)) = (head(section), head(section + 1)) else {
                panic!("sections {section} and after drawn");
            };
            let middle = f64::from(BENCH.0) / 2.0;
            let mut lines: Vec<Hit> = Vec::new();
            for y in top..bottom {
                if let Some(hit @ Hit::Unbuilt(..)) = bench.ui.at((middle, y as f64))
                    && lines.last() != Some(&hit)
                {
                    lines.push(hit);
                }
            }
            lines.len()
        };
        // A part of the sky: its lines, then its folded groups.
        for (section, rows) in [
            (
                2,
                crate::sample_data::ATMOSPHERE_FIELDS.len() + sky_groups(FORM_ATMOSPHERE).len(),
            ),
            (
                4,
                crate::sample_data::SKY_LIGHT_FIELDS.len() + sky_groups(FORM_SKY_LIGHT).len(),
            ),
            (7, crate::sample_data::HLOD_FIELDS.len()),
            (3, 0),
        ] {
            let mut bench = FoldBench::new();
            // The scene and its background folded, the section looked at opened alone.
            for fold in [0, 1, section] {
                bench.folds.toggle(Fold {
                    panel,
                    section: fold,
                });
            }
            bench.paint(panel);
            assert_eq!(lines_of(&bench, section), rows, "section {section}");
        }
        let hlod = &FoldBench::new().inputs.forms[usize::from(FORM_HLOD)];
        assert_eq!(hlod.value(1), Some(FormValue::Span(0.0, 256.0)));
        assert_eq!(hlod.value(5), Some(FormValue::Span(2048.0, 4096.0)));
    }

    /// Each step of the history is a row of a list, as the web editor's: the step the scene stands
    /// on chosen, the others on the ground of the panel, and a name with no glyph starting at the
    /// padding of its row.
    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    #[test]
    fn each_step_of_the_history_is_a_row_of_a_list_the_step_stood_on_chosen() {
        use crate::history::Edit;
        let mut bench = FoldBench::new();
        let history = &mut bench.session.editor.history;
        for shown in [true, false, true] {
            history.record(Edit::Shown(EntityHandle::DANGLING, shown));
        }
        if let Some(edit) = history.undo() {
            history.undone(edit);
        }
        bench.paint(PanelId::History);
        let look = bench.inputs.look;
        let row = look.control;
        let Some(first) = (0..i64::from(BENCH.1)).find(|y| {
            (0..i64::from(BENCH.0)).any(|x| bench.canvas.pixel(x, *y) == Some(look.accent_soft))
        }) else {
            panic!("the step stood on chosen");
        };
        // The chosen ground is the second row's of three: a name over it and one under it, none
        // under that.
        let end = i64::from(BENCH.0) - 2 * look.row_padding;
        let chosen = |y: i64| bench.canvas.pixel(end, y) == Some(look.accent_soft);
        let written = |top: i64| {
            (top..top + row).any(|y| {
                (0..end).any(
                    |x| !matches!(bench.canvas.pixel(x, y), Some(ground) if ground == look.panel),
                )
            })
        };
        assert!(chosen(first + row / 2));
        assert!(!chosen(first - row / 2), "the first step");
        assert!(!chosen(first + row + row / 2), "the step undone");
        assert!(written(first - row), "the first step over it");
        assert!(written(first + row), "the step undone under it");
        assert!(!written(first + 2 * row), "three steps");
        let spec = TreeSpec {
            depth: 0,
            branch: None,
            icon: None,
            name: "",
            suffix: "",
            chosen: false,
            shown: None,
            greyed: false,
        };
        let line = Rect::new(0, 0, 400, 40);
        let name = t3dd_controls::widgets::TreeRow::name_rect(&look, line, &spec);
        assert_eq!(name.x, look.row_padding, "no room kept for a glyph");
        let glyphed = TreeSpec {
            icon: Some((Icon::Cube, None)),
            ..spec
        };
        let glyphed = t3dd_controls::widgets::TreeRow::name_rect(&look, line, &glyphed);
        assert!(glyphed.x > look.row_padding);
    }

    /// The history and the generation drawn scrolled as kept (`editor.scroll.move`): the history
    /// back from its end shows other steps, no further than its first; the generation scrolled
    /// down shows another image, no further down than its end.
    #[test]
    fn the_history_and_the_generation_are_drawn_scrolled_as_kept() {
        use crate::history::Edit;
        let mut bench = FoldBench::new();
        for shown in (0..200).map(|step| step % 2 == 0) {
            bench
                .session
                .editor
                .history
                .record(Edit::Shown(EntityHandle::DANGLING, shown));
        }
        let drawn = |bench: &mut FoldBench, panel: PanelId, lines: f32| {
            bench
                .session
                .editor
                .kept_mut(crate::command::Writ::for_tests())
                .scrolls[panel.rank()] = lines;
            // On a clean ground: a corner laid over what was there mixes with it.
            let (width, height) = (bench.canvas.width(), bench.canvas.height());
            bench
                .canvas
                .fill(0, 0, i64::from(width), i64::from(height), [0; 4]);
            bench.paint(panel);
            bench.canvas.bytes().to_vec()
        };
        let end = drawn(&mut bench, PanelId::History, 0.0);
        let back = drawn(&mut bench, PanelId::History, 20.0);
        assert!(end != back, "back from its end, other steps");
        let first = drawn(&mut bench, PanelId::History, 10_000.0);
        let past = drawn(&mut bench, PanelId::History, 20_000.0);
        let differ = first.iter().zip(&past).position(|(a, b)| a != b);
        assert!(
            differ.is_none(),
            "its first row: {differ:?} of {}",
            first.len()
        );
        let top = drawn(&mut bench, PanelId::Generation, 0.0);
        bench.scroll.offset = 3 * bench.inputs.look.control;
        let (width, height) = (bench.canvas.width(), bench.canvas.height());
        bench
            .canvas
            .fill(0, 0, i64::from(width), i64::from(height), [0; 4]);
        bench.paint(PanelId::Generation);
        assert!(
            bench.canvas.bytes() != top.as_slice(),
            "scrolled down, another image"
        );
    }

    /// The file browser narrower than its column of the folders, as a window shrunk to a few
    /// points makes it: in a list and in tiles it is drawn without a fault, the column yielding
    /// its room, and the list never wider than what is left.
    #[test]
    fn a_file_browser_narrower_than_its_column_of_folders_is_drawn_without_a_fault() {
        let mut bench = FoldBench::new();
        for grid in [false, true] {
            bench.inputs.files_grid = grid;
            for width in (0..=640).step_by(16) {
                bench.width = width;
                bench.paint(PanelId::Files);
                if let Some(list) = bench.ui.rect_of(Hit::FileList) {
                    assert!(list.w >= 0, "{grid} {width}: {list:?}");
                }
                if let Some(tree) = bench.ui.rect_of(Hit::Folders) {
                    assert!(tree.w >= 0, "{grid} {width}: {tree:?}");
                }
            }
        }
    }

    /// Every place that scrolls notes its end as drawn, which the command that scrolls it and the
    /// window bound it with: the lines of a panel laid whole end where their last line stands at
    /// the foot (not at the offset they were drawn at), the palette, the column of the folders and
    /// the list of the files (which shares its place with the tiles) each note theirs; a panel
    /// whose lines are cut knows none.
    #[test]
    fn every_place_that_scrolls_notes_its_end_as_drawn() {
        let mut bench = FoldBench::new();
        let unknown = 99.0;
        let files = PanelId::Files.rank();
        let folders = crate::session::FOLDERS_SCROLL;
        let palette = PanelId::Palette.rank();
        for place in [files, folders, palette] {
            bench.inputs.scroll_ends[place] = unknown;
        }
        bench.inputs.files_grid = false;
        bench.paint(PanelId::Files);
        bench.paint(PanelId::Palette);
        for place in [files, folders, palette] {
            let end = bench.inputs.scroll_ends[place];
            assert!(end.is_finite() && end != unknown, "{place}: {end}");
        }
        // The two folders of the bench fit: neither the list nor the column scrolls.
        assert_eq!(bench.inputs.scroll_ends[files], 0.0);
        assert_eq!(bench.inputs.scroll_ends[folders], 0.0);
        // The generation fits whole: drawn scrolled down, its end is still its top.
        let generation = PanelId::Generation.rank();
        bench.scroll.offset = 3 * bench.inputs.look.control;
        bench.paint(PanelId::Generation);
        assert_eq!(bench.inputs.scroll_ends[generation], 0.0);
        // Lowered under its lines, it is cut: no end known, whatever it noted before.
        bench.scroll.offset = 0;
        bench.height = 4 * bench.inputs.look.control;
        bench.paint(PanelId::Generation);
        assert_eq!(bench.inputs.scroll_ends[generation], f32::INFINITY);
    }

    /// The form of the parameters of the generation takes the pointer where it lays its prompt,
    /// and what is typed there arrives in it: Enter breaks a line and the edit goes on, Tab ends
    /// it.
    #[test]
    fn the_prompt_of_the_generation_takes_what_is_typed_where_its_form_lays_it() {
        use t3dd_controls::widgets::{Event, Key, Mods};
        let mut bench = FoldBench::new();
        let (rect, prompt, place) = bench.generation_prompt();
        let point = prompt.middle();
        assert_eq!(
            bench.ui.at(prompt.centre()),
            Some(Hit::Form(FORM_GENERATION))
        );
        let none = Mods::default();
        let mut give = |event| {
            give_form(&mut bench.inputs, &bench.text, place, (event, rect));
        };
        give(Event::Down(point, none));
        give(Event::Up(point, none));
        give(Event::Text("roc"));
        give(Event::Text("her"));
        give(Event::Key(Key::Enter, none));
        let form = &bench.inputs.forms[usize::from(FORM_GENERATION)];
        assert_eq!(form.value(0), Some(FormValue::Text("rocher\n")));
        assert!(form.breaks_lines(), "Enter broke a line, the edit goes on");
        give_form(
            &mut bench.inputs,
            &bench.text,
            place,
            (Event::Key(Key::Tab, none), rect),
        );
        let form = &bench.inputs.forms[usize::from(FORM_GENERATION)];
        assert_eq!(form.value(0), Some(FormValue::Text("rocher\n")));
        assert!(!form.breaks_lines(), "Tab ended the edit");
    }

    /// What a form holds is kept once final, whatever ended its edit (Tab, Enter that sends it,
    /// a press on another control that acts at once): every field that differs from what is kept
    /// is given to `editor.field.set`; the field still being typed is not, and what is kept
    /// already is not given again.
    #[test]
    fn a_value_of_a_form_is_kept_once_final_whatever_ended_its_edit() {
        use t3dd_controls::widgets::{Event, Mods};
        let mut bench = FoldBench::new();
        let (rect, prompt, place) = bench.generation_prompt();
        let none = Mods::default();
        let give = |bench: &mut FoldBench, event| {
            give_form(&mut bench.inputs, &bench.text, place, (event, rect));
        };
        give(&mut bench, Event::Down(prompt.middle(), none));
        give(&mut bench, Event::Up(prompt.middle(), none));
        give(&mut bench, Event::Text("Villain"));
        let nothing_kept: [(u8, usize, String); 0] = [];
        assert!(
            form_to_keep(&bench.inputs, FORM_GENERATION, &nothing_kept).is_empty(),
            "still typed: not kept yet"
        );
        // The field typed in is the one still given: what follows what is kept leaves it, and
        // asks no image for it (it drew an image at each one before).
        let form = &bench.inputs.forms[usize::from(FORM_GENERATION)];
        assert_eq!(form.editing(), Some(0));
        // A press on another line of the form ends the edit, whatever that line does.
        let below = (
            prompt.middle().0,
            (prompt.bottom() + bench.inputs.look.control) as f32,
        );
        give(&mut bench, Event::Down(below, none));
        give(&mut bench, Event::Up(below, none));
        let to_keep = form_to_keep(&bench.inputs, FORM_GENERATION, &nothing_kept);
        assert!(
            to_keep.contains(&("form.0.0".to_owned(), "Villain".to_owned())),
            "{to_keep:?}"
        );
        let kept = [(FORM_GENERATION, 0, "Villain".to_owned())];
        assert!(
            !form_to_keep(&bench.inputs, FORM_GENERATION, &kept)
                .iter()
                .any(|(field, _)| field == "form.0.0"),
            "kept already: not given again"
        );
        // Typed again, then given up (Escape) while a terminal wrote another value: the field
        // shows what is kept, and gives nothing over it.
        give(&mut bench, Event::Down(prompt.middle(), none));
        give(&mut bench, Event::Up(prompt.middle(), none));
        give(&mut bench, Event::Text("s"));
        let written = [(FORM_GENERATION, 0, "Hero".to_owned())];
        let intent = give_form(
            &mut bench.inputs,
            &bench.text,
            place,
            (Event::Key(t3dd_controls::widgets::Key::Escape, none), rect),
        );
        assert_eq!(intent, t3dd_controls::widgets::FormIntent::Cancelled(0));
        form_show_kept(&mut bench.inputs, FORM_GENERATION, (0, &written));
        let form = &bench.inputs.forms[usize::from(FORM_GENERATION)];
        assert_eq!(form.value(0), Some(FormValue::Text("Hero")));
        assert!(form_to_keep(&bench.inputs, FORM_GENERATION, &written).is_empty());
    }

    /// The button that generates fills the foot of the panel of generation, from one inset of its
    /// side to the other, as the web editor's.
    #[test]
    fn the_button_that_generates_fills_the_foot_of_its_panel() {
        let mut bench = FoldBench::new();
        bench.paint(PanelId::Generation);
        let control = bench.inputs.look.control;
        let inset = bench.inputs.look.field_padding;
        // The foot: the last line of a control and its two insets of the panel.
        let mut found = None;
        for y in (0..i64::from(BENCH.1)).rev() {
            let row: Vec<i64> = (0..i64::from(BENCH.0))
                .filter(|x| matches!(bench.ui.at((*x as f64, y as f64)), Some(Hit::Inert(_))))
                .collect();
            if let (Some(first), Some(last)) = (row.first(), row.last()) {
                found = Some((*first, *last + 1, y));
                break;
            }
        }
        let Some((left, right, _)) = found else {
            panic!("the button that generates drawn");
        };
        let panel = bench.width;
        assert!(
            right - left >= panel - 2 * inset - control,
            "{left}..{right} of {panel}"
        );
        assert!(left <= 2 * inset, "{left}");
    }

    /// Each part of the sky switched on ends on its groups, as the web editor's: each a head of
    /// its own title under the last line of the part, folded, greyed, taking nothing (a click
    /// opens none), a rule between two, none above the first.
    #[test]
    fn a_part_of_the_sky_ends_on_its_groups_folded_greyed_and_shut() {
        let panel = PanelId::Properties;
        let mut bench = FoldBench::new();
        // The scene and its background folded, the atmosphere (on) opened alone.
        for fold in [0, 1, 2] {
            bench.folds.toggle(Fold {
                panel,
                section: fold,
            });
        }
        bench.paint(panel);
        let head = |bench: &FoldBench, section| {
            bench
                .ui
                .rect_of(Hit::Fold(Fold { panel, section }))
                .map(|rect| rect.y)
        };
        // Atmosphere open: its last line, then its three groups before the head of the sun.
        let (Some(top), Some(bottom)) = (head(&bench, 2), head(&bench, 3)) else {
            panic!("the atmosphere and the sun drawn");
        };
        let control = bench.inputs.look.control;
        let groups = sky_groups(FORM_ATMOSPHERE);
        let middle = f64::from(BENCH.0) / 2.0;
        // Each says, after « Not developed yet », what it holds: the web editor's sentence under
        // its open head.
        for (rank, (_, help)) in groups.iter().enumerate() {
            let rank = i64::try_from(rank).unwrap_or(i64::MAX);
            let count = i64::try_from(groups.len()).unwrap_or(i64::MAX);
            let y = bottom - (count - rank) * control + control / 2;
            assert!(y > top);
            assert_eq!(
                bench.ui.at((middle, y as f64)).map(|hit| match hit {
                    Hit::Unbuilt(_, said) => said,
                    _ => None,
                }),
                Some(Some(*help)),
                "group {rank} of the atmosphere greyed, shut, saying what it holds"
            );
        }
        // Every group of every part says it in every language, and no two alike.
        let helps: Vec<_> = SKY_GROUPS
            .iter()
            .flat_map(|(_, groups)| groups.iter().map(|(_, help)| *help))
            .collect();
        for language in (0..).map_while(Language::from_rank) {
            for help in &helps {
                assert!(!help.text(language).is_empty(), "{help:?} in {language:?}");
            }
            let mut texts: Vec<_> = helps.iter().map(|help| help.text(language)).collect();
            texts.sort_unstable();
            texts.dedup();
            assert_eq!(texts.len(), helps.len(), "{language:?}");
        }
        // Each group's title in the language of the window, in the web editor's order.
        let listed: Vec<_> = unbuilt_fields(Language::French)
            .filter(|(_, part, _)| *part == Label::SectionAtmosphere.text(Language::French))
            .map(|(_, _, name)| name)
            .collect();
        assert!(
            listed.ends_with(&["Composition de l’air", "Planète", "Rendu"]),
            "{listed:?}"
        );
        assert_eq!(sky_groups(FORM_CLOUDS).len(), 7);
        assert!(sky_groups(FORM_WORLD).is_empty());
    }

    /// Each line of the HLOD, as the web editor's: its tooltip says what it does after « Not
    /// developed yet »; each stage reads « from [..] m to [..] m » and has its eye at its end.
    #[test]
    fn the_lines_of_the_hlod_say_what_they_do_and_each_stage_has_its_unit_and_its_eye() {
        let panel = PanelId::Properties;
        let mut bench = FoldBench::new();
        for fold in [0, 1, 7] {
            bench.folds.toggle(Fold {
                panel,
                section: fold,
            });
        }
        bench.paint(panel);
        let middle = f64::from(BENCH.0) / 2.0;
        let mut helps = Vec::new();
        for y in 0..i64::from(BENCH.1) {
            if let Some(Hit::Unbuilt(_, help)) = bench.ui.at((middle, y as f64))
                && helps.last() != Some(&help)
            {
                helps.push(help);
            }
        }
        let wanted = [
            Label::HlodExpertHelp,
            Label::HlodObjectHelp,
            Label::HlodGroupedHelp,
            Label::HlodNearHelp,
            Label::HlodMediumHelp,
            Label::HlodFarHelp,
            Label::HlodForeverHelp,
        ];
        assert!(
            helps.windows(wanted.len()).any(|run| run
                .iter()
                .zip(wanted)
                .all(|(help, label)| *help == Some(label))),
            "{helps:?}"
        );
        let (fields, count) = form_fields(FORM_HLOD, Language::French);
        for field in &fields[..count] {
            match field.kind {
                FormKind::Span(_, words) => {
                    assert_eq!(words, ["de", "à", "m"]);
                    assert_eq!(field.tool, Some(Icon::Eye));
                }
                _ => assert_eq!(field.tool, None, "{}", field.name),
            }
        }
    }

    /// A field that writes its unit after its value (`sample_data::measured`, a span, a line of
    /// example of a unit) has no unit in its name, in any language: the unit is said at one place,
    /// the field (`009-editeur`). A name that ends between brackets is refused, but for
    /// the words that say what the line is about, not its unit (« Erreur à l’écran (LOD) »).
    /// Fault caught: « Walk (m/s) » beside a field that writes « m/s », « RAM Budget (MB) »
    /// beside one that writes « MiB ».
    #[test]
    fn a_field_that_writes_its_unit_has_none_in_its_name() {
        /// Fixed (structure): the words between brackets that end a name and say what the line is
        /// about: the level of detail.
        const ABOUT: [&str; 1] = ["(LOD)"];
        let measured_forms = (0..=u8::MAX)
            .flat_map(form_rows)
            .filter_map(|(name, kind, ..)| match kind {
                FormKind::Number(spec) if !spec.unit.is_empty() => Some(*name),
                FormKind::Span(..) => Some(*name),
                _ => None,
            });
        let measured_rows = crate::sample_data::ROWS
            .iter()
            .filter_map(|row| match row.kind {
                crate::sample_data::Kind::Number { unit, .. }
                    if !unit.words(Language::English).is_empty() =>
                {
                    Some(row.title)
                }
                _ => None,
            });
        let names: Vec<Label> = measured_forms.chain(measured_rows).collect();
        assert!(
            names.len() > 40,
            "the fields that write a unit: {}",
            names.len()
        );
        for name in names {
            for language in (0..crate::labels::LANGUAGE_COUNT).filter_map(Language::from_rank) {
                let words = name.text(language);
                assert!(
                    ABOUT.iter().any(|about| words.ends_with(about))
                        || (!words.ends_with(')') && !words.ends_with('）')),
                    "{name:?} in {language:?} says its unit, which its field writes: {words}"
                );
            }
        }
    }

    /// Each line of a part of the sky says what it does, as the web editor's tooltip of its line,
    /// in every language: none is left without its words.
    #[test]
    fn each_line_of_the_sky_says_what_it_does_in_every_language() {
        for place in [
            FORM_ATMOSPHERE,
            FORM_SUN,
            FORM_SKY_LIGHT,
            FORM_FOG,
            FORM_CLOUDS,
        ] {
            for (name, ..) in form_rows(place) {
                let help = form_help(place, *name);
                assert!(help.is_some(), "{place} {name:?}");
                for language in (0..).map_while(Language::from_rank) {
                    let words = help.map_or("", |help| help.text(language));
                    assert!(!words.is_empty(), "{place} {name:?} {language:?}");
                }
            }
        }
    }

    /// Each line of the quality of the rendering the editor cannot apply yet says what it does,
    /// as the web editor's tooltip of its line, after « Not developed yet »: where the settings are
    /// written, the measure of the graphics card, the mode, the scale, the adaptation.
    #[test]
    fn each_line_of_the_quality_says_what_it_does() {
        let mut bench = FoldBench::new();
        bench.paint(PanelId::Quality);
        let mut helps = Vec::new();
        for y in 0..i64::from(BENCH.1) {
            for x in (0..i64::from(BENCH.0)).step_by(10) {
                if let Some(Hit::Unbuilt(_, Some(help))) = bench.ui.at((x as f64, y as f64))
                    && !helps.contains(&help)
                {
                    helps.push(help);
                }
            }
        }
        let wanted = [
            Label::QualityScopeHelp,
            Label::QualityBenchmarkHelp,
            Label::QualityModeHelp,
            Label::QualityScaleHelp,
            Label::QualityDynamicHelp,
        ];
        assert_eq!(helps, wanted);
        for language in (0..).map_while(Language::from_rank) {
            for help in wanted {
                assert!(!help.text(language).is_empty(), "{help:?} in {language:?}");
            }
        }
    }

    /// The name of the entity chosen is a field of text one types in, holding its name; a name
    /// being typed is not put back by the name the entity still has.
    #[test]
    fn the_name_of_the_entity_chosen_is_a_field_that_holds_its_name() {
        let mut bench = FoldBench::new();
        bench.choose_shaped();
        bench.paint(PanelId::Properties);
        assert!(
            bench.ui.rect_of(Hit::EntityName).is_some(),
            "the name drawn as a field"
        );
        let name = bench.inputs.entity_name.text().to_owned();
        assert!(!name.is_empty(), "it holds the name of the entity");
        assert!(bench.inputs.can_type(Hit::EntityName));
        bench.inputs.start_typing(
            Hit::EntityName,
            false,
            &t3dd_controls::widgets::NumberSpec::new(0.1, 2),
        );
        bench.inputs.entity_name.replace("Typed");
        bench.paint(PanelId::Properties);
        assert_eq!(bench.inputs.entity_name.text(), "Typed");
    }

    /// While a world is being made, the name, the position and the colour of the entity chosen,
    /// the rows of the history and the eyes of the tree are greyed, their tooltip saying why, and take no typing:
    /// their commands would refuse them. Made, they play again.
    #[test]
    fn what_edits_the_entity_or_goes_through_the_history_waits_for_a_world_being_made() {
        let mut bench = FoldBench::new();
        let entity = bench.choose_shaped();
        bench
            .session
            .editor
            .history
            .record(crate::history::Edit::Shown(entity, true));
        let refused = Hit::Refused(Label::RefusedMaking);
        for making in [Some(1), None] {
            bench.session.editor.making = making;
            bench.paint(PanelId::Properties);
            let waits = making.is_some();
            assert_eq!(bench.ui.rect_of(Hit::EntityName).is_none(), waits);
            assert_eq!(
                bench.ui.rect_of(Hit::Colour(ENTITY_COLOUR)).is_none(),
                waits
            );
            assert_eq!(bench.ui.rect_of(refused).is_some(), waits);
            assert_eq!(bench.inputs.can_type(Hit::EntityName), !waits);
            assert_eq!(bench.inputs.can_type(Hit::Colour(ENTITY_COLOUR)), !waits);
            assert_eq!(bench.inputs.vector_live(VECTOR_POSITION), !waits);
            bench.paint(PanelId::History);
            let go = Hit::Act(Action::HistoryGo(0));
            assert_eq!(bench.ui.rect_of(go).is_none(), waits, "{making:?}");
            assert_eq!(bench.ui.rect_of(refused).is_some(), waits);
            // The eyes of the tree say why over them.
            bench.paint(PanelId::SceneTree);
            assert_eq!(bench.ui.rect_of(refused).is_some(), waits, "an eye");
        }
    }

    /// The colour of an entity is its own, with no default: its line has no button that puts one
    /// back, nothing at all past its field.
    #[test]
    fn a_value_with_no_default_has_no_button_that_puts_one_back() {
        let mut bench = FoldBench::new();
        bench.choose_shaped();
        bench.paint(PanelId::Properties);
        let Some(field) = bench.ui.rect_of(Hit::Colour(0)) else {
            panic!("the colour of the entity drawn");
        };
        let y = field.centre().1;
        for x in field.right()..i64::from(BENCH.0) {
            assert_eq!(bench.ui.at((x as f64, y)), None, "past the field at {x}");
        }
        assert_eq!(
            COLOUR_DEFAULTS[1].map(crate::theme::Ink::pixel),
            Some(theme::chart().viewport)
        );
    }

    /// The height of a panel lower than its lines, in pixels.
    const LOW: i64 = 600;

    /// Scrolled down step by step until it stops, a panel lower than its lines shows its last
    /// one: the wheel stops only once the end of its lines is in view, never a line short of it,
    /// whatever its last line is (a file, a row of three values, a form).
    #[test]
    fn a_panel_scrolled_to_its_end_shows_its_last_line() {
        let cases = [
            (PanelId::GameSetup, false),
            (PanelId::Properties, false),
            (PanelId::Properties, true),
            (PanelId::Quality, false),
        ];
        for (panel, entity) in cases {
            let mut bench = FoldBench::new();
            if entity {
                bench.choose_shaped();
            }
            bench.height = LOW;
            // Shorter than a line, as the wheel steps.
            let step = 16;
            let mut steps = 0;
            loop {
                bench.paint(panel);
                if !bench.scroll_of(panel).by(-step) {
                    break;
                }
                steps += 1;
                assert!(steps < 2000, "{panel:?} stops scrolling");
            }
            assert!(steps > 0, "{panel:?} is lower than its lines");
            // As far down, the panel taller: nothing of it lies under where it ended.
            bench.height = i64::from(BENCH.1);
            bench.paint(panel);
            let x = (bench.width / 2) as f64;
            for y in LOW..bench.height {
                let below = bench.ui.at((x, y as f64));
                assert_eq!(below, None, "{panel:?}, an entity {entity}: a line at {y}");
            }
        }
    }

    /// A panel scrolled moves each of its lines by as much: a note passing its top keeps the gap
    /// under it, and nothing under it jumps.
    #[test]
    fn a_panel_scrolled_moves_every_line_by_as_much() {
        let mut bench = FoldBench::new();
        let panel = PanelId::Quality;
        bench.paint(panel);
        let lists: Vec<(u8, Rect)> = (0..u8::try_from(LISTS).unwrap_or(u8::MAX))
            .filter_map(|place| Some((place, bench.ui.rect_of(Hit::List(place))?)))
            .collect();
        let lowest = lists.iter().map(|(_, at)| at.y).max();
        assert!(lowest.is_some(), "lists in {panel:?}");
        for offset in (1..lowest.unwrap_or(0)).step_by(7) {
            bench.scroll_of(panel).offset = offset;
            bench.paint(panel);
            for &(place, at) in &lists {
                if let Some(now) = bench.ui.rect_of(Hit::List(place)) {
                    assert_eq!(now.y, at.y - offset, "list {place} scrolled by {offset}");
                }
            }
        }
    }

    /// A note passing the top of its panel is still drawn, what is left of it: no band left empty
    /// while it leaves, and nothing of it over the head.
    #[test]
    fn a_note_passing_the_top_is_drawn_cut() {
        let mut bench = FoldBench::new();
        let panel = PanelId::Quality;
        bench.paint(panel);
        let look = bench.inputs.look;
        let first = quality_settings(QUALITY_GROUPS).start;
        let Some(line) = bench.ui.rect_of(Hit::List(first)) else {
            panic!("the first line of the groups of {panel:?}");
        };
        // The note of the groups lies over their first line, the gap of a line between.
        let words = Label::QualityGroupsHint.text(Language::French);
        let inset = theme::px(theme::chart().inset, look.scale);
        let height =
            t3dd_controls::widgets::about_height(&bench.text, bench.width - 2 * inset, words);
        let top = line.y - theme::px(theme::chart().gap, look.scale) - height;
        let area = t3dd_controls::widgets::PanelHead::height(&look);
        // The head within its round corners, which blend over what the canvas held.
        let across = bench.width - inset;
        let head_of = |canvas: &t3dd_controls::canvas::Canvas| -> Vec<_> {
            (area / 2..area)
                .flat_map(|y| (inset..across).map(move |x| canvas.pixel(x, y)))
                .collect()
        };
        let head = head_of(&bench.canvas);
        bench.scroll_of(panel).offset = top + height / 2 - area;
        bench.paint(panel);
        let kept = head == head_of(&bench.canvas);
        assert!(kept, "nothing of the note over the head");
        let ground = bench.canvas.pixel(inset, area);
        let inked = (area..area + height / 2)
            .any(|y| (inset..bench.width - inset).any(|x| bench.canvas.pixel(x, y) != ground));
        assert!(inked, "what is left of the note is drawn under the head");
    }

    /// A search of the tree of the scene walks the world once, then again only when something it
    /// read changed: its words, the world, a name; painted again, it walks nothing.
    #[test]
    fn a_search_of_the_tree_walks_the_world_only_when_what_it_read_changed() {
        let mut bench = FoldBench::new();
        let panel = PanelId::SceneTree;
        let place = crate::ui::search_of(panel).map(usize::from);
        let Some(filter) = place.and_then(|place| {
            bench
                .session
                .editor
                .kept_mut(crate::command::Writ::for_tests())
                .filters
                .get_mut(place)
        }) else {
            panic!("the search of the tree");
        };
        filter.push('e');
        bench.paint(panel);
        let walked = bench.session.swarm.visits;
        assert!(walked > 0, "walked for the words");
        assert!(bench.rows.count() > 1, "found entities");
        bench.paint(panel);
        bench.paint(panel);
        assert_eq!(bench.session.swarm.visits, walked, "nothing changed");
        let Some(entity) = bench.rows.entity(1) else {
            panic!("the first row read");
        };
        let Some(naming) = bench.session.names.naming("Zeta") else {
            panic!("a name given");
        };
        assert!(bench.session.swarm.name(entity, naming));
        bench.paint(panel);
        assert_eq!(bench.session.swarm.visits, walked + 1, "a name given");
        bench.paint(panel);
        assert_eq!(bench.session.swarm.visits, walked + 1);
        if let Some(filter) = place.and_then(|place| {
            bench
                .session
                .editor
                .kept_mut(crate::command::Writ::for_tests())
                .filters
                .get_mut(place)
        }) {
            filter.push('t');
        }
        bench.paint(panel);
        let again = bench.session.swarm.visits;
        assert!(again > walked + 1, "other words");
        assert_eq!(bench.rows.count(), 2, "the name given alone holds « et »");
        bench.paint(panel);
        assert_eq!(bench.session.swarm.visits, again);
    }

    /// The template chosen in a library stays the one chosen whatever its search shows: its tile
    /// is where the search puts it, none when the search hides it, and a click on a tile chooses
    /// the template of that tile.
    #[test]
    fn a_search_of_the_library_never_makes_another_template_chosen() {
        let language = Language::French;
        let kind = (0..LIBRARY_KIND_COUNT)
            .find(|kind| NEW_KINDS[*kind].templates.len() > 2)
            .unwrap_or(0);
        let templates = &NEW_KINDS[kind].templates;
        assert!(templates.len() > 2, "a kind with three templates");
        let view = LibraryView {
            kind,
            template: Some(2),
            ..LibraryView::default()
        };
        assert_eq!(library_tile(&view, "", language), Some(2));
        let name = templates[2].text(language);
        let alone = library_found(kind, name, language).count();
        let tile = library_tile(&view, name, language);
        let shown = tile.is_some_and(|tile| tile < alone);
        assert!(shown, "shown, where the search puts it");
        assert_eq!(library_template(&view, tile, (name, language)), Some(2));
        assert_eq!(library_tile(&view, "zzzz", language), None, "hidden");
        let first = templates[0].text(language);
        let shown = library_tile(&view, first, language);
        assert!(shown.is_none() || library_template(&view, shown, (first, language)) == Some(2));
    }

    #[test]
    fn every_form_has_its_fields_and_room_for_them() {
        for place in 0..u8::try_from(crate::ui::FORMS).unwrap_or(u8::MAX) {
            let rows = form_rows(place);
            assert!(!rows.is_empty(), "form {place}");
            assert!(rows.len() <= FORM_FIELDS_MOST, "form {place}");
            let (fields, count) = form_fields(place, Language::French);
            assert_eq!(count, rows.len());
            assert!(fields[..count].iter().all(|field| !field.name.is_empty()));
        }
    }
}
