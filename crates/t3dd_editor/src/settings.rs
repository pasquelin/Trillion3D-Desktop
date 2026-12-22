//! The settings of the editor itself, `editor.*`, each declared once with its default, its bounds
//! and its origin by the derivation of `t3dd_settings` (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9, « Réglages »).
//! The editor inscribes [`SETTING_SETS`] in its registry with those of the engine; its command
//! line writes some of them for the session (`crate::args`), the window of settings writes them
//! like any other, and the editor reads them from the registry (`crate::engine_settings`).
//!
//! Their sources are the file of the user and the session (`editor.*` never takes the project,
//! the platform nor a scene, T-EDI-6); the source Global joins them with the demand A of
//! `editeur-reglages.md`.

use t3dd_engine::settings::foundation::{DEFAULT_STOP_USER_FILES_BUDGET_MS, StopSettings};
use t3dd_reflect::{Reflect, Reflected, TypeDesc};
use t3dd_settings::{FactView, SettingChoice, SettingList, SettingSetDecl, SettingValue, Settings};

/// Every set of settings of the editor, in the order the editor inscribes them.
pub(crate) const SETTING_SETS: &[(&SettingSetDecl, &TypeDesc)] = &[
    (EditorSettings::DECL, EditorSettings::TYPE_DESC),
    (HistorySettings::DECL, HistorySettings::TYPE_DESC),
    (ReadoutSettings::DECL, ReadoutSettings::TYPE_DESC),
    (TooltipSettings::DECL, TooltipSettings::TYPE_DESC),
    (ClickSettings::DECL, ClickSettings::TYPE_DESC),
    (WheelSettings::DECL, WheelSettings::TYPE_DESC),
    (WindowSettings::DECL, WindowSettings::TYPE_DESC),
    (WindowSizeSettings::DECL, WindowSizeSettings::TYPE_DESC),
    (ProjectSettings::DECL, ProjectSettings::TYPE_DESC),
    (FontSettings::DECL, FontSettings::TYPE_DESC),
    (PresentSettings::DECL, PresentSettings::TYPE_DESC),
    (ViewSettings::DECL, ViewSettings::TYPE_DESC),
    (MeasureSettings::DECL, MeasureSettings::TYPE_DESC),
    (NavigationSettings::DECL, NavigationSettings::TYPE_DESC),
    (CameraSettings::DECL, CameraSettings::TYPE_DESC),
    (LookSettings::DECL, LookSettings::TYPE_DESC),
    (FullScreenSettings::DECL, FullScreenSettings::TYPE_DESC),
    (
        SystemButtonsSettings::DECL,
        SystemButtonsSettings::TYPE_DESC,
    ),
    (ChartValues::DECL, ChartValues::TYPE_DESC),
    (ChartLightValues::DECL, ChartLightValues::TYPE_DESC),
    (ChartCompactValues::DECL, ChartCompactValues::TYPE_DESC),
    (EngineHostSettings::DECL, EngineHostSettings::TYPE_DESC),
    (CalibratorSettings::DECL, CalibratorSettings::TYPE_DESC),
    (SceneFileSettings::DECL, SceneFileSettings::TYPE_DESC),
    (PreferencesSettings::DECL, PreferencesSettings::TYPE_DESC),
    (
        SettingsWindowSettings::DECL,
        SettingsWindowSettings::TYPE_DESC,
    ),
];

/// Where the window of settings keeps a value it writes, as chosen at its head
/// (`editor.settings.save_target`, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.4, §9).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.save_target", version = 1, default)]
pub(crate) enum WindowTarget {
    /// By the setting: a setting of the engine or of a module in this project, a preference of the
    /// editor in Global (the choice of the maintainer, 2026-12-03).
    #[default]
    Auto,
    /// Global: for the person, in all their projects, on this machine; never in a project nor in a
    /// game shipped.
    AllProjects,
    /// This project: in the project for a setting of the engine; in the file of the player of this
    /// project, out of the project, for a preference of the editor (T-EDI-6).
    Project,
    /// A trial: the session, lost at the close of the editor.
    Trial,
}

/// The window of settings (`editor.settings.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.settings_window_settings",
    version = 1,
    default,
    editor(title = "Window of settings", category = "general")
)]
#[settings(domain = "editor.settings", group = none)]
pub(crate) struct SettingsWindowSettings {
    /// Where the window keeps a value it writes: `auto` (a setting of the engine in this project, a
    /// preference of the editor in Global), `all_projects` (Global), `project` (this project),
    /// `trial` (the session, lost at the close). A choice made in the window lives in the session
    /// and goes when the window closes.
    #[reflect(editor(title = "Where values are kept", category = "general"))]
    #[setting(default = WindowTarget::Auto, machine = none,
              origin = "reasoning: the choices of the maintainer (questionnaire of 2026-12-03): a setting of the engine or of a module in this project, a preference of the editor in Global",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) save_target: WindowTarget,
}

/// The settings of the editor of the domain `editor`: the size of the swarm, the keys of the
/// camera, the wheel of the tree, the log, the language of the window.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.settings",
    version = 1,
    default,
    editor(title = "Editor", category = "general")
)]
#[settings(domain = "editor", group = none)]
pub(crate) struct EditorSettings {
    /// The most boxes the command that adds boxes makes; a swarm larger already, from
    /// `--swarm`, takes no more.
    #[reflect(range(1..=100_000_000), unit = "count(objects)", editor(title = "Most boxes", category = "general"))]
    #[setting(default = 4_000_000, machine = none,
              origin = "to_measure: four million boxes, the load the editor is meant to stay fluid with, not measured by a bench yet (the benches of the editor, step 1); more is a choice",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) most_boxes: u64,

    /// How many times more boxes, or fewer, at each step of the commands that add or remove
    /// boxes.
    #[reflect(range(2..=1000), unit = "count(units)", editor(title = "Growth of the swarm", category = "general"))]
    #[setting(default = 10, machine = none,
              origin = "reasoning: a power of ten at each step, the sizes a person reads at a glance",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) growth: u64,

    /// The rows of the tree of the scene one line of a wheel scrolls, turned over it or sent by
    /// the command that scrolls it.
    #[reflect(range(0.25..=100.0), unit = "count(rows)", editor(title = "Rows a line of the wheel scrolls", category = "general"))]
    #[setting(default = 3.0, machine = none,
              origin = "reasoning: three rows a line, as the lists of the systems scroll",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) wheel_rows: f32,

    /// The turn of the camera at a press of a key that turns it, in radians.
    #[reflect(range(0.001..=1.570_796_4), unit = "rad", editor(title = "Turn of a key", category = "general"))]
    #[setting(default = 0.1, machine = none,
              origin = "reasoning: a tenth of a radian, a small turn that a key held repeats smoothly",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) key_turn: f32,

    /// The steps closer of the camera at a press of a key that brings it closer or farther.
    #[reflect(range(0.01..=100.0), unit = "count(steps)", editor(title = "Steps of a key", category = "general"))]
    #[setting(default = 1.0, machine = none,
              origin = "reasoning: one step of the wheel of the view per press",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) key_steps: f32,

    /// The lines the log of the commands keeps, the last ones; changed, the log keeps its newest
    /// lines that fit.
    #[reflect(range(8..=256), unit = "count(records)", editor(title = "Lines of the log", category = "general"))]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a screen of lines and more; the log reserves them once",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) log_lines: u32,
    /// The projects opened the editor keeps, the most recent first; past them, the oldest is
    /// forgotten (`editor.project.open`).
    #[reflect(range(1..=256), unit = "count(records)", editor(title = "Recent projects kept", category = "general"))]
    #[setting(default = 16, machine = none,
              origin = "reasoning: more than the cards of the chooser of the project show; a list the person reads at a glance",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) recent_projects_most: u32,
    /// The collections of the file browser the editor keeps; one past them is refused
    /// (`editor.collection.create`).
    #[reflect(range(1..=4096), unit = "count(records)", editor(title = "Collections kept", category = "general"))]
    #[setting(default = 256, machine = none,
              origin = "reasoning: far more than a column of folders shows; a bound to the memory of names a terminal may make",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) collections_most: u32,
    /// The lines of the wheel a place that scrolls is kept down at most while its end is not
    /// known (its lines not all laid yet, or the place not drawn): past them, `editor.scroll.move`
    /// stops there; once drawn, the place keeps within its end.
    #[reflect(range(16.0..=1_000_000.0), unit = "count(lines)", editor(title = "Lines scrolled past an end not known", category = "general"))]
    #[setting(default = 10_000.0, machine = none,
              origin = "reasoning: far past the longest panel of lines; a bound to a count a terminal may send",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) scroll_unknown_most: f32,

    /// The most times a lock file of the editor (the folder of the test images, a rescue copy) is
    /// made and taken again when another editor's cleaning removes it under its taking; past
    /// them, the taking is refused and says so. A search of the rescue copies waits, for all
    /// of them together, one time fewer than this while the system has no lock to give
    /// (`editor.lock_pause_ms`).
    #[reflect(range(1..=4096), unit = "count(tries)", editor(title = "Takings of a lock", category = "debug"))]
    #[setting(default = 16, machine = none,
              origin = "reasoning: a cleaning removes a free lock once; sixteen editors cleaning at the same instant, far more than a person opens, still leave one taking",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) lock_tries_most: u32,

    /// The time the search of a rescue copy waits before it asks a lock again, when the system
    /// says it has no lock to give: a want that may pass on a disk that keeps locks. The
    /// whole search waits one time fewer than `editor.lock_tries_most` at most; past these waits, the
    /// disk is taken for one that keeps no lock.
    #[reflect(range(0..=1000), unit = "ms", editor(title = "Wait before a lock is asked again", category = "debug"))]
    #[setting(default = 25, machine = none,
              origin = "reasoning: sixteen takings wait less than half a second in all for one search of the copies, off the images",
              scope = user, sources = "user, session", writer = author)]
    pub(crate) lock_pause_ms: u32,

    /// The language of the window, by its code (`fr`, `en`…); empty, the language of the system.
    /// `--language` writes it for the session.
    #[reflect(editor(title = "Language", category = "general"))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the language of the system, as every application of it speaks",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) language: String,

    /// The zoom of the interface: one point of the style is so many points of the screen.
    /// `--zoom` writes it for the session.
    #[reflect(range(0.25..=8.0), unit = "ratio", editor(title = "Zoom of the interface", category = "appearance"))]
    #[setting(default = 1.0, machine = none,
              origin = "reasoning: one point of the style is one point of the screen",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "each window of the editor takes it as it opens: its size, its least size and the density of what it lays out"))]
    pub(crate) zoom: f64,

    /// The boxes of the swarm at the opening, besides the scene: a load to measure the editor
    /// with. `--swarm` writes it for the session.
    #[reflect(range(0..=100_000_000), unit = "count(objects)", editor(title = "Boxes at the opening", category = "debug"))]
    #[setting(default = 0, machine = none,
              origin = "reasoning: the scene alone; a swarm is a measure",
              scope = user, sources = "user, session", writer = author,
              takes_effect = reload(host, reason = "the world is made at the opening"))]
    pub(crate) swarm: u64,
}

/// The history of the edits of the editor (`editor.history.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.history_settings",
    version = 1,
    default,
    editor(title = "History", category = "general")
)]
#[settings(domain = "editor.history", group = none)]
pub(crate) struct HistorySettings {
    /// The edits undo keeps, the oldest forgotten past them; `--history` writes it for the
    /// session. Taken at once: a smaller depth forgets the oldest steps. Replaced by the budget of the history of the engine at the
    /// step 6 of the editor.
    #[reflect(range(1..=100_000), unit = "count(steps)", editor(title = "Steps of undo", category = "general"))]
    #[setting(default = 64, machine = none,
              origin = "reasoning: the choice of the editor, a session of work and more",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) depth: u32,
}

/// The readout of the engine in the header (`editor.readout.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.readout_settings",
    version = 1,
    default,
    editor(title = "Readout", category = "general")
)]
#[settings(domain = "editor.readout", group = none)]
pub(crate) struct ReadoutSettings {
    /// The period of the readout, in milliseconds: the window its figures are smoothed over when
    /// it averages, how often its memory is read again while images are drawn, and the longest
    /// time between two images that is still the time of an image. `--readout-period` writes it
    /// for the session.
    #[reflect(range(50.0..=2000.0), unit = "ms", editor(title = "Period of the readout", category = "general"))]
    #[setting(default = 200.0, machine = none,
              origin = "reasoning: the choice of the maintainer (the wanted gap 9 to the web editor), five readings a second",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) period_ms: f64,

    /// Whether each figure of the readout is the last image's (on), or an average over its
    /// period (off), until a click on the readout asks the other and the layout keeps it.
    #[reflect(editor(title = "Figures of the last image", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the choice of the maintainer (the wanted gap 9 to the web editor)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) per_image: bool,
}

/// Who shows the bubbles of help: the editor's own, or the system's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.tooltip_host", version = 1, default)]
pub(crate) enum TooltipHost {
    /// The editor's bubbles, in a window of the system the pointer goes through.
    #[default]
    Own,
    /// The bubbles of the system: until the engine opens them (the step 8b of the editor), none
    /// shows but the readout's, which is always the editor's.
    System,
}

/// The bubbles of help (`editor.tooltip.*`). Their delay is that of the controls,
/// `controls.look.tooltip_delay_ms`, one name.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.tooltip_settings",
    version = 1,
    default,
    editor(title = "Bubbles of help", category = "general")
)]
#[settings(domain = "editor.tooltip", group = none)]
pub(crate) struct TooltipSettings {
    /// Who shows the bubbles of help: `own`, the editor's, until the engine opens those of the
    /// system on macOS and Windows; `system` before then shows none but the readout's, the
    /// capacity said blocked.
    #[reflect(editor(title = "Bubbles of help", category = "general"))]
    #[setting(default = TooltipHost::Own, machine = none,
              origin = "reasoning: the answer of the maintainer of 2026-12-03, « keep them meanwhile »",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) host: TooltipHost,
}

/// A click (`editor.click.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.click_settings",
    version = 1,
    default,
    editor(title = "Click", category = "general")
)]
#[settings(domain = "editor.click", group = none)]
pub(crate) struct ClickSettings {
    /// How far, in pixels, the pointer may move between a press and its release for them to be a
    /// click rather than a drag.
    #[reflect(range(0.0..=32.0), unit = "px", editor(title = "Slop of a click", category = "general"))]
    #[setting(default = 4.0, machine = none,
              origin = "reasoning: a hand that clicks moves a few pixels; a drag goes farther",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) slop_px: f64,
}

/// The wheel (`editor.wheel.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.wheel_settings",
    version = 1,
    default,
    editor(title = "Wheel", category = "general")
)]
#[settings(domain = "editor.wheel", group = none)]
pub(crate) struct WheelSettings {
    /// The points a smooth scroll (a trackpad) travels for one line of a wheel.
    #[reflect(range(1.0..=400.0), unit = "count(points)", editor(title = "Points of a line of the wheel", category = "general"))]
    #[setting(default = 40.0, machine = none,
              origin = "reasoning: the height of a few rows of text, the line a notched wheel turns",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) points_per_step: f64,
}

/// The main window (`editor.window.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.window_settings",
    version = 1,
    default,
    editor(title = "Window", category = "general")
)]
#[settings(domain = "editor.window", group = none)]
pub(crate) struct WindowSettings {
    /// Whether the window opens filling the screen; off, at its size
    /// (`editor.window.default_size_pt`). A size given on the command line opens it at that size.
    #[reflect(editor(title = "Open maximized", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the choice of the maintainer, a place of work opens whole",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the window opens once"))]
    pub(crate) open_maximized: bool,
}

/// The size of the main window when it does not open filling the screen
/// (`editor.window.default_size_pt.*`), in points.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.window_size_settings",
    version = 1,
    default,
    editor(title = "Size of the window", category = "general")
)]
#[settings(domain = "editor.window.default_size_pt", group = none)]
pub(crate) struct WindowSizeSettings {
    /// The width, in points: room for the list, the view and the properties side by side.
    /// `--width` writes it for the session.
    #[reflect(range(640.0..=16_384.0), unit = "count(points)", editor(title = "Width", category = "general"))]
    #[setting(default = 1440.0, machine = none,
              origin = "reasoning: the width of a laptop's screen, the panels and the view side by side",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the window opens once"))]
    pub(crate) width: f64,

    /// The height, in points. `--height` writes it for the session.
    #[reflect(range(640.0..=16_384.0), unit = "count(points)", editor(title = "Height", category = "general"))]
    #[setting(default = 900.0, machine = none,
              origin = "reasoning: the height of a laptop's screen",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the window opens once"))]
    pub(crate) height: f64,
}

/// The project the editor opens (`editor.project.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.project_settings",
    version = 1,
    default,
    editor(title = "Project", category = "general")
)]
#[settings(domain = "editor.project", group = none)]
pub(crate) struct ProjectSettings {
    /// The folder of the project the files show; empty, the project of example of the crate.
    /// `--project` writes it for the session.
    #[reflect(path, editor(title = "Folder of the project", category = "general"))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the project of example beside the editor, until the editor opens projects",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the files of the project are read at the opening"))]
    pub(crate) path: String,
}

/// `editor.scene_file.rescue_wait_most_ms`: what the longest stop of the engine host needs as the
/// editor closes ([`crate::closing::last_needed_ms`]).
fn last_files_wait_ms(view: &FactView<'_>) -> SettingValue {
    let budget = view.setting_u32_or(
        StopSettings::USER_FILES_BUDGET_MS_NAME,
        DEFAULT_STOP_USER_FILES_BUDGET_MS,
    );
    let margin = view.setting_u32_or(
        EngineHostSettings::STOP_MARGIN_MS_NAME,
        EngineHostSettings::STOP_MARGIN_MS_DEFAULT,
    );
    let needed = crate::closing::last_needed_ms(u64::from(budget) + u64::from(margin));
    SettingValue::Unsigned(needed)
}

/// The files of the scenes the editor opens and saves (`editor.scene_file.*`,
/// `009-editeur`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.scene_file_settings",
    version = 1,
    default,
    editor(title = "Files of the scenes", category = "general")
)]
#[settings(domain = "editor.scene_file", group = none)]
pub(crate) struct SceneFileSettings {
    /// Whether each saving waits for the file and its folder to be on the disk (`fsync`, the full
    /// one where the system has it) before it says the scene saved: a cut of the power then never
    /// loses what was said saved. Off, a saving is quicker and the system writes when it will.
    #[reflect(editor(title = "Save to the disk at once", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: a scene said saved is on the disk, as the systems' documents are",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) durable: bool,

    /// Whether closing a scene changed since its saving (its tab, another scene opened, the
    /// editor quit) asks first to save it, not to save it, or to stay; off, it is saved without
    /// asking, then closes (a scene without a file asks where to save it), as macOS does.
    #[reflect(editor(title = "Ask to keep changes when closing", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the choice of the systems (macOS asks by default), and of the editor studied: no work lost without a word",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) ask_on_close: bool,

    /// How long the editor asked to close waits for a saving under way before it says so, and
    /// offers to wait on, to close without waiting, or to stay open.
    #[reflect(range(0..=600_000), unit = "ms", editor(title = "Wait before telling a slow close", category = "general"))]
    #[setting(default = 2000, machine = none,
              origin = "reasoning: longer than a saving on a disk that answers, short enough that a close never seems ignored",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) close_notice_ms: u32,

    /// The longest the editor that closes waits for the disk, all its waits together, the last of
    /// them `rescue_wait_most_ms` comprised: past it, it closes without waiting, says in
    /// the journal of the events each saving not finished, and the file of the scene holds all of
    /// what it held or all of what is written. A change made after the last saving asked is asked
    /// about instead. Zero waits for nothing.
    #[reflect(range(0..=3_600_000), unit = "ms", editor(title = "Longest wait for the disk when closing", category = "general"))]
    #[setting(default = 30_000, machine = none,
              origin = "reasoning: the choice of the maintainer, far longer than a saving on a disk that answers, and an editor that always closes",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) close_wait_most_ms: u32,

    /// The last part of `close_wait_most_ms`, kept for what the editor writes as it ends: the
    /// rescue copy of a scene whose saving did not finish, the preferences, the files of the
    /// engine. It is all a close asked « without waiting » waits for; half of the whole at most, so
    /// that a saving keeps its part. By default it follows the longest stop of the engine host;
    /// written lower, that stop may be cut, which the log of the editor says.
    #[reflect(range(0..=800_000), unit = "ms", editor(title = "Wait for the last files when closing", category = "general"))]
    #[setting(default = derived(last_files_wait_ms,
                                reads = [StopSettings::USER_FILES_BUDGET_MS_NAME, EngineHostSettings::STOP_MARGIN_MS_NAME]),
              origin = "reasoning: engine.stop.user_files_budget_ms and editor.engine_host.stop_margin_ms, the share of the journal of the events added (8 s at their defaults): the stop of the engine is never cut by the close, with no second setting to change",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) rescue_wait_most_ms: u32,

    /// The most files of scenes the file browser lists in a project: the walk of its folders
    /// stops there.
    #[reflect(range(1..=1_000_000), unit = "count(files)", editor(title = "Scenes listed at most", category = "general"))]
    #[setting(default = 4096, machine = none,
              origin = "reasoning: far more scenes than a project holds, a walk of its folders that stays short",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) most_listed: u32,

    /// The most entries (files and folders) the walk of a project for its scenes visits: a
    /// project of very many files is listed in part, never read whole before its scenes show.
    /// Each folder the walk reaches is read whole and its names sorted before the cut falls in
    /// it, so that the cut is the same on every machine; once the most is reached, no other
    /// folder is read.
    #[reflect(range(1..=100_000_000), unit = "count(entries)", editor(title = "Entries walked at most", category = "general"))]
    #[setting(default = 200_000, machine = none,
              origin = "reasoning: a large project of tens of thousands of files walked whole, a fraction of a second off the images; past it, an index of the project",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) most_walked: u32,

    /// The largest file of a scene the editor reads, in bytes: a larger one is refused, said in
    /// the log, never read.
    #[reflect(range(1024..=4_294_967_295), unit = "bytes", editor(title = "Largest scene read", category = "general"))]
    #[setting(default = 67_108_864, machine = none,
              origin = "reasoning: 64 MiB, a scene of hundreds of thousands of objects in text; past it, the streaming of the scenes",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) most_bytes: u64,

    /// The file of the scene opened at the launch, in the folder of the project; empty, the
    /// scene of example. `--scene` writes it for the session.
    #[reflect(
        path,
        editor(title = "Scene opened at the launch", category = "general")
    )]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the scene of example until the person names one",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the scene is opened at the launch"))]
    pub(crate) open_at_start: String,
}

/// The files of the person's preferences the editor writes: the layout, the shortcuts, the recent
/// projects (`editor.preferences.*`, `009-editeur`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.preferences_settings",
    version = 1,
    default,
    editor(title = "Files of the preferences", category = "general")
)]
#[settings(domain = "editor.preferences", group = none)]
pub(crate) struct PreferencesSettings {
    /// Whether each file of the preferences is on the disk (`fsync`, the full one where the system
    /// has it) before it replaces the one it follows, then its folder: a cut of the power then never
    /// leaves it empty. Off, the writing is quicker and the system writes when it will.
    #[reflect(editor(
        title = "Write the preferences to the disk at once",
        category = "general"
    ))]
    #[setting(default = true, machine = none,
              origin = "reasoning: a cut of the power never leaves a file of the preferences empty, as a scene saved",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) durable: bool,

    /// How long a file the former writing of a preference left beside it (`<file>.writing`, a
    /// close cut short) stays unchanged before the launch removes it: that writing took no lock,
    /// and a file changed since is one another editor may be writing still.
    #[reflect(range(0..=86_400_000), unit = "ms", editor(
        title = "Quiet time of a file a cut writing left",
        category = "general"
    ))]
    #[setting(default = 60_000, machine = none,
              origin = "reasoning: that writing filled its file in one call and renamed it at once, in milliseconds; a minute unchanged is a writing no editor finishes",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) leftover_quiet_ms: u32,
}

/// The calibrator of the test scenes (`editor.calibrator.*`, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, amendments
/// 23 and 24).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.calibrator_settings",
    version = 1,
    default,
    editor(title = "Calibrator of the test scenes", category = "debug")
)]
#[settings(domain = "editor.calibrator", group = none)]
pub(crate) struct CalibratorSettings {
    /// The share of the width of the list of the test scenes each column but the name takes (its
    /// family, what it waits for): the name takes what they leave.
    #[reflect(range(0.05..=0.45), unit = "ratio", editor(title = "Share of a column of the list", category = "debug"))]
    #[setting(default = 0.25, machine = none,
              origin = "reasoning: a quarter each for the family and what it waits for, the half they leave to the name, the longest words",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) list_column_share: f64,

    /// The most bytes of the end of what the program of a test image said that its pane shows when
    /// it fails: only that end of its file is read.
    #[reflect(range(64..=65_536), unit = "count(bytes)", editor(title = "Words of a program that failed", category = "debug"))]
    #[setting(default = 600, machine = none,
              origin = "reasoning: a few lines of an error, the last ones, which say why; enough for a pane, never a whole journal",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) said_bytes: u32,
}

/// The host of the engine the editor opens (`editor.engine_host.*`, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md,
/// amendment 1 point 5).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.engine_host_settings",
    version = 1,
    default,
    editor(title = "Host of the engine", category = "general")
)]
#[settings(domain = "editor.engine_host", group = none)]
pub(crate) struct EngineHostSettings {
    /// How long the editor waits at most, before its first image, for the host of the engine it
    /// starts beside its window, its fonts and its device; past it, the editor opens on the
    /// declared defaults and the window of settings says why. Read before the host answers: from
    /// the command line alone (`--host-wait`).
    #[reflect(range(100..=120_000), unit = "ms", editor(title = "Wait for the host of the engine", category = "general"))]
    #[setting(default = 10_000, machine = none,
              origin = "to_measure: bench/editeur-reglages, scenario opening; a start reads the machine and the files of the project, ten seconds leave room for a slow disk",
              scope = global, sources = "session", writer = author,
              takes_effect = reload(host, reason = "read once, before the host of the engine starts"))]
    pub(crate) start_wait_ms: u32,

    /// What the stop of the host takes besides the files of the person (its modules, its
    /// scheduler, its journal), added to its budget for them (`engine.stop.user_files_budget_ms`):
    /// past both, the editor that closes no longer waits for its end, and says so. Read when the
    /// editor waits (its close, a host started again), as the host holds it; `--host-stop-margin`
    /// gives it for the session.
    #[reflect(range(0..=60_000), unit = "ms", editor(title = "Margin of the stop of the host", category = "general"))]
    #[setting(default = 2_000, machine = none,
              origin = "to_measure: ten times what a stop of the tests of the facade takes on a loaded machine",
              scope = global, sources = "user, session", writer = author)]
    pub(crate) stop_margin_ms: u32,

    /// How many times its budget of stop (budget and margin) the editor waits for the host it
    /// stops to start another on another project: past it, the editor does not start the new
    /// host, and says the one before does not stop. Read when the editor waits, as the host holds
    /// it; `--host-restart-factor` gives it for the session.
    #[reflect(range(1..=100), unit = "ratio", editor(title = "Wait for a host started again", category = "general"))]
    #[setting(default = 4, machine = none,
              origin = "reasoning: the decision of the conductor (review of L1, round 4): four times the stop a close waits for",
              scope = global, sources = "user, session", writer = author)]
    pub(crate) restart_wait_factor: u32,

    /// How many boundaries of the main track the window plays at most at its close while calls
    /// still wait on it (a burst of a terminal or an agent): each is held by its budget, and those
    /// it leaves are played by the next; past the bound, what still waits is answered by the
    /// closing of the track. Read once, at the close.
    #[reflect(range(1..=1_024), unit = "count(boundaries)", editor(title = "Boundaries played at the close", category = "general"))]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a burst that fills the queue of the main track is played in a few boundaries; sixty-four leave room for a slow machine and keep the close under a second at the assumed rate",
              scope = global, sources = "user, session", writer = author)]
    pub(crate) close_boundaries: u32,

    /// How often the window reads what came of a module it turns on or off, until the host
    /// answers: a module that takes long to start is followed to its end, never waited for.
    #[reflect(range(10..=10_000), unit = "ms", editor(title = "Follow a module turned on or off every", category = "general"))]
    #[setting(default = 100, machine = none,
              origin = "reasoning: a tenth of a second, the delay a person takes for at once; ten reads a second of one answer cost nothing",
              scope = global, sources = "user, session", writer = author)]
    pub(crate) switch_poll_ms: u32,

    /// The events of the topics the window of settings follows read at most at once: a burst
    /// longer is read in several reads of the same wake.
    #[reflect(range(1..=4_096), unit = "count(events)", editor(title = "Events read at once", category = "general"))]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a page of a burst of writes, as many as a page of setting.list asks values",
              scope = global, sources = "user, session", writer = author)]
    pub(crate) events_per_read: u32,
}

/// The font of the text (`editor.font.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.font_settings",
    version = 1,
    default,
    editor(title = "Font", category = "appearance")
)]
#[settings(domain = "editor.font", group = none)]
pub(crate) struct FontSettings {
    /// A font file of its own for the text; empty, the sans-serif of the system, asked by its
    /// generic family. `--font` writes it for the session.
    #[reflect(path, editor(title = "Font file", category = "appearance"))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the font of the system, as its applications write",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the font is read at the opening"))]
    pub(crate) path: String,
}

/// The presentation of the images (`editor.present.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.present_settings",
    version = 1,
    default,
    editor(title = "Presentation", category = "rendering")
)]
#[settings(domain = "editor.present", group = none)]
pub(crate) struct PresentSettings {
    /// The images handed to the bridge at once, at most: one more than the images of a layer of
    /// Metal. Retired with the presentation of the engine (step 9), which `present.*` sets.
    #[reflect(range(1..=4), unit = "count(images)", editor(title = "Images in flight", category = "rendering"))]
    #[setting(default = 4, machine = none,
              origin = "reasoning: one more than the three images of a layer of Metal; two once the measure of the step 1 allows it",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the ring of images is made at the opening"))]
    pub(crate) images_in_flight: u32,

    /// The rate of the screen assumed when the screen tells none, in images a second. Taken at
    /// once: the pace of the windows, and the steps of the world and the budget of the boundary
    /// from the next image on (the main track is sized at the opening for every rate of the range).
    #[reflect(range(24..=1000), unit = "Hz", editor(title = "Rate assumed", category = "rendering"))]
    #[setting(default = 60, machine = none,
              origin = "standard: the rate of most screens",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) assumed_rate_hz: u32,

    /// How long before the deadline of rendering of an update of the screen the thread of
    /// presentation stops taking an image handed over into it, in milliseconds: the two copies of
    /// an image of a large screen and the hand to the system, done by the deadline.
    #[reflect(range(0..=50), unit = "ms", editor(title = "Margin before the deadline of an image", category = "rendering"))]
    #[setting(default = 4, machine = none,
              origin = "to_measure: the copies of an image of a large screen on the GPU of the machine of measure, not measured by a bench yet (the benches of the editor, step 1)",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the threads of presentation take it when they start"))]
    pub(crate) display_margin_ms: u64,

    /// The sendings again an update of the screen read past its deadline still gets when the
    /// queue is busy (another window submitting at the same moment): the screen shows its image
    /// at its next update at worst, so it is not put off at the first refusal (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md,
    /// amendments 5 and 6). Each follows a wait of the thread, asleep, ended by the window that
    /// gives the token back, or at `busy_wait_most_us` at the latest.
    #[reflect(range(0..=1000), unit = "count(sendings)", editor(title = "Sendings again of a late image", category = "rendering"))]
    #[setting(default = 8, machine = none,
              origin = "to_measure: by reasoning for now, each sending again follows a wait asleep, ended by the token given back by another window (one window woken per token) or by the longest wait for the queue; a few let the windows that wait take it in turn; not measured yet (the counts of the busy queue a build of the self-test prints, the benches of the editor, step 1)",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the threads of presentation take it when they start"))]
    pub(crate) late_busy_retries: u32,

    /// The longest one wait of a thread of presentation for the token of the queue lasts, in
    /// microseconds, when another window holds it: the thread waits parked, woken by the window
    /// that gives the token back, and sends again at this bound at the latest (a holder that wakes
    /// nobody), or at the deadline of its image if it comes first; past that deadline, each of the
    /// late sendings again of an update read late waits this bound at most (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, amendment
    /// 6).
    #[reflect(range(50..=100_000), unit = "us", editor(title = "Longest wait for the queue", category = "rendering"))]
    #[setting(default = 2000, machine = none,
              origin = "to_measure: by reasoning for now, the window that holds the token wakes the one that waits, and the bound only meets a wake that never comes, so it bounds only what such a lost wake costs, whatever the rate of the screen (the deadline of the image cuts it first when it comes first); not measured yet (the counts of the busy queue a build of the self-test prints, the benches of the editor, step 1)",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the device of the editor takes it when it opens"))]
    pub(crate) busy_wait_most_us: u64,

    /// The rectangles an image of a window sends to the GPU at most: past them, the pair whose
    /// union adds the fewest pixels is joined (`009-editeur`). Read when
    /// the presenter of a window is made.
    #[reflect(range(1..=64), unit = "count(rectangles)", editor(title = "Rectangles sent at most", category = "rendering"))]
    #[setting(default = 16, machine = none,
              origin = "reasoning: as a compositor's ring of damage bounds its rectangles (wlroots, WLR_DAMAGE_RING_MAX_RECTS, 20), 16 holds the parts of the layer an image of the interface changes (a panel, the two bands of the readout, the view, the handles), a copy each; to be set by bench/editeur-interface-locale",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "each window reads it when its presenter is made"))]
    pub(crate) changed_rects_most: u32,

    /// How long the end of the device waits for the GPU to finish, in milliseconds.
    #[reflect(range(100..=60_000), unit = "ms", editor(title = "Wait of the end of the device", category = "rendering"))]
    #[setting(default = 2000, machine = none,
              origin = "reasoning: longer than any work of an image of the editor, short enough not to hold a closing",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the device is opened once"))]
    pub(crate) close_wait_ms: u64,
}

/// The view in space (`editor.view.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.view_settings",
    version = 1,
    default,
    editor(title = "View", category = "rendering")
)]
#[settings(domain = "editor.view", group = none)]
pub(crate) struct ViewSettings {
    /// The bands of rows the view in space is cut into, dealt to the threads; 0, the rule: as
    /// many threads as the cores, `threads_most` at most, `bands_per_thread` bands each.
    #[reflect(range(0..=1024), unit = "count(bands)", editor(title = "Bands of the view", category = "rendering"))]
    #[setting(default = 0, machine = none,
              origin = "reasoning: the rule reads the cores of the machine; a number sets them",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the threads of the view start with it"))]
    pub(crate) bands: u32,

    /// The most threads the view is drawn on, the one that composes the image among them, when
    /// `bands` is 0: as many as the cores of the machine, up to this.
    #[reflect(range(1..=1024), unit = "count(threads)", editor(title = "Threads of the view at most", category = "rendering"))]
    #[setting(default = 8, machine = none,
              origin = "to_measure: past eight threads the bands of a view of a screen are too thin to pay their wake; not measured by a bench yet (the benches of the editor, step 1)",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the threads of the view start with it"))]
    pub(crate) threads_most: u32,

    /// The bands each thread is dealt in turn when `bands` is 0, so that the sky and the floor are
    /// shared alike.
    #[reflect(range(1..=64), unit = "count(bands)", editor(title = "Bands of a thread", category = "rendering"))]
    #[setting(default = 4, machine = none,
              origin = "reasoning: a few bands a thread deal the light rows of the sky and the heavy rows of the floor alike",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the threads of the view start with it"))]
    pub(crate) bands_per_thread: u32,
}

/// What a measured run holds its images to (`editor.measure.*`): `--spin`, `--sweep`, and the
/// self-test in its build.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.measure_settings",
    version = 1,
    default,
    editor(title = "Measures", category = "debug")
)]
#[settings(domain = "editor.measure", group = none)]
pub(crate) struct MeasureSettings {
    /// The share of the images a measured run asks that must be presented at least; fewer, and
    /// it fails. `--least-presented` writes it for the session.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Images presented at least", category = "debug"))]
    #[setting(default = 0.5, machine = none,
              origin = "reasoning: half of those asked, a run that drops more is broken",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) least_presented: f64,

    /// The most turns of the loop in a row woken by its time without an image in a measured run;
    /// more, and it fails: the loop turns empty. `--most-idle-wakes` writes it for the session.
    #[reflect(range(1..=1_000_000), unit = "count(wakes)", editor(title = "Idle wakes at most", category = "debug"))]
    #[setting(default = 1000, machine = none,
              origin = "reasoning: some seconds of a loop that wakes for nothing",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) most_idle_wakes: u32,
}

/// The key that makes a flight of the camera faster while it is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.boost_key", version = 1, default)]
pub(crate) enum BoostKey {
    /// Either key Shift.
    #[default]
    Shift,
    /// Either key Option (Alt): during a flight it makes it faster and starts no gesture of the
    /// camera (an orbit, a slide, a dolly); out of a flight it makes them as ever.
    Alt,
}

/// How the mouse and the keys drive the camera of the view (`editor.navigation.*`), the web
/// editor's values (`stores/bindings.ts`, `engine/navigationMath.ts`, `engine/navigation.ts`,
/// commit `7a9fe9d0`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.navigation_settings",
    version = 1,
    default,
    editor(title = "Navigation", category = "view")
)]
#[settings(domain = "editor.navigation", group = none)]
pub(crate) struct NavigationSettings {
    /// The speed of a flight and of a walk at the opening, in metres a second; the list « Speed »
    /// of the bar of the view changes it for the session.
    #[reflect(range(0.5..=200.0), unit = "m/s", editor(title = "Speed of the camera", category = "view"))]
    #[setting(default = 4.0, machine = none,
              origin = "trillion3d: FLY_SPEED of the web editor (stores/bindings.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) fly_speed: f64,

    /// The speeds the list « Speed » of the bar of the view offers, rising, in metres a second.
    #[reflect(range(0.5..=200.0), unit = "m/s", length(1..=32), editor(title = "Speeds offered", category = "view"))]
    #[setting(default = SettingList::of(&[0.5, 1.0, 2.0, 4.0, 8.0, 12.0, 16.0, 20.0, 50.0, 75.0, 100.0, 200.0]), machine = none,
              origin = "trillion3d: the twelve speeds of the web editor (src/features/viewport/snapping.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) speed_choices: SettingList<f64>,

    /// How many times faster a flight goes while the key of `boost_key` is held.
    #[reflect(range(1.0..=10.0), unit = "ratio", editor(title = "Boost", category = "view"))]
    #[setting(default = 3.0, machine = none,
              origin = "trillion3d: BOOST_FACTOR of the web editor (stores/bindings.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) boost_factor: f64,

    /// The key held that makes a flight faster: `shift` or `alt` (Option, which during a flight
    /// starts no gesture of the camera); never Control nor Command, which never take the flight.
    #[reflect(editor(title = "Key of the boost", category = "view"))]
    #[setting(default = BoostKey::Shift, machine = none,
              origin = "trillion3d: the web editor holds Shift (shared/domain/shortcut.ts, commit 7a9fe9d0); here Shift or Option, as the design of the editor offers (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/014-editeur-gestes-commandes-et-menus.md)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) boost_key: BoostKey,

    /// The turn around the target for a drag of the whole height of the view, in radians.
    #[reflect(range(0.1..=25.132_742), unit = "rad", editor(title = "Turn of an orbit", category = "view"))]
    #[setting(default = std::f64::consts::TAU, machine = none,
              origin = "trillion3d: ORBIT_TURN_PER_HEIGHT of the web editor (engine/navigationMath.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) orbit_turn_per_height: f64,

    /// The turn of the head for a point dragged, in radians.
    #[reflect(range(0.0001..=0.1), unit = "rad", editor(title = "Turn of a look", category = "view"))]
    #[setting(default = 0.005, machine = none,
              origin = "trillion3d: LOOK_SENSITIVITY of the web editor (engine/navigationMath.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) look_turn_per_point: f64,

    /// The seconds of flight a point dragged walks.
    #[reflect(range(0.001..=1.0), unit = "s", editor(title = "Walk of a point", category = "view"))]
    #[setting(default = 0.01, machine = none,
              origin = "trillion3d: WALK_SECONDS_PER_PIXEL of the web editor (engine/navigationMath.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) walk_seconds_per_point: f64,

    /// The points dragged for one step of the wheel closer or farther.
    #[reflect(range(1.0..=1000.0), unit = "count(points)", editor(title = "Points of a step closer", category = "view"))]
    #[setting(default = 60.0, machine = none,
              origin = "trillion3d: DRAG_PIXELS of the web editor (engine/navigationMath.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) dolly_points_per_step: f64,

    /// The longest step of a flight, in milliseconds: an image late does not throw the camera
    /// far away.
    #[reflect(range(1..=1000), unit = "ms", editor(title = "Longest step of a flight", category = "view"))]
    #[setting(default = 100, machine = none,
              origin = "trillion3d: the step bounded to 0.1 s of the web editor (engine/navigation.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) fly_step_most_ms: u32,
}

/// The camera of the view (`editor.camera.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.camera_settings",
    version = 1,
    default,
    editor(title = "Camera", category = "view")
)]
#[settings(domain = "editor.camera", group = none)]
pub(crate) struct CameraSettings {
    /// The farthest a command of the camera moves it at once, in metres; a distance past it is
    /// refused at its application.
    #[reflect(range(1.0..=1.0e9), unit = "m", editor(title = "Farthest move", category = "view"))]
    #[setting(default = 1.0e6, machine = none,
              origin = "reasoning: farther than any world of the editor is wide",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) travel_most_m: f64,
}

/// The theme of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.theme", version = 1, default)]
pub(crate) enum Theme {
    /// Dark: the chart (`controls.look.*`).
    #[default]
    Dark,
    /// Light: the chart with the light theme's colours (`controls.look_light.*`).
    Light,
    /// The appearance of the system, followed while the editor runs (the main window hears it
    /// change).
    System,
}

/// The density of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.density", version = 1, default)]
pub(crate) enum Density {
    /// Comfortable: the chart's measures.
    #[default]
    Comfortable,
    /// Compact: the chart with the compact density's measures (`controls.look_compact.*`).
    Compact,
}

/// Whether the motions of the interface are cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "editor.reduce_motion", version = 1, default)]
pub(crate) enum ReduceMotion {
    /// As the option « Reduce motion » of the accessibility of the system, read at the opening.
    #[default]
    System,
    /// Cut, whatever the system says.
    On,
    /// Kept, whatever the system says.
    Off,
}

/// The appearance of the window (`editor.look.*`): its theme, its density and its motions. Its
/// accent is that of the controls, `controls.look.accent`, one name.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.look_settings",
    version = 1,
    default,
    editor(title = "Appearance", category = "appearance")
)]
#[settings(domain = "editor.look", group = none)]
pub(crate) struct LookSettings {
    /// The theme: `dark`, `light`, or `system`, the appearance of the system.
    #[reflect(editor(title = "Theme", category = "appearance"))]
    #[setting(default = Theme::Dark, machine = none,
              origin = "trillion3d: the dark theme of the web editor, its default (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) theme: Theme,

    /// The density: `comfortable` or `compact`.
    #[reflect(editor(title = "Density", category = "appearance"))]
    #[setting(default = Density::Comfortable, machine = none,
              origin = "trillion3d: the comfortable density of the web editor, its default (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) density: Density,

    /// Whether the motions of the interface are cut: `system`, as the accessibility of the
    /// system says, or `on` or `off`, set by hand, which wins. The editor has no motion to cut
    /// yet: its line is greyed, and says so.
    #[reflect(editor(title = "Reduce motion", category = "appearance"))]
    #[setting(default = ReduceMotion::System, machine = none,
              origin = "reasoning: the option of the accessibility of the system, as its applications follow it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) reduce_motion: ReduceMotion,
}

/// What the band at the top of the window is painted with in full screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "system_ui.band_fill", version = 1, default)]
pub(crate) enum BandFillChoice {
    /// Black, as the band the system leaves on a screen with a housing of a camera.
    #[default]
    Black,
    /// The ground of the header.
    Header,
}

/// The head of the window in the full screen of the system (`system_ui.full_screen.*`,
/// docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md 16.7 and 16.17), served by the editor until the service of the system of the
/// engine serves it, which then declares this set, one name; the command line is one of their
/// sources (`--hold-head`, `--reserve-menu-band`, `--hover-signs`, `--band-fill`,
/// `--exit-answer-wait`, `--exit-resend-span`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "system_ui.full_screen_settings",
    version = 1,
    default,
    editor(title = "Full screen", category = "general")
)]
#[settings(domain = "system_ui.full_screen", group = none)]
pub(crate) struct FullScreenSettings {
    /// The head held whole in full screen: the band of the menu bar kept free at the top, the
    /// header under it with the three buttons of the window on its line.
    #[reflect(editor(title = "Hold the head", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the ask of the maintainer (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md amendment 16 point 7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) hold_head: bool,

    /// The band of the menu bar kept free where the system leaves none.
    #[reflect(editor(title = "Keep the band of the menu bar", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the ask of the maintainer (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md amendment 16 point 7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) reserve_menu_band: bool,

    /// Close and zoom show their signs while the pointer is over the three buttons.
    #[reflect(editor(title = "Signs of the buttons", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the ask of the maintainer (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md amendment 16 point 7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) hover_signs: bool,

    /// What the band is painted with: `black` or `header`.
    #[reflect(editor(title = "Fill of the band", category = "general"))]
    #[setting(default = BandFillChoice::Black, machine = none,
              origin = "reasoning: the ask of the maintainer (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md amendment 16 point 7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) band_fill: BandFillChoice,

    /// How long an exit asked holds « exit under way » while the window keeps the full screen,
    /// in milliseconds; past it, the exit is sent again.
    #[reflect(range(100..=5000), unit = "ms", editor(title = "Wait of an exit", category = "general"))]
    #[setting(default = 500, machine = none,
              origin = "to_measure: a wide margin over the time the style of the window takes to lose the full screen, for a slower machine (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md amendment 16 point 17 (d)); the benches of the editor, step 1",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) exit_answer_wait_ms: u64,

    /// How long after its first send an exit the system did not take is sent again, in
    /// milliseconds; 0, never.
    #[reflect(range(0..=10_000), unit = "ms", editor(title = "Span of the resends of an exit", category = "general"))]
    #[setting(default = 2000, machine = none,
              origin = "reasoning: four resends at the default wait (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md amendment 16 point 17 (n))",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) exit_resend_span_ms: u64,
}

/// How the editor follows its three buttons of the system and the full screen of its window while
/// they settle (`editor.system_buttons.*`): the editor's own rules, beside the settings of the
/// full screen the service of the system's interface declares (`system_ui.full_screen.*`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.system_buttons_settings",
    version = 1,
    default,
    editor(title = "Buttons of the system", category = "general")
)]
#[settings(domain = "editor.system_buttons", group = none)]
pub(crate) struct SystemButtonsSettings {
    /// The calls the pointer may make, crossing the top of the header while the detached bar of
    /// the full screen is not hidden yet, before the full screen is left or a new row is asked:
    /// one going up, one coming down (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md 16.6).
    #[reflect(range(0..=16), unit = "count(calls)", editor(title = "Calls of the pointer at the top", category = "general"))]
    #[setting(default = 2, machine = none,
              origin = "reasoning: the rule of docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md amendment 16 point 6, one call going up, one coming down",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) pointer_recalls: u8,

    /// The looks at the system after a change of the full screen of the window, at most, while
    /// its style does not say the same yet or the head is not held: they span its animation.
    #[reflect(range(1..=255), unit = "count(times)", editor(title = "Looks while the full screen settles", category = "general"))]
    #[setting(default = 15, machine = none,
              origin = "to_measure: the looks span the animation of the full screen, half a second to a second, seen in the runs of the window, not measured by a bench",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) settle_looks: u8,

    /// How often the system is looked at again while the full screen settles, in milliseconds.
    #[reflect(range(10..=1000), unit = "ms", editor(title = "Period of the looks while the full screen settles", category = "general"))]
    #[setting(default = 100, machine = none,
              origin = "to_measure: a tenth of a second, under the step of the animation of the full screen, not measured by a bench",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) settle_every_ms: u64,
}

/// The chart of the editor itself (`editor.chart.*`): the colours, the sizes and the shares of its
/// frame, its panels, its windows and its view, beside those of the controls (`controls.look.*`).
/// Each default is the editor's style, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md,
/// and the choices of the maintainer the code cited); followed live (`crate::theme::replace`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.chart_values",
    version = 1,
    default,
    editor(title = "Chart of the editor", category = "appearance")
)]
#[settings(domain = "editor.chart", group = none)]
pub(crate) struct ChartValues {
    /// Ground of the view.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Ground of the view", category = "view"))]
    #[setting(default = 0x33_36_3b, machine = none, origin = "trillion3d: --color-viewport of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) viewport: u32,
    /// Lines of the floor.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Lines of the floor", category = "view"))]
    #[setting(default = 0x45_48_4e, machine = none, origin = "trillion3d: the line of the floor of the web editor's view, #45484e (taken by the first editor, commit 71f922f65), not --color-viewport-line",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) viewport_line: u32,
    /// Major lines of the floor.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Major lines of the floor", category = "view"))]
    #[setting(default = 0x5c_60_68, machine = none, origin = "trillion3d: every tenth line of the floor of the web editor's view, #5c6068 (taken by the first editor, commit 71f922f65)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) viewport_line_major: u32,
    /// Accent written as text.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Accent written as text", category = "appearance"))]
    #[setting(default = 0x61_93_f3, machine = none, origin = "trillion3d: --color-accent-ink of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.2)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) accent_ink: u32,
    /// Success.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Success", category = "appearance"))]
    #[setting(default = 0x57_a7_73, machine = none, origin = "trillion3d: --color-success of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) success: u32,
    /// Handle of the axis x.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Handle of the axis x", category = "view"))]
    #[setting(default = 0xff_00_00, machine = none, origin = "trillion3d: the handles of the web editor (its gizmo), kept to the value",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) handle_x: u32,
    /// Handle of the axis y.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Handle of the axis y", category = "view"))]
    #[setting(default = 0x00_ff_00, machine = none, origin = "trillion3d: the handles of the web editor (its gizmo), kept to the value",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) handle_y: u32,
    /// Handle of the axis z.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Handle of the axis z", category = "view"))]
    #[setting(default = 0x00_00_ff, machine = none, origin = "trillion3d: the handles of the web editor (its gizmo), kept to the value",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) handle_z: u32,
    /// Handle under the pointer.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Handle under the pointer", category = "view"))]
    #[setting(default = 0xff_ff_00, machine = none, origin = "trillion3d: the handles of the web editor (its gizmo), kept to the value",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) handle_lit: u32,
    /// Sky at its top.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Sky at its top", category = "view"))]
    #[setting(default = 0x3d_55_75, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) sky_top: u32,
    /// Sky at its horizon.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Sky at its horizon", category = "view"))]
    #[setting(default = 0x8c_9c_b0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) sky_horizon: u32,
    /// Band of the menu bar in full screen.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Band of the menu bar in full screen", category = "general"))]
    #[setting(default = 0x00_00_00, machine = none, origin = "reasoning: the band of the menus of the system in full screen, black as macOS paints it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) menu_band: u32,
    /// Tint of a scene.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of a scene", category = "appearance"))]
    #[setting(default = 0xca_9f_47, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_scene: u32,
    /// Tint of data.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of data", category = "appearance"))]
    #[setting(default = 0xa2_bc_d5, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_data: u32,
    /// Tint of audio.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of audio", category = "appearance"))]
    #[setting(default = 0x37_be_37, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_audio: u32,
    /// Tint of effects.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of effects", category = "appearance"))]
    #[setting(default = 0xff_be_d5, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_effects: u32,
    /// Tint of controls.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of controls", category = "appearance"))]
    #[setting(default = 0x65_a7_fd, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_controls: u32,
    /// Tint of an animation.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of an animation", category = "appearance"))]
    #[setting(default = 0x91_f6_a1, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_animation: u32,
    /// Tint of a camera.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of a camera", category = "appearance"))]
    #[setting(default = 0xde_92_8a, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_camera: u32,
    /// Tint of a trigger.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of a trigger", category = "appearance"))]
    #[setting(default = 0x36_b9_98, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_trigger: u32,
    /// Tint of an interface.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of an interface", category = "appearance"))]
    #[setting(default = 0x6f_ec_fa, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_interface: u32,
    /// Tint of a sequence.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of a sequence", category = "appearance"))]
    #[setting(default = 0xd4_b4_fd, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_sequence: u32,
    /// Tint of foliage.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of foliage", category = "appearance"))]
    #[setting(default = 0x42_db_b1, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_foliage: u32,
    /// Tint of a sky.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of a sky", category = "appearance"))]
    #[setting(default = 0x36_b9_98, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_sky: u32,
    /// Tint of an image.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of an image", category = "appearance"))]
    #[setting(default = 0xde_8c_bb, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_image: u32,
    /// Tint of a material.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of a material", category = "appearance"))]
    #[setting(default = 0xcb_8f_de, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_material: u32,
    /// Tint of distant scenery.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of distant scenery", category = "appearance"))]
    #[setting(default = 0xff_b7_76, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_distant: u32,
    /// Tint of code.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint of code", category = "appearance"))]
    #[setting(default = 0x88_b3_34, machine = none, origin = "trillion3d: the tint of its domain in the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_code: u32,
    /// Lines of a size of the floor per line of the next.
    #[reflect(range(2..=100), unit = "count(lines)", editor(title = "Lines of a size of the floor per line of the next", category = "view"))]
    #[setting(default = 10, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_major: u32,
    /// Sizes of cells of the floor, each ten times the one before (`floor_major`): eight span a
    /// hundred million times the finest step, past any view.
    #[reflect(range(1..=8), unit = "count(sizes)", editor(title = "Sizes of cells of the floor", category = "view"))]
    #[setting(default = 5, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_sizes: u32,
    /// Thickness of a line of the floor.
    #[reflect(range(0.25..=16.0), unit = "count(points)", editor(title = "Thickness of a line of the floor", category = "view"))]
    #[setting(default = 1.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_line_points: f64,
    /// Thickness of an axis of the floor.
    #[reflect(range(0.25..=16.0), unit = "count(points)", editor(title = "Thickness of an axis of the floor", category = "view"))]
    #[setting(default = 1.5, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_axis_points: f64,
    /// Space of the lines of the floor shown whole.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space of the lines of the floor shown whole", category = "view"))]
    #[setting(default = 16.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_fade_whole: f64,
    /// Space of the lines of the floor gone.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space of the lines of the floor gone", category = "view"))]
    #[setting(default = 8.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_fade_gone: f64,
    /// Faintest line of the floor laid: this opacity is taken off every line of the floor, which
    /// fades to nothing below it without a step, what is left stretched back to the whole share of
    /// the line. A line whose whole share is no more than it is never laid: a setting slid across
    /// that share (its own, or the share of ink of the floor, or a line thinned under a pixel)
    /// makes the line come or go at once, whole.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Faintest line of the floor laid", category = "view"))]
    #[setting(default = 0.03, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10); taken off without a step (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/016-editeur-boucle-d-image-et-presentation.md, « La grille du sol sans bruit », row 2)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_faintest: f64,
    /// Softness of the lines of the floor: the width of the box a line is spread by on the screen,
    /// over the pixel it is drawn on (0, a box of a pixel alone; 1, a triangle two pixels wide).
    #[reflect(range(0.0..=3.0), unit = "px", editor(title = "Softness of the lines of the floor", category = "view"))]
    #[setting(default = 1.0, machine = none, origin = "reasoning: a triangle filter steadies a line that moves (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/016-editeur-boucle-d-image-et-presentation.md, « La grille du sol sans bruit », row 1); the default the noise of the floor measured by its test (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/016-editeur-boucle-d-image-et-presentation.md, « La grille du sol sans bruit », row 5)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_line_softness: f64,
    /// Average tint of the faded lines of the floor: the ink a size of lines lays on average,
    /// laid evenly over the floor as its lines fade, so that the floor keeps its light as the
    /// camera comes closer or goes away; off, the floor fades into the sky far away.
    #[reflect(editor(
        title = "Average tint of the faded lines of the floor",
        category = "view"
    ))]
    #[setting(default = false, machine = none, origin = "reasoning: a fade that keeps the energy of the lines (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/016-editeur-boucle-d-image-et-presentation.md, « La grille du sol sans bruit », row 3), off by default: measured, it darkens the far floor up to eight times the ink of its lines and ends in an edge at the horizon (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/016-editeur-boucle-d-image-et-presentation.md, « La grille du sol sans bruit », row 3)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_average_tint: bool,
    /// Distance of the floor shown whole, in heights.
    #[reflect(range(0.0..=1000.0), unit = "ratio", editor(title = "Distance of the floor shown whole, in heights", category = "view"))]
    #[setting(default = 20.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_far_whole: f64,
    /// Distance of the floor gone, in heights.
    #[reflect(range(0.0..=1000.0), unit = "ratio", editor(title = "Distance of the floor gone, in heights", category = "view"))]
    #[setting(default = 50.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_far_gone: f64,
    /// Least distance of the floor shown whole.
    #[reflect(range(0.01..=1.0e6), unit = "m", editor(title = "Least distance of the floor shown whole", category = "view"))]
    #[setting(default = 5.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_far_least: f64,
    /// Share of the ink of the floor.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Share of the ink of the floor", category = "view"))]
    #[setting(default = 0.7, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_ink_share: f64,
    /// Longest wait for a band of the view.
    #[reflect(range(1..=1000), unit = "ms", editor(title = "Longest wait for a band of the view", category = "rendering"))]
    #[setting(default = 2, machine = none, origin = "to_measure: a choice of the editor not measured by a bench yet (the benches of the editor, step 1)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) view_band_wait_ms: u64,
    /// Size of the handles.
    #[reflect(range(0.1..=4.0), unit = "ratio", editor(title = "Size of the handles", category = "view"))]
    #[setting(default = 0.75, machine = none, origin = "trillion3d: the handles of the web editor (its gizmo), kept to the value",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) handle_size: f64,
    /// Height of the status bar.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Height of the status bar", category = "appearance"))]
    #[setting(default = 22.5, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) status_bar: f64,
    /// Sides of the status bar.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Sides of the status bar", category = "appearance"))]
    #[setting(default = 14.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) status_sides: f64,
    /// Space under the status bar.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space under the status bar", category = "appearance"))]
    #[setting(default = 6.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) status_under: f64,
    /// Space between the parts of the status bar.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space between the parts of the status bar", category = "appearance"))]
    #[setting(default = 12.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) status_between: f64,
    /// Space after a glyph of the status bar.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space after a glyph of the status bar", category = "appearance"))]
    #[setting(default = 6.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) status_glyph_gap: f64,
    /// Space between the parts of the header.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space between the parts of the header", category = "appearance"))]
    #[setting(default = 12.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) header_between: f64,
    /// Space after a glyph of the header.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space after a glyph of the header", category = "appearance"))]
    #[setting(default = 4.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) header_glyph_gap: f64,
    /// Share of the budget of an image that warns.
    #[reflect(range(0.0..=10.0), unit = "ratio", editor(title = "Share of the budget of an image that warns", category = "general"))]
    #[setting(default = 0.8, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) readout_near_budget: f64,
    /// Share of the budget of an image that refuses.
    #[reflect(range(0.0..=10.0), unit = "ratio", editor(title = "Share of the budget of an image that refuses", category = "general"))]
    #[setting(default = 1.0, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) readout_over_budget: f64,
    /// Periods after which an image is late.
    #[reflect(range(1.0..=10.0), unit = "ratio", editor(title = "Periods after which an image is late", category = "general"))]
    #[setting(default = 1.5, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) readout_late_periods: f64,
    /// Space inside a panel.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space inside a panel", category = "appearance"))]
    #[setting(default = 8.0, machine = none, origin = "trillion3d: PANEL_INSET, p-2 (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) inset: f64,
    /// Space above the first line of the properties.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space above the first line of the properties", category = "appearance"))]
    #[setting(default = 4.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) lines_top: f64,
    /// Light of everywhere on a box.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Light of everywhere on a box", category = "view"))]
    #[setting(default = 0.38, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) ambient: f32,
    /// Light of the sun on a box.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Light of the sun on a box", category = "view"))]
    #[setting(default = 0.62, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) diffuse: f32,
    /// Width of a rail.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Width of a rail", category = "appearance"))]
    #[setting(default = 48.0, machine = none, origin = "trillion3d: --sc-rail of the comfortable density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) rail: f64,
    /// Inset of the buttons of the full screen.
    #[reflect(range(-64.0..=64.0), unit = "count(points)", editor(title = "Inset of the buttons of the full screen", category = "general"))]
    #[setting(default = -4.0, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) system_buttons_inset: f64,
    /// Room at the bottom of a rail.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Room at the bottom of a rail", category = "appearance"))]
    #[setting(default = 6.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) rail_bottom: f64,
    /// Space between two buttons of a rail.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space between two buttons of a rail", category = "appearance"))]
    #[setting(default = 8.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) rail_between: f64,
    /// Room at each side of the rule of a rail.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Room at each side of the rule of a rail", category = "appearance"))]
    #[setting(default = 4.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) rail_rule_room: f64,
    /// Share of a button the rule of a rail spans.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Share of a button the rule of a rail spans", category = "appearance"))]
    #[setting(default = 0.8, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) rail_rule_share: f64,
    /// Width of the left column.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Width of the left column", category = "appearance"))]
    #[setting(default = 320.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) left_column: f64,
    /// Width of the right column.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Width of the right column", category = "appearance"))]
    #[setting(default = 460.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) right_column: f64,
    /// Height of the low zone.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Height of the low zone", category = "appearance"))]
    #[setting(default = 240.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) low_zone: f64,
    /// Room under the panels.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Room under the panels", category = "appearance"))]
    #[setting(default = 6.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) columns_padding: f64,
    /// Least width of a column.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Least width of a column", category = "appearance"))]
    #[setting(default = 140.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) column_least: f64,
    /// Most width of a column, and most height of the low band, that a handle between two zones
    /// sets (`editor.layout.size.set`): past it, no screen shows the zones beside it. Read never
    /// under `editor.chart.column_least`.
    #[reflect(range(0.0..=65536.0), unit = "count(points)", editor(title = "Most width of a column or height of the low band", category = "appearance"))]
    #[setting(default = 8192.0, machine = none, origin = "reasoning: twice the widest screen in points read today (4096); a column wider leaves no room for the document on any",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) column_most: f64,
    /// Share of the right column its top takes.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Share of the right column its top takes", category = "appearance"))]
    #[setting(default = 0.5, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) right_split: f64,
    /// Share of the left column its top takes.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Share of the left column its top takes", category = "appearance"))]
    #[setting(default = 0.5, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) left_split: f64,
    /// Drag before the icon of a rail follows.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Drag before the icon of a rail follows", category = "general"))]
    #[setting(default = 4.0, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) rail_drag_start: f64,
    /// Share of the low band its start takes.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Share of the low band its start takes", category = "appearance"))]
    #[setting(default = 0.5, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) low_split: f64,
    /// Share of an end of the low band its first half takes.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Share of an end of the low band its first half takes", category = "appearance"))]
    #[setting(default = 0.5, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) low_half_split: f64,
    /// Band of the tabs of documents.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Band of the tabs of documents", category = "appearance"))]
    #[setting(default = 40.0, machine = none, origin = "trillion3d: --sc-tab of the comfortable density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tab: f64,
    /// Column of the folders of the files.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Column of the folders of the files", category = "appearance"))]
    #[setting(default = 200.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) folder_column: f64,
    /// Column of the modified of a file.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Column of the modified of a file", category = "appearance"))]
    #[setting(default = 100.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) file_column_modified: f64,
    /// Column of the size of a file.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Column of the size of a file", category = "appearance"))]
    #[setting(default = 60.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) file_column_size: f64,
    /// Column of the type of a file.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Column of the type of a file", category = "appearance"))]
    #[setting(default = 300.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) file_column_type: f64,
    /// Sides of the bar of a collection.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Sides of the bar of a collection", category = "appearance"))]
    #[setting(default = 8.0, machine = none, origin = "trillion3d: the side margins of a bar, 8 px (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) bar_inline_sides: f64,
    /// Room above and under the bar of a collection.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Room above and under the bar of a collection", category = "appearance"))]
    #[setting(default = 6.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) bar_inline_round: f64,
    /// Step of a position dragged, per point.
    #[reflect(range(0.0001..=100.0), unit = "m", editor(title = "Step of a position dragged, per point", category = "view"))]
    #[setting(default = 0.01, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) position_step: f64,
    /// Step of an angle at the opening.
    #[reflect(range(0.1..=180.0), unit = "deg", editor(title = "Step of an angle at the opening", category = "view"))]
    #[setting(default = 15.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) angle_step: f64,
    /// Step of a scale at the opening.
    #[reflect(range(0.001..=10.0), unit = "ratio", editor(title = "Step of a scale at the opening", category = "view"))]
    #[setting(default = 0.1, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) scale_step: f64,
    /// Step of the grid at the opening.
    #[reflect(range(0.001..=1000.0), unit = "m", editor(title = "Step of the grid at the opening", category = "view"))]
    #[setting(default = 0.5, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) grid_step: f64,
    /// Field of view at the opening.
    #[reflect(range(5.0..=170.0), unit = "deg", editor(title = "Field of view at the opening", category = "view"))]
    #[setting(default = 50.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) field_of_view_degrees: f64,
    /// Near plane of the view.
    #[reflect(range(0.001..=100.0), unit = "m", editor(title = "Near plane of the view", category = "view"))]
    #[setting(default = 0.1, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) view_near: f64,
    /// Target of the camera at the opening, x.
    #[reflect(range(-1.0e6..=1.0e6), unit = "m", editor(title = "Target of the camera at the opening, x", category = "view"))]
    #[setting(default = 0.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_target_x: f64,
    /// Target of the camera at the opening, y.
    #[reflect(range(-1.0e6..=1.0e6), unit = "m", editor(title = "Target of the camera at the opening, y", category = "view"))]
    #[setting(default = 0.5, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_target_y: f64,
    /// Target of the camera at the opening, z.
    #[reflect(range(-1.0e6..=1.0e6), unit = "m", editor(title = "Target of the camera at the opening, z", category = "view"))]
    #[setting(default = 0.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_target_z: f64,
    /// Turn of the camera at the opening.
    #[reflect(range(-6.3..=6.3), unit = "rad", editor(title = "Turn of the camera at the opening", category = "view"))]
    #[setting(default = 0.65, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_start_yaw: f64,
    /// Height of the camera at the opening.
    #[reflect(range(-1.57..=1.57), unit = "rad", editor(title = "Height of the camera at the opening", category = "view"))]
    #[setting(default = 0.38, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_start_pitch: f64,
    /// Distance of the camera at the opening.
    #[reflect(range(0.01..=1.0e6), unit = "m", editor(title = "Distance of the camera at the opening", category = "view"))]
    #[setting(default = 12.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_start_distance: f64,
    /// Highest the camera goes.
    #[reflect(range(0.1..=1.57), unit = "rad", editor(title = "Highest the camera goes", category = "view"))]
    #[setting(default = 1.45, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_pitch_most: f64,
    /// Nearest the camera goes.
    #[reflect(range(0.001..=1.0e6), unit = "m", editor(title = "Nearest the camera goes", category = "view"))]
    #[setting(default = 0.5, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_distance_least: f64,
    /// Farthest the camera goes.
    #[reflect(range(0.001..=1.0e6), unit = "m", editor(title = "Farthest the camera goes", category = "view"))]
    #[setting(default = 150.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_distance_most: f64,
    /// Factor of a step closer.
    #[reflect(range(1.001..=10.0), unit = "ratio", editor(title = "Factor of a step closer", category = "view"))]
    #[setting(default = 1.12, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) camera_zoom_factor: f64,
    /// Half side an entity with no shape is framed in.
    #[reflect(range(0.001..=1000.0), unit = "m", editor(title = "Half side an entity with no shape is framed in", category = "view"))]
    #[setting(default = 0.25, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) frame_shapeless_half: f64,
    /// Height of the lines of the floor.
    #[reflect(range(0.0..=10.0), unit = "m", editor(title = "Height of the lines of the floor", category = "view"))]
    #[setting(default = 0.01, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) floor_lift: f64,
    /// Where the fixed light comes from, x.
    #[reflect(range(-1.0..=1.0), unit = "ratio", editor(title = "Where the fixed light comes from, x", category = "view"))]
    #[setting(default = 0.35, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) light_towards_x: f64,
    /// Where the fixed light comes from, y.
    #[reflect(range(-1.0..=1.0), unit = "ratio", editor(title = "Where the fixed light comes from, y", category = "view"))]
    #[setting(default = 1.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) light_towards_y: f64,
    /// Where the fixed light comes from, z.
    #[reflect(range(-1.0..=1.0), unit = "ratio", editor(title = "Where the fixed light comes from, z", category = "view"))]
    #[setting(default = 0.55, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) light_towards_z: f64,
    /// Entities drawn as boxes at most.
    #[reflect(range(1..=100_000_000), unit = "count(objects)", editor(title = "Entities drawn as boxes at most", category = "view"))]
    #[setting(default = 40_000, machine = none, origin = "to_measure: a choice of the editor not measured by a bench yet (the benches of the editor, step 1)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) view_boxes_at_most: u64,
    /// Side of the dot of an entity.
    #[reflect(range(0.25..=64.0), unit = "count(points)", editor(title = "Side of the dot of an entity", category = "view"))]
    #[setting(default = 1.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) view_dot_points: f64,
    /// Outline of the entity chosen.
    #[reflect(range(0.25..=64.0), unit = "count(points)", editor(title = "Outline of the entity chosen", category = "view"))]
    #[setting(default = 2.0, machine = none, origin = "reasoning: the provisional view of the editor drawn on the processor, as the web editor shows its view; replaced by the renderer of the engine (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) view_chosen_points: f64,
    /// Reach of the mouse on a handle.
    #[reflect(range(0.0..=64.0), unit = "count(points)", editor(title = "Reach of the mouse on a handle", category = "view"))]
    #[setting(default = 5.0, machine = none, origin = "trillion3d: the handles of the web editor (its gizmo), kept to the value",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) handle_grab_points: f64,
    /// Least width of the window.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least width of the window", category = "general"))]
    #[setting(default = 1280.0, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) window_least_width: f64,
    /// Least height of the window.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least height of the window", category = "general"))]
    #[setting(default = 720.0, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) window_least_height: f64,
    /// Width of the window of settings.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Width of the window of settings", category = "general"))]
    #[setting(default = 760.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) settings_window_width: f64,
    /// Height of the window of settings.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Height of the window of settings", category = "general"))]
    #[setting(default = 540.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) settings_window_height: f64,
    /// Least width of the window of settings.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least width of the window of settings", category = "general"))]
    #[setting(default = 560.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) settings_window_least_width: f64,
    /// Least height of the window of settings.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least height of the window of settings", category = "general"))]
    #[setting(default = 420.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) settings_window_least_height: f64,
    /// Least width of a panel in a window.
    #[reflect(range(50.0..=16384.0), unit = "count(points)", editor(title = "Least width of a panel in a window", category = "general"))]
    #[setting(default = 240.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) panel_window_least_width: f64,
    /// Least height of a panel in a window.
    #[reflect(range(50.0..=16384.0), unit = "count(points)", editor(title = "Least height of a panel in a window", category = "general"))]
    #[setting(default = 160.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) panel_window_least_height: f64,
    /// Least of a window of a panel shown on a screen.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Least of a window of a panel shown on a screen", category = "general"))]
    #[setting(default = 40.0, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) panel_window_shown: f64,
    /// Offset across of a window of a panel.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Offset across of a window of a panel", category = "general"))]
    #[setting(default = 80.0, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) panel_window_offset_across: f64,
    /// Offset down of a window of a panel.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Offset down of a window of a panel", category = "general"))]
    #[setting(default = 80.0, machine = none, origin = "reasoning: the choice of the editor and of its maintainer, cited where the code was written",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) panel_window_offset_down: f64,
    /// Width of a window of a panel.
    #[reflect(range(50.0..=16384.0), unit = "count(points)", editor(title = "Width of a window of a panel", category = "general"))]
    #[setting(default = 360.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) panel_window_width: f64,
    /// Height of a window of a panel.
    #[reflect(range(50.0..=16384.0), unit = "count(points)", editor(title = "Height of a window of a panel", category = "general"))]
    #[setting(default = 520.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) panel_window_height: f64,
    /// Column of the version of a licence.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Column of the version of a licence", category = "appearance"))]
    #[setting(default = 90.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) licence_column_version: f64,
    /// Column of a licence.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Column of a licence", category = "appearance"))]
    #[setting(default = 200.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) licence_column_licence: f64,
    /// Tile of a template.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Tile of a template", category = "appearance"))]
    #[setting(default = 96.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) template_tile: f64,
    /// Space above the button of a project.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space above the button of a project", category = "appearance"))]
    #[setting(default = 16.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) new_document_above: f64,
    /// Margin under the button of a project.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Margin under the button of a project", category = "appearance"))]
    #[setting(default = 20.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) new_document_under: f64,
    /// Space under the title of a page.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space under the title of a page", category = "appearance"))]
    #[setting(default = 16.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) new_document_title: f64,
    /// Space between a caption and its field.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space between a caption and its field", category = "appearance"))]
    #[setting(default = 6.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) new_document_caption: f64,
    /// Space between two fields.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Space between two fields", category = "appearance"))]
    #[setting(default = 12.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) new_document_fields: f64,
    /// Share of the column of the kinds of the library.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Share of the column of the kinds of the library", category = "appearance"))]
    #[setting(default = 0.22, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) library_kinds_share: f64,
    /// Least of the column of the kinds of the library.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Least of the column of the kinds of the library", category = "appearance"))]
    #[setting(default = 144.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) library_kinds_least: f64,
    /// Most of the column of the kinds of the library.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Most of the column of the kinds of the library", category = "appearance"))]
    #[setting(default = 224.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) library_kinds_most: f64,
    /// Tile of the library.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Tile of the library", category = "appearance"))]
    #[setting(default = 80.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) library_tile: f64,
    /// Column of what is chosen in the library.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Column of what is chosen in the library", category = "appearance"))]
    #[setting(default = 240.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) library_chosen: f64,
    /// Least width of the document.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Least width of the document", category = "appearance"))]
    #[setting(default = 320.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) document_least: f64,
    /// Least share of a half of a column.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Least share of a half of a column", category = "appearance"))]
    #[setting(default = 0.1, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) split_least: f64,
    /// Most share of a half of a column.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Most share of a half of a column", category = "appearance"))]
    #[setting(default = 0.9, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) split_most: f64,
    /// Width of the window of the modules.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Width of the window of the modules", category = "general"))]
    #[setting(default = 640.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) modules_window_width: f64,
    /// Height of the window of the modules.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Height of the window of the modules", category = "general"))]
    #[setting(default = 560.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) modules_window_height: f64,
    /// Least width of the window of the modules.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least width of the window of the modules", category = "general"))]
    #[setting(default = 420.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) modules_window_least_width: f64,
    /// Least height of the window of the modules.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least height of the window of the modules", category = "general"))]
    #[setting(default = 320.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) modules_window_least_height: f64,
    /// Width of the window of a new document.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Width of the window of a new document", category = "general"))]
    #[setting(default = 860.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) new_document_window_width: f64,
    /// Height of the window of a new document.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Height of the window of a new document", category = "general"))]
    #[setting(default = 680.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) new_document_window_height: f64,
    /// Least width of the window of a new document.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least width of the window of a new document", category = "general"))]
    #[setting(default = 720.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) new_document_window_least_width: f64,
    /// Least height of the window of a new document.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least height of the window of a new document", category = "general"))]
    #[setting(default = 520.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) new_document_window_least_height: f64,
    /// Width of the window of the licences.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Width of the window of the licences", category = "general"))]
    #[setting(default = 720.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) licences_window_width: f64,
    /// Height of the window of the licences.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Height of the window of the licences", category = "general"))]
    #[setting(default = 600.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) licences_window_height: f64,
    /// Least width of the window of the licences.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least width of the window of the licences", category = "general"))]
    #[setting(default = 480.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) licences_window_least_width: f64,
    /// Least height of the window of the licences.
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least height of the window of the licences", category = "general"))]
    #[setting(default = 360.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) licences_window_least_height: f64,
    /// Width of the window « About ».
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Width of the window « About »", category = "general"))]
    #[setting(default = 420.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) about_window_width: f64,
    /// Height of the window « About ».
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Height of the window « About »", category = "general"))]
    #[setting(default = 360.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) about_window_height: f64,
    /// Least width of the window « About ».
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least width of the window « About »", category = "general"))]
    #[setting(default = 360.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) about_window_least_width: f64,
    /// Least height of the window « About ».
    #[reflect(range(100.0..=16384.0), unit = "count(points)", editor(title = "Least height of the window « About »", category = "general"))]
    #[setting(default = 320.0, machine = none, origin = "reasoning: the first editor's value, set on the screen of the web editor by eye; its style writes no figure for it",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) about_window_least_height: f64,
    /// Fields of view offered.
    #[reflect(range(5.0..=170.0), unit = "deg", length(1..=32), editor(title = "Fields of view offered", category = "view"))]
    #[setting(default = SettingList::of(&[30.0, 50.0, 70.0, 90.0]), machine = none, origin = "trillion3d: the lists of the bar of the view of the web editor",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) fields_of_view: SettingList<f64>,
    /// Steps of the grid offered.
    #[reflect(range(0.001..=1000.0), unit = "m", length(1..=32), editor(title = "Steps of the grid offered", category = "view"))]
    #[setting(default = SettingList::of(&[0.1, 0.25, 0.5, 1.0, 2.0, 5.0]), machine = none, origin = "trillion3d: the lists of the bar of the view of the web editor",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) grid_steps: SettingList<f64>,
    /// Steps of an angle offered.
    #[reflect(range(0.1..=180.0), unit = "deg", length(1..=32), editor(title = "Steps of an angle offered", category = "view"))]
    #[setting(default = SettingList::of(&[5.0, 10.0, 15.0, 30.0, 45.0, 90.0]), machine = none, origin = "trillion3d: the lists of the bar of the view of the web editor",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) angle_steps: SettingList<f64>,
    /// Steps of a scale offered.
    #[reflect(range(0.001..=10.0), unit = "ratio", length(1..=32), editor(title = "Steps of a scale offered", category = "view"))]
    #[setting(default = SettingList::of(&[0.05, 0.1, 0.25, 0.5, 1.0]), machine = none, origin = "trillion3d: the lists of the bar of the view of the web editor",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) scale_steps: SettingList<f64>,
}

/// The measures of the chart of the editor at the compact density (`editor.chart_compact.*`),
/// beside those of the controls (`controls.look_compact.*`): the gabarits of the frame of the
/// style at that density.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.chart_compact_values",
    version = 1,
    default,
    editor(title = "Chart of the editor, compact", category = "appearance")
)]
#[settings(domain = "editor.chart_compact", group = none)]
pub(crate) struct ChartCompactValues {
    /// Width of a rail, at the compact density.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Width of a rail", category = "appearance"))]
    #[setting(default = 42.0, machine = none, origin = "trillion3d: --sc-rail of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) rail: f64,
    /// Band of the tabs of documents, at the compact density.
    #[reflect(range(0.0..=4096.0), unit = "count(points)", editor(title = "Band of the tabs of documents", category = "appearance"))]
    #[setting(default = 32.0, machine = none, origin = "trillion3d: --sc-tab of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tab: f64,
}

/// The colours of the chart of the editor in the light theme (`editor.chart_light.*`), those the
/// style restates for it (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4); a colour it does
/// not restate keeps its dark value.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "editor.chart_light_values",
    version = 1,
    default,
    editor(title = "Chart of the editor, light", category = "appearance")
)]
#[settings(domain = "editor.chart_light", group = none)]
pub(crate) struct ChartLightValues {
    /// Viewport, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Viewport (light)", category = "appearance"))]
    #[setting(default = 0xba_bd_c4, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) viewport: u32,
    /// Viewport line, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Viewport line (light)", category = "appearance"))]
    #[setting(default = 0x9a_a0_a8, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) viewport_line: u32,
    /// Accent ink, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Accent ink (light)", category = "appearance"))]
    #[setting(default = 0x2a_5d_c0, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) accent_ink: u32,
    /// Success, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Success (light)", category = "appearance"))]
    #[setting(default = 0x29_6e_46, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) success: u32,
    /// Tint scene, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint scene (light)", category = "appearance"))]
    #[setting(default = 0x89_64_19, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_scene: u32,
    /// Tint audio, in the light theme.
    // Its default is written without the separators of the other colours: a last group `_16`
    // would read as the type of the number.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint audio (light)", category = "appearance"))]
    #[setting(default = 0x167b16, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_audio: u32,
    /// Tint camera, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint camera (light)", category = "appearance"))]
    #[setting(default = 0xc8_31_24, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_camera: u32,
    /// Tint trigger, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint trigger (light)", category = "appearance"))]
    #[setting(default = 0x15_78_60, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_trigger: u32,
    /// Tint interface, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint interface (light)", category = "appearance"))]
    #[setting(default = 0x27_72_96, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_interface: u32,
    /// Tint sky, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint sky (light)", category = "appearance"))]
    #[setting(default = 0x15_78_60, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_sky: u32,
    /// Tint image, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint image (light)", category = "appearance"))]
    #[setting(default = 0xc4_23_81, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_image: u32,
    /// Tint material, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint material (light)", category = "appearance"))]
    #[setting(default = 0xa9_25_d5, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_material: u32,
    /// Tint distant, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint distant (light)", category = "appearance"))]
    #[setting(default = 0x72_38_05, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_distant: u32,
    /// Tint code, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint code (light)", category = "appearance"))]
    #[setting(default = 0x55_74_14, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_code: u32,
    /// Tint controls, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint controls (light)", category = "appearance"))]
    #[setting(default = 0x0d_46_b4, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_controls: u32,
    /// Tint animation, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint animation (light)", category = "appearance"))]
    #[setting(default = 0x12_52_2c, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_animation: u32,
    /// Tint foliage, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint foliage (light)", category = "appearance"))]
    #[setting(default = 0x06_37_2a, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_foliage: u32,
    /// Tint effects, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint effects (light)", category = "appearance"))]
    #[setting(default = 0x92_1b_4d, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_effects: u32,
    /// Tint data, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint data (light)", category = "appearance"))]
    #[setting(default = 0x41_4e_67, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_data: u32,
    /// Tint sequence, in the light theme.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Tint sequence (light)", category = "appearance"))]
    #[setting(default = 0x2c_00_66, machine = none, origin = "trillion3d: the light theme of the style (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to §2.4)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) tint_sequence: u32,
}
