//! The sample data of the window of settings, in one place: the lines whose setting the engine
//! does not declare yet (the language, the appearance, the quality, the sound…), with their
//! values of example; the accounts of the keys of services; the devices. A panel never writes a
//! value of example itself: it reads this table, and the commands `preview.setting.*` change the
//! values here as they change the engine's settings in its registry.

use crate::canvas::{Pixel, rgb};
use crate::labels::Label;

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
    /// The values the frame of the editor keeps outside the window of settings (where the values
    /// of the window go, the panels' lines of example): no page of the window lists them.
    Frame,
}

/// The groups of the rendering, each a section of the page « Rendu ».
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

/// What a line of example holds, and so the control that sets it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    /// A switch.
    Toggle,
    /// One of these.
    Choice(&'static [Choice]),
    /// A number within bounds, of a step and decimals.
    Number {
        min: f64,
        max: f64,
        step: f64,
        decimals: usize,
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
const SCOPES: &[Choice] = &[
    Choice::Word(Label::ScopeProject),
    Choice::Word(Label::ScopeThisScene),
];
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
const ACCENT: Pixel = rgb(0x34, 0x6e, 0xf2);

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

const fn number(min: f64, max: f64, step: f64, decimals: usize) -> Kind {
    Kind::Number {
        min,
        max,
        step,
        decimals,
    }
}

/// The lines of example, page by page, in the order the window shows them.
#[rustfmt::skip]
pub(crate) static ROWS: &[SampleRow] = &[
    row(PageId::General, "general.language", (Label::RowLanguage, Some(Label::RowLanguageHelp)), Kind::Choice(LANGUAGES), Initial::Choice(0)),
    row(PageId::General, "general.autosave", (Label::RowAutosave, Some(Label::RowAutosaveHelp)), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Appearance, "appearance.theme", (Label::RowTheme, Some(Label::RowThemeHelp)), Kind::Choice(THEMES), Initial::Choice(0)),
    row(PageId::Appearance, "appearance.density", (Label::RowDensity, Some(Label::RowDensityHelp)), Kind::Choice(DENSITIES), Initial::Choice(0)),
    row(PageId::Appearance, "appearance.accent", (Label::RowAccent, Some(Label::RowAccentHelp)), Kind::Color, Initial::Color(ACCENT)),
    row(PageId::Appearance, "appearance.font_scale", (Label::RowFontScale, Some(Label::RowFontScaleHelp)), Kind::Slider { min: 0.85, max: 1.4, step: 0.05 }, Initial::Number(1.0)),
    row(PageId::Appearance, "appearance.reduce_motion", (Label::RowReduceMotion, Some(Label::RowReduceMotionHelp)), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Project, "project.title", (Label::RowProjectName, Some(Label::RowProjectNameHelp)), Kind::Text, Initial::Text("sample-project")),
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
    row(PageId::World, "world.geometry_pool", (Label::RowGeometryPool, Some(Label::RowGeometryPoolHelp)), number(0.0, 4096.0, 16.0, 0), Initial::Number(512.0)),
    row(PageId::World, "world.texture_pool", (Label::RowTexturePool, Some(Label::RowTexturePoolHelp)), number(0.0, 4096.0, 16.0, 0), Initial::Number(256.0)),
    row(PageId::World, "world.temporal_antialiasing", (Label::RowTemporalAa, Some(Label::RowTemporalAaHelp)), Kind::Toggle, Initial::Bool(true)),
    row(PageId::World, "world.pixel_error", (Label::RowPixelError, Some(Label::RowPixelErrorHelp)), number(0.1, 8.0, 0.1, 1), Initial::Number(1.0)),
    row(PageId::Physics, "physics.simulation_range", (Label::RowSimulationRange, Some(Label::RowSimulationRangeHelp)), number(0.0, 10_000.0, 1.0, 0), Initial::Number(500.0)),
    row(PageId::Physics, "physics.step", (Label::RowPhysicsStep, Some(Label::RowPhysicsStepHelp)), number(0.001, 0.1, 0.001, 4), Initial::Number(0.0167)),
    row(PageId::Physics, "physics.restitution_threshold", (Label::RowRestitution, Some(Label::RowRestitutionHelp)), number(0.0, 10.0, 0.1, 2), Initial::Number(1.0)),
    row(PageId::Physics, "physics.penetration_slop", (Label::RowPenetration, Some(Label::RowPenetrationHelp)), number(0.0, 0.1, 0.001, 3), Initial::Number(0.005)),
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
    row(PageId::Compiler, "compiler.triangle_budget", (Label::RowTriangleBudget, Some(Label::RowTriangleBudgetHelp)), number(0.0, 10_000_000.0, 1000.0, 0), Initial::Number(1_000_000.0)),
    row(PageId::Compiler, "compiler.threads", (Label::RowCompilerThreads, Some(Label::RowCompilerThreadsHelp)), number(1.0, 64.0, 1.0, 0), Initial::Number(8.0)),
    row(PageId::Compiler, "compiler.memory", (Label::RowRamBudget, Some(Label::RowRamBudgetHelp)), number(256.0, 65_536.0, 256.0, 0), Initial::Number(4096.0)),
    row(PageId::Compiler, "compiler.simplification", (Label::RowSimplification, Some(Label::RowSimplificationHelp)), Kind::Toggle, Initial::Bool(true)),
    row(PageId::Three, "view.scheme", (Label::RowNavPreset, Some(Label::RowNavPresetHelp)), Kind::Choice(SCHEMES), Initial::Choice(0)),
    row(PageId::Three, "view.orbit_with", (Label::RowOrbitWith, Some(Label::RowOrbitWithHelp)), Kind::Choice(ORBITS), Initial::Choice(0)),
    row(PageId::Three, "view.fly_keys", (Label::RowFlyKeys, None), Kind::Choice(FLIES), Initial::Choice(0)),
    row(PageId::Three, "view.orbit_selection", (Label::RowOrbitSelection, Some(Label::RowOrbitSelectionHelp)), Kind::Toggle, Initial::Bool(true)),
    row(PageId::Three, "view.orbit_cursor", (Label::RowOrbitCursor, None), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Three, "view.fly_speed", (Label::RowFlySpeed, Some(Label::RowFlySpeedHelp)), Kind::Slider { min: 0.1, max: 20.0, step: 0.1 }, Initial::Number(4.0)),
    row(PageId::Three, "view.boost", (Label::RowBoost, Some(Label::RowBoostHelp)), Kind::Slider { min: 1.0, max: 10.0, step: 0.5 }, Initial::Number(4.0)),
    row(PageId::Three, "view.handle_size", (Label::RowGizmoSize, Some(Label::RowGizmoSizeHelp)), Kind::Slider { min: 0.5, max: 2.0, step: 0.1 }, Initial::Number(1.0)),
    row(PageId::Three, "view.surface_align", (Label::RowSurfaceAlign, Some(Label::RowSurfaceAlignHelp)), Kind::Toggle, Initial::Bool(false)),
    row(PageId::Three, "view.surface_offset", (Label::RowSurfaceOffset, Some(Label::RowSurfaceOffsetHelp)), Kind::Slider { min: 0.0, max: 1.0, step: 0.01 }, Initial::Number(0.0)),
    row(PageId::Mcp, "mcp.connect", (Label::McpConnect, Some(Label::McpConnectHelp)), Kind::Toggle, Initial::Bool(true)),
    row(PageId::Mcp, "mcp.copy_command", (Label::McpCommand, Some(Label::McpCommandHelp)), Kind::Action(Label::McpCopy), Initial::None),
    row(PageId::Mcp, "mcp.copy_config", (Label::McpConfig, Some(Label::McpConfigHelp)), Kind::Action(Label::McpCopy), Initial::None),
    row(PageId::Frame, "settings.scope", (Label::ScopeProject, Some(Label::ScopeProjectHint)), Kind::Choice(SCOPES), Initial::Choice(0)),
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

/// The count of the modules of example.
pub(crate) const MODULE_COUNT: usize = 6;

/// The modules of example (the engine does not list its modules to the preview yet).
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

/// A program shipped with the editor, as the window of the licences lists it: its name, its
/// version, its licence (the dependencies of the preview, as its lock file pins them).
pub(crate) static LICENCES: &[[&str; 3]] = &[
    ["ab_glyph", "0.2.32", "Apache-2.0"],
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

/// The count of the kinds of document.
pub(crate) const KIND_COUNT: usize = 8;

/// The kinds of document the window of a new document offers, in its order: their glyph, the
/// color of their kind and their name.
pub(crate) static DOCUMENT_KINDS: [(crate::icons::Icon, Pixel, Label); KIND_COUNT] = [
    (
        crate::icons::Icon::Folder,
        crate::theme::TINT_GROUP,
        Label::DocumentProject,
    ),
    (
        crate::icons::Icon::Scene,
        crate::theme::TINT_SCENE,
        Label::SceneRoot,
    ),
    (
        crate::icons::Icon::Sparkle,
        crate::theme::TINT_EFFECTS,
        Label::DocumentMaterial,
    ),
    (
        crate::icons::Icon::Code,
        crate::theme::TINT_DATA,
        Label::DocumentScript,
    ),
    (
        crate::icons::Icon::Square,
        crate::theme::TINT_CONTROLS,
        Label::DocumentInterface,
    ),
    (
        crate::icons::Icon::Play,
        crate::theme::TINT_ANIMATION,
        Label::DocumentSequence,
    ),
    (
        crate::icons::Icon::Cloud,
        crate::theme::TINT_DATA,
        Label::FieldSky,
    ),
    (
        crate::icons::Icon::File,
        crate::theme::TINT_CAMERA,
        Label::DocumentImage,
    ),
];

/// The count of the documents of example of the project.
pub(crate) const DOCUMENT_COUNT: usize = 7;

/// The documents of example of the project, its recent ones: the place of their kind in
/// [`DOCUMENT_KINDS`] and their name. The first is the scene the view shows, the one open at the
/// start.
pub(crate) static DOCUMENTS: [(usize, &str); DOCUMENT_COUNT] = [
    (1, crate::panels::SCENE_NAME),
    (2, "Stone"),
    (3, "Player"),
    (4, "Title menu"),
    (5, "Opening"),
    (6, "Dusk"),
    (7, "Logo"),
];

/// The templates a new document starts from: their names.
pub(crate) static TEMPLATES: [Label; TEMPLATE_COUNT] = [Label::TemplateEmpty, Label::TemplateBasic];

/// The count of the templates.
pub(crate) const TEMPLATE_COUNT: usize = 2;

/// The kind of document the window of a new document lands on: the scene.
pub(crate) const DOCUMENT_KIND_FIRST: usize = 1;

/// The count of the fields of a file of the panels: the sky of the scene, then the starting scene,
/// the avatar, the interface and the map of keys of the game mode.
pub(crate) const ASSET_FIELDS: usize = 5;

/// The files of example each field of a file offers, by its place (the engine lists no file of a
/// kind yet): as the files of the project would be named.
pub(crate) static ASSET_FILES: [&[&str]; ASSET_FIELDS] = [
    &["Skies/Dusk.sky.json", "Skies/Overcast.sky.json"],
    &["Scenes/Main.scene.json", "Scenes/Menu.scene.json"],
    &["Avatars/Walker.avatar.json"],
    &["Interfaces/Hud.gui.json", "Interfaces/Pause.gui.json"],
    &["Controls/Default.input.json"],
];

/// A model of generation of example: its name and the service it runs on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SampleModel {
    pub(crate) name: &'static str,
    pub(crate) runs_on: &'static str,
}

/// The models of example the panel of generation offers (the service of the accounts of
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
    crate::widgets::FormKind<'static>,
    bool,
    crate::widgets::FormValue<'static>,
);

/// The bytes a prompt holds.
const PROMPT_BYTES: usize = 512;

/// The fields of the model of example in use, as its schema would declare them: the prompt, the
/// size of the image, the steps, the seed.
pub(crate) static GENERATION_FIELDS: [SampleField; 5] = {
    use crate::widgets::{FormKind, FormValue, NumberSpec};
    let side = FormKind::Number(NumberSpec::new(64.0, 0).within(256.0, 2048.0));
    [
        (
            Label::GenPrompt,
            FormKind::Text(PROMPT_BYTES),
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

/// A number of a field of example: `step`, `decimals`, within `min` and `max`.
const fn bounded(
    step: f64,
    decimals: usize,
    (min, max): (f64, f64),
) -> crate::widgets::FormKind<'static> {
    crate::widgets::FormKind::Number(
        crate::widgets::NumberSpec::new(step, decimals).within(min, max),
    )
}

/// A field of example that is a number, not required.
const fn number_field(
    name: Label,
    kind: crate::widgets::FormKind<'static>,
    default: f64,
) -> SampleField {
    (
        name,
        kind,
        false,
        crate::widgets::FormValue::Number(default),
    )
}

/// The speeds of a body, in metres a second.
const SPEED: crate::widgets::FormKind<'static> = bounded(0.1, 1, (0.0, 20.0));

/// The groups of the settings of the character of example the panel of the game mode folds: the
/// title of each, whether it is open at the opening (what a game is tuned by first), its fields
/// as a schema of the engine would declare them.
pub(crate) static CHARACTER_GROUPS: [(Label, bool, &[SampleField]); 7] = [
    (
        Label::GmWalking,
        true,
        &[
            number_field(Label::GmWalkSpeed, SPEED, 6.0),
            number_field(Label::GmAcceleration, bounded(0.5, 1, (0.0, 100.0)), 20.0),
            number_field(Label::GmMaxSlope, bounded(1.0, 0, (0.0, 90.0)), 45.0),
        ],
    ),
    (
        Label::GmJumping,
        true,
        &[
            number_field(Label::GmJumpSpeed, SPEED, 4.2),
            number_field(Label::GmJumps, bounded(1.0, 0, (1.0, 5.0)), 1.0),
            number_field(Label::GmAirControl, bounded(0.05, 2, (0.0, 1.0)), 0.35),
        ],
    ),
    (
        Label::GmBody,
        false,
        &[number_field(
            Label::GmEyeHeight,
            bounded(0.01, 2, (0.2, 3.0)),
            1.6,
        )],
    ),
    (
        Label::GmView,
        true,
        &[
            number_field(Label::GmLookSpeed, bounded(0.05, 2, (0.05, 5.0)), 1.0),
            number_field(Label::GmLookDown, bounded(1.0, 0, (-90.0, 0.0)), -89.0),
            number_field(Label::GmLookUp, bounded(1.0, 0, (0.0, 90.0)), 89.0),
        ],
    ),
    (
        Label::GmCrouching,
        false,
        &[
            (
                Label::GmCanCrouch,
                crate::widgets::FormKind::Switch,
                false,
                crate::widgets::FormValue::On(true),
            ),
            number_field(Label::GmCrouchHeight, bounded(0.01, 2, (0.2, 3.0)), 0.9),
        ],
    ),
    (
        Label::GmSwimming,
        false,
        &[
            number_field(Label::GmSwimSpeed, SPEED, 3.0),
            number_field(Label::GmFlySpeed, SPEED, 6.0),
        ],
    ),
    (
        Label::GmSimulation,
        false,
        &[number_field(
            Label::GmSubsteps,
            bounded(1.0, 0, (1.0, 16.0)),
            8.0,
        )],
    ),
];

/// The generation of example under way, launched from the panel: how far it has got.
pub(crate) const GENERATION_DONE: f32 = 0.4;

/// The values of example now, by the rank of their line in [`ROWS`].
#[derive(Debug)]
pub(crate) struct Samples {
    values: Vec<Value>,
}

impl Samples {
    /// Every line at its default. At the opening: it allocates.
    pub(crate) fn new() -> Self {
        Self {
            values: ROWS.iter().map(|row| row.default.value()).collect(),
        }
    }

    /// The rank of the line named `name`, if it is one.
    pub(crate) fn rank(name: &str) -> Option<usize> {
        ROWS.iter().position(|row| row.name == name)
    }

    /// The value of the line of rank `rank`.
    pub(crate) fn value(&self, rank: usize) -> Option<&Value> {
        self.values.get(rank)
    }

    /// Whether the line of rank `rank` holds another value than its default.
    pub(crate) fn changed(&self, rank: usize) -> bool {
        match (self.values.get(rank), ROWS.get(rank)) {
            (Some(value), Some(row)) => *value != row.default.value(),
            _ => false,
        }
    }

    /// Sets the line of rank `rank` from the words `words` (as the command carries them); the
    /// refusal, said, if they do not fit its kind.
    pub(crate) fn set(&mut self, rank: usize, words: &str) -> Result<(), String> {
        let (Some(row), Some(slot)) = (ROWS.get(rank), self.values.get_mut(rank)) else {
            return Err("no such line".to_owned());
        };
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
                    .filter(|digits| digits.len() == 6)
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
