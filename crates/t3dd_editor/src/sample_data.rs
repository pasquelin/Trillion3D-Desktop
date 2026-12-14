//! The sample data of the window of settings, in one place: the lines whose setting the engine
//! does not declare yet (the language, the appearance, the quality, the sound…), with their
//! values of example; the accounts of the keys of services; the devices. A panel never writes a
//! value of example itself: it reads this table, and the commands `editor.sample.*` change the
//! values here as they change the engine's settings in its registry.

use crate::labels::{Label, Language, SymbolUnit, words_of_unit};
use t3dd_controls::canvas::{Pixel, rgb};
use t3dd_controls::settings::TextValues;
use t3dd_reflect::Unit;
use t3dd_settings::SettingValue;

use crate::command::Rgb;
use crate::settings::ReduceMotion;

/// The pages of the window of settings, in the order of its list (the editor of the style's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageId {
    General,
    Appearance,
    Account,
    Project,
    Quality,
    Rendering,
    World,
    Physics,
    Audio,
    Debug,
    Compiler,
    Three,
    Input,
    Shortcuts,
    Mcp,
}

/// Fixed (structure): the groups of the rendering, each a section of the page « Rendu ».
pub(crate) const RENDER_GROUPS: [Label; 9] = [
    Label::GroupViewDistance,
    Label::GroupEdgeSmoothing,
    Label::GroupImageEffects,
    Label::GroupShadows,
    Label::GroupTextures,
    Label::GroupEffects,
    Label::GroupFoliage,
    Label::GroupIndirectLight,
    Label::GroupSky,
];

/// A choice of a list: words of the table, or a name that names itself (a language).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    Word(Label),
    Name(&'static str),
}

impl Choice {
    /// Its words in `language`: those of the table, or the name itself.
    pub(crate) fn text(self, language: Language) -> &'static str {
        match self {
            Self::Word(label) => label.text(language),
            Self::Name(name) => name,
        }
    }
}

/// What a line of example holds, and so the control that sets it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    /// A switch.
    Toggle,
    /// One of these.
    Choice(&'static [Choice]),
    /// A number within bounds, of a step and decimals, and the unit its field writes after it.
    Number {
        min: f64,
        max: f64,
        step: f64,
        decimals: usize,
        unit: SampleUnit,
    },
    /// A number on a slider.
    Slider { min: f64, max: f64, step: f64 },
    /// A text.
    Text,
    /// A color.
    Color,
    /// A button that acts (it has no value): its words.
    Action(Label),
}

/// The unit a number of example is written in, declared with its line, never in the words that
/// explain it: a unit of the closed list of the schemas, written in the words the engine's settings
/// get ([`words_of_unit`]), or the mebibytes a pool of memory is set in, which that list does not
/// hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SampleUnit {
    /// A unit of the schemas (`Unit::None`: none written).
    Declared(Unit),
    /// Mebibytes.
    Mebibytes,
}

impl SampleUnit {
    /// Its words in `language`, as the field writes them after its value.
    pub(crate) fn words(self, language: Language) -> &'static str {
        match self {
            Self::Declared(unit) => words_of_unit(unit, language),
            Self::Mebibytes => Label::UnitMebibyte.text(language),
        }
    }
}

/// A value of example.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Bool(bool),
    Choice(u16),
    Number(f64),
    Text(String),
    Color(Pixel),
    /// A button: no value.
    None,
}

/// A line of example: its page, its name for the commands, its words, its control, its default.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SampleRow {
    pub(crate) page: PageId,
    pub(crate) name: &'static str,
    pub(crate) title: Label,
    pub(crate) help: Option<Label>,
    pub(crate) kind: Kind,
    pub(crate) default: Initial,
}

/// The default of a line of example (a text without its storage).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Initial {
    Bool(bool),
    Choice(u16),
    Number(f64),
    Text(&'static str),
    Color(Pixel),
    None,
}

impl Initial {
    /// As a value.
    pub(crate) fn value(self) -> Value {
        match self {
            Self::Bool(on) => Value::Bool(on),
            Self::Choice(rank) => Value::Choice(rank),
            Self::Number(number) => Value::Number(number),
            Self::Text(text) => Value::Text(text.to_owned()),
            Self::Color(color) => Value::Color(color),
            Self::None => Value::None,
        }
    }

    /// Whether `value` is this default, compared where it lies: a text is not copied.
    pub(crate) fn is(self, value: &Value) -> bool {
        match (self, value) {
            (Self::Bool(on), Value::Bool(now)) => on == *now,
            (Self::Choice(rank), Value::Choice(now)) => rank == *now,
            (Self::Number(number), Value::Number(now)) => number == *now,
            (Self::Text(text), Value::Text(now)) => text == now,
            (Self::Color(color), Value::Color(now)) => color == *now,
            (Self::None, Value::None) => true,
            _ => false,
        }
    }
}

const LANGUAGES: &[Choice] = &[
    Choice::Word(Label::ChoiceSystem),
    Choice::Name("Français"),
    Choice::Name("English"),
    Choice::Name("Deutsch"),
    Choice::Name("Español"),
    Choice::Name("हिन्दी"),
    Choice::Name("Bahasa Indonesia"),
    Choice::Name("Italiano"),
    Choice::Name("日本語"),
    Choice::Name("한국어"),
    Choice::Name("Português"),
    Choice::Name("Русский"),
    Choice::Name("Türkçe"),
    Choice::Name("Tiếng Việt"),
    Choice::Name("中文"),
    Choice::Name("العربية"),
];
const THEMES: &[Choice] = &[
    Choice::Word(Label::ChoiceDark),
    Choice::Word(Label::ChoiceLight),
    Choice::Word(Label::ChoiceSystem),
];
const DENSITIES: &[Choice] = &[
    Choice::Word(Label::ChoiceComfortable),
    Choice::Word(Label::ChoiceCompact),
];
const PRESETS: &[Choice] = &[
    Choice::Word(Label::LevelAuto),
    Choice::Word(Label::LevelSmooth),
    Choice::Word(Label::LevelBalanced),
    Choice::Word(Label::LevelFine),
    Choice::Word(Label::LevelMax),
    Choice::Word(Label::LevelCinematic),
];
const LEVELS: &[Choice] = &[
    Choice::Word(Label::LevelPreset),
    Choice::Word(Label::LevelSmooth),
    Choice::Word(Label::LevelBalanced),
    Choice::Word(Label::LevelFine),
    Choice::Word(Label::LevelMax),
    Choice::Word(Label::LevelCinematic),
];
const COUNTS: &[Choice] = &[
    Choice::Word(Label::SoundNoLimit),
    Choice::Name("8"),
    Choice::Name("16"),
    Choice::Name("32"),
    Choice::Name("64"),
];
const RULES: &[Choice] = &[
    Choice::Word(Label::RulePreventNew),
    Choice::Word(Label::RuleStopOldest),
    Choice::Word(Label::RuleStopQuietest),
];
const VIEWS: &[Choice] = &[Choice::Word(Label::ViewBeauty)];
const SCHEMES: &[Choice] = &[
    Choice::Word(Label::NavStudio),
    Choice::Word(Label::NavBlender),
    Choice::Word(Label::NavUnity),
    Choice::Word(Label::NavRoblox),
    Choice::Word(Label::NavCustom),
];
const ORBITS: &[Choice] = &[
    Choice::Word(Label::OrbitLeftAlt),
    Choice::Word(Label::OrbitLeft),
    Choice::Word(Label::OrbitMiddle),
];
const FLIES: &[Choice] = &[
    Choice::Word(Label::FlyAnyButton),
    Choice::Word(Label::FlyRightButton),
    Choice::Word(Label::FlyAlways),
];

/// The accent of the chart, the default of the color of the accent.
const ACCENT: Pixel = t3dd_controls::canvas::rgb_word(t3dd_controls::theme::ACCENT);

/// The name of the line of the size of the text, which the text of the interface follows.
const TEXT_SIZE: &str = "appearance.font_scale";

/// The slider of the line « Text size »: the bounds of the setting `controls.text.scale`, and
/// as its step the default of `controls.text.scale_step`, which the window replaces by the step
/// the registry holds each time it reads the line.
const TEXT_SIZE_SLIDER: Kind = {
    let range = TextValues::SCALE_RANGE;
    Kind::Slider {
        min: *range.start() as f64,
        max: *range.end() as f64,
        step: TextValues::SCALE_STEP_DEFAULT as f64,
    }
};

const fn row(
    page: PageId,
    name: &'static str,
    (title, help): (Label, Option<Label>),
    kind: Kind,
    default: Initial,
) -> SampleRow {
    SampleRow {
        page,
        name,
        title,
        help,
        kind,
        default,
    }
}

const fn number((min, max): (f64, f64), step: f64, decimals: usize, unit: SampleUnit) -> Kind {
    Kind::Number {
        min,
        max,
        step,
        decimals,
        unit,
    }
}

/// A unit of the schemas, for a line of example.
const fn declared(unit: Unit) -> SampleUnit {
    SampleUnit::Declared(unit)
}

/// Fixed (format): the hexadecimal digits of a colour written `#RRGGBB`.
const HEX_DIGITS: usize = 6;

/// The line of the language of the window.
pub(crate) const LANGUAGE_ROW: &str = "general.language";

/// The setting of the language of the window, the one the line of the language writes.
pub(crate) const LANGUAGE_SETTING: &str = "editor.language";

/// How a line shows the value of the setting it writes.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Mirror {
    /// A language, by its rank among the languages after « the system's », the setting by its
    /// code (empty: the system's).
    Language,
    /// A choice, of the same ranks as the setting's.
    Choice,
    /// A switch the setting holds as a choice: on and off set by hand; the line shows what holds.
    Motion,
    /// A colour, the setting a word `0xRRGGBB`.
    Color,
    /// A number, the setting's.
    Number,
}

/// The lines of example that write a setting of the editor or of the controls and show what it
/// holds: the setting is the one source, the line its face (`Samples::setting_words`,
/// `Samples::mirror`).
pub(crate) const MIRRORED: &[(&str, &str, Mirror)] = &[
    (LANGUAGE_ROW, LANGUAGE_SETTING, Mirror::Language),
    ("appearance.theme", "editor.look.theme", Mirror::Choice),
    ("appearance.density", "editor.look.density", Mirror::Choice),
    ("appearance.accent", "controls.look.accent", Mirror::Color),
    (
        "appearance.reduce_motion",
        "editor.look.reduce_motion",
        Mirror::Motion,
    ),
    (
        "view.handle_size",
        "editor.chart.handle_size",
        Mirror::Number,
    ),
];

/// Fixed (structure): data of example: the lines of example, page by page, in the order the window shows them.
#[rustfmt::skip]
pub(crate) static ROWS: &[SampleRow] = &[
    row(PageId::General, LANGUAGE_ROW, (Label::RowLanguage, Some(Label::RowLanguageHelp)), Kind::Choice(LANGUAGES), Initial::Choice(0)),
    row(PageId::General, "general.autosave", (Label::RowAutosave, Some(Label::RowAutosaveHelp)), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Appearance, "appearance.theme", (Label::RowTheme, Some(Label::RowThemeHelp)), Kind::Choice(THEMES), Initial::Choice(0)),
    row(PageId::Appearance, "appearance.density", (Label::RowDensity, Some(Label::RowDensityHelp)), Kind::Choice(DENSITIES), Initial::Choice(0)),
    row(PageId::Appearance, "appearance.accent", (Label::RowAccent, Some(Label::RowAccentHelp)), Kind::Color, Initial::Color(ACCENT)),
    row(PageId::Appearance, TEXT_SIZE,(Label::RowFontScale, Some(Label::RowFontScaleHelp)), TEXT_SIZE_SLIDER, Initial::Number(TextValues::SCALE_DEFAULT as f64)),
    row(PageId::Appearance, "appearance.reduce_motion", (Label::RowReduceMotion, Some(Label::RowReduceMotionHelp)), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Project, "project.title", (Label::RowProjectName, Some(Label::RowProjectNameHelp)), Kind::Text, Initial::Text(PROJECT_NAME)),
    row(PageId::Project, "project.summary", (Label::RowProjectSummary, Some(Label::RowProjectSummaryHelp)), Kind::Text, Initial::Text("")),
    row(PageId::Quality, "quality.preset", (Label::RowQualityPreset, Some(Label::RowQualityPresetHelp)), Kind::Choice(PRESETS), Initial::Choice(0)),
    row(PageId::Quality, "quality.view_distance", (Label::QualityViewDistance, Some(Label::QualityViewDistanceHelp)), Kind::Choice(LEVELS), Initial::Choice(0)),
    row(PageId::Quality, "quality.edge_smoothing", (Label::QualityEdgeSmoothing, Some(Label::QualityEdgeSmoothingHelp)), Kind::Choice(LEVELS), Initial::Choice(0)),
    row(PageId::Quality, "quality.image_effects", (Label::QualityImageEffects, Some(Label::QualityImageEffectsHelp)), Kind::Choice(LEVELS), Initial::Choice(0)),
    row(PageId::Quality, "quality.shadows", (Label::QualityShadows, Some(Label::QualityShadowsHelp)), Kind::Choice(LEVELS), Initial::Choice(0)),
    row(PageId::Quality, "quality.textures", (Label::QualityTextures, Some(Label::QualityTexturesHelp)), Kind::Choice(LEVELS), Initial::Choice(0)),
    row(PageId::Quality, "quality.effects", (Label::QualityEffects, Some(Label::QualityEffectsHelp)), Kind::Choice(LEVELS), Initial::Choice(0)),
    row(PageId::Quality, "quality.foliage", (Label::QualityFoliage, Some(Label::QualityFoliageHelp)), Kind::Choice(LEVELS), Initial::Choice(0)),
    row(PageId::Quality, "quality.indirect_light", (Label::QualityIndirectLight, Some(Label::QualityIndirectLightHelp)), Kind::Choice(LEVELS), Initial::Choice(0)),
    row(PageId::World, "world.geometry_pool", (Label::RowGeometryPool, Some(Label::RowGeometryPoolHelp)), number((0.0, 4096.0), 16.0, 0, SampleUnit::Mebibytes), Initial::Number(512.0)),
    row(PageId::World, "world.texture_pool", (Label::RowTexturePool, Some(Label::RowTexturePoolHelp)), number((0.0, 4096.0), 16.0, 0, SampleUnit::Mebibytes), Initial::Number(256.0)),
    row(PageId::World, "world.temporal_antialiasing", (Label::RowTemporalAa, Some(Label::RowTemporalAaHelp)), Kind::Toggle, Initial::Bool(true)),
    row(PageId::World, "world.pixel_error", (Label::RowPixelError, Some(Label::RowPixelErrorHelp)), number((0.1, 8.0), 0.1, 1, declared(Unit::Pixel)), Initial::Number(1.0)),
    row(PageId::Physics, "physics.simulation_range", (Label::RowSimulationRange, Some(Label::RowSimulationRangeHelp)), number((0.0, 10_000.0), 1.0, 0, declared(Unit::Meter)), Initial::Number(500.0)),
    row(PageId::Physics, "physics.step", (Label::RowPhysicsStep, Some(Label::RowPhysicsStepHelp)), number((0.001, 0.1), 0.001, 4, declared(Unit::Second)), Initial::Number(0.0167)),
    row(PageId::Physics, "physics.restitution_threshold", (Label::RowRestitution, Some(Label::RowRestitutionHelp)), number((0.0, 10.0), 0.1, 2, declared(Unit::MeterPerSecondSquared)), Initial::Number(1.0)),
    row(PageId::Physics, "physics.penetration_slop", (Label::RowPenetration, Some(Label::RowPenetrationHelp)), number((0.0, 0.1), 0.001, 3, declared(Unit::Meter)), Initial::Number(0.005)),
    row(PageId::Audio, "audio.master.volume", (Label::SoundMasterVolume, Some(Label::SoundMasterVolumeHelp)), Kind::Slider { min: 0.0, max: 1.0, step: 0.01 }, Initial::Number(1.0)),
    row(PageId::Audio, "audio.master.count", (Label::SoundMasterCount, Some(Label::SoundMasterCountHelp)), Kind::Choice(COUNTS), Initial::Choice(3)),
    row(PageId::Audio, "audio.master.rule", (Label::SoundMasterRule, Some(Label::SoundRuleHelp)), Kind::Choice(RULES), Initial::Choice(1)),
    row(PageId::Audio, "audio.music.volume", (Label::SoundMusicVolume, Some(Label::SoundMusicVolumeHelp)), Kind::Slider { min: 0.0, max: 1.0, step: 0.01 }, Initial::Number(1.0)),
    row(PageId::Audio, "audio.music.count", (Label::SoundMusicCount, Some(Label::SoundMusicCountHelp)), Kind::Choice(COUNTS), Initial::Choice(0)),
    row(PageId::Audio, "audio.music.rule", (Label::SoundMusicRule, Some(Label::SoundRuleHelp)), Kind::Choice(RULES), Initial::Choice(1)),
    row(PageId::Audio, "audio.sfx.volume", (Label::SoundSfxVolume, Some(Label::SoundSfxVolumeHelp)), Kind::Slider { min: 0.0, max: 1.0, step: 0.01 }, Initial::Number(1.0)),
    row(PageId::Audio, "audio.sfx.count", (Label::SoundSfxCount, Some(Label::SoundSfxCountHelp)), Kind::Choice(COUNTS), Initial::Choice(0)),
    row(PageId::Audio, "audio.sfx.rule", (Label::SoundSfxRule, Some(Label::SoundRuleHelp)), Kind::Choice(RULES), Initial::Choice(1)),
    row(PageId::Audio, "audio.voice.volume", (Label::SoundVoiceVolume, Some(Label::SoundVoiceVolumeHelp)), Kind::Slider { min: 0.0, max: 1.0, step: 0.01 }, Initial::Number(1.0)),
    row(PageId::Audio, "audio.voice.count", (Label::SoundVoiceCount, Some(Label::SoundVoiceCountHelp)), Kind::Choice(COUNTS), Initial::Choice(0)),
    row(PageId::Audio, "audio.voice.rule", (Label::SoundVoiceRule, Some(Label::SoundRuleHelp)), Kind::Choice(RULES), Initial::Choice(1)),
    row(PageId::Debug, "debug.stats", (Label::RowStats, Some(Label::RowStatsHelp)), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Debug, "debug.profiling", (Label::RowProfiling, Some(Label::RowProfilingHelp)), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Debug, "debug.view", (Label::RowDiagnostic, Some(Label::RowDiagnosticHelp)), Kind::Choice(VIEWS), Initial::Choice(0)),
    row(PageId::Compiler, "compiler.triangle_budget", (Label::RowTriangleBudget, Some(Label::RowTriangleBudgetHelp)), number((0.0, 10_000_000.0), 1000.0, 0, declared(Unit::None)), Initial::Number(1_000_000.0)),
    row(PageId::Compiler, "compiler.threads", (Label::RowCompilerThreads, Some(Label::RowCompilerThreadsHelp)), number((1.0, 64.0), 1.0, 0, declared(Unit::None)), Initial::Number(8.0)),
    row(PageId::Compiler, "compiler.memory", (Label::RowRamBudget, Some(Label::RowRamBudgetHelp)), number((256.0, 65_536.0), 256.0, 0, SampleUnit::Mebibytes), Initial::Number(4096.0)),
    row(PageId::Compiler, "compiler.simplification", (Label::RowSimplification, Some(Label::RowSimplificationHelp)), Kind::Toggle, Initial::Bool(true)),
    row(PageId::Three, "view.scheme", (Label::RowNavPreset, Some(Label::RowNavPresetHelp)), Kind::Choice(SCHEMES), Initial::Choice(0)),
    row(PageId::Three, "view.orbit_with", (Label::RowOrbitWith, Some(Label::RowOrbitWithHelp)), Kind::Choice(ORBITS), Initial::Choice(0)),
    row(PageId::Three, "view.fly_keys", (Label::RowFlyKeys, None), Kind::Choice(FLIES), Initial::Choice(0)),
    row(PageId::Three, "view.orbit_selection", (Label::RowOrbitSelection, Some(Label::RowOrbitSelectionHelp)), Kind::Toggle, Initial::Bool(true)),
    row(PageId::Three, "view.orbit_cursor", (Label::RowOrbitCursor, None), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Three, "view.fly_speed", (Label::RowFlySpeed, Some(Label::RowFlySpeedHelp)), Kind::Slider { min: 0.1, max: 20.0, step: 0.1 }, Initial::Number(4.0)),
    row(PageId::Three, "view.boost", (Label::RowBoost, Some(Label::RowBoostHelp)), Kind::Slider { min: 1.0, max: 10.0, step: 0.5 }, Initial::Number(4.0)),
    row(PageId::Three, "view.handle_size", (Label::RowHandleSize, Some(Label::RowHandleSizeHelp)), Kind::Slider { min: 0.75, max: 2.0, step: 0.05 }, Initial::Number(crate::settings::ChartValues::HANDLE_SIZE_DEFAULT)),
    row(PageId::Three, "view.surface_align", (Label::RowSurfaceAlign, Some(Label::RowSurfaceAlignHelp)), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Three, "view.surface_offset", (Label::RowSurfaceOffset, Some(Label::RowSurfaceOffsetHelp)), Kind::Slider { min: 0.0, max: 1.0, step: 0.01 }, Initial::Number(0.0)),
    row(PageId::Mcp, "mcp.connect", (Label::McpConnect, Some(Label::McpConnectHelp)), Kind::Toggle, Initial::Bool(true)),
    row(PageId::Mcp, "mcp.copy_command", (Label::McpCommand, Some(Label::McpCommandHelp)), Kind::Action(Label::McpCopy), Initial::None),
    row(PageId::Mcp, "mcp.copy_config", (Label::McpConfig, Some(Label::McpConfigHelp)), Kind::Action(Label::McpCopy), Initial::None),
];

/// An account of a service of generation: the service, the name its owner gave its key, and
/// whether it is the one used.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Account {
    pub(crate) service: &'static str,
    pub(crate) name: &'static str,
    pub(crate) active: bool,
}

/// The accounts of example.
pub(crate) static ACCOUNTS: &[Account] = &[
    Account {
        service: "Scenario",
        name: "studio",
        active: true,
    },
    Account {
        service: "Scenario",
        name: "essais",
        active: false,
    },
];

/// The devices of example the page « Périphériques » lists (the keyboard and the mouse; no
/// gamepad).
pub(crate) static DEVICES: &[Label] = &[Label::DeviceKeyboard, Label::DeviceMouse];

/// A module of the engine of example the window of the modules lists: its name, its sentence,
/// the modules it requires (by their places in [`MODULES`]) and whether it is on at the opening.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SampleModule {
    pub(crate) name: Label,
    pub(crate) about: Label,
    pub(crate) requires: &'static [usize],
    pub(crate) on: bool,
}

/// The name of the project of example.
pub(crate) const PROJECT_NAME: &str = "sample-project";

/// Fixed (structure): data of example: the count of the modules of example.
pub(crate) const MODULE_COUNT: usize = 6;

/// Fixed (structure): data of example: the modules of example (the engine does not list its modules to the editor yet).
pub(crate) static MODULES: [SampleModule; MODULE_COUNT] = [
    SampleModule {
        name: Label::ModuleAnimation,
        about: Label::ModuleAnimationAbout,
        requires: &[],
        on: true,
    },
    SampleModule {
        name: Label::ModuleSky,
        about: Label::ModuleSkyAbout,
        requires: &[],
        on: true,
    },
    SampleModule {
        name: Label::ModuleAudio,
        about: Label::ModuleAudioAbout,
        requires: &[],
        on: true,
    },
    SampleModule {
        name: Label::ModulePhysics,
        about: Label::ModulePhysicsAbout,
        requires: &[],
        on: true,
    },
    SampleModule {
        name: Label::ModuleTerrain,
        about: Label::ModuleTerrainAbout,
        requires: &[],
        on: false,
    },
    SampleModule {
        name: Label::ModuleFoliage,
        about: Label::ModuleFoliageAbout,
        requires: &[4],
        on: false,
    },
];

/// Fixed (structure): data of example: a program or a set of glyphs the editor ships, as the window of the licences lists it: its
/// name, its version, its licence (the libraries at the version its lock file pins, the icons at
/// the version their outlines were copied from).
pub(crate) static LICENCES: &[[&str; 3]] = &[
    ["ab_glyph_rasterizer", "0.1.10", "Apache-2.0"],
    ["Material Design Icons", "7.4.47", "Apache-2.0"],
    ["muda", "0.21.2", "Apache-2.0 OR MIT"],
    ["objc2", "0.6.5", "MIT"],
    ["objc2-foundation", "0.3.2", "MIT"],
    ["objc2-metal", "0.3.2", "Zlib OR Apache-2.0 OR MIT"],
    ["objc2-quartz-core", "0.3.2", "Zlib OR Apache-2.0 OR MIT"],
    ["raw-window-handle", "0.6.2", "MIT OR Apache-2.0 OR Zlib"],
    ["rfd", "0.18.0", "MIT"],
    ["smallvec", "1.16.5", "MIT OR Apache-2.0"],
    ["ttf-parser", "0.25.1", "MIT OR Apache-2.0"],
    ["winit", "0.30.13", "Apache-2.0"],
];

/// Fixed (structure): data of example: the count of the documents of example of the project.
pub(crate) const DOCUMENT_COUNT: usize = 7;

/// Fixed (structure): data of example: the documents of example of the project, its recent ones: the place of their kind in
/// [`NEW_KINDS`] (whose glyph and tint they wear) and their name. The first is the scene the view
/// shows, the one open at the start.
pub(crate) static DOCUMENTS: [(usize, &str); DOCUMENT_COUNT] = [
    (0, crate::panels::SCENE_NAME),
    (8, "Stone"),
    (13, "Player"),
    (1, "Title menu"),
    (4, "Opening"),
    (6, "Dusk"),
    (7, "Logo"),
];

/// A kind of document the window of a new document makes, as the editor of the style offers it:
/// its glyph and its tint, its name, the title of its page, the end of the name of its files, the
/// folder of the project it goes to, the templates it starts from in their order, the one chosen at
/// the opening, and whether the library holds more of them (the tile « See more »).
#[derive(Debug, Clone, Copy)]
pub(crate) struct NewKind {
    pub(crate) icon: t3dd_controls::icons::Icon,
    pub(crate) tint: crate::theme::Ink,
    pub(crate) name: Label,
    pub(crate) title: Label,
    pub(crate) extension: &'static str,
    pub(crate) folder: &'static str,
    pub(crate) templates: &'static [Label],
    pub(crate) first: usize,
    pub(crate) more: bool,
}

/// Fixed (structure): data of example: the count of the kinds of a new document.
pub(crate) const NEW_KIND_COUNT: usize = 14;

/// Fixed (structure): data of example: the kind of a new document, by its place in [`NEW_KINDS`], whose page asks the scene it works
/// with: the sequence.
pub(crate) const NEW_SEQUENCE: usize = 4;

/// The templates of a scene, which a new project starts from too.
const SCENE_TEMPLATES: &[Label] = &[
    Label::TemplateEmpty,
    Label::TemplateBasic,
    Label::TplFirstPerson,
    Label::TplThirdPerson,
    Label::SetupTopDown,
    Label::TplCar,
    Label::SetupAircraft,
    Label::TplPhotoStudio,
    Label::TplCinema,
    Label::TplArchitecture,
    Label::QualityImageEffects,
];

/// The page of a new project, before the kinds: its title and its templates.
pub(crate) const NEW_PROJECT: NewKind = NewKind {
    icon: t3dd_controls::icons::Icon::FolderPlus,
    tint: crate::theme::Ink::Scene,
    name: Label::DocCreateProject,
    title: Label::NewProjectTitle,
    extension: "",
    folder: "",
    templates: SCENE_TEMPLATES,
    first: 1,
    more: true,
};

/// The kinds of a new document, in the order of the editor of the style.
pub(crate) static NEW_KINDS: [NewKind; NEW_KIND_COUNT] = {
    use t3dd_controls::icons::Icon;
    const fn kind(
        (icon, tint, name, title): (Icon, crate::theme::Ink, Label, Label),
        (extension, folder): (&'static str, &'static str),
        (templates, first, more): (&'static [Label], usize, bool),
    ) -> NewKind {
        NewKind {
            icon,
            tint,
            name,
            title,
            extension,
            folder,
            templates,
            first,
            more,
        }
    }
    [
        kind(
            (
                Icon::Scene,
                crate::theme::Ink::Scene,
                Label::SceneRoot,
                Label::NewSceneTitle,
            ),
            (".scene.json", "Scenes"),
            (SCENE_TEMPLATES, 1, true),
        ),
        kind(
            (
                Icon::GridView,
                crate::theme::Ink::Interface,
                Label::DocumentInterface,
                Label::NewInterfaceTitle,
            ),
            (".ui.json", "GUI"),
            (
                &[
                    Label::TemplateEmpty,
                    Label::TplHud,
                    Label::TplMainMenu,
                    Label::TplPause,
                    Label::TplMainMenuControls,
                    Label::TplPauseControls,
                ],
                0,
                true,
            ),
        ),
        kind(
            (
                Icon::Gamepad,
                crate::theme::Ink::Controls,
                Label::KindInputMap,
                Label::NewInputMapTitle,
            ),
            (".input.json", "Controls"),
            (
                &[
                    Label::TplStudio,
                    Label::TplCharacter,
                    Label::SetupVehicle,
                    Label::TplFlight,
                    Label::TplMenu,
                ],
                1,
                true,
            ),
        ),
        kind(
            (
                Icon::Walk,
                crate::theme::Ink::Animation,
                Label::KindAnimationGraph,
                Label::NewAnimationGraphTitle,
            ),
            (".anim.json", "Animations"),
            (&[Label::TplCharacter], 0, true),
        ),
        kind(
            (
                Icon::Play,
                crate::theme::Ink::Sequence,
                Label::DocumentSequence,
                Label::NewSequenceTitle,
            ),
            (".seq.json", "Sequences"),
            (
                &[
                    Label::LevelCinematic,
                    Label::TplDialogue,
                    Label::TplIntro,
                    Label::GroupGameplay,
                    Label::TplCustom,
                ],
                0,
                true,
            ),
        ),
        kind(
            (
                Icon::Ground,
                crate::theme::Ink::Foliage,
                Label::KindFoliageType,
                Label::NewFoliageTypeTitle,
            ),
            (".foliage.json", "Models"),
            (
                &[
                    Label::TplDefault,
                    Label::TplTree,
                    Label::TplBush,
                    Label::TplGrass,
                    Label::TplRock,
                ],
                0,
                true,
            ),
        ),
        kind(
            (
                Icon::Cloud,
                crate::theme::Ink::Sky,
                Label::FieldSky,
                Label::NewSkyTitle,
            ),
            (".gltf", "Skyboxes"),
            (&[], 0, false),
        ),
        kind(
            (
                Icon::Picture,
                crate::theme::Ink::Image,
                Label::DocumentImage,
                Label::NewImageTitle,
            ),
            (".png", "Images"),
            (
                &[
                    Label::GenFamilyTexture,
                    Label::TplTransparent,
                    Label::TplSkyImage,
                    Label::TplScreen,
                    Label::TplIcon,
                ],
                0,
                true,
            ),
        ),
        kind(
            (
                Icon::Hexagon,
                crate::theme::Ink::Material,
                Label::DocumentMaterial,
                Label::NewMaterialTitle,
            ),
            (".mtlx", "Materials"),
            (
                &[
                    Label::TplDefault,
                    Label::TplMetal,
                    Label::TplGlass,
                    Label::TplEmissive,
                    Label::TplGraph,
                    Label::TplLightPattern,
                    Label::QualityImageEffects,
                    Label::TplVolume,
                    Label::TplFunction,
                    Label::TplInstance,
                ],
                0,
                true,
            ),
        ),
        kind(
            (
                Icon::Sparkle,
                crate::theme::Ink::Effects,
                Label::KindParticleSystem,
                Label::NewParticleSystemTitle,
            ),
            (".particles.json", "Effects"),
            (
                &[
                    Label::TplFire,
                    Label::TplSmoke,
                    Label::TplSparks,
                    Label::TplRain,
                    Label::TplDust,
                    Label::TplMagic,
                    Label::TemplateEmpty,
                ],
                0,
                true,
            ),
        ),
        kind(
            (
                Icon::ListView,
                crate::theme::Ink::Data,
                Label::KindDataTable,
                Label::NewDataTableTitle,
            ),
            (".table.json", "Data"),
            (
                &[Label::TemplateEmpty, Label::TplItems, Label::TplEnemies],
                0,
                false,
            ),
        ),
        kind(
            (
                Icon::Collections,
                crate::theme::Ink::Distant,
                Label::KindDistantLayer,
                Label::NewDistantLayerTitle,
            ),
            (".hlod.json", "HLOD"),
            (
                &[
                    Label::TplLight,
                    Label::TplMerged,
                    Label::TplSimplified,
                    Label::TplSilhouette,
                ],
                1,
                false,
            ),
        ),
        kind(
            (
                Icon::Person,
                crate::theme::Ink::Controls,
                Label::SetupAvatar,
                Label::NewAvatarTitle,
            ),
            (".avatar.json", "Avatars"),
            (&[], 0, false),
        ),
        kind(
            (
                Icon::Code,
                crate::theme::Ink::Code,
                Label::DocumentScript,
                Label::NewScriptTitle,
            ),
            (".ts", "Scripts"),
            (
                &[
                    Label::TemplateEmpty,
                    Label::TplRotator,
                    Label::TplCoin,
                    Label::TplGoal,
                    Label::TplLauncher,
                    Label::TplDoor,
                ],
                0,
                true,
            ),
        ),
    ]
};

/// Fixed (structure): data of example: the most tiles a page of a new document shows: its templates and « See more ».
pub(crate) const NEW_TILES_MOST: usize = 12;

/// Fixed (structure): data of example: the count of the fields of a file of the panels: the sky of the scene, then the starting scene,
/// the avatar, the interface and the map of keys of the game setup, the scene the editor opens, the
/// sequence the game starts with, the avatar, the map of keys and the interface of this scene.
pub(crate) const ASSET_FIELDS: usize = 10;

/// The files of example each field of a file offers, by its place (the engine lists no file of a
/// kind yet): as the files of the project would be named.
pub(crate) static ASSET_FILES: [&[&str]; ASSET_FIELDS] = [
    &["Skies/Dusk.sky.json", "Skies/Overcast.sky.json"],
    &["Scenes/Main.scene.json", "Scenes/Menu.scene.json"],
    &["Avatars/Walker.avatar.json"],
    &["Interfaces/Hud.gui.json", "Interfaces/Pause.gui.json"],
    &["Controls/Default.input.json"],
    &["Scenes/Main.scene.json", "Scenes/Menu.scene.json"],
    &["Sequences/Opening.seq.json"],
    &["Avatars/Walker.avatar.json"],
    &["Controls/Default.input.json"],
    &["Interfaces/Hud.gui.json", "Interfaces/Pause.gui.json"],
];

/// A model of generation of example: its name and the service it runs on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SampleModel {
    pub(crate) name: &'static str,
    pub(crate) runs_on: &'static str,
}

/// Fixed (structure): data of example: the models of example the panel of generation offers (the service of the accounts of
/// example); the first is the one in use.
pub(crate) static MODELS: [SampleModel; 3] = [
    SampleModel {
        name: "Aube 2",
        runs_on: "Scenario",
    },
    SampleModel {
        name: "Lueur XL",
        runs_on: "Scenario",
    },
    SampleModel {
        name: "Brume",
        runs_on: "Scenario",
    },
];

/// A field of a form of example, as a schema would declare it: its name, its kind, whether it is
/// required, its default.
pub(crate) type SampleField = (
    Label,
    t3dd_controls::widgets::FormKind,
    bool,
    t3dd_controls::widgets::FormValue<'static>,
);

/// Fixed (structure): data of example: the bytes a prompt holds.
const PROMPT_BYTES: usize = 512;

/// Fixed (structure): data of example: the lines the box of a prompt shows, as the web editor's (`LongText`, `rows={4}`).
const PROMPT_ROWS: u8 = 4;

/// Fixed (structure): data of example: the fields of the model of example in use, as its schema would declare them: the prompt, the
/// size of the image, the steps, the seed.
pub(crate) static GENERATION_FIELDS: [SampleField; 5] = {
    use t3dd_controls::widgets::{FormKind, FormValue, NumberSpec};
    let side = measured(
        NumberSpec::new(64.0, 0).within(256.0, 2048.0),
        SymbolUnit::Pixel,
    );
    [
        (
            Label::GenPrompt,
            FormKind::Text(PROMPT_BYTES, PROMPT_ROWS),
            true,
            FormValue::Text(""),
        ),
        (Label::GenWidth, side, false, FormValue::Number(1024.0)),
        (Label::GenHeight, side, false, FormValue::Number(1024.0)),
        (
            Label::GenSteps,
            FormKind::Number(NumberSpec::new(1.0, 0).within(1.0, 50.0)),
            false,
            FormValue::Number(28.0),
        ),
        (
            Label::GenSeed,
            FormKind::Number(NumberSpec::new(1.0, 0).within(0.0, 4_294_967_295.0)),
            false,
            FormValue::Number(0.0),
        ),
    ]
};

/// Fixed (structure): data of example: the least share of the view per side the scale of the resolution asks, in percent: the third
/// the coarsest mode draws at; the largest, the whole view.
const SCALE_PERCENT: (f64, f64) = (33.0, 100.0);

/// Fixed (structure): data of example: the fields of the resolution of the quality of the rendering, after its mode: its scale in
/// percent of the view per side (the whole view while the engine draws at no share of its own),
/// whether it adapts to the time of an image (off).
pub(crate) static RESOLUTION_FIELDS: [SampleField; 2] = [
    number_field(
        Label::QualityScale,
        measured(number_spec(1.0, 0, SCALE_PERCENT), SymbolUnit::Percent),
        100.0,
    ),
    (
        Label::QualityDynamic,
        t3dd_controls::widgets::FormKind::Switch,
        false,
        t3dd_controls::widgets::FormValue::On(false),
    ),
];

/// Fixed (structure): data of example: the fields of the diagnostics of the quality of the rendering: the statistics of the engine in
/// the view, the profiling of its steps; both off.
pub(crate) static DIAGNOSTIC_FIELDS: [SampleField; 2] = [
    (
        Label::QualityStats,
        t3dd_controls::widgets::FormKind::Switch,
        false,
        t3dd_controls::widgets::FormValue::On(false),
    ),
    (
        Label::QualityProfiling,
        t3dd_controls::widgets::FormKind::Switch,
        false,
        t3dd_controls::widgets::FormValue::On(false),
    ),
];

/// A switch of a field of example, `on` by default.
const fn switch_field(name: Label, on: bool) -> SampleField {
    (
        name,
        t3dd_controls::widgets::FormKind::Switch,
        false,
        t3dd_controls::widgets::FormValue::On(on),
    )
}

/// A number of a field of example: `step`, `decimals`, from `min` up with no end.
const fn from_least(step: f64, decimals: usize, min: f64) -> t3dd_controls::widgets::FormKind {
    t3dd_controls::widgets::FormKind::Number(from_least_spec(step, decimals, min))
}

/// What [`from_least`] is, for a field [`measured`] in a unit.
const fn from_least_spec(
    step: f64,
    decimals: usize,
    min: f64,
) -> t3dd_controls::widgets::NumberSpec {
    number_spec(step, decimals, (min, f64::INFINITY))
}

/// Fixed (structure): data of example: the world of the scene, as the web editor's properties lay it: the gravity (m/s², the Earth's by
/// default), the height under which a player falling starts again (m).
pub(crate) static WORLD_FIELDS: [SampleField; 2] = [
    number_field(
        Label::FieldGravity,
        measured(
            from_least_spec(0.1, 2, 0.0),
            SymbolUnit::MeterPerSecondSquared,
        ),
        9.81,
    ),
    number_field(
        Label::FieldFallLimit,
        measured(
            number_spec(1.0, 0, (f64::NEG_INFINITY, f64::INFINITY)),
            SymbolUnit::Meter,
        ),
        -30.0,
    ),
];

/// Fixed (structure): data of example: the grading of the image of the scene: the exposure follows the light by default, its own
/// figure kept for when it does not.
pub(crate) static GRADING_FIELDS: [SampleField; 2] = [
    switch_field(Label::PostExposureAuto, true),
    number_field(Label::PostExposure, from_least(0.05, 2, 0.01), 1.0),
];

/// Fixed (structure): data of example: the vignette of the image of the scene: how strongly its edges darken, the engine's own.
pub(crate) static VIGNETTE_FIELDS: [SampleField; 1] = [number_field(
    Label::PostVignette,
    from_least(0.05, 2, 0.0),
    0.4,
)];

/// Fixed (structure): data of example: the sharpening of the image of the scene, from 0 to 10, none by default.
pub(crate) static SHARPEN_FIELDS: [SampleField; 1] = [number_field(
    Label::PostAmount,
    bounded(0.1, 1, (0.0, 10.0)),
    0.0,
)];

/// Fixed (structure): data of example: the bloom of the image of the scene: its intensity, its threshold (every point glows at -1),
/// its radius, the engine's own.
pub(crate) static BLOOM_FIELDS: [SampleField; 3] = [
    number_field(Label::PostIntensity, from_least(0.05, 3, 0.0), 0.675),
    number_field(Label::PostThreshold, from_least(0.05, 2, -1.0), -1.0),
    number_field(Label::PostRadius, from_least(0.1, 1, 0.0), 4.0),
];

/// The depth of field of the image of the scene: off by default (its distance and its aperture
/// show once it is on).
pub(crate) static FOCUS_FIELDS: [SampleField; 1] = [switch_field(Label::PostEnabled, false)];

/// A number of a field of example: `step`, `decimals`, with no bound.
const fn free(step: f64, decimals: usize) -> t3dd_controls::widgets::FormKind {
    t3dd_controls::widgets::FormKind::Number(free_spec(step, decimals))
}

/// What [`free`] is, for a field [`measured`] in a unit.
const fn free_spec(step: f64, decimals: usize) -> t3dd_controls::widgets::NumberSpec {
    number_spec(step, decimals, (f64::NEG_INFINITY, f64::INFINITY))
}

/// A colour of a field of example, its red, green and blue, not required.
const fn colour_field(name: Label, [red, green, blue]: Rgb) -> SampleField {
    (
        name,
        t3dd_controls::widgets::FormKind::Colour,
        false,
        t3dd_controls::widgets::FormValue::Colour([blue, green, red, u8::MAX]),
    )
}

/// Fixed (structure): data of example: white, black, and the greys of the albedo of the ground (0.402) and of the clouds (0.98) of
/// the engine, as the web editor writes them (its colours in sRGB).
const WHITE: Rgb = [255, 255, 255];
/// Fixed (structure): data of example, the values a panel of example shows.
const BLACK: Rgb = [0, 0, 0];
/// Fixed (structure): data of example, the values a panel of example shows.
const GROUND_GREY: Rgb = [170, 170, 170];
/// Fixed (structure): data of example, the values a panel of example shows.
const CLOUD_GREY: Rgb = [253, 253, 253];

/// Fixed (structure): data of example: a share from none to the whole.
const SHARE: t3dd_controls::widgets::FormKind = bounded(0.01, 2, (0.0, 1.0));

/// Fixed (structure): data of example: the atmosphere of the sky, its first lines as the web editor lays them, with the engine's
/// defaults: the haze over the distance, where it starts, the gains of the sky and of the air (a
/// line per channel), the part of the sky in the fog, the lowest sun, the halo of the sun, the
/// colour of the ground.
pub(crate) static ATMOSPHERE_FIELDS: [SampleField; 12] = [
    number_field(Label::SkyHazeFar, from_least(0.1, 2, 0.0), 1.0),
    number_field(
        Label::SkyHazeStart,
        measured(from_least_spec(0.1, 2, 0.0), SymbolUnit::Kilometer),
        0.1,
    ),
    number_field(Label::SkyRed, from_least(0.1, 2, 0.0), 1.0),
    number_field(Label::SkyGreen, from_least(0.1, 2, 0.0), 1.0),
    number_field(Label::SkyBlue, from_least(0.1, 2, 0.0), 1.0),
    number_field(Label::SkyAirRed, from_least(0.1, 2, 0.0), 1.0),
    number_field(Label::SkyAirGreen, from_least(0.1, 2, 0.0), 1.0),
    number_field(Label::SkyAirBlue, from_least(0.1, 2, 0.0), 1.0),
    number_field(Label::SkyInFog, from_least(0.1, 2, 0.0), 1.0),
    number_field(
        Label::SkySunLeast,
        measured(number_spec(1.0, 0, (-90.0, 90.0)), SymbolUnit::Degree),
        -90.0,
    ),
    number_field(Label::SkySunHalo, bounded(0.01, 3, (-0.999, 0.999)), 0.8),
    colour_field(Label::SkyGroundColour, GROUND_GREY),
];

/// Fixed (structure): data of example: the sun of the sky, its first lines as the web editor lays them, with the engine's defaults:
/// its place (its height, its heading), its intensity, its tint by temperature, its colour, the
/// size of its disk, its shadows, the tint of its disk, its shadows in the air.
pub(crate) static SUN_FIELDS: [SampleField; 10] = [
    number_field(
        Label::SkySunHeight,
        measured(free_spec(1.0, 4), SymbolUnit::Degree),
        -16.2856,
    ),
    number_field(
        Label::SkySunHeading,
        measured(free_spec(1.0, 4), SymbolUnit::Degree),
        43.7319,
    ),
    number_field(
        Label::SkySunIntensity,
        measured(from_least_spec(0.1, 2, 0.0), SymbolUnit::Lux),
        6.0,
    ),
    switch_field(Label::SkyNaturalTint, true),
    number_field(
        Label::SkyTemperature,
        measured(free_spec(10.0, 0), SymbolUnit::Kelvin),
        6500.0,
    ),
    colour_field(Label::SkyColour, WHITE),
    number_field(
        Label::SkyDiskSize,
        measured(number_spec(0.01, 4, (0.0, 180.0)), SymbolUnit::Degree),
        0.7357,
    ),
    switch_field(Label::SkyCastsShadows, true),
    colour_field(Label::SkyDiskTint, WHITE),
    switch_field(Label::SkyShadowsInAir, true),
];

/// Fixed (structure): data of example: the light of the sky, its first lines as the web editor lays them, with the engine's
/// defaults: its intensity, its colour, the colour that may stand under the horizon and its share,
/// its capture in real time and its size.
pub(crate) static SKY_LIGHT_FIELDS: [SampleField; 7] = [
    number_field(Label::SkyIntensity, free(0.1, 2), 1.0),
    colour_field(Label::SkyColour, WHITE),
    switch_field(Label::SkySolidBelow, false),
    colour_field(Label::SkyColourBelow, BLACK),
    number_field(Label::SkyBelowShare, SHARE, 1.0),
    switch_field(Label::SkyLiveCapture, true),
    number_field(Label::SkyCaptureSize, from_least(1.0, 0, 1.0), 128.0),
];

/// Fixed (structure): data of example: the fog of height, its first lines as the web editor lays them, with the engine's defaults.
pub(crate) static FOG_FIELDS: [SampleField; 6] = [
    number_field(Label::SkyDensity, from_least(0.001, 3, 0.0), 0.002),
    colour_field(Label::SkyColour, BLACK),
    number_field(Label::SkyFalloff, from_least(0.001, 3, 0.0), 0.02),
    number_field(
        Label::SkyBaseHeight,
        measured(free_spec(1.0, 2), SymbolUnit::Meter),
        0.0,
    ),
    number_field(Label::SkyMaxOpacity, SHARE, 1.0),
    number_field(
        Label::SkyFogStart,
        measured(from_least_spec(1.0, 0, 0.0), SymbolUnit::Meter),
        0.0,
    ),
];

/// Fixed (structure): data of example: the clouds, their first lines as the web editor lays them, with the engine's defaults: the
/// wind is a line per number of it.
pub(crate) static CLOUD_FIELDS: [SampleField; 12] = [
    number_field(Label::SkyCoverage, free(0.01, 2), -0.2),
    number_field(Label::SkyDensity, free(0.001, 3), 0.008),
    number_field(
        Label::SkyAltitude,
        measured(free_spec(0.1, 1), SymbolUnit::Kilometer),
        5.0,
    ),
    number_field(
        Label::SkyThickness,
        measured(from_least_spec(0.1, 1, 0.1), SymbolUnit::Kilometer),
        10.0,
    ),
    number_field(
        Label::SkyPatternSize,
        measured(from_least_spec(1.0, 0, 1.0), SymbolUnit::Kilometer),
        256.0,
    ),
    number_field(Label::SkyWindX, free(0.1, 2), 1.0),
    number_field(Label::SkyWindZ, free(0.1, 2), 1.0),
    number_field(Label::SkyWindUp, free(0.1, 2), 0.5),
    number_field(Label::SkyWindSpeed, free(0.01, 6), 0.333_333),
    colour_field(Label::SkyColour, CLOUD_GREY),
    number_field(Label::SkyCloudSkyLight, free(0.05, 2), 0.5),
    number_field(Label::SkyStorm, free(0.05, 2), 0.0),
];

/// Fixed (structure): data of example: the distance in metres the objects of the scene are drawn themselves to, by default: the range
/// of the first grid of the web editor (`GRID_LOADING_RANGE`, `features/compile/hlodModel.ts`);
/// the stages of the engine's chain after them reach 512 m, then twice as far each
/// (`LOADING_RANGE · 2^level`, the same file), as the web editor reads them (`hlodStages.ts`).
const HLOD_REACH: f64 = 256.0;

/// Fixed (structure): data of example: the farthest an end of a stage reaches, in metres (`MAX_LOADING_RANGE`,
/// `features/compile/loadingDistances.ts`); the nearest, the camera, where the objects start.
const HLOD_FARTHEST: f64 = 20_000.0;

/// A stage of the HLOD named `name`, from `from` to `to` times the reach of the objects, in whole
/// metres; its words are its language's ([`crate::panels::form_fields`]).
const fn hlod_stage(name: Label, (from, to): (f64, f64)) -> SampleField {
    (
        name,
        t3dd_controls::widgets::FormKind::Span(
            t3dd_controls::widgets::NumberSpec::new(1.0, 0).within(0.0, HLOD_FARTHEST),
            ["", "", ""],
        ),
        false,
        t3dd_controls::widgets::FormValue::Span(from * HLOD_REACH, to * HLOD_REACH),
    )
}

/// Fixed (structure): data of example: the HLOD of the scene in its simple mode, as the web editor lays it: the switch of the expert
/// mode, the stages from near to far, each a span in metres, whether the last is drawn at any
/// distance.
pub(crate) static HLOD_FIELDS: [SampleField; 7] = [
    switch_field(Label::HlodExpert, false),
    hlod_stage(Label::HlodObject, (0.0, 1.0)),
    hlod_stage(Label::HlodGrouped, (1.0, 2.0)),
    hlod_stage(Label::HlodNear, (2.0, 4.0)),
    hlod_stage(Label::HlodMedium, (4.0, 8.0)),
    hlod_stage(Label::HlodFar, (8.0, 16.0)),
    switch_field(Label::HlodForever, false),
];

/// A number of a field of example: `step`, `decimals`, within `min` and `max`.
const fn bounded(
    step: f64,
    decimals: usize,
    bounds: (f64, f64),
) -> t3dd_controls::widgets::FormKind {
    t3dd_controls::widgets::FormKind::Number(number_spec(step, decimals, bounds))
}

/// What a number of a field of example is: `step`, `decimals`, within `min` and `max`.
const fn number_spec(
    step: f64,
    decimals: usize,
    (min, max): (f64, f64),
) -> t3dd_controls::widgets::NumberSpec {
    t3dd_controls::widgets::NumberSpec::new(step, decimals).within(min, max)
}

/// A field of example that is a number, not required.
const fn number_field(
    name: Label,
    kind: t3dd_controls::widgets::FormKind,
    default: f64,
) -> SampleField {
    (
        name,
        kind,
        false,
        t3dd_controls::widgets::FormValue::Number(default),
    )
}

/// A field of a number of `spec`, `unit` written after its value: its symbol, the same in every
/// language, held by the field itself, so that no form reads it again at each image. A unit said
/// by a translated word is no [`SymbolUnit`]: a field measured in one does not compile.
const fn measured(
    spec: t3dd_controls::widgets::NumberSpec,
    unit: SymbolUnit,
) -> t3dd_controls::widgets::FormKind {
    t3dd_controls::widgets::FormKind::Number(spec.unit(unit.symbol()))
}

/// A number of the character that is never under zero, of `step` and `decimals`: a speed, a
/// braking, a height, a length of time, a count.
const fn positive(step: f64, decimals: usize) -> t3dd_controls::widgets::FormKind {
    t3dd_controls::widgets::FormKind::Number(positive_spec(step, decimals))
}

/// What [`positive`] is, for a field [`measured`] in a unit.
const fn positive_spec(step: f64, decimals: usize) -> t3dd_controls::widgets::NumberSpec {
    number_spec(step, decimals, (0.0, f64::INFINITY))
}

/// Fixed (structure): data of example: the room of the sensitivity of the look, which the engine leaves empty by default (a
/// half-turn for the height of the view, whatever its size): an empty box, as the web editor's.
const LOOK_SPEED_BYTES: usize = 16;

/// Fixed (structure): data of example: the groups of the settings of the character the panel of the game setup folds, as the web editor
/// lays the engine's fields of the character: the title of each, what it holds (the sentence under
/// its open head), whether it is open at the opening (what a game is tuned by first), its fields
/// with the engine's defaults (as its sentences give them). The walking ends on how fast the body
/// turns, as the web editor's row under it.
pub(crate) static CHARACTER_GROUPS: [(Label, Label, bool, &[SampleField]); 8] = [
    (
        Label::SetupWalking,
        Label::SetupWalkingHelp,
        true,
        &[
            number_field(
                Label::SetupWalkSpeed,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecond),
                6.0,
            ),
            number_field(
                Label::SetupAcceleration,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecondSquared),
                20.48,
            ),
            number_field(Label::SetupFootFriction, positive(0.1, 2), 8.0),
            number_field(
                Label::SetupGroundBraking,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecondSquared),
                20.48,
            ),
            number_field(Label::SetupBrakeMultiplier, positive(0.1, 2), 2.0),
            number_field(
                Label::SetupStickLeastSpeed,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecond),
                0.0,
            ),
            number_field(
                Label::SetupStepHeight,
                measured(positive_spec(0.01, 2), SymbolUnit::Meter),
                0.45,
            ),
            number_field(
                Label::SetupMaxSlope,
                measured(positive_spec(1.0, 3), SymbolUnit::Degree),
                44.765,
            ),
            number_field(
                Label::SetupTurnSpeed,
                measured(positive_spec(30.0, 0), SymbolUnit::DegreePerSecond),
                0.0,
            ),
        ],
    ),
    (
        Label::SetupJumping,
        Label::SetupJumpingHelp,
        true,
        &[
            number_field(
                Label::SetupJumpSpeed,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecond),
                4.2,
            ),
            number_field(Label::SetupJumps, from_least(1.0, 0, 1.0), 1.0),
            number_field(
                Label::SetupJumpHoldTime,
                measured(positive_spec(0.01, 2), SymbolUnit::Second),
                0.0,
            ),
            switch_field(Label::SetupHeldJumpGravity, true),
            switch_field(Label::SetupKeepJumpSpeed, true),
            number_field(Label::SetupSteerInAir, SHARE, 0.05),
            number_field(Label::SetupAirBoost, positive(0.1, 2), 2.0),
            number_field(
                Label::SetupAirBoostBelow,
                measured(positive_spec(0.01, 2), SymbolUnit::MeterPerSecond),
                0.25,
            ),
            number_field(Label::SetupGravityShare, positive(0.1, 2), 1.0),
            number_field(
                Label::SetupAirBraking,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecondSquared),
                0.0,
            ),
            number_field(Label::SetupAirSideFriction, positive(0.1, 2), 0.0),
            number_field(
                Label::SetupFallSpeedMost,
                measured(positive_spec(1.0, 0), SymbolUnit::MeterPerSecond),
                40.0,
            ),
        ],
    ),
    (
        Label::SetupBody,
        Label::SetupBodyHelp,
        false,
        &[number_field(
            Label::SetupEyeHeight,
            measured(positive_spec(0.01, 2), SymbolUnit::Meter),
            1.52,
        )],
    ),
    (
        Label::SetupWeight,
        Label::SetupWeightHelp,
        false,
        &[
            number_field(
                Label::SetupMass,
                measured(positive_spec(1.0, 0), SymbolUnit::Kilogram),
                100.0,
            ),
            number_field(
                Label::SetupPushStrength,
                measured(positive_spec(1.0, 0), SymbolUnit::Newton),
                250.0,
            ),
        ],
    ),
    (
        Label::SetupView,
        Label::SetupViewHelp,
        true,
        &[
            (
                Label::SetupLookSpeed,
                t3dd_controls::widgets::FormKind::Text(LOOK_SPEED_BYTES, 1),
                false,
                t3dd_controls::widgets::FormValue::Text(""),
            ),
            number_field(
                Label::SetupLookDown,
                measured(free_spec(1.0, 0), SymbolUnit::Degree),
                -89.0,
            ),
            number_field(
                Label::SetupLookUp,
                measured(free_spec(1.0, 0), SymbolUnit::Degree),
                89.0,
            ),
            number_field(
                Label::SetupHeadBob,
                measured(positive_spec(0.001, 3), SymbolUnit::Meter),
                0.035,
            ),
            number_field(
                Label::SetupLandingDip,
                measured(positive_spec(0.01, 2), SymbolUnit::Second),
                0.06,
            ),
        ],
    ),
    (
        Label::SetupCrouching,
        Label::SetupCrouchingHelp,
        false,
        &[
            switch_field(Label::SetupCanCrouch, false),
            number_field(
                Label::SetupCrouchHeight,
                measured(positive_spec(0.01, 2), SymbolUnit::Meter),
                0.8,
            ),
            number_field(
                Label::SetupCrouchSpeed,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecond),
                3.0,
            ),
            switch_field(Label::SetupCrouchFromFeet, false),
        ],
    ),
    (
        Label::SetupSwimming,
        Label::SetupSwimmingHelp,
        false,
        &[
            switch_field(Label::SetupCanSwim, true),
            number_field(
                Label::SetupSwimSpeed,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecond),
                3.0,
            ),
            number_field(
                Label::SetupSwimBraking,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecondSquared),
                0.0,
            ),
            number_field(Label::SetupBuoyancy, positive(0.1, 2), 1.0),
            number_field(Label::SetupFluidFriction, positive(0.1, 2), 0.3),
            switch_field(Label::SetupFlying, false),
            number_field(
                Label::SetupFlySpeed,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecond),
                6.0,
            ),
            number_field(
                Label::SetupFlyBraking,
                measured(positive_spec(0.1, 2), SymbolUnit::MeterPerSecondSquared),
                0.0,
            ),
        ],
    ),
    (
        Label::SetupSimulation,
        Label::SetupSimulationHelp,
        false,
        &[
            number_field(
                Label::SetupBrakingStep,
                measured(positive_spec(0.001, 4), SymbolUnit::Second),
                1.0 / 33.0,
            ),
            number_field(
                Label::SetupLongestStep,
                measured(positive_spec(0.01, 2), SymbolUnit::Second),
                0.05,
            ),
            number_field(Label::SetupSubsteps, from_least(1.0, 0, 1.0), 8.0),
            number_field(Label::SetupApexTries, positive(1.0, 0), 2.0),
        ],
    ),
];

/// Fixed (structure): data of example: how the sequence the game starts with plays, as the web editor lays the settings of a sequence
/// played: whether it loops, its rate (the game's clock at 1), whether it holds its last frame.
pub(crate) static PLAYBACK_FIELDS: [SampleField; 3] = [
    switch_field(Label::SeqLoop, false),
    number_field(Label::SeqPlayRate, from_least(0.1, 1, 0.1), 1.0),
    switch_field(Label::SeqHoldLast, false),
];

/// Fixed (structure): data of example: the room of the key that skips a sequence, as its code names it.
const SKIP_KEY_BYTES: usize = 32;

/// Fixed (structure): data of example: what the sequence the game starts with does to the game while it plays, as the web editor lays
/// it: the controls locked, the avatar and the interface hidden, whether it goes on through a change
/// of scene, the key that skips it (none by default).
pub(crate) static WHILE_PLAYING_FIELDS: [SampleField; 5] = [
    switch_field(Label::SeqLockControls, false),
    switch_field(Label::SeqHidePlayer, false),
    switch_field(Label::SeqHideHud, false),
    switch_field(Label::SeqCarryOver, false),
    (
        Label::SeqSkipKey,
        t3dd_controls::widgets::FormKind::Text(SKIP_KEY_BYTES, 1),
        false,
        t3dd_controls::widgets::FormValue::Text(""),
    ),
];

/// Fixed (structure): data of example: the generation of example under way, launched from the panel: how far it has got.
pub(crate) const GENERATION_DONE: f32 = 0.4;

/// The values of example now, by the rank of their line in [`ROWS`].
#[derive(Debug)]
pub(crate) struct Samples {
    values: Vec<Value>,
    /// How many writes were asked (each written or refused): what reads the values reads them
    /// again only when it moved.
    version: u64,
}

impl Samples {
    /// Every line at its default. At the opening: it allocates.
    pub(crate) fn new() -> Self {
        Self {
            values: ROWS.iter().map(|row| row.default.value()).collect(),
            version: 0,
        }
    }

    /// How many writes were asked.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// The rank of the line named `name`, if it is one.
    pub(crate) fn rank(name: &str) -> Option<usize> {
        ROWS.iter().position(|row| row.name == name)
    }

    /// The value of the line of rank `rank`.
    pub(crate) fn value(&self, rank: usize) -> Option<&Value> {
        self.values.get(rank)
    }

    /// The setting of the engine the line of rank `rank` writes, if it writes one: the line
    /// « Text size » of the page Appearance writes `controls.text.scale`, the one scale the text
    /// of the whole interface follows, and shows it.
    pub(crate) fn engine_setting(rank: usize) -> Option<&'static str> {
        if ROWS.get(rank)?.name != TEXT_SIZE {
            return None;
        }
        TextValues::SCALE.decl().map(|setting| setting.name)
    }

    /// The setting the line of rank `rank` shows (the size of the text, or one of [`MIRRORED`]),
    /// and the words `value`, shown on the line, gives the setting: the window writes the
    /// setting by its own name, never by the line's. None for a line of example alone. Off the
    /// images: it allocates the words.
    pub(crate) fn setting_words(rank: usize, value: &Value) -> Option<(&'static str, String)> {
        if let (Some(setting), Value::Number(number)) = (Self::engine_setting(rank), value) {
            return Some((setting, number.to_string()));
        }
        let row = ROWS.get(rank)?;
        let (_, setting, kind) = MIRRORED.iter().find(|(name, ..)| *name == row.name)?;
        let words = match (kind, value) {
            (Mirror::Language, Value::Choice(chosen)) => usize::from(*chosen)
                .checked_sub(1)
                .and_then(crate::labels::Language::from_rank)
                .map_or("", crate::labels::Language::code)
                .to_owned(),
            (Mirror::Choice, Value::Choice(chosen)) => chosen.to_string(),
            (Mirror::Motion, Value::Bool(on)) => {
                let motion = if *on {
                    ReduceMotion::On
                } else {
                    ReduceMotion::Off
                };
                (motion as u16).to_string()
            }
            (Mirror::Number, Value::Number(number)) => number.to_string(),
            (Mirror::Color, Value::Color([blue, green, red, _])) => {
                u32::from_be_bytes([0, *red, *green, *blue]).to_string()
            }
            _ => return None,
        };
        Some((setting, words))
    }

    /// Shows in the lines of [`MIRRORED`] what their settings hold in `settings`: at the opening,
    /// and after any write. A value a line cannot show leaves the line as it was.
    pub(crate) fn mirror(&mut self, settings: &crate::engine_settings::EngineSettings) {
        for (name, setting, kind) in MIRRORED {
            let (Some(rank), Some(key)) = (Self::rank(name), settings.key(setting)) else {
                continue;
            };
            let value = match (kind, settings.value(key)) {
                (Mirror::Language, Some(SettingValue::Text(code))) => {
                    let chosen = crate::labels::Language::from_code(code)
                        .map_or(0, |language| language.rank() + 1);
                    Value::Choice(u16::try_from(chosen).unwrap_or(0))
                }
                (Mirror::Choice, Some(SettingValue::Choice(chosen))) => Value::Choice(*chosen),
                (Mirror::Motion, Some(SettingValue::Choice(_))) => Value::Bool(
                    settings
                        .followed()
                        .reduce_motion(crate::input::system_reduces_motion()),
                ),
                (Mirror::Number, Some(SettingValue::Float(number))) => Value::Number(*number),
                (Mirror::Color, Some(SettingValue::Unsigned(word))) => {
                    let word = u32::try_from(*word).unwrap_or_default();
                    let [_, red, green, blue] = word.to_be_bytes();
                    Value::Color(rgb(red, green, blue))
                }
                _ => continue,
            };
            if let Some(slot) = self.values.get_mut(rank)
                && *slot != value
            {
                *slot = value;
                self.version += 1;
            }
        }
    }

    /// The rank of the line « Text size », which shows the scale of the text the registry holds.
    pub(crate) fn text_size() -> Option<usize> {
        Self::rank(TEXT_SIZE)
    }

    /// Whether the line of rank `rank` holds another value than its default.
    pub(crate) fn changed(&self, rank: usize) -> bool {
        match (self.values.get(rank), ROWS.get(rank)) {
            (Some(value), Some(row)) => !row.default.is(value),
            _ => false,
        }
    }

    /// Whether the line of rank `rank` holds another value than its default, read from the
    /// setting it writes when it writes one ([`MIRRORED`]: the setting is the one source).
    pub(crate) fn changed_in(
        &self,
        rank: usize,
        settings: &crate::engine_settings::EngineSettings,
    ) -> bool {
        match Self::mirror_of(rank).and_then(|setting| settings.key(setting)) {
            Some(key) => settings.changed(key),
            None => self.changed(rank),
        }
    }

    /// The setting the line of rank `rank` shows: the size of the text's, or one of [`MIRRORED`].
    pub(crate) fn setting_of(rank: usize) -> Option<&'static str> {
        Self::engine_setting(rank).or_else(|| Self::mirror_of(rank))
    }

    /// The setting the line of rank `rank` writes, if it is one of [`MIRRORED`].
    pub(crate) fn mirror_of(rank: usize) -> Option<&'static str> {
        let row = ROWS.get(rank)?;
        MIRRORED
            .iter()
            .find(|(name, ..)| *name == row.name)
            .map(|(_, setting, _)| *setting)
    }

    /// Sets the line of rank `rank` from the words `words` (as the command carries them); the
    /// refusal, said, if they do not fit its kind.
    pub(crate) fn set(&mut self, rank: usize, words: &str) -> Result<(), String> {
        let (Some(row), Some(slot)) = (ROWS.get(rank), self.values.get_mut(rank)) else {
            return Err("no such line".to_owned());
        };
        // Counted written or refused: what showed a value refused reads the one kept again.
        self.version += 1;
        let refused = || format!("{words:?} does not fit {}", row.name);
        *slot = match row.kind {
            Kind::Toggle => Value::Bool(words.parse().map_err(|_| refused())?),
            Kind::Choice(choices) => {
                let rank: u16 = words.parse().map_err(|_| refused())?;
                if usize::from(rank) >= choices.len() {
                    return Err(refused());
                }
                Value::Choice(rank)
            }
            Kind::Number { min, max, .. } | Kind::Slider { min, max, .. } => {
                let number: f64 = words.parse().map_err(|_| refused())?;
                if !(min..=max).contains(&number) {
                    return Err(refused());
                }
                Value::Number(number)
            }
            Kind::Text => Value::Text(words.to_owned()),
            Kind::Color => {
                let rgb24 = words
                    .strip_prefix('#')
                    .filter(|digits| digits.len() == HEX_DIGITS)
                    .and_then(|digits| u32::from_str_radix(digits, 16).ok())
                    .ok_or_else(refused)?;
                let [_, red, green, blue] = rgb24.to_be_bytes();
                Value::Color(rgb(red, green, blue))
            }
            Kind::Action(_) => return Err(refused()),
        };
        Ok(())
    }

    /// Puts the line of rank `rank` back to its default.
    pub(crate) fn reset(&mut self, rank: usize) {
        if let (Some(row), Some(slot)) = (ROWS.get(rank), self.values.get_mut(rank)) {
            *slot = row.default.value();
            self.version += 1;
        }
    }
}

/// A family of test scenes, one per phenomenon (docs/design/mires.md §3.2), in the order of the
/// contract: the heading the debug menu and the list of the calibrator rank them under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SceneFamily {
    Optimisation,
    Motion,
    Ghosting,
    DirectLight,
    IndirectLight,
    Reflections,
    Shadows,
    ObjectDetail,
    WorldDetail,
    Flicker,
    Transparency,
}

// The families, in the order of the contract.
t3dd_base::define_choice_table!(pub(crate) SceneFamily {
    Optimisation,
    Motion,
    Ghosting,
    DirectLight,
    IndirectLight,
    Reflections,
    Shadows,
    ObjectDetail,
    WorldDetail,
    Flicker,
    Transparency
} read);

/// A test scene of the catalogue, as the calibrator shows it before the engine lists them
/// (docs/design/mires.md, amendment 1, A1.3, time 0: a table of example drawn from §3.5 and §3.7;
/// `test_scenes.list` takes its place at time 3): its stable name, its family, its two sentences
/// (in English, as the contract writes them), what it measures, the lots it waits for before it
/// plays, the domains of settings of the systems it judges (`concerns`, A1.5), and whether it
/// times what the screen shows (never in a pane, A1.2 C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SceneSample {
    pub(crate) name: &'static str,
    pub(crate) family: SceneFamily,
    pub(crate) shows: &'static str,
    pub(crate) right: &'static str,
    pub(crate) measures: &'static str,
    pub(crate) waits_for: &'static str,
    pub(crate) concerns: &'static [&'static str],
    pub(crate) timed: bool,
}

/// Fixed (structure): data of example: the count of the test scenes of the catalogue.
pub(crate) const SCENE_COUNT: usize = 24;

/// Fixed (structure): data of example: the test scenes of the catalogue, by family in the order
/// of the contract, then in the order of their tables (docs/design/mires.md §3.5, §3.7). None
/// plays yet: each waits for the lots named.
#[rustfmt::skip]
pub(crate) static SCENES: [SceneSample; SCENE_COUNT] = [
    SceneSample { name: "idle-core", family: SceneFamily::Optimisation, shows: "A world of the ECS that nothing moves: the engine must do nothing. It does not cover the window nor the graphics card.", right: "No step played, no wake-up past one a second, no allocation.", measures: "steps played and slept, wake-ups of the conductor, tasks launched, allocations", waits_for: "mires-L1a", concerns: &["task", "frame", "ecs"], timed: false },
    SceneSample { name: "scale-core", family: SceneFamily::Optimisation, shows: "Worlds of growing size where a few entities move: the work follows what moves. It does not time anything.", right: "The rows received and published stay those of the smallest world, at any count of workers.", measures: "rows received and published, tasks launched, allocations, per step", waits_for: "mires-L1a", concerns: &["ecs", "frame", "task"], timed: false },
    SceneSample { name: "idle-host", family: SceneFamily::Optimisation, shows: "The whole host, its window open on the test image, nothing moving. It does not judge the image itself.", right: "Without a redraw, no submission, no presentation, no wake-up.", measures: "images, submissions, presentations, wake-ups of the threads", waits_for: "mires-L5", concerns: &["gpu", "present", "window"], timed: true },
    SceneSample { name: "cadence-under-load", family: SceneFamily::Optimisation, shows: "A bar crosses the full screen at a constant speed under a load of the processor and of the card. It does not measure the latency.", right: "Every image shown at its time: a steady step, none missed.", measures: "the time each image is shown, images missed, time of the card per image", waits_for: "mires-L6", concerns: &["present", "frame", "gpu"], timed: true },
    SceneSample { name: "latency", family: SceneFamily::Optimisation, shows: "A panorama turned by the mouse: from the hand to the screen. It does not judge the steadiness.", right: "The median within one and a half periods, the slowest within two and a half.", measures: "the latency the engine measures, part by part", waits_for: "mires-L7", concerns: &["present", "input", "frame"], timed: true },
    SceneSample { name: "scale-render", family: SceneFamily::Optimisation, shows: "From one object to a million instances, an empty view, many lights: the work follows what is seen. It does not judge the shading.", right: "Nothing drawn twice at rest, nothing on an empty view, work bounded by what is seen.", measures: "groups, vertices, indirect arguments read again, objects kept, per pass", waits_for: "renderer.md (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "editor-cadence", family: SceneFamily::Optimisation, shows: "The editor in full screen, its 3D view turning, its panels open, under load. It does not judge the engine alone.", right: "A steady step under load, nothing at rest.", measures: "the time each image is shown, and what the interface costs per image", waits_for: "editeur-cadence (P3b)", concerns: &["editor", "controls"], timed: true },
    SceneSample { name: "motion-reprojection", family: SceneFamily::Motion, shows: "A coloured body crosses a room from under a pixel to more than itself per image. It does not judge the shadows.", right: "No trail behind the body, the uncovered ground back at once.", measures: "the trail against the twin, the memory of an uncovering, the delay of a pose", waits_for: "upscaling.md (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-resolve", family: SceneFamily::Ghosting, shows: "A body with a signature glides then stops in a room without colour. Only the judged pass keeps a history.", right: "No signature left where the body was.", measures: "the trail against the twin, at several caps of the rate", waits_for: "upscaling.md (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-contact-shadow", family: SceneFamily::Ghosting, shows: "A body glides then stops, its contact shadow judged alone. It does not judge the other shadows.", right: "No dark trail where the body was.", measures: "the trail against the twin", waits_for: "ombres.md (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-indirect", family: SceneFamily::Ghosting, shows: "A tint carried by a body onto the floor around it, the body gone. It does not judge the direct light.", right: "The tint gone with the body.", measures: "the trail against the fresh world, where the truth is smooth", waits_for: "lumiere-indirecte.md (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-shadow-cache", family: SceneFamily::Ghosting, shows: "A shadow kept in a cache, its caster moved away. It does not judge the shape of the shadow.", right: "The shadow gone with its caster.", measures: "the trail against the fresh world", waits_for: "ombres.md (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-reflection", family: SceneFamily::Ghosting, shows: "A reflection of a body that moved away. It does not judge the sharpness of the reflection.", right: "The reflection gone with the body.", measures: "the trail against the fresh world", waits_for: "lumiere-indirecte.md (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-fog", family: SceneFamily::Ghosting, shows: "A ray in the fog cut by a body that moved away. It does not judge the density of the fog.", right: "The ray whole again once the body left.", measures: "the trail against the fresh world", waits_for: "ciel-et-atmosphere.md (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-street", family: SceneFamily::Ghosting, shows: "A car of blocks drives down a sunny street, half in a shadow, by a light wall. Nothing is isolated.", right: "No pass leaves a trail, all together.", measures: "the trails of every pass together", waits_for: "image-finale.md (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "direct-light", family: SceneFamily::DirectLight, shows: "A dark room of lights from tiny to huge, and the oven: spheres from mirror to matte in a box of glowing walls.", right: "The sphere vanishes into its wall; no energy lost or made.", measures: "the FLIP distance against the hand value and the reference mode, the energy", waits_for: "eclairage.md (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "indirect-light", family: SceneFamily::IndirectLight, shows: "A white room with a red wall and a green one, sealed rooms, a corridor of two bounces. It does not judge the direct light.", right: "The tint of the hand value, no leak into the dark room.", measures: "the tint of a pixel, the leak, the delay of a tint, the noise", waits_for: "lumiere-indirecte.md (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "reflections", family: SceneFamily::Reflections, shows: "A closed hall: what leaves the screen, what hides behind a pillar, metal strips from smooth to rough.", right: "A reflection present when its object is off the screen.", measures: "the FLIP distance against the path tracer, the reflections off the screen", waits_for: "lumiere-indirecte.md (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "shadows", family: SceneFamily::Shadows, shows: "A courtyard under a low sun: wires, fences, thin stems, contacts, moving bodies on a still floor.", right: "No hole, no dash, nothing redrawn on the still floor.", measures: "the FLIP distance on a mask, holes and dashes, pages redrawn", waits_for: "ombres.md (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "object-detail", family: SceneFamily::ObjectDetail, shows: "An avenue of the same objects from two metres to five kilometres, and a level frozen seen up close.", right: "No hole, no back and forth on a still camera; the frozen level looks coarse.", measures: "the jump of a level, holes, thin things covered, back and forth", waits_for: "renderer.md (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "texture-detail", family: SceneFamily::ObjectDetail, shows: "Very fine textures seen up close then far, a camera that rushes. It does not judge the geometry.", right: "No page blurred long, nothing flickering at rest.", measures: "blurred pages after a view arrives, sweeps, flicker of the level chosen", waits_for: "texturing-virtuel.md (P10)", concerns: &["gpu"], timed: false },
    SceneSample { name: "world-detail", family: SceneFamily::WorldDetail, shows: "A district of several kilometres, each cell of a strong colour, a fast drive across it.", right: "No hole at a switch, no freeze during the drive.", measures: "the jump at a switch, cells late, the first whole image", waits_for: "monde.md (P6)", concerns: &["gpu"], timed: false },
    SceneSample { name: "fine-detail-flicker", family: SceneFamily::Flicker, shows: "A wall of test cards finer than a pixel, a slow pan, a cut of the camera.", right: "Nothing flickers on a still view; no false ring.", measures: "the share that flickers, false rings against the reference mode", waits_for: "upscaling.md (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "transparency", family: SceneFamily::Transparency, shows: "Stacks of panes, crossing surfaces, frosted glass, coloured shadows.", right: "The right order at each pixel.", measures: "the FLIP distance against the reference mode, the order per pixel", waits_for: "image-finale.md (P3c)", concerns: &["gpu"], timed: false },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A field of example measured in a unit — of the character, of the sky, of the world —
    /// holds the symbol of that unit, the same in every language, resolved once where the field is
    /// declared: no form reads it again at each image (editeur.md amendment 18). Fault caught: a
    /// unit written as the schemas write it (« m/s2 ») and read back into words at each image and
    /// each move of the pointer; the sun's height and heading, whose unit only their names said.
    #[test]
    fn a_field_of_an_example_holds_the_symbol_of_its_unit() {
        let unit_of = |name: Label| {
            CHARACTER_GROUPS
                .iter()
                .flat_map(|(_, _, _, fields)| fields.iter())
                .chain(SUN_FIELDS.iter())
                .chain(WORLD_FIELDS.iter())
                .find(|(field, ..)| *field == name)
                .map(|(_, kind, ..)| match kind {
                    t3dd_controls::widgets::FormKind::Number(spec) => spec.unit,
                    _ => "",
                })
        };
        assert_eq!(unit_of(Label::SetupAcceleration), Some("m/s²"));
        assert_eq!(unit_of(Label::SetupMaxSlope), Some("°"));
        assert_eq!(unit_of(Label::SetupEyeHeight), Some("m"));
        assert_eq!(unit_of(Label::SetupFootFriction), Some(""));
        assert_eq!(unit_of(Label::SkySunHeight), Some("°"));
        assert_eq!(unit_of(Label::SkySunHeading), Some("°"));
        assert_eq!(unit_of(Label::SkySunIntensity), Some("lx"));
        assert_eq!(unit_of(Label::FieldGravity), Some("m/s²"));
    }

    /// The window of the licences names the set the outlines of the icons come from, its version
    /// and its licence (lot E1b, editeur.md amendment 2, point 3.4).
    #[test]
    fn the_window_of_the_licences_names_the_set_of_the_icons() {
        assert!(
            LICENCES.contains(&["Material Design Icons", "7.4.47", "Apache-2.0"]),
            "the set the outlines come from, its version and its licence"
        );
    }

    #[test]
    fn a_choice_says_its_words_of_the_table_or_its_own_name() {
        for language in [Language::French, Language::English] {
            assert_eq!(
                Choice::Word(Label::ChoiceSystem).text(language),
                Label::ChoiceSystem.text(language)
            );
            assert_eq!(Choice::Name("Deutsch").text(language), "Deutsch");
        }
    }

    /// A page as the test writes it: name, title, end, folder, tint, templates.
    type WebKind = (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        [u8; 3],
        &'static str,
    );

    /// The pages of the window of a new document as the editor of the style shows them, in
    /// French: the name of the kind, the title of its page, the end of its files, its folder, its
    /// tint, its templates (the one chosen at the opening marked `✓`), and « Voir plus ».
    const WEB_KINDS: [WebKind; NEW_KIND_COUNT] = [
        (
            "Scène",
            "Nouvelle scène",
            ".scene.json",
            "Scenes",
            [202, 159, 71],
            "Vide · Base ✓ · 1re personne · 3e personne · Vue de dessus · Voiture · Avion · Studio photo · Cinéma · Architecture · Post-traitement · Voir plus",
        ),
        (
            "Interface",
            "Nouvelle interface",
            ".ui.json",
            "GUI",
            [111, 236, 250],
            "Vide ✓ · HUD · Menu principal · Menu de pause · Menu + contrôles · Pause + contrôles · Voir plus",
        ),
        (
            "Carte de contrôles",
            "Nouvelle carte de contrôles",
            ".input.json",
            "Controls",
            [101, 167, 253],
            "Studio · Personnage ✓ · Véhicule · Vol · Menu · Voir plus",
        ),
        (
            "Graphe d’animation",
            "Nouveau graphe d’animation",
            ".anim.json",
            "Animations",
            [145, 246, 161],
            "Personnage ✓ · Voir plus",
        ),
        (
            "Séquence",
            "Nouvelle séquence",
            ".seq.json",
            "Sequences",
            [212, 180, 253],
            "Cinématique ✓ · Dialogue · Introduction · Jeu · Personnalisée · Voir plus",
        ),
        (
            "Type de feuillage",
            "Nouveau type de feuillage",
            ".foliage.json",
            "Models",
            [66, 219, 177],
            "Par défaut ✓ · Arbre · Buisson · Herbe · Rocher · Voir plus",
        ),
        (
            "Ciel",
            "Nouveau ciel",
            ".gltf",
            "Skyboxes",
            [54, 185, 152],
            "",
        ),
        (
            "Image",
            "Nouvelle image",
            ".png",
            "Images",
            [222, 140, 187],
            "Texture ✓ · Transparente · Ciel 2:1 · Écran · Icône · Voir plus",
        ),
        (
            "Matière",
            "Nouvelle matière",
            ".mtlx",
            "Materials",
            [203, 143, 222],
            "Par défaut ✓ · Métal · Verre · Lumineux · Graphe · Fonction de lumière · Post-traitement · Volume · Fonction · Instance · Voir plus",
        ),
        (
            "Système de particules",
            "Nouveau système de particules",
            ".particles.json",
            "Effects",
            [255, 190, 213],
            "Feu ✓ · Fumée · Étincelles · Pluie · Poussière · Magie · Vide · Voir plus",
        ),
        (
            "Table de données",
            "Nouvelle table de données",
            ".table.json",
            "Data",
            [162, 188, 213],
            "Vide ✓ · Objets · Ennemis",
        ),
        (
            "Couche HLOD",
            "Nouvelle couche HLOD",
            ".hlod.json",
            "HLOD",
            [255, 183, 118],
            "Allégé · Fusionné ✓ · Simplifié · Silhouette",
        ),
        (
            "Avatar",
            "Nouvel avatar",
            ".avatar.json",
            "Avatars",
            [101, 167, 253],
            "",
        ),
        (
            "Script",
            "Nouveau script",
            ".ts",
            "Scripts",
            [136, 179, 52],
            "Vide ✓ · Rotation · Pièce · Arrivée · Lanceur · Porte · Voir plus",
        ),
    ];

    /// The templates of `kind` as the test writes them.
    fn templates_of(kind: &NewKind) -> String {
        let french = crate::labels::Language::French;
        let mut names: Vec<String> = kind
            .templates
            .iter()
            .enumerate()
            .map(|(place, label)| {
                let mark = if place == kind.first { " ✓" } else { "" };
                format!("{}{mark}", label.text(french))
            })
            .collect();
        if kind.more {
            names.push(Label::DocMore.text(french).to_owned());
        }
        names.join(" · ")
    }

    #[test]
    fn the_pages_of_a_new_document_are_those_of_the_editor_of_the_style() {
        let french = crate::labels::Language::French;
        for (kind, (name, title, extension, folder, [red, green, blue], templates)) in
            NEW_KINDS.iter().zip(WEB_KINDS)
        {
            assert_eq!(kind.name.text(french), name);
            assert_eq!(kind.title.text(french), title);
            assert_eq!((kind.extension, kind.folder), (extension, folder), "{name}");
            assert_eq!(
                kind.tint.pixel(),
                t3dd_controls::canvas::rgb(red, green, blue),
                "{name}"
            );
            assert_eq!(templates_of(kind), templates, "{name}");
            assert!(kind.templates.len() < NEW_TILES_MOST);
        }
        assert_eq!(NEW_PROJECT.title.text(french), "Nouveau projet");
        assert_eq!(
            templates_of(&NEW_PROJECT),
            "Vide · Base ✓ · 1re personne · 3e personne · Vue de dessus · Voiture · Avion · Studio photo · Cinéma · Architecture · Post-traitement · Voir plus"
        );
    }

    /// The line of the size of the text writes the scale of the text of the controls, and has its
    /// bounds and its default: whatever the setting holds, the line shows it.
    #[test]
    fn the_line_of_the_size_of_the_text_writes_the_scale_the_text_follows() {
        let Some(rank) = Samples::text_size() else {
            panic!("the line of the size of the text");
        };
        assert_eq!(
            Samples::engine_setting(rank),
            TextValues::SCALE.decl().map(|setting| setting.name)
        );
        assert!(
            (0..ROWS.len())
                .filter(|other| *other != rank)
                .all(|other| Samples::engine_setting(other).is_none()),
            "the other lines write no setting of the engine"
        );
        let Kind::Slider { min, max, .. } = ROWS[rank].kind else {
            panic!("the line of the size of the text is a slider");
        };
        let range = TextValues::SCALE_RANGE;
        assert_eq!((min as f32, max as f32), (*range.start(), *range.end()));
        assert_eq!(
            Samples::new().value(rank),
            Some(&Value::Number(f64::from(TextValues::SCALE_DEFAULT)))
        );
    }

    #[test]
    fn every_line_has_a_name_of_its_own_and_its_default_fits_its_kind() {
        for (rank, row) in ROWS.iter().enumerate() {
            assert_eq!(Samples::rank(row.name), Some(rank), "{} twice", row.name);
            let fits = matches!(
                (row.kind, row.default),
                (Kind::Toggle, Initial::Bool(_))
                    | (
                        Kind::Number { .. } | Kind::Slider { .. },
                        Initial::Number(_)
                    )
                    | (Kind::Text, Initial::Text(_))
                    | (Kind::Color, Initial::Color(_))
                    | (Kind::Action(_), Initial::None)
            ) || matches!((row.kind, row.default),
                (Kind::Choice(choices), Initial::Choice(at)) if usize::from(at) < choices.len());
            assert!(fits, "{}", row.name);
        }
    }

    #[test]
    fn a_value_set_is_read_back_and_put_back_to_its_default() {
        let mut samples = Samples::new();
        let Some(rank) = Samples::rank("appearance.font_scale") else {
            panic!("the line is declared");
        };
        assert!(!samples.changed(rank));
        assert_eq!(samples.set(rank, "1.2"), Ok(()));
        assert_eq!(samples.value(rank), Some(&Value::Number(1.2)));
        assert!(samples.changed(rank));
        assert!(samples.set(rank, "9").is_err());
        samples.reset(rank);
        assert!(!samples.changed(rank));
    }

    #[test]
    fn whether_a_line_holds_its_default_is_read_without_an_allocation() {
        let mut samples = Samples::new();
        let Some(text) = ROWS.iter().position(|row| row.kind == Kind::Text) else {
            panic!("a line of text");
        };
        let Initial::Text(default) = ROWS[text].default else {
            panic!("a text by default");
        };
        assert_eq!(samples.set(text, "another"), Ok(()));
        let counted = allocation_counter::measure(|| {
            assert!(samples.changed(text), "another text");
            for rank in 0..ROWS.len() {
                let _ = samples.changed(rank);
            }
        });
        assert_eq!(counted.count_total, 0);
        assert_eq!(samples.set(text, default), Ok(()));
        assert!(!samples.changed(text), "its default written");
    }
}
