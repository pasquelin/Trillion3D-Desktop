//! The sample data of the window of settings, in one place: the lines whose setting the engine
//! does not declare yet (the language, the appearance, the quality, the sound…), with their
//! values of example; the accounts of the keys of services; the devices. A panel never writes a
//! value of example itself: it reads this table, and the commands `editor.sample.*` change the
//! values here as they change the engine's settings in its registry.

use crate::labels::{LANGUAGE_COUNT, Label, Language, SymbolUnit, words_of_unit};
use t3dd_controls::canvas::{Pixel, rgb};
use t3dd_controls::settings::TextValues;
use t3dd_reflect::Unit;
use t3dd_settings::SettingValue;

use crate::command::Rgb;
use crate::settings::{NavigationSettings, ReduceMotion};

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
/// The names of the languages, each in its own letters, one after the other: what the text makes
/// ready before the settings show them.
pub(crate) fn language_names() -> String {
    let names = LANGUAGES.iter().filter_map(|choice| match choice {
        Choice::Name(name) => Some(*name),
        Choice::Word(_) => None,
    });
    names.collect()
}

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
/// The choices of the navigation, in the order of their settings (`navigation_profile.rs`).
const SCHEMES: &[Choice] = &[
    Choice::Word(Label::NavStudio),
    Choice::Word(Label::NavWalkAndFly),
    Choice::Word(Label::NavSelectAndFly),
    Choice::Word(Label::NavMiddleOrbit),
    Choice::Word(Label::NavAlwaysFly),
    Choice::Word(Label::NavCustom),
];
const ORBITS: &[Choice] = &[
    Choice::Word(Label::OrbitLeftAlt),
    Choice::Word(Label::OrbitLeft),
    Choice::Word(Label::OrbitMiddle),
];
const PANS: &[Choice] = &[
    Choice::Word(Label::OrbitMiddle),
    Choice::Word(Label::PanMiddleShift),
    Choice::Word(Label::PanLeftAltShift),
];
const DOLLIES: &[Choice] = &[
    Choice::Word(Label::DollyRightAlt),
    Choice::Word(Label::DollyMiddleControl),
];
const LEFT_DRAGS: &[Choice] = &[
    Choice::Word(Label::GestureWalk),
    Choice::Word(Label::GestureRectangle),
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

/// How a line shows the value of the setting it writes.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Mirror {
    /// A language, by its rank among the languages after « the system's », the setting by its
    /// code (empty: the system's).
    Language,
    /// A choice, of the same ranks as the setting's.
    Choice,
    /// A switch, the setting's.
    Toggle,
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
    (
        LANGUAGE_ROW,
        crate::settings::EditorSettings::LANGUAGE_NAME,
        Mirror::Language,
    ),
    (
        "appearance.theme",
        crate::settings::LookSettings::THEME_NAME,
        Mirror::Choice,
    ),
    (
        "appearance.density",
        crate::settings::LookSettings::DENSITY_NAME,
        Mirror::Choice,
    ),
    (
        "appearance.accent",
        t3dd_controls::settings::LookValues::ACCENT_NAME,
        Mirror::Color,
    ),
    (
        "appearance.reduce_motion",
        crate::settings::LookSettings::REDUCE_MOTION_NAME,
        Mirror::Motion,
    ),
    (
        "view.handle_size",
        crate::settings::ChartValues::HANDLE_SIZE_NAME,
        Mirror::Number,
    ),
    (
        "view.scheme",
        crate::settings::NavigationSettings::PROFILE_NAME,
        Mirror::Choice,
    ),
    (
        "view.orbit_with",
        crate::settings::NavigationSettings::CUSTOM_ORBIT_NAME,
        Mirror::Choice,
    ),
    (
        "view.pan_with",
        crate::settings::NavigationSettings::CUSTOM_PAN_NAME,
        Mirror::Choice,
    ),
    (
        "view.dolly_with",
        crate::settings::NavigationSettings::CUSTOM_DOLLY_NAME,
        Mirror::Choice,
    ),
    (
        "view.left_drag",
        crate::settings::NavigationSettings::CUSTOM_LEFT_DRAG_NAME,
        Mirror::Choice,
    ),
    (
        "view.fly_keys",
        crate::settings::NavigationSettings::CUSTOM_FLY_NAME,
        Mirror::Choice,
    ),
    (
        "view.fly_speed",
        crate::settings::NavigationSettings::FLY_SPEED_NAME,
        Mirror::Number,
    ),
    (
        "view.boost",
        crate::settings::NavigationSettings::BOOST_FACTOR_NAME,
        Mirror::Number,
    ),
    (
        "view.orbit_selection",
        crate::settings::NavigationSettings::ORBIT_SELECTION_NAME,
        Mirror::Toggle,
    ),
    (
        "view.orbit_cursor",
        crate::settings::NavigationSettings::ORBIT_POINTER_NAME,
        Mirror::Toggle,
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
    row(PageId::Three, "view.pan_with", (Label::RowPanWith, None), Kind::Choice(PANS), Initial::Choice(0)),
    row(PageId::Three, "view.dolly_with", (Label::RowDollyWith, None), Kind::Choice(DOLLIES), Initial::Choice(0)),
    row(PageId::Three, "view.left_drag", (Label::RowLeftDrag, None), Kind::Choice(LEFT_DRAGS), Initial::Choice(0)),
    row(PageId::Three, "view.fly_keys", (Label::RowFlyKeys, None), Kind::Choice(FLIES), Initial::Choice(0)),
    row(PageId::Three, "view.orbit_selection", (Label::RowOrbitSelection, Some(Label::RowOrbitSelectionHelp)), Kind::Toggle, Initial::Bool(true)),
    row(PageId::Three, "view.orbit_cursor", (Label::RowOrbitCursor, None), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Three, "view.fly_speed", (Label::RowFlySpeed, Some(Label::RowFlySpeedHelp)), Kind::Slider { min: *NavigationSettings::FLY_SPEED_RANGE.start(), max: *NavigationSettings::FLY_SPEED_RANGE.end(), step: 0.5 }, Initial::Number(NavigationSettings::FLY_SPEED_DEFAULT)),
    row(PageId::Three, "view.boost", (Label::RowBoost, Some(Label::RowBoostHelp)), Kind::Slider { min: *NavigationSettings::BOOST_FACTOR_RANGE.start(), max: *NavigationSettings::BOOST_FACTOR_RANGE.end(), step: 0.5 }, Initial::Number(NavigationSettings::BOOST_FACTOR_DEFAULT)),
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
    ["Noto Sans", "2.015", t3dd_fonts::LICENCE],
    ["Noto Sans Arabic", "2.013", t3dd_fonts::LICENCE],
    ["Noto Sans Devanagari", "2.007", t3dd_fonts::LICENCE],
    ["Noto Sans JP", "2.004", t3dd_fonts::LICENCE],
    ["Noto Sans KR", "2.004", t3dd_fonts::LICENCE],
    ["Noto Sans SC", "2.004", t3dd_fonts::LICENCE],
    ["Noto Sans Symbols", "2.003", t3dd_fonts::LICENCE],
    ["Noto Sans Symbols 2", "2.008", t3dd_fonts::LICENCE],
    ["objc2", "0.6.5", "MIT"],
    ["objc2-foundation", "0.3.2", "MIT"],
    ["objc2-metal", "0.3.2", "Zlib OR Apache-2.0 OR MIT"],
    ["objc2-quartz-core", "0.3.2", "Zlib OR Apache-2.0 OR MIT"],
    ["raw-window-handle", "0.6.2", "MIT OR Apache-2.0 OR Zlib"],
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
    &["Scenes/Main.scene.toml", "Scenes/Menu.scene.toml"],
    &["Avatars/Walker.avatar.json"],
    &["Interfaces/Hud.gui.json", "Interfaces/Pause.gui.json"],
    &["Controls/Default.input.json"],
    &["Scenes/Main.scene.toml", "Scenes/Menu.scene.toml"],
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
            (Mirror::Toggle, Value::Bool(on)) => on.to_string(),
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
                (Mirror::Toggle, Some(SettingValue::Bool(on))) => Value::Bool(*on),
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

/// A family of test scenes, one per phenomenon (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/003-mires-architecture.md §3.2), in the order of the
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
/// (`011-affichage-a-l-ecran-et-latence`, A1.3, time 0: a table of example drawn from §3.5 and §3.7;
/// `test_scenes.list` takes its place at time 3): its stable name, its family (its two sentences
/// and what it measures, in every language, are [`scene_words`]), the lots it waits for before it
/// plays, the domains of settings of the systems it judges (`concerns`, A1.5), and whether it
/// times what the screen shows (never in a pane, A1.2 C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SceneSample {
    pub(crate) name: &'static str,
    pub(crate) family: SceneFamily,
    pub(crate) waits_for: &'static str,
    pub(crate) concerns: &'static [&'static str],
    pub(crate) timed: bool,
}

/// Fixed (structure): data of example: what each test scene of [`SCENES`] shows and does not
/// judge, what is right, and what it measures, in each language of the style, in the order of
/// [`Language::ALL`] (the English words the contract's, docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/003-mires-architecture.md §3.5, §3.7), under
/// the name of its scene, in the order of [`SCENES`].
#[rustfmt::skip]
static SCENE_WORDS: [(&str, [[&str; SCENE_SENTENCES]; LANGUAGE_COUNT]); SCENE_COUNT] = [
    ("idle-core", [
        ["Un monde de l’ECS que rien ne bouge : le moteur ne doit rien faire. Elle ne couvre ni la fenêtre ni la carte graphique.", "Aucun pas joué, aucun réveil au-delà d’un par seconde, aucune allocation.", "pas joués et dormis, réveils du chef d’orchestre, tâches lancées, allocations"],
        ["A world of the ECS that nothing moves: the engine must do nothing. It does not cover the window nor the graphics card.", "No step played, no wake-up past one a second, no allocation.", "steps played and slept, wake-ups of the conductor, tasks launched, allocations"],
        ["Eine ECS-Welt, in der sich nichts bewegt: Die Engine darf nichts tun. Fenster und Grafikkarte deckt sie nicht ab.", "Kein Schritt gespielt, kein Aufwachen über eines pro Sekunde, keine Allokation.", "gespielte und geschlafene Schritte, Aufwachen des Dirigenten, gestartete Aufgaben, Allokationen"],
        ["Un mundo del ECS que nada mueve: el motor no debe hacer nada. No cubre la ventana ni la tarjeta gráfica.", "Ningún paso jugado, ningún despertar más allá de uno por segundo, ninguna asignación.", "pasos jugados y dormidos, despertares del director, tareas lanzadas, asignaciones"],
        ["ECS की एक दुनिया जिसे कुछ नहीं हिलाता: इंजन को कुछ नहीं करना चाहिए। यह विंडो या ग्राफ़िक्स कार्ड को नहीं परखता।", "कोई चरण नहीं चला, एक प्रति सेकंड से अधिक जागना नहीं, कोई आवंटन नहीं।", "चले और सोए चरण, संचालक का जागना, शुरू किए गए कार्य, आवंटन"],
        ["Dunia ECS yang tidak digerakkan apa pun: mesin tidak boleh melakukan apa-apa. Tidak mencakup jendela maupun kartu grafis.", "Tidak ada langkah dijalankan, tidak ada bangun lebih dari sekali per detik, tidak ada alokasi.", "langkah yang dijalankan dan ditidurkan, bangunnya konduktor, tugas yang diluncurkan, alokasi"],
        ["Un mondo dell’ECS che nulla muove: il motore non deve fare nulla. Non copre la finestra né la scheda grafica.", "Nessun passo eseguito, nessun risveglio oltre uno al secondo, nessuna allocazione.", "passi eseguiti e dormiti, risvegli del direttore, attività avviate, allocazioni"],
        ["何も動かない ECS の世界：エンジンは何もしてはなりません。ウィンドウとグラフィックスカードは対象外です。", "ステップの実行なし、毎秒 1 回を超える起床なし、割り当てなし。", "実行・休止したステップ、指揮役の起床、起動したタスク、割り当て"],
        ["아무것도 움직이지 않는 ECS 세계: 엔진은 아무것도 하지 않아야 합니다. 창과 그래픽 카드는 다루지 않습니다.", "실행된 단계 없음, 초당 한 번을 넘는 깨어남 없음, 할당 없음.", "실행되고 잠든 단계, 지휘자의 깨어남, 시작된 작업, 할당"],
        ["Um mundo do ECS que nada move: o motor não deve fazer nada. Não cobre a janela nem a placa gráfica.", "Nenhum passo executado, nenhum despertar além de um por segundo, nenhuma alocação.", "passos executados e dormidos, despertares do maestro, tarefas lançadas, alocações"],
        ["Мир ECS, который ничто не двигает: движок не должен ничего делать. Окно и видеокарту она не охватывает.", "Ни одного шага, не больше одного пробуждения в секунду, ни одного выделения памяти.", "выполненные шаги и шаги во сне, пробуждения дирижёра, запущенные задачи, выделения памяти"],
        ["Hiçbir şeyin kıpırdatmadığı bir ECS dünyası: motor hiçbir şey yapmamalı. Pencereyi ve ekran kartını kapsamaz.", "Oynatılan adım yok, saniyede birden fazla uyanma yok, ayırma yok.", "oynatılan ve uyunan adımlar, şefin uyanmaları, başlatılan görevler, ayırmalar"],
        ["Một thế giới ECS không gì di chuyển: động cơ không được làm gì. Nó không bao gồm cửa sổ hay card đồ họa.", "Không bước nào chạy, không thức dậy quá một lần mỗi giây, không cấp phát.", "các bước đã chạy và đã ngủ, số lần nhạc trưởng thức dậy, tác vụ đã khởi chạy, cấp phát"],
        ["一个没有任何东西移动的 ECS 世界：引擎不应做任何事。它不涉及窗口和显卡。", "没有执行任何步，每秒唤醒不超过一次，没有分配。", "执行与休眠的步、调度者的唤醒、启动的任务、分配"],
        ["عالم ECS لا يحرّكه شيء: يجب ألّا يفعل المحرك شيئًا. لا يشمل النافذة ولا بطاقة الرسوم.", "لا خطوة مُنفَّذة، ولا استيقاظ أكثر من مرة في الثانية، ولا تخصيص.", "الخطوات المُنفَّذة والنائمة، استيقاظات المايسترو، المهام المُشغَّلة، التخصيصات"],
    ]),
    ("scale-core", [
        ["Des mondes de taille croissante où quelques entités bougent : le travail suit ce qui bouge. Elle ne chronomètre rien.", "Les lignes reçues et publiées restent celles du plus petit monde, quel que soit le nombre d’ouvriers.", "lignes reçues et publiées, tâches lancées, allocations, par pas"],
        ["Worlds of growing size where a few entities move: the work follows what moves. It does not time anything.", "The rows received and published stay those of the smallest world, at any count of workers.", "rows received and published, tasks launched, allocations, per step"],
        ["Welten wachsender Größe, in denen sich wenige Entitäten bewegen: Die Arbeit folgt dem, was sich bewegt. Sie misst keine Zeit.", "Die empfangenen und veröffentlichten Zeilen bleiben die der kleinsten Welt, bei jeder Zahl von Arbeitern.", "empfangene und veröffentlichte Zeilen, gestartete Aufgaben, Allokationen, pro Schritt"],
        ["Mundos de tamaño creciente donde se mueven unas pocas entidades: el trabajo sigue a lo que se mueve. No cronometra nada.", "Las filas recibidas y publicadas siguen siendo las del mundo más pequeño, con cualquier número de trabajadores.", "filas recibidas y publicadas, tareas lanzadas, asignaciones, por paso"],
        ["बढ़ते आकार की दुनियाएँ जिनमें कुछ इकाइयाँ हिलती हैं: काम उसी के पीछे चलता है जो हिलता है। यह कुछ भी समय से नहीं मापता।", "प्राप्त और प्रकाशित पंक्तियाँ सबसे छोटी दुनिया जितनी ही रहती हैं, कर्मियों की किसी भी संख्या पर।", "प्राप्त और प्रकाशित पंक्तियाँ, शुरू किए गए कार्य, आवंटन, प्रति चरण"],
        ["Dunia dengan ukuran yang bertambah tempat beberapa entitas bergerak: pekerjaan mengikuti apa yang bergerak. Tidak mengukur waktu apa pun.", "Baris yang diterima dan diterbitkan tetap sama dengan dunia terkecil, berapa pun jumlah pekerjanya.", "baris yang diterima dan diterbitkan, tugas yang diluncurkan, alokasi, per langkah"],
        ["Mondi di dimensione crescente in cui poche entità si muovono: il lavoro segue ciò che si muove. Non cronometra nulla.", "Le righe ricevute e pubblicate restano quelle del mondo più piccolo, con qualsiasi numero di lavoratori.", "righe ricevute e pubblicate, attività avviate, allocazioni, per passo"],
        ["少数のエンティティが動く、大きさが増していく世界：仕事は動くものに従います。時間は計測しません。", "受信・公開された行は、ワーカー数にかかわらず最小の世界と同じままです。", "受信・公開された行、起動したタスク、割り当て（ステップごと）"],
        ["몇몇 개체가 움직이는, 크기가 커지는 세계들: 작업은 움직이는 것을 따릅니다. 시간은 재지 않습니다.", "받고 게시한 행은 작업자 수와 관계없이 가장 작은 세계의 것과 같습니다.", "받고 게시한 행, 시작된 작업, 할당(단계별)"],
        ["Mundos de tamanho crescente onde poucas entidades se movem: o trabalho segue o que se move. Não cronometra nada.", "As linhas recebidas e publicadas continuam as do menor mundo, com qualquer número de trabalhadores.", "linhas recebidas e publicadas, tarefas lançadas, alocações, por passo"],
        ["Миры растущего размера, где движутся несколько сущностей: работа следует за тем, что движется. Время она не измеряет.", "Полученные и опубликованные строки остаются такими же, как в самом маленьком мире, при любом числе рабочих.", "полученные и опубликованные строки, запущенные задачи, выделения памяти, за шаг"],
        ["Birkaç varlığın hareket ettiği, giderek büyüyen dünyalar: iş, hareket edeni izler. Hiçbir şeyin süresini ölçmez.", "Alınan ve yayımlanan satırlar, işçi sayısı ne olursa olsun en küçük dünyanınkiyle aynı kalır.", "alınan ve yayımlanan satırlar, başlatılan görevler, ayırmalar, adım başına"],
        ["Những thế giới có kích thước tăng dần, nơi vài thực thể di chuyển: công việc đi theo những gì di chuyển. Nó không đo thời gian.", "Số dòng nhận và công bố vẫn bằng của thế giới nhỏ nhất, với bất kỳ số luồng làm việc nào.", "dòng nhận và công bố, tác vụ đã khởi chạy, cấp phát, mỗi bước"],
        ["规模不断增大的世界，其中只有少数实体移动：工作量跟随移动的东西。它不计时。", "无论工作线程多少，接收与发布的行数都与最小的世界相同。", "接收与发布的行、启动的任务、分配（每步）"],
        ["عوالم يكبر حجمها تتحرك فيها بضع كيانات: العمل يتبع ما يتحرك. لا تقيس الوقت.", "تبقى الصفوف المستلمة والمنشورة هي نفسها صفوف أصغر عالم، أيًّا كان عدد العمّال.", "الصفوف المستلمة والمنشورة، المهام المُشغَّلة، التخصيصات، لكل خطوة"],
    ]),
    ("idle-host", [
        ["L’hôte entier, sa fenêtre ouverte sur l’image d’essai, rien ne bouge. Elle ne juge pas l’image elle-même.", "Sans image à refaire, aucune soumission, aucune présentation, aucun réveil.", "images, soumissions, présentations, réveils des fils"],
        ["The whole host, its window open on the test image, nothing moving. It does not judge the image itself.", "Without a redraw, no submission, no presentation, no wake-up.", "images, submissions, presentations, wake-ups of the threads"],
        ["Der ganze Host, sein Fenster auf das Testbild geöffnet, nichts bewegt sich. Das Bild selbst beurteilt sie nicht.", "Ohne Neuzeichnen keine Übermittlung, keine Präsentation, kein Aufwachen.", "Bilder, Übermittlungen, Präsentationen, Aufwachen der Threads"],
        ["El anfitrión entero, su ventana abierta sobre la imagen de prueba, nada se mueve. No juzga la imagen en sí.", "Sin redibujado, ningún envío, ninguna presentación, ningún despertar.", "imágenes, envíos, presentaciones, despertares de los hilos"],
        ["पूरा होस्ट, उसकी विंडो परीक्षण छवि पर खुली, कुछ नहीं हिलता। यह स्वयं छवि को नहीं परखता।", "दोबारा बनाने को कुछ न हो तो कोई सबमिशन नहीं, कोई प्रस्तुति नहीं, कोई जागना नहीं।", "छवियाँ, सबमिशन, प्रस्तुतियाँ, थ्रेड का जागना"],
        ["Seluruh host, jendelanya terbuka pada gambar uji, tidak ada yang bergerak. Tidak menilai gambar itu sendiri.", "Tanpa penggambaran ulang, tidak ada pengiriman, presentasi, maupun bangun.", "gambar, pengiriman, presentasi, bangunnya utas"],
        ["L’host intero, la sua finestra aperta sull’immagine di prova, nulla si muove. Non giudica l’immagine in sé.", "Senza ridisegno, nessun invio, nessuna presentazione, nessun risveglio.", "immagini, invii, presentazioni, risvegli dei thread"],
        ["ホスト全体。ウィンドウはテスト画像を開いたまま、何も動きません。画像そのものは判定しません。", "再描画がなければ、送信も表示も起床もありません。", "画像、送信、表示、スレッドの起床"],
        ["호스트 전체, 창은 테스트 이미지를 연 채, 아무것도 움직이지 않습니다. 이미지 자체는 판단하지 않습니다.", "다시 그릴 것이 없으면 제출도, 표시도, 깨어남도 없습니다.", "이미지, 제출, 표시, 스레드의 깨어남"],
        ["O anfitrião inteiro, a sua janela aberta na imagem de teste, nada se move. Não julga a imagem em si.", "Sem redesenho, nenhum envio, nenhuma apresentação, nenhum despertar.", "imagens, envios, apresentações, despertares das threads"],
        ["Весь хост, его окно открыто на тестовом изображении, ничто не движется. Само изображение она не оценивает.", "Без перерисовки — ни отправки, ни показа, ни пробуждения.", "изображения, отправки, показы, пробуждения потоков"],
        ["Tüm ana bilgisayar, penceresi deneme görüntüsüne açık, hiçbir şey kıpırdamıyor. Görüntünün kendisini değerlendirmez.", "Yeniden çizim yoksa gönderim, sunum ve uyanma da yok.", "görüntüler, gönderimler, sunumlar, iş parçacıklarının uyanmaları"],
        ["Toàn bộ máy chủ, cửa sổ mở trên ảnh thử, không gì di chuyển. Nó không đánh giá bản thân ảnh.", "Không vẽ lại thì không gửi, không trình chiếu, không thức dậy.", "ảnh, lần gửi, lần trình chiếu, lần các luồng thức dậy"],
        ["整个宿主，窗口打开着测试图像，没有任何东西移动。它不评判图像本身。", "不需要重绘时，没有提交、没有呈现、没有唤醒。", "图像、提交、呈现、线程唤醒"],
        ["المضيف كله، نافذته مفتوحة على صورة الاختبار، ولا شيء يتحرك. لا تحكم على الصورة نفسها.", "بلا إعادة رسم، لا إرسال ولا عرض ولا استيقاظ.", "الصور، عمليات الإرسال، العروض، استيقاظات الخيوط"],
    ]),
    ("cadence-under-load", [
        ["Une barre traverse le plein écran à vitesse constante sous une charge du processeur et de la carte. Elle ne mesure pas la latence.", "Chaque image montrée à son heure : un pas régulier, aucune manquée.", "l’heure où chaque image est montrée, les images manquées, le temps de la carte par image"],
        ["A bar crosses the full screen at a constant speed under a load of the processor and of the card. It does not measure the latency.", "Every image shown at its time: a steady step, none missed.", "the time each image is shown, images missed, time of the card per image"],
        ["Ein Balken quert den Vollbildschirm mit konstanter Geschwindigkeit unter Last von Prozessor und Karte. Die Latenz misst sie nicht.", "Jedes Bild zu seiner Zeit gezeigt: ein gleichmäßiger Takt, keines verpasst.", "der Zeitpunkt, zu dem jedes Bild gezeigt wird, verpasste Bilder, Zeit der Karte pro Bild"],
        ["Una barra cruza la pantalla completa a velocidad constante bajo una carga del procesador y de la tarjeta. No mide la latencia.", "Cada imagen mostrada a su hora: un paso regular, ninguna perdida.", "la hora en que se muestra cada imagen, imágenes perdidas, tiempo de la tarjeta por imagen"],
        ["प्रोसेसर और कार्ड पर भार के बीच एक पट्टी स्थिर गति से पूरी स्क्रीन पार करती है। यह विलंब नहीं मापता।", "हर छवि अपने समय पर दिखे: एक नियमित लय, कोई छूटी नहीं।", "हर छवि दिखने का समय, छूटी छवियाँ, प्रति छवि कार्ड का समय"],
        ["Sebuah batang melintasi layar penuh dengan kecepatan tetap di bawah beban prosesor dan kartu. Tidak mengukur latensi.", "Setiap gambar tampil tepat waktu: langkah yang teratur, tak satu pun terlewat.", "waktu tiap gambar ditampilkan, gambar yang terlewat, waktu kartu per gambar"],
        ["Una barra attraversa lo schermo intero a velocità costante sotto un carico del processore e della scheda. Non misura la latenza.", "Ogni immagine mostrata al suo momento: un passo regolare, nessuna mancata.", "l’istante in cui ogni immagine è mostrata, immagini mancate, tempo della scheda per immagine"],
        ["プロセッサとカードに負荷をかけた状態で、バーが一定の速さで全画面を横切ります。遅延は測りません。", "すべての画像が時間どおりに表示され、一定の歩調で、取りこぼしはありません。", "各画像が表示される時刻、取りこぼした画像、画像ごとのカードの時間"],
        ["프로세서와 카드에 부하가 걸린 상태에서 막대가 일정한 속도로 전체 화면을 가로지릅니다. 지연은 재지 않습니다.", "모든 이미지가 제때 표시됨: 고른 걸음, 놓친 것 없음.", "각 이미지가 표시되는 시각, 놓친 이미지, 이미지당 카드 시간"],
        ["Uma barra atravessa o ecrã inteiro a velocidade constante sob uma carga do processador e da placa. Não mede a latência.", "Cada imagem mostrada na sua hora: um passo regular, nenhuma perdida.", "a hora em que cada imagem é mostrada, imagens perdidas, tempo da placa por imagem"],
        ["Полоса пересекает весь экран с постоянной скоростью под нагрузкой процессора и карты. Задержку она не измеряет.", "Каждое изображение показано вовремя: ровный шаг, ни одного пропуска.", "момент показа каждого изображения, пропущенные изображения, время карты на изображение"],
        ["İşlemci ve kart yük altındayken bir çubuk tam ekranı sabit hızla geçer. Gecikmeyi ölçmez.", "Her görüntü zamanında gösterilir: düzenli bir adım, hiçbiri kaçmaz.", "her görüntünün gösterildiği an, kaçan görüntüler, görüntü başına kart süresi"],
        ["Một thanh băng qua toàn màn hình với tốc độ không đổi dưới tải của bộ xử lý và card. Nó không đo độ trễ.", "Mỗi ảnh hiện đúng lúc: nhịp đều, không ảnh nào bị lỡ.", "thời điểm mỗi ảnh được hiển thị, ảnh bị lỡ, thời gian của card mỗi ảnh"],
        ["在处理器和显卡负载下，一根条以恒定速度横穿全屏。它不测量延迟。", "每帧都按时显示：步调均匀，无一遗漏。", "每帧显示的时刻、遗漏的帧、每帧的显卡时间"],
        ["شريط يعبر ملء الشاشة بسرعة ثابتة تحت حِمل على المعالج والبطاقة. لا تقيس زمن الاستجابة.", "كل صورة تُعرض في وقتها: خطوة منتظمة، دون فوات أي صورة.", "وقت عرض كل صورة، الصور الفائتة، زمن البطاقة لكل صورة"],
    ]),
    ("latency", [
        ["Un panorama tourné par la souris : de la main à l’écran. Elle ne juge pas la régularité.", "La médiane sous une période et demie, la plus lente sous deux et demie.", "la latence que le moteur mesure, partie par partie"],
        ["A panorama turned by the mouse: from the hand to the screen. It does not judge the steadiness.", "The median within one and a half periods, the slowest within two and a half.", "the latency the engine measures, part by part"],
        ["Ein Panorama, mit der Maus gedreht: von der Hand bis zum Bildschirm. Die Gleichmäßigkeit beurteilt sie nicht.", "Der Median unter anderthalb Perioden, der langsamste unter zweieinhalb.", "die Latenz, die die Engine misst, Teil für Teil"],
        ["Un panorama girado con el ratón: de la mano a la pantalla. No juzga la regularidad.", "La mediana por debajo de un periodo y medio, la más lenta por debajo de dos y medio.", "la latencia que mide el motor, parte por parte"],
        ["माउस से घुमाया गया एक पैनोरमा: हाथ से स्क्रीन तक। यह नियमितता को नहीं परखता।", "माध्यिका डेढ़ अवधि के भीतर, सबसे धीमी ढाई के भीतर।", "इंजन द्वारा मापा गया विलंब, भाग दर भाग"],
        ["Panorama yang diputar dengan tetikus: dari tangan ke layar. Tidak menilai keteraturan.", "Median di bawah satu setengah periode, yang paling lambat di bawah dua setengah.", "latensi yang diukur mesin, bagian demi bagian"],
        ["Un panorama ruotato dal mouse: dalla mano allo schermo. Non giudica la regolarità.", "La mediana entro un periodo e mezzo, la più lenta entro due e mezzo.", "la latenza che il motore misura, parte per parte"],
        ["マウスで回すパノラマ：手から画面まで。滑らかさは判定しません。", "中央値は 1.5 周期以内、最も遅いものは 2.5 周期以内。", "エンジンが測る遅延（部分ごと）"],
        ["마우스로 돌리는 파노라마: 손에서 화면까지. 고르기는 판단하지 않습니다.", "중앙값은 1.5주기 이내, 가장 느린 것은 2.5주기 이내.", "엔진이 측정하는 지연, 부분별"],
        ["Um panorama rodado pelo rato: da mão ao ecrã. Não julga a regularidade.", "A mediana abaixo de um período e meio, a mais lenta abaixo de dois e meio.", "a latência que o motor mede, parte por parte"],
        ["Панорама, вращаемая мышью: от руки до экрана. Равномерность она не оценивает.", "Медиана в пределах полутора периодов, самая медленная — в пределах двух с половиной.", "задержка, которую измеряет движок, по частям"],
        ["Fareyle döndürülen bir panorama: elden ekrana. Düzenliliği değerlendirmez.", "Medyan bir buçuk periyodun, en yavaşı iki buçuk periyodun altında.", "motorun ölçtüğü gecikme, parça parça"],
        ["Một ảnh toàn cảnh xoay bằng chuột: từ tay đến màn hình. Nó không đánh giá độ đều.", "Trung vị dưới một chu kỳ rưỡi, chậm nhất dưới hai chu kỳ rưỡi.", "độ trễ mà động cơ đo, từng phần"],
        ["用鼠标转动的全景：从手到屏幕。它不评判平稳性。", "中位数在 1.5 个周期内，最慢的在 2.5 个周期内。", "引擎逐部分测得的延迟"],
        ["بانوراما تُدار بالفأرة: من اليد إلى الشاشة. لا تحكم على الانتظام.", "الوسيط أقل من دورة ونصف، والأبطأ أقل من دورتين ونصف.", "زمن الاستجابة الذي يقيسه المحرك، جزءًا جزءًا"],
    ]),
    ("scale-render", [
        ["D’un objet à un million d’instances, une vue vide, de nombreuses lumières : le travail suit ce qui est vu. Elle ne juge pas l’ombrage.", "Rien dessiné deux fois au repos, rien sur une vue vide, un travail borné par ce qui est vu.", "groupes, sommets, arguments indirects relus, objets gardés, par passe"],
        ["From one object to a million instances, an empty view, many lights: the work follows what is seen. It does not judge the shading.", "Nothing drawn twice at rest, nothing on an empty view, work bounded by what is seen.", "groups, vertices, indirect arguments read again, objects kept, per pass"],
        ["Von einem Objekt bis zu einer Million Instanzen, eine leere Ansicht, viele Lichter: Die Arbeit folgt dem Sichtbaren. Die Schattierung beurteilt sie nicht.", "Nichts doppelt gezeichnet in Ruhe, nichts bei leerer Ansicht, Arbeit begrenzt durch das Sichtbare.", "Gruppen, Eckpunkte, erneut gelesene indirekte Argumente, behaltene Objekte, pro Durchgang"],
        ["De un objeto a un millón de instancias, una vista vacía, muchas luces: el trabajo sigue a lo que se ve. No juzga el sombreado.", "Nada dibujado dos veces en reposo, nada en una vista vacía, trabajo acotado por lo que se ve.", "grupos, vértices, argumentos indirectos releídos, objetos conservados, por pasada"],
        ["एक वस्तु से दस लाख प्रतियों तक, एक खाली दृश्य, कई रोशनियाँ: काम वही करता है जो दिखता है। यह छायांकन को नहीं परखता।", "विश्राम में कुछ भी दो बार नहीं बनता, खाली दृश्य पर कुछ नहीं, काम दिखने वाले से सीमित।", "समूह, शीर्ष, दोबारा पढ़े अप्रत्यक्ष तर्क, रखी गई वस्तुएँ, प्रति पास"],
        ["Dari satu objek hingga sejuta instans, tampilan kosong, banyak cahaya: pekerjaan mengikuti apa yang terlihat. Tidak menilai pewarnaan.", "Tidak ada yang digambar dua kali saat diam, tidak ada pada tampilan kosong, pekerjaan dibatasi oleh yang terlihat.", "grup, verteks, argumen tak langsung yang dibaca ulang, objek yang disimpan, per lintasan"],
        ["Da un oggetto a un milione di istanze, una vista vuota, molte luci: il lavoro segue ciò che si vede. Non giudica l’ombreggiatura.", "Nulla disegnato due volte a riposo, nulla su una vista vuota, lavoro limitato da ciò che si vede.", "gruppi, vertici, argomenti indiretti riletti, oggetti tenuti, per passata"],
        ["1 個のオブジェクトから 100 万インスタンスまで、空のビュー、多数のライト：仕事は見えるものに従います。陰影は判定しません。", "静止時に二重描画なし、空のビューでは何もなし、仕事は見えるものに比例。", "グループ、頂点、再読込した間接引数、保持したオブジェクト（パスごと）"],
        ["객체 하나에서 인스턴스 백만 개까지, 빈 보기, 많은 조명: 작업은 보이는 것을 따릅니다. 셰이딩은 판단하지 않습니다.", "정지 시 두 번 그리지 않음, 빈 보기에서는 아무것도 없음, 작업은 보이는 것으로 제한.", "그룹, 정점, 다시 읽은 간접 인수, 유지된 객체, 패스별"],
        ["De um objeto a um milhão de instâncias, uma vista vazia, muitas luzes: o trabalho segue o que se vê. Não julga o sombreamento.", "Nada desenhado duas vezes em repouso, nada numa vista vazia, trabalho limitado pelo que se vê.", "grupos, vértices, argumentos indiretos relidos, objetos mantidos, por passagem"],
        ["От одного объекта до миллиона экземпляров, пустой вид, много источников света: работа следует за видимым. Затенение она не оценивает.", "В покое ничего не рисуется дважды, на пустом виде — ничего, работа ограничена видимым.", "группы, вершины, повторно прочитанные косвенные аргументы, сохранённые объекты, за проход"],
        ["Bir nesneden bir milyon örneğe, boş bir görünüm, birçok ışık: iş görüneni izler. Gölgelendirmeyi değerlendirmez.", "Durağanken hiçbir şey iki kez çizilmez, boş görünümde hiçbir şey, iş görünenle sınırlı.", "gruplar, köşeler, yeniden okunan dolaylı argümanlar, tutulan nesneler, geçiş başına"],
        ["Từ một vật thể đến một triệu bản thể, một khung nhìn trống, nhiều đèn: công việc đi theo những gì được thấy. Nó không đánh giá đổ bóng.", "Không vẽ gì hai lần khi đứng yên, không gì trên khung nhìn trống, công việc giới hạn bởi những gì được thấy.", "nhóm, đỉnh, đối số gián tiếp đọc lại, vật thể giữ lại, mỗi lượt"],
        ["从一个物体到一百万个实例、空视图、大量灯光：工作量跟随可见之物。它不评判着色。", "静止时不重复绘制，空视图时不绘制，工作量受可见之物限制。", "组、顶点、重新读取的间接参数、保留的物体（每遍）"],
        ["من جسم واحد إلى مليون نسخة، عرض فارغ، أضواء كثيرة: العمل يتبع ما يُرى. لا تحكم على التظليل.", "لا شيء يُرسم مرتين في السكون، ولا شيء في عرض فارغ، والعمل محدود بما يُرى.", "المجموعات، الرؤوس، الوسائط غير المباشرة المعاد قراءتها، الأجسام المحفوظة، لكل تمريرة"],
    ]),
    ("editor-cadence", [
        ["L’éditeur en plein écran, sa vue 3D qui tourne, ses panneaux ouverts, sous charge. Elle ne juge pas le moteur seul.", "Un pas régulier sous charge, rien au repos.", "l’heure où chaque image est montrée, et ce que l’interface coûte par image"],
        ["The editor in full screen, its 3D view turning, its panels open, under load. It does not judge the engine alone.", "A steady step under load, nothing at rest.", "the time each image is shown, and what the interface costs per image"],
        ["Der Editor im Vollbild, seine 3D-Ansicht dreht sich, seine Bedienfelder offen, unter Last. Die Engine allein beurteilt sie nicht.", "Ein gleichmäßiger Takt unter Last, nichts in Ruhe.", "der Zeitpunkt, zu dem jedes Bild gezeigt wird, und was die Oberfläche pro Bild kostet"],
        ["El editor a pantalla completa, su vista 3D girando, sus paneles abiertos, bajo carga. No juzga el motor solo.", "Un paso regular bajo carga, nada en reposo.", "la hora en que se muestra cada imagen, y lo que cuesta la interfaz por imagen"],
        ["पूरी स्क्रीन पर एडिटर, उसका 3D दृश्य घूमता, पैनल खुले, भार के बीच। यह अकेले इंजन को नहीं परखता।", "भार में नियमित लय, विश्राम में कुछ नहीं।", "हर छवि दिखने का समय, और प्रति छवि इंटरफ़ेस की लागत"],
        ["Editor dalam layar penuh, tampilan 3D-nya berputar, panelnya terbuka, di bawah beban. Tidak menilai mesin saja.", "Langkah teratur di bawah beban, tidak ada apa-apa saat diam.", "waktu tiap gambar ditampilkan, dan biaya antarmuka per gambar"],
        ["L’editor a schermo intero, la sua vista 3D che ruota, i pannelli aperti, sotto carico. Non giudica il solo motore.", "Un passo regolare sotto carico, nulla a riposo.", "l’istante in cui ogni immagine è mostrata, e quanto costa l’interfaccia per immagine"],
        ["全画面のエディター、回る 3D ビュー、開いたパネル、負荷あり。エンジン単体は判定しません。", "負荷下でも一定の歩調、静止時は何もしない。", "各画像が表示される時刻と、画像ごとのインターフェースの負担"],
        ["전체 화면의 편집기, 도는 3D 보기, 열린 패널, 부하 상태. 엔진만 따로 판단하지는 않습니다.", "부하에서도 고른 걸음, 정지 시에는 아무것도 없음.", "각 이미지가 표시되는 시각과 이미지당 인터페이스 비용"],
        ["O editor em ecrã inteiro, a sua vista 3D a rodar, os painéis abertos, sob carga. Não julga o motor sozinho.", "Um passo regular sob carga, nada em repouso.", "a hora em que cada imagem é mostrada, e o que a interface custa por imagem"],
        ["Редактор во весь экран, его 3D-вид вращается, панели открыты, под нагрузкой. Движок отдельно она не оценивает.", "Ровный шаг под нагрузкой, ничего в покое.", "момент показа каждого изображения и стоимость интерфейса на изображение"],
        ["Tam ekran düzenleyici, 3B görünümü dönüyor, panelleri açık, yük altında. Motoru tek başına değerlendirmez.", "Yük altında düzenli bir adım, durağanken hiçbir şey.", "her görüntünün gösterildiği an ve arayüzün görüntü başına maliyeti"],
        ["Trình soạn thảo toàn màn hình, khung nhìn 3D đang xoay, các bảng mở, dưới tải. Nó không đánh giá riêng động cơ.", "Nhịp đều dưới tải, không gì khi đứng yên.", "thời điểm mỗi ảnh được hiển thị, và chi phí giao diện mỗi ảnh"],
        ["全屏编辑器，3D 视图在转动，面板打开，处于负载下。它不单独评判引擎。", "负载下步调均匀，静止时不做任何事。", "每帧显示的时刻，以及界面每帧的开销"],
        ["المحرر بملء الشاشة، عرضه ثلاثي الأبعاد يدور، ولوحاته مفتوحة، تحت الحِمل. لا تحكم على المحرك وحده.", "خطوة منتظمة تحت الحِمل، ولا شيء في السكون.", "وقت عرض كل صورة، وكلفة الواجهة لكل صورة"],
    ]),
    ("motion-reprojection", [
        ["Un corps coloré traverse une pièce, de moins d’un pixel à plus que lui-même par image. Elle ne juge pas les ombres.", "Aucune traînée derrière le corps, le sol découvert revenu aussitôt.", "la traînée face au jumeau, la mémoire d’une découverte, le retard d’une pose"],
        ["A coloured body crosses a room from under a pixel to more than itself per image. It does not judge the shadows.", "No trail behind the body, the uncovered ground back at once.", "the trail against the twin, the memory of an uncovering, the delay of a pose"],
        ["Ein farbiger Körper quert einen Raum, von unter einem Pixel bis über seine eigene Größe pro Bild. Die Schatten beurteilt sie nicht.", "Keine Spur hinter dem Körper, der freigelegte Boden sofort zurück.", "die Spur gegenüber dem Zwilling, das Gedächtnis einer Freilegung, die Verzögerung einer Pose"],
        ["Un cuerpo coloreado cruza una sala, de menos de un píxel a más que él mismo por imagen. No juzga las sombras.", "Ninguna estela tras el cuerpo, el suelo descubierto de vuelta enseguida.", "la estela frente al gemelo, la memoria de un descubrimiento, el retraso de una pose"],
        ["एक रंगीन पिंड कमरे को पार करता है, प्रति छवि एक पिक्सेल से कम से लेकर अपने आकार से अधिक तक। यह छायाओं को नहीं परखता।", "पिंड के पीछे कोई लकीर नहीं, खुला फ़र्श तुरंत लौट आता है।", "जुड़वाँ के सामने लकीर, खुलने की स्मृति, मुद्रा की देरी"],
        ["Sebuah benda berwarna melintasi ruangan, dari kurang dari satu piksel hingga lebih dari ukurannya per gambar. Tidak menilai bayangan.", "Tidak ada jejak di belakang benda, lantai yang terbuka kembali seketika.", "jejak dibanding kembarannya, ingatan atas yang tersingkap, keterlambatan sebuah pose"],
        ["Un corpo colorato attraversa una stanza, da meno di un pixel a più di sé stesso per immagine. Non giudica le ombre.", "Nessuna scia dietro il corpo, il pavimento scoperto subito di ritorno.", "la scia rispetto al gemello, la memoria di una scopertura, il ritardo di una posa"],
        ["色付きの物体が部屋を横切ります。1 画像あたり 1 ピクセル未満から自身の大きさ以上まで。影は判定しません。", "物体の後ろに尾を引かず、現れた床はすぐ戻ります。", "双子と比べた尾、現れた部分の記憶、姿勢の遅れ"],
        ["색이 있는 물체가 방을 가로지릅니다. 이미지당 1픽셀 미만부터 자기 크기 이상까지. 그림자는 판단하지 않습니다.", "물체 뒤에 끌림 없음, 드러난 바닥은 즉시 돌아옴.", "쌍둥이 대비 끌림, 드러남의 기억, 자세의 지연"],
        ["Um corpo colorido atravessa uma sala, de menos de um píxel a mais do que ele próprio por imagem. Não julga as sombras.", "Nenhum rasto atrás do corpo, o chão descoberto de volta logo.", "o rasto face ao gémeo, a memória de uma descoberta, o atraso de uma pose"],
        ["Цветное тело пересекает комнату — от доли пикселя до больше собственного размера за изображение. Тени она не оценивает.", "Никакого шлейфа за телом, открывшийся пол возвращается сразу.", "шлейф по сравнению с двойником, память об открывшемся, запаздывание позы"],
        ["Renkli bir cisim bir odayı geçer, görüntü başına bir pikselden azdan kendisinden fazlasına. Gölgeleri değerlendirmez.", "Cismin ardında iz yok, açığa çıkan zemin hemen geri gelir.", "ikize göre iz, açığa çıkanın belleği, bir pozun gecikmesi"],
        ["Một vật có màu băng qua căn phòng, từ dưới một điểm ảnh đến hơn chính nó mỗi ảnh. Nó không đánh giá bóng.", "Không có vệt sau vật, nền được lộ ra trở lại ngay.", "vệt so với bản sinh đôi, bộ nhớ của phần lộ ra, độ trễ của một tư thế"],
        ["一个彩色物体穿过房间，每帧从不足一个像素到超过自身大小。它不评判阴影。", "物体后方无拖影，露出的地面立即恢复。", "相对孪生体的拖影、露出区域的记忆、姿态的延迟"],
        ["جسم ملوّن يعبر غرفة، من أقل من بكسل إلى أكثر من حجمه في كل صورة. لا تحكم على الظلال.", "لا أثر خلف الجسم، والأرض المكشوفة تعود فورًا.", "الأثر مقارنةً بالتوأم، ذاكرة الانكشاف، تأخر الوضعية"],
    ]),
    ("ghost-resolve", [
        ["Un corps à signature glisse puis s’arrête dans une pièce sans couleur. Seule la passe jugée garde un historique.", "Aucune signature laissée là où était le corps.", "la traînée face au jumeau, à plusieurs plafonds de cadence"],
        ["A body with a signature glides then stops in a room without colour. Only the judged pass keeps a history.", "No signature left where the body was.", "the trail against the twin, at several caps of the rate"],
        ["Ein Körper mit Signatur gleitet und hält dann in einem farblosen Raum. Nur der beurteilte Durchgang behält einen Verlauf.", "Keine Signatur bleibt, wo der Körper war.", "die Spur gegenüber dem Zwilling, bei mehreren Obergrenzen der Bildrate"],
        ["Un cuerpo con firma se desliza y luego se detiene en una sala sin color. Solo la pasada juzgada guarda un historial.", "Ninguna firma dejada donde estaba el cuerpo.", "la estela frente al gemelo, con varios topes de frecuencia"],
        ["हस्ताक्षर वाला एक पिंड बेरंग कमरे में फिसलता है फिर रुक जाता है। केवल परखा गया पास इतिहास रखता है।", "जहाँ पिंड था वहाँ कोई हस्ताक्षर नहीं बचा।", "जुड़वाँ के सामने लकीर, दर की कई सीमाओं पर"],
        ["Sebuah benda bertanda meluncur lalu berhenti di ruangan tanpa warna. Hanya lintasan yang dinilai yang menyimpan riwayat.", "Tidak ada tanda yang tertinggal di tempat benda tadi.", "jejak dibanding kembarannya, pada beberapa batas laju"],
        ["Un corpo con una firma scivola poi si ferma in una stanza senza colore. Solo la passata giudicata tiene una storia.", "Nessuna firma lasciata dove era il corpo.", "la scia rispetto al gemello, a più limiti della cadenza"],
        ["印のある物体が色のない部屋で滑ってから止まります。履歴を持つのは判定対象のパスだけです。", "物体があった場所に印は残りません。", "双子と比べた尾（複数のフレームレート上限で）"],
        ["표식이 있는 물체가 색 없는 방에서 미끄러지다 멈춥니다. 판단하는 패스만 이력을 가집니다.", "물체가 있던 자리에 표식이 남지 않음.", "쌍둥이 대비 끌림, 여러 프레임 상한에서"],
        ["Um corpo com assinatura desliza e depois para numa sala sem cor. Só a passagem julgada guarda um histórico.", "Nenhuma assinatura deixada onde estava o corpo.", "o rasto face ao gémeo, em vários tetos de cadência"],
        ["Тело с меткой скользит и останавливается в бесцветной комнате. Историю хранит только оцениваемый проход.", "Никакой метки там, где было тело.", "шлейф по сравнению с двойником, при нескольких пределах частоты"],
        ["İmzalı bir cisim renksiz bir odada kayar sonra durur. Yalnızca değerlendirilen geçiş bir geçmiş tutar.", "Cismin bulunduğu yerde imza kalmaz.", "ikize göre iz, birkaç hız tavanında"],
        ["Một vật mang dấu trượt rồi dừng trong căn phòng không màu. Chỉ lượt được đánh giá giữ lịch sử.", "Không dấu nào sót lại nơi vật từng ở.", "vệt so với bản sinh đôi, ở nhiều mức trần nhịp"],
        ["带标记的物体在无色房间中滑动后停下。只有被评判的那一遍保留历史。", "物体原来的位置不留下标记。", "相对孪生体的拖影（多个帧率上限下）"],
        ["جسم ذو بصمة ينزلق ثم يتوقف في غرفة بلا لون. التمريرة المحكوم عليها وحدها تحفظ سجلًا.", "لا بصمة تبقى حيث كان الجسم.", "الأثر مقارنةً بالتوأم، عند عدة سقوف للمعدّل"],
    ]),
    ("ghost-contact-shadow", [
        ["Un corps glisse puis s’arrête, son ombre de contact jugée seule. Elle ne juge pas les autres ombres.", "Aucune traînée sombre là où était le corps.", "la traînée face au jumeau"],
        ["A body glides then stops, its contact shadow judged alone. It does not judge the other shadows.", "No dark trail where the body was.", "the trail against the twin"],
        ["Ein Körper gleitet und hält dann, sein Kontaktschatten allein beurteilt. Die anderen Schatten beurteilt sie nicht.", "Keine dunkle Spur, wo der Körper war.", "die Spur gegenüber dem Zwilling"],
        ["Un cuerpo se desliza y luego se detiene, su sombra de contacto juzgada sola. No juzga las demás sombras.", "Ninguna estela oscura donde estaba el cuerpo.", "la estela frente al gemelo"],
        ["एक पिंड फिसलता है फिर रुकता है, केवल उसकी संपर्क छाया परखी जाती है। यह अन्य छायाओं को नहीं परखता।", "जहाँ पिंड था वहाँ कोई काली लकीर नहीं।", "जुड़वाँ के सामने लकीर"],
        ["Sebuah benda meluncur lalu berhenti, hanya bayangan kontaknya yang dinilai. Tidak menilai bayangan lain.", "Tidak ada jejak gelap di tempat benda tadi.", "jejak dibanding kembarannya"],
        ["Un corpo scivola poi si ferma, giudicata solo la sua ombra di contatto. Non giudica le altre ombre.", "Nessuna scia scura dove era il corpo.", "la scia rispetto al gemello"],
        ["物体が滑ってから止まり、その接触影だけを判定します。ほかの影は判定しません。", "物体があった場所に暗い尾は残りません。", "双子と比べた尾"],
        ["물체가 미끄러지다 멈추고, 접촉 그림자만 판단합니다. 다른 그림자는 판단하지 않습니다.", "물체가 있던 자리에 어두운 끌림 없음.", "쌍둥이 대비 끌림"],
        ["Um corpo desliza e depois para, só a sua sombra de contacto julgada. Não julga as outras sombras.", "Nenhum rasto escuro onde estava o corpo.", "o rasto face ao gémeo"],
        ["Тело скользит и останавливается, оценивается только его контактная тень. Другие тени она не оценивает.", "Никакого тёмного шлейфа там, где было тело.", "шлейф по сравнению с двойником"],
        ["Bir cisim kayar sonra durur, yalnızca temas gölgesi değerlendirilir. Diğer gölgeleri değerlendirmez.", "Cismin bulunduğu yerde karanlık iz yok.", "ikize göre iz"],
        ["Một vật trượt rồi dừng, chỉ bóng tiếp xúc của nó được đánh giá. Nó không đánh giá các bóng khác.", "Không vệt tối nào nơi vật từng ở.", "vệt so với bản sinh đôi"],
        ["物体滑动后停下，只评判其接触阴影。它不评判其他阴影。", "物体原来的位置没有暗色拖影。", "相对孪生体的拖影"],
        ["جسم ينزلق ثم يتوقف، ويُحكم على ظل تلامسه وحده. لا تحكم على الظلال الأخرى.", "لا أثر داكن حيث كان الجسم.", "الأثر مقارنةً بالتوأم"],
    ]),
    ("ghost-indirect", [
        ["Une teinte portée par un corps sur le sol autour de lui, le corps parti. Elle ne juge pas la lumière directe.", "La teinte partie avec le corps.", "la traînée face au monde neuf, là où la vérité est douce"],
        ["A tint carried by a body onto the floor around it, the body gone. It does not judge the direct light.", "The tint gone with the body.", "the trail against the fresh world, where the truth is smooth"],
        ["Ein Farbton, den ein Körper auf den Boden um sich wirft, der Körper fort. Das direkte Licht beurteilt sie nicht.", "Der Farbton mit dem Körper verschwunden.", "die Spur gegenüber der frischen Welt, wo die Wahrheit glatt ist"],
        ["Un tinte que un cuerpo lleva al suelo a su alrededor, el cuerpo ya ido. No juzga la luz directa.", "El tinte se fue con el cuerpo.", "la estela frente al mundo nuevo, donde la verdad es suave"],
        ["एक पिंड द्वारा आसपास के फ़र्श पर डाला गया रंग, पिंड जा चुका। यह सीधी रोशनी को नहीं परखता।", "रंग पिंड के साथ चला गया।", "नई दुनिया के सामने लकीर, जहाँ सत्य कोमल है"],
        ["Rona yang dibawa benda ke lantai di sekitarnya, bendanya sudah pergi. Tidak menilai cahaya langsung.", "Rona hilang bersama bendanya.", "jejak dibanding dunia baru, tempat kebenarannya halus"],
        ["Una tinta portata da un corpo sul pavimento intorno, il corpo andato via. Non giudica la luce diretta.", "La tinta andata via con il corpo.", "la scia rispetto al mondo nuovo, dove la verità è morbida"],
        ["物体が周りの床に落とした色合い。物体はもういません。直接光は判定しません。", "色合いは物体とともに消えます。", "新しい世界と比べた尾（正解がなめらかな所で）"],
        ["물체가 주변 바닥에 드리운 색조, 물체는 떠났습니다. 직접광은 판단하지 않습니다.", "색조가 물체와 함께 사라짐.", "새 세계 대비 끌림, 정답이 매끄러운 곳에서"],
        ["Uma tonalidade levada por um corpo ao chão à sua volta, o corpo já partido. Não julga a luz direta.", "A tonalidade partiu com o corpo.", "o rasto face ao mundo novo, onde a verdade é suave"],
        ["Оттенок, отброшенный телом на пол вокруг, тело ушло. Прямой свет она не оценивает.", "Оттенок исчез вместе с телом.", "шлейф по сравнению с новым миром, там, где истина гладкая"],
        ["Bir cismin çevresindeki zemine taşıdığı renk tonu, cisim gitmiş. Doğrudan ışığı değerlendirmez.", "Renk tonu cisimle birlikte gitmiş.", "yeni dünyaya göre iz, doğrunun yumuşak olduğu yerde"],
        ["Một sắc màu do vật mang xuống nền quanh nó, vật đã đi. Nó không đánh giá ánh sáng trực tiếp.", "Sắc màu đi cùng với vật.", "vệt so với thế giới mới, nơi đáp án mượt"],
        ["物体投到周围地面的色调，物体已离开。它不评判直接光。", "色调随物体一同消失。", "相对全新世界的拖影（在真值平滑处）"],
        ["صبغة يحملها جسم إلى الأرض حوله، وقد رحل الجسم. لا تحكم على الضوء المباشر.", "رحلت الصبغة مع الجسم.", "الأثر مقارنةً بالعالم الجديد، حيث الحقيقة ناعمة"],
    ]),
    ("ghost-shadow-cache", [
        ["Une ombre gardée en cache, celui qui la portait éloigné. Elle ne juge pas la forme de l’ombre.", "L’ombre partie avec celui qui la portait.", "la traînée face au monde neuf"],
        ["A shadow kept in a cache, its caster moved away. It does not judge the shape of the shadow.", "The shadow gone with its caster.", "the trail against the fresh world"],
        ["Ein im Zwischenspeicher gehaltener Schatten, sein Werfer entfernt. Die Form des Schattens beurteilt sie nicht.", "Der Schatten mit seinem Werfer verschwunden.", "die Spur gegenüber der frischen Welt"],
        ["Una sombra guardada en caché, su emisor alejado. No juzga la forma de la sombra.", "La sombra se fue con su emisor.", "la estela frente al mundo nuevo"],
        ["कैश में रखी एक छाया, उसे डालने वाला दूर हटा। यह छाया के आकार को नहीं परखता।", "छाया उसे डालने वाले के साथ चली गई।", "नई दुनिया के सामने लकीर"],
        ["Bayangan yang disimpan di cache, pembuatnya dipindahkan. Tidak menilai bentuk bayangan.", "Bayangan hilang bersama pembuatnya.", "jejak dibanding dunia baru"],
        ["Un’ombra tenuta in cache, chi la proiettava allontanato. Non giudica la forma dell’ombra.", "L’ombra andata via con chi la proiettava.", "la scia rispetto al mondo nuovo"],
        ["キャッシュに保持された影。影を落とす物体は離れました。影の形は判定しません。", "影は落とす物体とともに消えます。", "新しい世界と比べた尾"],
        ["캐시에 보관된 그림자, 그림자를 드리운 물체는 멀어졌습니다. 그림자의 모양은 판단하지 않습니다.", "그림자가 드리운 물체와 함께 사라짐.", "새 세계 대비 끌림"],
        ["Uma sombra guardada em cache, quem a projetava afastado. Não julga a forma da sombra.", "A sombra partiu com quem a projetava.", "o rasto face ao mundo novo"],
        ["Тень, хранимая в кэше, её отбрасыватель удалён. Форму тени она не оценивает.", "Тень исчезла вместе с отбрасывателем.", "шлейф по сравнению с новым миром"],
        ["Önbellekte tutulan bir gölge, onu düşüren uzaklaştırılmış. Gölgenin biçimini değerlendirmez.", "Gölge, onu düşürenle birlikte gitmiş.", "yeni dünyaya göre iz"],
        ["Một bóng được giữ trong bộ đệm, vật đổ bóng đã dời đi. Nó không đánh giá hình dạng của bóng.", "Bóng đi cùng với vật đổ bóng.", "vệt so với thế giới mới"],
        ["缓存中保留的阴影，投影者已移开。它不评判阴影的形状。", "阴影随投影者一同消失。", "相对全新世界的拖影"],
        ["ظل محفوظ في ذاكرة مؤقتة، وقد أُبعد ملقيه. لا تحكم على شكل الظل.", "رحل الظل مع ملقيه.", "الأثر مقارنةً بالعالم الجديد"],
    ]),
    ("ghost-reflection", [
        ["Le reflet d’un corps qui s’est éloigné. Elle ne juge pas la netteté du reflet.", "Le reflet parti avec le corps.", "la traînée face au monde neuf"],
        ["A reflection of a body that moved away. It does not judge the sharpness of the reflection.", "The reflection gone with the body.", "the trail against the fresh world"],
        ["Die Spiegelung eines Körpers, der sich entfernt hat. Die Schärfe der Spiegelung beurteilt sie nicht.", "Die Spiegelung mit dem Körper verschwunden.", "die Spur gegenüber der frischen Welt"],
        ["El reflejo de un cuerpo que se alejó. No juzga la nitidez del reflejo.", "El reflejo se fue con el cuerpo.", "la estela frente al mundo nuevo"],
        ["दूर हट चुके एक पिंड का प्रतिबिंब। यह प्रतिबिंब की स्पष्टता को नहीं परखता।", "प्रतिबिंब पिंड के साथ चला गया।", "नई दुनिया के सामने लकीर"],
        ["Pantulan benda yang telah menjauh. Tidak menilai ketajaman pantulan.", "Pantulan hilang bersama bendanya.", "jejak dibanding dunia baru"],
        ["Il riflesso di un corpo che si è allontanato. Non giudica la nitidezza del riflesso.", "Il riflesso andato via con il corpo.", "la scia rispetto al mondo nuovo"],
        ["離れていった物体の映り込み。映り込みの鮮明さは判定しません。", "映り込みは物体とともに消えます。", "新しい世界と比べた尾"],
        ["멀어진 물체의 반사. 반사의 선명도는 판단하지 않습니다.", "반사가 물체와 함께 사라짐.", "새 세계 대비 끌림"],
        ["O reflexo de um corpo que se afastou. Não julga a nitidez do reflexo.", "O reflexo partiu com o corpo.", "o rasto face ao mundo novo"],
        ["Отражение тела, которое удалилось. Чёткость отражения она не оценивает.", "Отражение исчезло вместе с телом.", "шлейф по сравнению с новым миром"],
        ["Uzaklaşmış bir cismin yansıması. Yansımanın netliğini değerlendirmez.", "Yansıma cisimle birlikte gitmiş.", "yeni dünyaya göre iz"],
        ["Phản chiếu của một vật đã đi xa. Nó không đánh giá độ nét của phản chiếu.", "Phản chiếu đi cùng với vật.", "vệt so với thế giới mới"],
        ["已经远离的物体的反射。它不评判反射的清晰度。", "反射随物体一同消失。", "相对全新世界的拖影"],
        ["انعكاس جسم ابتعد. لا تحكم على حدّة الانعكاس.", "رحل الانعكاس مع الجسم.", "الأثر مقارنةً بالعالم الجديد"],
    ]),
    ("ghost-fog", [
        ["Un rayon dans le brouillard coupé par un corps qui s’est éloigné. Elle ne juge pas la densité du brouillard.", "Le rayon de nouveau entier une fois le corps parti.", "la traînée face au monde neuf"],
        ["A ray in the fog cut by a body that moved away. It does not judge the density of the fog.", "The ray whole again once the body left.", "the trail against the fresh world"],
        ["Ein Strahl im Nebel, unterbrochen von einem Körper, der sich entfernt hat. Die Dichte des Nebels beurteilt sie nicht.", "Der Strahl wieder ganz, sobald der Körper fort ist.", "die Spur gegenüber der frischen Welt"],
        ["Un rayo en la niebla cortado por un cuerpo que se alejó. No juzga la densidad de la niebla.", "El rayo de nuevo entero una vez ido el cuerpo.", "la estela frente al mundo nuevo"],
        ["कोहरे में एक किरण, जिसे दूर हट चुके पिंड ने काटा था। यह कोहरे के घनत्व को नहीं परखता।", "पिंड के जाते ही किरण फिर पूरी।", "नई दुनिया के सामने लकीर"],
        ["Seberkas sinar dalam kabut yang terpotong oleh benda yang telah menjauh. Tidak menilai kepadatan kabut.", "Sinar utuh kembali setelah benda pergi.", "jejak dibanding dunia baru"],
        ["Un raggio nella nebbia tagliato da un corpo che si è allontanato. Non giudica la densità della nebbia.", "Il raggio di nuovo intero una volta andato via il corpo.", "la scia rispetto al mondo nuovo"],
        ["離れていった物体に遮られていた霧の中の光線。霧の濃さは判定しません。", "物体が去れば光線は元どおり。", "新しい世界と比べた尾"],
        ["멀어진 물체가 가로막았던 안개 속 광선. 안개의 밀도는 판단하지 않습니다.", "물체가 떠나면 광선이 다시 온전함.", "새 세계 대비 끌림"],
        ["Um raio no nevoeiro cortado por um corpo que se afastou. Não julga a densidade do nevoeiro.", "O raio de novo inteiro uma vez partido o corpo.", "o rasto face ao mundo novo"],
        ["Луч в тумане, перекрытый телом, которое удалилось. Плотность тумана она не оценивает.", "Луч снова целый, как только тело ушло.", "шлейф по сравнению с новым миром"],
        ["Uzaklaşmış bir cismin kestiği, sis içindeki bir ışın. Sisin yoğunluğunu değerlendirmez.", "Cisim gidince ışın yeniden bütün.", "yeni dünyaya göre iz"],
        ["Một tia sáng trong sương bị cắt bởi một vật đã đi xa. Nó không đánh giá mật độ sương.", "Tia sáng lại nguyên vẹn khi vật đã đi.", "vệt so với thế giới mới"],
        ["雾中被已远离物体切断的光束。它不评判雾的浓度。", "物体离开后光束恢复完整。", "相对全新世界的拖影"],
        ["شعاع في الضباب قطعه جسم ابتعد. لا تحكم على كثافة الضباب.", "الشعاع كامل من جديد بعد رحيل الجسم.", "الأثر مقارنةً بالعالم الجديد"],
    ]),
    ("ghost-street", [
        ["Une voiture de blocs descend une rue ensoleillée, à moitié dans une ombre, le long d’un mur clair. Rien n’est isolé.", "Aucune passe ne laisse de traînée, toutes ensemble.", "les traînées de toutes les passes ensemble"],
        ["A car of blocks drives down a sunny street, half in a shadow, by a light wall. Nothing is isolated.", "No pass leaves a trail, all together.", "the trails of every pass together"],
        ["Ein Auto aus Blöcken fährt eine sonnige Straße hinab, halb im Schatten, an einer hellen Wand entlang. Nichts ist isoliert.", "Kein Durchgang hinterlässt eine Spur, alle zusammen.", "die Spuren aller Durchgänge zusammen"],
        ["Un coche de bloques baja una calle soleada, medio en sombra, junto a un muro claro. Nada está aislado.", "Ninguna pasada deja estela, todas juntas.", "las estelas de todas las pasadas juntas"],
        ["ब्लॉकों की एक कार धूप वाली गली में उतरती है, आधी छाया में, एक उजली दीवार के साथ। कुछ भी अलग नहीं।", "कोई पास लकीर नहीं छोड़ता, सब एक साथ।", "सभी पासों की लकीरें एक साथ"],
        ["Mobil dari balok melaju di jalan yang cerah, setengah dalam bayangan, di sepanjang dinding terang. Tidak ada yang dipisahkan.", "Tidak ada lintasan yang meninggalkan jejak, semuanya bersama.", "jejak semua lintasan bersama"],
        ["Un’auto di blocchi scende una strada soleggiata, per metà in ombra, lungo un muro chiaro. Nulla è isolato.", "Nessuna passata lascia una scia, tutte insieme.", "le scie di tutte le passate insieme"],
        ["ブロックでできた車が日の当たる通りを下ります。半分は影の中、明るい壁沿い。何も切り離しません。", "どのパスも尾を残さない（すべて同時に）。", "すべてのパスの尾をまとめて"],
        ["블록으로 된 자동차가 햇빛 드는 거리를 내려갑니다. 절반은 그림자 속, 밝은 벽을 따라. 아무것도 따로 떼지 않습니다.", "어떤 패스도 끌림을 남기지 않음, 모두 함께.", "모든 패스의 끌림을 함께"],
        ["Um carro de blocos desce uma rua soalheira, meio na sombra, junto a um muro claro. Nada está isolado.", "Nenhuma passagem deixa rasto, todas juntas.", "os rastos de todas as passagens juntas"],
        ["Машина из блоков едет по солнечной улице, наполовину в тени, вдоль светлой стены. Ничто не выделено отдельно.", "Ни один проход не оставляет шлейфа, все вместе.", "шлейфы всех проходов вместе"],
        ["Bloklardan bir araba güneşli bir sokaktan iner, yarısı gölgede, açık renkli bir duvar boyunca. Hiçbir şey ayrılmaz.", "Hiçbir geçiş iz bırakmaz, hepsi birlikte.", "tüm geçişlerin izleri birlikte"],
        ["Một chiếc xe bằng khối chạy xuống con phố đầy nắng, nửa trong bóng, dọc một bức tường sáng. Không gì bị tách riêng.", "Không lượt nào để lại vệt, tất cả cùng lúc.", "vệt của mọi lượt cùng lúc"],
        ["一辆积木车沿阳光街道驶下，一半在阴影中，贴着一面亮墙。没有任何隔离。", "所有遍一起都不留拖影。", "所有遍的拖影合计"],
        ["سيارة من مكعبات تنزل شارعًا مشمسًا، نصفها في الظل، بمحاذاة جدار فاتح. لا شيء معزول.", "لا تمريرة تترك أثرًا، كلها معًا.", "آثار كل التمريرات معًا"],
    ]),
    ("direct-light", [
        ["Une pièce sombre aux lumières de minuscules à immenses, et le four : des sphères du miroir au mat dans une boîte aux murs lumineux.", "La sphère disparaît dans son mur ; aucune énergie perdue ni créée.", "la distance FLIP face à la valeur à la main et au mode de référence, l’énergie"],
        ["A dark room of lights from tiny to huge, and the oven: spheres from mirror to matte in a box of glowing walls.", "The sphere vanishes into its wall; no energy lost or made.", "the FLIP distance against the hand value and the reference mode, the energy"],
        ["Ein dunkler Raum mit Lichtern von winzig bis riesig, und der Ofen: Kugeln von Spiegel bis matt in einem Kasten mit leuchtenden Wänden.", "Die Kugel verschwindet in ihrer Wand; keine Energie verloren oder erzeugt.", "der FLIP-Abstand zum Handwert und zum Referenzmodus, die Energie"],
        ["Una sala oscura con luces de diminutas a enormes, y el horno: esferas de espejo a mate en una caja de paredes luminosas.", "La esfera desaparece en su pared; ninguna energía perdida ni creada.", "la distancia FLIP frente al valor a mano y al modo de referencia, la energía"],
        ["बहुत छोटी से विशाल रोशनियों वाला एक अँधेरा कमरा, और भट्ठी: चमकती दीवारों वाले बक्से में दर्पण से मैट तक गोले।", "गोला अपनी दीवार में गुम हो जाता है; कोई ऊर्जा खोई या बनी नहीं।", "हाथ से निकाले मान और संदर्भ मोड के सामने FLIP दूरी, ऊर्जा"],
        ["Ruangan gelap dengan cahaya dari sangat kecil hingga sangat besar, dan oven: bola dari cermin hingga tidak mengilap dalam kotak berdinding bercahaya.", "Bola lenyap ke dalam dindingnya; tidak ada energi yang hilang atau tercipta.", "jarak FLIP terhadap nilai tangan dan mode referensi, energinya"],
        ["Una stanza buia con luci da minuscole a enormi, e il forno: sfere da specchio a opache in una scatola dalle pareti luminose.", "La sfera scompare nella sua parete; nessuna energia persa o creata.", "la distanza FLIP rispetto al valore a mano e alla modalità di riferimento, l’energia"],
        ["ごく小さな光から巨大な光までの暗い部屋と、オーブン：光る壁の箱の中の、鏡面からつや消しまでの球。", "球は壁に溶け込み、エネルギーの損失も生成もありません。", "手計算の値と基準モードに対する FLIP 距離、エネルギー"],
        ["아주 작은 것부터 거대한 것까지 조명이 있는 어두운 방, 그리고 오븐: 빛나는 벽의 상자 안, 거울부터 무광까지의 구.", "구가 벽 속으로 사라짐; 잃거나 생긴 에너지 없음.", "손으로 구한 값과 기준 모드 대비 FLIP 거리, 에너지"],
        ["Uma sala escura com luzes de minúsculas a imensas, e o forno: esferas de espelho a mate numa caixa de paredes luminosas.", "A esfera desaparece na sua parede; nenhuma energia perdida ou criada.", "a distância FLIP face ao valor à mão e ao modo de referência, a energia"],
        ["Тёмная комната с источниками света от крошечных до огромных и «печь»: сферы от зеркальных до матовых в коробке со светящимися стенами.", "Сфера исчезает в своей стене; энергия не теряется и не возникает.", "расстояние FLIP до ручного значения и эталонного режима, энергия"],
        ["Minicikten devasaya ışıklarıyla karanlık bir oda ve fırın: ışıyan duvarlı bir kutuda aynadan matlığa küreler.", "Küre duvarında kaybolur; enerji ne kaybolur ne oluşur.", "elle bulunan değere ve başvuru kipine göre FLIP uzaklığı, enerji"],
        ["Một căn phòng tối với các đèn từ cực nhỏ đến khổng lồ, và lò: các quả cầu từ gương đến mờ trong một hộp có tường phát sáng.", "Quả cầu biến vào bức tường của nó; không năng lượng nào mất hay sinh ra.", "khoảng cách FLIP so với giá trị tính tay và chế độ tham chiếu, năng lượng"],
        ["一个光源从极小到巨大的暗室，以及“烤箱”：发光墙壁的盒子里从镜面到哑光的球体。", "球体融入其墙壁；能量既不损失也不产生。", "相对手算值和参考模式的 FLIP 距离、能量"],
        ["غرفة مظلمة بأضواء من دقيقة إلى هائلة، والفرن: كرات من المرآة إلى غير اللامعة في صندوق بجدران مضيئة.", "تختفي الكرة في جدارها؛ لا طاقة تُفقد ولا تُخلق.", "مسافة FLIP مقارنةً بالقيمة اليدوية ووضع المرجع، الطاقة"],
    ]),
    ("indirect-light", [
        ["Une pièce blanche avec un mur rouge et un vert, des pièces closes, un couloir à deux rebonds. Elle ne juge pas la lumière directe.", "La teinte de la valeur à la main, aucune fuite dans la pièce sombre.", "la teinte d’un pixel, la fuite, le retard d’une teinte, le bruit"],
        ["A white room with a red wall and a green one, sealed rooms, a corridor of two bounces. It does not judge the direct light.", "The tint of the hand value, no leak into the dark room.", "the tint of a pixel, the leak, the delay of a tint, the noise"],
        ["Ein weißer Raum mit einer roten und einer grünen Wand, geschlossene Räume, ein Gang mit zwei Abprallern. Das direkte Licht beurteilt sie nicht.", "Der Farbton des Handwerts, kein Leck in den dunklen Raum.", "der Farbton eines Pixels, das Leck, die Verzögerung eines Farbtons, das Rauschen"],
        ["Una sala blanca con una pared roja y otra verde, salas cerradas, un pasillo de dos rebotes. No juzga la luz directa.", "El tinte del valor a mano, ninguna fuga en la sala oscura.", "el tinte de un píxel, la fuga, el retraso de un tinte, el ruido"],
        ["एक लाल और एक हरी दीवार वाला सफ़ेद कमरा, बंद कमरे, दो उछालों वाला गलियारा। यह सीधी रोशनी को नहीं परखता।", "हाथ से निकाले मान का रंग, अँधेरे कमरे में कोई रिसाव नहीं।", "एक पिक्सेल का रंग, रिसाव, रंग की देरी, शोर"],
        ["Ruangan putih dengan satu dinding merah dan satu hijau, ruangan tertutup, lorong dua pantulan. Tidak menilai cahaya langsung.", "Rona sesuai nilai tangan, tidak ada kebocoran ke ruangan gelap.", "rona sebuah piksel, kebocoran, keterlambatan rona, derau"],
        ["Una stanza bianca con una parete rossa e una verde, stanze chiuse, un corridoio a due rimbalzi. Non giudica la luce diretta.", "La tinta del valore a mano, nessuna perdita nella stanza buia.", "la tinta di un pixel, la perdita, il ritardo di una tinta, il rumore"],
        ["赤い壁と緑の壁のある白い部屋、閉じた部屋、2 回反射する廊下。直接光は判定しません。", "手計算の値どおりの色合い、暗い部屋への漏れなし。", "ピクセルの色合い、漏れ、色合いの遅れ、ノイズ"],
        ["빨간 벽과 초록 벽이 있는 흰 방, 닫힌 방들, 두 번 반사되는 복도. 직접광은 판단하지 않습니다.", "손으로 구한 값의 색조, 어두운 방으로 새는 빛 없음.", "픽셀의 색조, 누출, 색조의 지연, 노이즈"],
        ["Uma sala branca com uma parede vermelha e uma verde, salas fechadas, um corredor de dois ressaltos. Não julga a luz direta.", "A tonalidade do valor à mão, nenhuma fuga para a sala escura.", "a tonalidade de um píxel, a fuga, o atraso de uma tonalidade, o ruído"],
        ["Белая комната с красной и зелёной стенами, закрытые комнаты, коридор с двумя отскоками. Прямой свет она не оценивает.", "Оттенок ручного значения, никакой утечки в тёмную комнату.", "оттенок пикселя, утечка, запаздывание оттенка, шум"],
        ["Bir kırmızı ve bir yeşil duvarlı beyaz bir oda, kapalı odalar, iki sekmeli bir koridor. Doğrudan ışığı değerlendirmez.", "Elle bulunan değerin tonu, karanlık odaya sızıntı yok.", "bir pikselin tonu, sızıntı, bir tonun gecikmesi, gürültü"],
        ["Một căn phòng trắng với một bức tường đỏ và một xanh lục, các phòng kín, một hành lang hai lần nảy. Nó không đánh giá ánh sáng trực tiếp.", "Sắc màu theo giá trị tính tay, không rò rỉ vào phòng tối.", "sắc màu của một điểm ảnh, rò rỉ, độ trễ của sắc màu, nhiễu"],
        ["一间有一面红墙和一面绿墙的白色房间、封闭的房间、两次反弹的走廊。它不评判直接光。", "色调符合手算值，暗室无漏光。", "像素的色调、漏光、色调的延迟、噪声"],
        ["غرفة بيضاء بجدار أحمر وآخر أخضر، وغرف مغلقة، وممر بارتدادين. لا تحكم على الضوء المباشر.", "صبغة القيمة اليدوية، ولا تسرّب إلى الغرفة المظلمة.", "صبغة البكسل، التسرّب، تأخر الصبغة، الضجيج"],
    ]),
    ("reflections", [
        ["Un hall fermé : ce qui sort de l’écran, ce qui se cache derrière un pilier, des bandes de métal du lisse au rugueux.", "Un reflet présent quand son objet est hors de l’écran.", "la distance FLIP face au traceur de chemins, les reflets hors de l’écran"],
        ["A closed hall: what leaves the screen, what hides behind a pillar, metal strips from smooth to rough.", "A reflection present when its object is off the screen.", "the FLIP distance against the path tracer, the reflections off the screen"],
        ["Eine geschlossene Halle: was den Bildschirm verlässt, was sich hinter einer Säule verbirgt, Metallstreifen von glatt bis rau.", "Eine Spiegelung vorhanden, wenn ihr Objekt außerhalb des Bildschirms ist.", "der FLIP-Abstand zum Path-Tracer, die Spiegelungen außerhalb des Bildschirms"],
        ["Un vestíbulo cerrado: lo que sale de la pantalla, lo que se esconde tras un pilar, bandas de metal de lisas a rugosas.", "Un reflejo presente cuando su objeto está fuera de la pantalla.", "la distancia FLIP frente al trazador de caminos, los reflejos fuera de la pantalla"],
        ["एक बंद हॉल: जो स्क्रीन से बाहर जाता है, जो खंभे के पीछे छिपता है, चिकनी से खुरदुरी धातु की पट्टियाँ।", "वस्तु स्क्रीन से बाहर हो तब भी उसका प्रतिबिंब मौजूद।", "पथ अनुरेखक के सामने FLIP दूरी, स्क्रीन से बाहर के प्रतिबिंब"],
        ["Aula tertutup: yang keluar dari layar, yang bersembunyi di balik pilar, lembaran logam dari halus hingga kasar.", "Pantulan tetap ada saat objeknya di luar layar.", "jarak FLIP terhadap penjejak lintasan, pantulan dari luar layar"],
        ["Una sala chiusa: ciò che esce dallo schermo, ciò che si nasconde dietro un pilastro, strisce di metallo da lisce a ruvide.", "Un riflesso presente quando il suo oggetto è fuori dallo schermo.", "la distanza FLIP rispetto al tracciatore di percorsi, i riflessi fuori dallo schermo"],
        ["閉じたホール：画面外に出るもの、柱の陰に隠れるもの、なめらかから粗いまでの金属の帯。", "対象が画面外にあっても映り込みが存在します。", "パストレーサーに対する FLIP 距離、画面外からの映り込み"],
        ["닫힌 홀: 화면 밖으로 나가는 것, 기둥 뒤에 숨는 것, 매끈한 것부터 거친 것까지의 금속 띠.", "대상이 화면 밖에 있어도 반사가 존재함.", "경로 추적기 대비 FLIP 거리, 화면 밖 반사"],
        ["Um átrio fechado: o que sai do ecrã, o que se esconde atrás de um pilar, tiras de metal do liso ao rugoso.", "Um reflexo presente quando o seu objeto está fora do ecrã.", "a distância FLIP face ao traçador de caminhos, os reflexos fora do ecrã"],
        ["Закрытый зал: то, что уходит с экрана, то, что прячется за колонной, металлические полосы от гладких до шероховатых.", "Отражение есть, когда его объект за пределами экрана.", "расстояние FLIP до трассировщика путей, отражения за пределами экрана"],
        ["Kapalı bir salon: ekrandan çıkan, bir sütunun ardına saklanan, pürüzsüzden pürüzlüye metal şeritler.", "Nesnesi ekran dışındayken de yansıma var.", "yol izleyiciye göre FLIP uzaklığı, ekran dışındaki yansımalar"],
        ["Một sảnh kín: những gì ra khỏi màn hình, những gì nấp sau cột, các dải kim loại từ nhẵn đến nhám.", "Phản chiếu vẫn có khi vật của nó ở ngoài màn hình.", "khoảng cách FLIP so với bộ dò đường, phản chiếu ngoài màn hình"],
        ["一个封闭大厅：移出屏幕的、藏在柱子后的、从光滑到粗糙的金属条。", "物体在屏幕外时反射仍然存在。", "相对路径追踪器的 FLIP 距离、屏幕外的反射"],
        ["قاعة مغلقة: ما يخرج من الشاشة، وما يختبئ خلف عمود، وشرائط معدن من الأملس إلى الخشن.", "انعكاس حاضر حين يكون جسمه خارج الشاشة.", "مسافة FLIP مقارنةً بمتتبّع المسارات، الانعكاسات من خارج الشاشة"],
    ]),
    ("shadows", [
        ["Une cour sous un soleil bas : des fils, des grillages, de fines tiges, des contacts, des corps qui bougent sur un sol immobile.", "Aucun trou, aucun pointillé, rien de redessiné sur le sol immobile.", "la distance FLIP sur un masque, les trous et les pointillés, les pages redessinées"],
        ["A courtyard under a low sun: wires, fences, thin stems, contacts, moving bodies on a still floor.", "No hole, no dash, nothing redrawn on the still floor.", "the FLIP distance on a mask, holes and dashes, pages redrawn"],
        ["Ein Hof unter tiefer Sonne: Drähte, Zäune, dünne Stängel, Kontakte, bewegte Körper auf ruhendem Boden.", "Kein Loch, keine Strichelung, nichts neu gezeichnet auf dem ruhenden Boden.", "der FLIP-Abstand auf einer Maske, Löcher und Strichelungen, neu gezeichnete Seiten"],
        ["Un patio bajo un sol bajo: cables, vallas, tallos finos, contactos, cuerpos que se mueven sobre un suelo inmóvil.", "Ningún agujero, ningún punteado, nada redibujado en el suelo inmóvil.", "la distancia FLIP sobre una máscara, agujeros y punteados, páginas redibujadas"],
        ["नीचे सूरज के तले एक आँगन: तार, जालियाँ, पतली डंडियाँ, संपर्क, स्थिर फ़र्श पर हिलते पिंड।", "कोई छेद नहीं, कोई बिंदुदार रेखा नहीं, स्थिर फ़र्श पर कुछ दोबारा नहीं बना।", "मास्क पर FLIP दूरी, छेद और बिंदु, दोबारा बने पृष्ठ"],
        ["Halaman di bawah matahari rendah: kawat, pagar, batang tipis, sentuhan, benda bergerak di atas lantai diam.", "Tidak ada lubang, tidak ada putus-putus, tidak ada yang digambar ulang di lantai diam.", "jarak FLIP pada sebuah masker, lubang dan putus-putus, halaman yang digambar ulang"],
        ["Un cortile sotto un sole basso: fili, reti, steli sottili, contatti, corpi in movimento su un pavimento fermo.", "Nessun buco, nessun tratteggio, nulla ridisegnato sul pavimento fermo.", "la distanza FLIP su una maschera, buchi e tratteggi, pagine ridisegnate"],
        ["低い太陽の下の中庭：電線、金網、細い茎、接触、静止した床の上で動く物体。", "穴なし、破線状の途切れなし、静止した床の再描画なし。", "マスク上の FLIP 距離、穴と途切れ、再描画したページ"],
        ["낮은 해 아래의 마당: 전선, 철망, 가는 줄기, 접촉, 멈춘 바닥 위를 움직이는 물체.", "구멍 없음, 끊긴 점선 없음, 멈춘 바닥에서 다시 그린 것 없음.", "마스크 위 FLIP 거리, 구멍과 점선, 다시 그린 페이지"],
        ["Um pátio sob um sol baixo: fios, redes, caules finos, contactos, corpos que se movem num chão imóvel.", "Nenhum buraco, nenhum tracejado, nada redesenhado no chão imóvel.", "a distância FLIP numa máscara, buracos e tracejados, páginas redesenhadas"],
        ["Двор под низким солнцем: провода, сетки, тонкие стебли, контакты, движущиеся тела на неподвижном полу.", "Ни дыр, ни пунктира, ничего не перерисовано на неподвижном полу.", "расстояние FLIP по маске, дыры и пунктир, перерисованные страницы"],
        ["Alçak güneş altında bir avlu: teller, çitler, ince saplar, temaslar, durağan zeminde hareket eden cisimler.", "Delik yok, kesik çizgi yok, durağan zeminde yeniden çizilen bir şey yok.", "bir maske üzerinde FLIP uzaklığı, delikler ve kesikler, yeniden çizilen sayfalar"],
        ["Một sân dưới mặt trời thấp: dây, lưới, thân cây mảnh, điểm tiếp xúc, vật di chuyển trên nền đứng yên.", "Không lỗ, không đứt nét, không gì vẽ lại trên nền đứng yên.", "khoảng cách FLIP trên mặt nạ, lỗ và đứt nét, trang vẽ lại"],
        ["低角度阳光下的庭院：电线、栅栏、细茎、接触处、在静止地面上移动的物体。", "无空洞、无虚线断裂，静止地面上不重绘。", "遮罩上的 FLIP 距离、空洞与虚线、重绘的页"],
        ["فناء تحت شمس منخفضة: أسلاك، أسيجة، سيقان رفيعة، تلامسات، أجسام تتحرك على أرض ساكنة.", "لا ثقوب، ولا تقطّع، ولا شيء يُعاد رسمه على الأرض الساكنة.", "مسافة FLIP على قناع، الثقوب والتقطّعات، الصفحات المعاد رسمها"],
    ]),
    ("object-detail", [
        ["Une avenue des mêmes objets de deux mètres à cinq kilomètres, et un niveau figé vu de près.", "Aucun trou, aucun va-et-vient sur une caméra immobile ; le niveau figé paraît grossier.", "le saut d’un niveau, les trous, les choses fines couvertes, les va-et-vient"],
        ["An avenue of the same objects from two metres to five kilometres, and a level frozen seen up close.", "No hole, no back and forth on a still camera; the frozen level looks coarse.", "the jump of a level, holes, thin things covered, back and forth"],
        ["Eine Allee derselben Objekte von zwei Metern bis fünf Kilometern, und eine eingefrorene Stufe aus der Nähe.", "Kein Loch, kein Hin und Her bei ruhender Kamera; die eingefrorene Stufe wirkt grob.", "der Sprung einer Stufe, Löcher, verdeckte dünne Dinge, Hin und Her"],
        ["Una avenida de los mismos objetos de dos metros a cinco kilómetros, y un nivel congelado visto de cerca.", "Ningún agujero, ningún vaivén con la cámara quieta; el nivel congelado se ve tosco.", "el salto de un nivel, agujeros, cosas finas cubiertas, vaivenes"],
        ["दो मीटर से पाँच किलोमीटर तक एक ही वस्तुओं का एक मार्ग, और पास से देखा गया एक जमा हुआ स्तर।", "स्थिर कैमरे पर कोई छेद नहीं, कोई आना-जाना नहीं; जमा स्तर मोटा दिखता है।", "स्तर की छलाँग, छेद, ढकी पतली चीज़ें, आना-जाना"],
        ["Jalan raya berisi objek yang sama dari dua meter hingga lima kilometer, dan tingkat yang dibekukan dilihat dari dekat.", "Tidak ada lubang, tidak ada bolak-balik pada kamera diam; tingkat beku tampak kasar.", "lompatan tingkat, lubang, benda tipis yang tertutup, bolak-balik"],
        ["Un viale degli stessi oggetti da due metri a cinque chilometri, e un livello congelato visto da vicino.", "Nessun buco, nessun andirivieni con la camera ferma; il livello congelato appare grossolano.", "il salto di un livello, buchi, cose sottili coperte, andirivieni"],
        ["2 メートルから 5 キロメートルまで同じ物体が並ぶ大通りと、近くで見る固定した詳細レベル。", "静止カメラで穴も行き来もなし。固定したレベルは粗く見えます。", "レベルの跳び、穴、覆われた細いもの、行き来"],
        ["2미터에서 5킬로미터까지 같은 객체가 늘어선 대로, 그리고 가까이서 본 고정된 단계.", "정지한 카메라에서 구멍도, 오락가락도 없음; 고정된 단계는 거칠게 보임.", "단계의 도약, 구멍, 가려진 가는 것, 오락가락"],
        ["Uma avenida dos mesmos objetos de dois metros a cinco quilómetros, e um nível congelado visto de perto.", "Nenhum buraco, nenhum vaivém com a câmara parada; o nível congelado parece grosseiro.", "o salto de um nível, buracos, coisas finas cobertas, vaivéns"],
        ["Проспект из одних и тех же объектов от двух метров до пяти километров и замороженный уровень вблизи.", "Ни дыр, ни мельтешения при неподвижной камере; замороженный уровень выглядит грубо.", "скачок уровня, дыры, перекрытые тонкие объекты, мельтешение"],
        ["İki metreden beş kilometreye aynı nesnelerden bir cadde ve yakından görülen dondurulmuş bir seviye.", "Durağan kamerada delik yok, gidip gelme yok; dondurulmuş seviye kaba görünür.", "bir seviyenin sıçraması, delikler, örtülen ince şeyler, gidip gelmeler"],
        ["Một đại lộ cùng các vật thể từ hai mét đến năm kilômét, và một mức bị đóng băng nhìn gần.", "Không lỗ, không chập chờn qua lại với camera đứng yên; mức đóng băng trông thô.", "bước nhảy của một mức, lỗ, vật mảnh bị che, chập chờn qua lại"],
        ["从两米到五公里排列同样物体的大道，以及近看的冻结层级。", "静止相机下无空洞、无来回切换；冻结的层级看起来粗糙。", "层级跳变、空洞、被遮盖的细物、来回切换"],
        ["جادة من الأجسام نفسها من مترين إلى خمسة كيلومترات، ومستوى مجمّد يُرى عن قرب.", "لا ثقوب ولا تذبذب مع كاميرا ثابتة؛ والمستوى المجمّد يبدو خشنًا.", "قفزة المستوى، الثقوب، الأشياء الرفيعة المغطاة، التذبذب"],
    ]),
    ("texture-detail", [
        ["Des textures très fines vues de près puis de loin, une caméra qui se précipite. Elle ne juge pas la géométrie.", "Aucune page longtemps floue, rien qui scintille au repos.", "pages floues après l’arrivée d’une vue, balayages, scintillement du niveau choisi"],
        ["Very fine textures seen up close then far, a camera that rushes. It does not judge the geometry.", "No page blurred long, nothing flickering at rest.", "blurred pages after a view arrives, sweeps, flicker of the level chosen"],
        ["Sehr feine Texturen aus der Nähe, dann aus der Ferne, eine Kamera, die vorprescht. Die Geometrie beurteilt sie nicht.", "Keine Seite lange unscharf, nichts flimmert in Ruhe.", "unscharfe Seiten nach Ankunft einer Ansicht, Schwenks, Flimmern der gewählten Stufe"],
        ["Texturas muy finas vistas de cerca y luego de lejos, una cámara que se precipita. No juzga la geometría.", "Ninguna página borrosa mucho tiempo, nada parpadea en reposo.", "páginas borrosas tras llegar una vista, barridos, parpadeo del nivel elegido"],
        ["बहुत महीन बनावटें पहले पास से फिर दूर से, एक तेज़ दौड़ता कैमरा। यह ज्यामिति को नहीं परखता।", "कोई पृष्ठ देर तक धुंधला नहीं, विश्राम में कुछ नहीं टिमटिमाता।", "दृश्य पहुँचने के बाद धुंधले पृष्ठ, स्वीप, चुने स्तर की टिमटिमाहट"],
        ["Tekstur sangat halus dilihat dari dekat lalu dari jauh, kamera yang melesat. Tidak menilai geometri.", "Tidak ada halaman yang lama kabur, tidak ada yang berkedip saat diam.", "halaman kabur setelah sebuah tampilan tiba, sapuan, kedipan tingkat yang dipilih"],
        ["Texture finissime viste da vicino poi da lontano, una camera che si precipita. Non giudica la geometria.", "Nessuna pagina a lungo sfocata, nulla che sfarfalla a riposo.", "pagine sfocate dopo l’arrivo di una vista, panoramiche, sfarfallio del livello scelto"],
        ["とても細かいテクスチャを近くで、次に遠くで見ます。カメラは急に動きます。形状は判定しません。", "長くぼやけたページなし、静止時のちらつきなし。", "ビュー到着後のぼやけたページ、スイープ、選んだレベルのちらつき"],
        ["아주 섬세한 텍스처를 가까이, 다음엔 멀리서 봅니다. 카메라가 급히 움직입니다. 기하는 판단하지 않습니다.", "오래 흐린 페이지 없음, 정지 시 깜박임 없음.", "보기가 도착한 뒤 흐린 페이지, 스윕, 선택한 단계의 깜박임"],
        ["Texturas muito finas vistas de perto e depois de longe, uma câmara que se precipita. Não julga a geometria.", "Nenhuma página muito tempo desfocada, nada a cintilar em repouso.", "páginas desfocadas após a chegada de uma vista, varrimentos, cintilação do nível escolhido"],
        ["Очень тонкие текстуры вблизи, затем издалека, камера, которая бросается вперёд. Геометрию она не оценивает.", "Ни одной страницы, долго остающейся размытой, ничего не мерцает в покое.", "размытые страницы после прихода вида, проходы, мерцание выбранного уровня"],
        ["Önce yakından sonra uzaktan görülen çok ince dokular, hızla atılan bir kamera. Geometriyi değerlendirmez.", "Uzun süre bulanık sayfa yok, durağanken titreyen bir şey yok.", "bir görünüm gelince bulanık sayfalar, taramalar, seçilen seviyenin titremesi"],
        ["Các kết cấu rất mịn nhìn gần rồi nhìn xa, một camera lao nhanh. Nó không đánh giá hình học.", "Không trang nào mờ lâu, không gì nhấp nháy khi đứng yên.", "trang mờ sau khi một khung nhìn đến, lượt quét, nhấp nháy của mức đã chọn"],
        ["先近看后远看的极细纹理，相机快速冲过。它不评判几何。", "没有长时间模糊的页，静止时无闪烁。", "视图到达后的模糊页、扫视、所选层级的闪烁"],
        ["نسيج دقيق جدًا يُرى عن قرب ثم من بعيد، وكاميرا تندفع. لا تحكم على الهندسة.", "لا صفحة تبقى ضبابية طويلًا، ولا شيء يومض في السكون.", "الصفحات الضبابية بعد وصول عرض، المسحات، وميض المستوى المختار"],
    ]),
    ("world-detail", [
        ["Un quartier de plusieurs kilomètres, chaque cellule d’une couleur franche, une traversée rapide.", "Aucun trou à une bascule, aucun gel pendant la traversée.", "le saut à une bascule, les cellules en retard, la première image entière"],
        ["A district of several kilometres, each cell of a strong colour, a fast drive across it.", "No hole at a switch, no freeze during the drive.", "the jump at a switch, cells late, the first whole image"],
        ["Ein Viertel von mehreren Kilometern, jede Zelle in kräftiger Farbe, eine schnelle Fahrt hindurch.", "Kein Loch beim Umschalten, kein Einfrieren während der Fahrt.", "der Sprung beim Umschalten, verspätete Zellen, das erste vollständige Bild"],
        ["Un barrio de varios kilómetros, cada celda de un color vivo, una travesía rápida.", "Ningún agujero en un cambio, ninguna congelación durante la travesía.", "el salto en un cambio, celdas retrasadas, la primera imagen completa"],
        ["कई किलोमीटर का एक इलाका, हर कोष्ठ एक गहरे रंग का, उसके आर-पार तेज़ सफ़र।", "बदलाव पर कोई छेद नहीं, सफ़र में कोई ठहराव नहीं।", "बदलाव पर छलाँग, देर से आए कोष्ठ, पहली पूरी छवि"],
        ["Sebuah distrik beberapa kilometer, setiap sel berwarna tegas, perjalanan cepat melintasinya.", "Tidak ada lubang saat peralihan, tidak ada macet selama perjalanan.", "lompatan saat peralihan, sel yang terlambat, gambar utuh pertama"],
        ["Un quartiere di diversi chilometri, ogni cella di un colore deciso, un attraversamento rapido.", "Nessun buco a un cambio, nessun blocco durante l’attraversamento.", "il salto a un cambio, celle in ritardo, la prima immagine intera"],
        ["数キロメートルの街区。各セルははっきりした色で、そこを高速で走り抜けます。", "切り替えで穴なし、走行中のフリーズなし。", "切り替え時の跳び、遅れたセル、最初の完全な画像"],
        ["수 킬로미터의 구역, 각 셀은 뚜렷한 색, 그곳을 빠르게 가로지름.", "전환 시 구멍 없음, 주행 중 멈춤 없음.", "전환 시 도약, 늦은 셀, 첫 온전한 이미지"],
        ["Um bairro de vários quilómetros, cada célula de uma cor forte, uma travessia rápida.", "Nenhum buraco numa troca, nenhum congelamento durante a travessia.", "o salto numa troca, células atrasadas, a primeira imagem inteira"],
        ["Квартал в несколько километров, каждая ячейка яркого цвета, быстрый проезд через него.", "Ни дыры при переключении, ни замирания во время проезда.", "скачок при переключении, опоздавшие ячейки, первое целое изображение"],
        ["Birkaç kilometrelik bir semt, her hücre canlı bir renkte, içinden hızlı bir geçiş.", "Geçişte delik yok, yolculuk boyunca donma yok.", "geçişteki sıçrama, geciken hücreler, ilk bütün görüntü"],
        ["Một khu phố dài vài kilômét, mỗi ô một màu rõ, một lượt băng qua nhanh.", "Không lỗ khi chuyển, không đứng hình trong lúc băng qua.", "bước nhảy khi chuyển, ô đến trễ, ảnh trọn vẹn đầu tiên"],
        ["一个数公里的街区，每个单元一种鲜明颜色，快速穿越其中。", "切换时无空洞，穿越时不卡顿。", "切换时的跳变、迟到的单元、第一张完整图像"],
        ["حيّ بطول عدة كيلومترات، كل خلية بلون صريح، وعبور سريع فيه.", "لا ثقب عند التبديل، ولا تجمّد أثناء العبور.", "القفزة عند التبديل، الخلايا المتأخرة، أول صورة كاملة"],
    ]),
    ("fine-detail-flicker", [
        ["Un mur de mires plus fines qu’un pixel, un panoramique lent, une coupe de la caméra.", "Rien ne scintille sur une vue immobile ; aucun faux anneau.", "la part qui scintille, les faux anneaux face au mode de référence"],
        ["A wall of test cards finer than a pixel, a slow pan, a cut of the camera.", "Nothing flickers on a still view; no false ring.", "the share that flickers, false rings against the reference mode"],
        ["Eine Wand aus Testkarten, feiner als ein Pixel, ein langsamer Schwenk, ein Kameraschnitt.", "Nichts flimmert bei ruhender Ansicht; kein falscher Ring.", "der Anteil, der flimmert, falsche Ringe gegenüber dem Referenzmodus"],
        ["Un muro de cartas de ajuste más finas que un píxel, una panorámica lenta, un corte de cámara.", "Nada parpadea en una vista quieta; ningún anillo falso.", "la parte que parpadea, anillos falsos frente al modo de referencia"],
        ["एक पिक्सेल से भी महीन परीक्षण पट्टों की दीवार, धीमा पैन, कैमरे का कट।", "स्थिर दृश्य पर कुछ नहीं टिमटिमाता; कोई झूठा छल्ला नहीं।", "टिमटिमाने वाला हिस्सा, संदर्भ मोड के सामने झूठे छल्ले"],
        ["Dinding kartu uji yang lebih halus dari satu piksel, geseran pelan, potongan kamera.", "Tidak ada yang berkedip pada tampilan diam; tidak ada cincin palsu.", "bagian yang berkedip, cincin palsu dibanding mode referensi"],
        ["Un muro di monoscopi più fini di un pixel, una panoramica lenta, un taglio della camera.", "Nulla sfarfalla su una vista ferma; nessun falso anello.", "la parte che sfarfalla, falsi anelli rispetto alla modalità di riferimento"],
        ["1 ピクセルより細かいテストチャートの壁、ゆっくりしたパン、カメラのカット。", "静止したビューでちらつきなし。偽のリングなし。", "ちらつく割合、基準モードに対する偽のリング"],
        ["1픽셀보다 가는 테스트 패턴의 벽, 느린 패닝, 카메라 컷.", "정지한 보기에서 깜박임 없음; 가짜 고리 없음.", "깜박이는 비율, 기준 모드 대비 가짜 고리"],
        ["Uma parede de mires mais finas do que um píxel, uma panorâmica lenta, um corte de câmara.", "Nada cintila numa vista parada; nenhum falso anel.", "a parte que cintila, falsos anéis face ao modo de referência"],
        ["Стена из испытательных таблиц тоньше пикселя, медленная панорама, монтажная склейка камеры.", "На неподвижном виде ничего не мерцает; ни одного ложного кольца.", "доля мерцания, ложные кольца относительно эталонного режима"],
        ["Bir pikselden ince deneme desenlerinden bir duvar, yavaş bir kaydırma, bir kamera kesmesi.", "Durağan görünümde hiçbir şey titremez; sahte halka yok.", "titreyen pay, başvuru kipine göre sahte halkalar"],
        ["Một bức tường gồm các bảng thử mịn hơn một điểm ảnh, một lượt lia chậm, một cú cắt camera.", "Không gì nhấp nháy trên khung nhìn đứng yên; không vòng giả.", "phần nhấp nháy, vòng giả so với chế độ tham chiếu"],
        ["一面比像素还细的测试卡墙，缓慢平移，一次镜头切换。", "静止视图中无闪烁；无伪环纹。", "闪烁的比例、相对参考模式的伪环纹"],
        ["جدار من بطاقات اختبار أدقّ من بكسل، وتحريك بطيء، وقطع للكاميرا.", "لا شيء يومض في عرض ساكن؛ ولا حلقة زائفة.", "النسبة التي تومض، الحلقات الزائفة مقارنةً بوضع المرجع"],
    ]),
    ("transparency", [
        ["Des piles de vitres, des surfaces qui se croisent, du verre dépoli, des ombres colorées.", "Le bon ordre à chaque pixel.", "la distance FLIP face au mode de référence, l’ordre par pixel"],
        ["Stacks of panes, crossing surfaces, frosted glass, coloured shadows.", "The right order at each pixel.", "the FLIP distance against the reference mode, the order per pixel"],
        ["Stapel von Scheiben, sich kreuzende Flächen, Milchglas, farbige Schatten.", "Die richtige Reihenfolge an jedem Pixel.", "der FLIP-Abstand zum Referenzmodus, die Reihenfolge pro Pixel"],
        ["Pilas de cristales, superficies que se cruzan, vidrio esmerilado, sombras de color.", "El orden correcto en cada píxel.", "la distancia FLIP frente al modo de referencia, el orden por píxel"],
        ["काँच की परतों के ढेर, आपस में कटती सतहें, धुंधला काँच, रंगीन छायाएँ।", "हर पिक्सेल पर सही क्रम।", "संदर्भ मोड के सामने FLIP दूरी, प्रति पिक्सेल क्रम"],
        ["Tumpukan kaca, permukaan yang bersilangan, kaca buram, bayangan berwarna.", "Urutan yang benar di setiap piksel.", "jarak FLIP terhadap mode referensi, urutan per piksel"],
        ["Pile di lastre, superfici che si incrociano, vetro smerigliato, ombre colorate.", "L’ordine giusto a ogni pixel.", "la distanza FLIP rispetto alla modalità di riferimento, l’ordine per pixel"],
        ["重なったガラス板、交差する面、すりガラス、色付きの影。", "各ピクセルで正しい順序。", "基準モードに対する FLIP 距離、ピクセルごとの順序"],
        ["겹친 유리판, 교차하는 면, 반투명 유리, 색이 있는 그림자.", "각 픽셀에서 올바른 순서.", "기준 모드 대비 FLIP 거리, 픽셀별 순서"],
        ["Pilhas de vidros, superfícies que se cruzam, vidro fosco, sombras coloridas.", "A ordem certa em cada píxel.", "a distância FLIP face ao modo de referência, a ordem por píxel"],
        ["Стопки стёкол, пересекающиеся поверхности, матовое стекло, цветные тени.", "Правильный порядок в каждом пикселе.", "расстояние FLIP до эталонного режима, порядок по пикселям"],
        ["Cam yığınları, kesişen yüzeyler, buzlu cam, renkli gölgeler.", "Her pikselde doğru sıra.", "başvuru kipine göre FLIP uzaklığı, piksel başına sıra"],
        ["Chồng các tấm kính, các mặt cắt nhau, kính mờ, bóng có màu.", "Đúng thứ tự ở mỗi điểm ảnh.", "khoảng cách FLIP so với chế độ tham chiếu, thứ tự mỗi điểm ảnh"],
        ["层叠的玻璃板、相交的表面、磨砂玻璃、彩色阴影。", "每个像素的顺序正确。", "相对参考模式的 FLIP 距离、每像素的顺序"],
        ["أكوام من الألواح الزجاجية، أسطح متقاطعة، زجاج مصنفر، ظلال ملوّنة.", "الترتيب الصحيح عند كل بكسل.", "مسافة FLIP مقارنةً بوضع المرجع، الترتيب لكل بكسل"],
    ]),
];

/// Fixed (structure): the sentences of a test scene: what it shows, what is right, what it
/// measures.
const SCENE_SENTENCES: usize = 3;

/// What the test scene of place `place` in [`SCENES`] shows and does not judge, what is right, and
/// what it measures, in `language`.
pub(crate) fn scene_words(place: usize, language: Language) -> [&'static str; SCENE_SENTENCES] {
    SCENE_WORDS
        .get(place)
        .and_then(|(_, languages)| languages.get(language.rank()))
        .copied()
        .unwrap_or([""; SCENE_SENTENCES])
}

/// Fixed (structure): data of example: the count of the test scenes of the catalogue.
pub(crate) const SCENE_COUNT: usize = 24;

/// Fixed (structure): data of example: the test scenes of the catalogue, by family in the order
/// of the contract, then in the order of their tables (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/003-mires-architecture.md §3.5, §3.7). None
/// plays yet: each waits for the lots named.
#[rustfmt::skip]
pub(crate) static SCENES: [SceneSample; SCENE_COUNT] = [
    SceneSample { name: "idle-core", family: SceneFamily::Optimisation, waits_for: "mires-L1a", concerns: &["task", "frame", "ecs"], timed: false },
    SceneSample { name: "scale-core", family: SceneFamily::Optimisation, waits_for: "mires-L1a", concerns: &["ecs", "frame", "task"], timed: false },
    SceneSample { name: "idle-host", family: SceneFamily::Optimisation, waits_for: "mires-L5", concerns: &["gpu", "present", "window"], timed: true },
    SceneSample { name: "cadence-under-load", family: SceneFamily::Optimisation, waits_for: "mires-L6", concerns: &["present", "frame", "gpu"], timed: true },
    SceneSample { name: "latency", family: SceneFamily::Optimisation, waits_for: "mires-L7", concerns: &["present", "input", "frame"], timed: true },
    SceneSample { name: "scale-render", family: SceneFamily::Optimisation, waits_for: "rendu-de-la-scene (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "editor-cadence", family: SceneFamily::Optimisation, waits_for: "editeur-cadence (P3b)", concerns: &["editor", "controls"], timed: true },
    SceneSample { name: "motion-reprojection", family: SceneFamily::Motion, waits_for: "image-temporelle-et-montee-en-resolution (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-resolve", family: SceneFamily::Ghosting, waits_for: "image-temporelle-et-montee-en-resolution (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-contact-shadow", family: SceneFamily::Ghosting, waits_for: "ombres-ciel-et-image (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-indirect", family: SceneFamily::Ghosting, waits_for: "lumiere-indirecte (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-shadow-cache", family: SceneFamily::Ghosting, waits_for: "ombres-ciel-et-image (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-reflection", family: SceneFamily::Ghosting, waits_for: "lumiere-indirecte (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-fog", family: SceneFamily::Ghosting, waits_for: "ombres-ciel-et-image (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "ghost-street", family: SceneFamily::Ghosting, waits_for: "ombres-ciel-et-image (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "direct-light", family: SceneFamily::DirectLight, waits_for: "eclairage-et-matieres (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "indirect-light", family: SceneFamily::IndirectLight, waits_for: "lumiere-indirecte (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "reflections", family: SceneFamily::Reflections, waits_for: "lumiere-indirecte (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "shadows", family: SceneFamily::Shadows, waits_for: "ombres-ciel-et-image (P3c)", concerns: &["gpu"], timed: false },
    SceneSample { name: "object-detail", family: SceneFamily::ObjectDetail, waits_for: "rendu-de-la-scene (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "texture-detail", family: SceneFamily::ObjectDetail, waits_for: "textures-virtuelles (P10)", concerns: &["gpu"], timed: false },
    SceneSample { name: "world-detail", family: SceneFamily::WorldDetail, waits_for: "monde-ouvert (P6)", concerns: &["gpu"], timed: false },
    SceneSample { name: "fine-detail-flicker", family: SceneFamily::Flicker, waits_for: "image-temporelle-et-montee-en-resolution (P3)", concerns: &["gpu"], timed: false },
    SceneSample { name: "transparency", family: SceneFamily::Transparency, waits_for: "ombres-ciel-et-image (P3c)", concerns: &["gpu"], timed: false },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The fault: a test scene inserted or moved in one table and not the other, every scene
    /// after it saying another's sentences.
    #[test]
    fn the_sentences_of_each_test_scene_are_under_its_own_name() {
        for (scene, (name, _)) in SCENES.iter().zip(&SCENE_WORDS) {
            assert_eq!(scene.name, *name);
        }
    }

    /// A field of example measured in a unit — of the character, of the sky, of the world —
    /// holds the symbol of that unit, the same in every language, resolved once where the field is
    /// declared: no form reads it again at each image (`009-editeur`). Fault caught: a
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
    /// and its licence (lot E1b, `009-editeur`.4).
    #[test]
    fn the_window_of_the_licences_names_the_set_of_the_icons() {
        assert!(
            LICENCES.contains(&["Material Design Icons", "7.4.47", "Apache-2.0"]),
            "the set the outlines come from, its version and its licence"
        );
    }

    /// It names every font the editor ships, as its record does. Fault to see failing: a font
    /// shipped, or brought to another version, that the window does not say.
    #[test]
    fn the_window_of_the_licences_names_every_font_shipped() {
        for font in t3dd_fonts::FONTS {
            let row = [font.name, font.version, t3dd_fonts::LICENCE];
            assert!(LICENCES.contains(&row), "{row:?}");
        }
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
