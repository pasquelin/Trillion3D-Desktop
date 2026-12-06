//! The settings of the editor itself, `editor.*`, each declared once with its default, its bounds
//! and its origin by the derivation of `t3dd_settings` (docs/design/editeur.md §9, « Réglages »).
//! The editor inscribes [`SETTING_SETS`] in its registry with those of the engine; its command
//! line writes some of them for the session (`crate::args`), the window of settings writes them
//! like any other, and the editor reads them from the registry (`crate::engine_settings`).
//!
//! Their sources are the file of the user and the session (`editor.*` never takes the project,
//! the platform nor a scene, T-EDI-6); the source Global joins them with the demand A of
//! `editeur-reglages.md`.

use t3dd_reflect::Reflect;
use t3dd_settings::{SettingChoice, SettingList, SettingSetDecl, Settings};

/// Every set of settings of the editor, in the order the editor inscribes them.
pub(crate) const SETTING_SETS: &[&SettingSetDecl] = &[
    EditorSettings::DECL,
    HistorySettings::DECL,
    ReadoutSettings::DECL,
    TooltipSettings::DECL,
    ClickSettings::DECL,
    WheelSettings::DECL,
    WindowSettings::DECL,
    WindowSizeSettings::DECL,
    ProjectSettings::DECL,
    FontSettings::DECL,
    PresentSettings::DECL,
    ViewSettings::DECL,
    MeasureSettings::DECL,
    NavigationSettings::DECL,
    CameraSettings::DECL,
    LookSettings::DECL,
    FullScreenSettings::DECL,
];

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
              takes_effect = reload(host, reason = "the look is made at the opening"))]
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
    /// session. Read at the opening. Replaced by the budget of the history of the engine at the
    /// step 6 of the editor.
    #[reflect(range(1..=100_000), unit = "count(steps)", editor(title = "Steps of undo", category = "general"))]
    #[setting(default = 64, machine = none,
              origin = "reasoning: the choice of the editor, a session of work and more",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the history reserves its steps at the opening"))]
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

    /// The rate of the screen assumed when the screen tells none, in images a second.
    #[reflect(range(24..=1000), unit = "Hz", editor(title = "Rate assumed", category = "rendering"))]
    #[setting(default = 60, machine = none,
              origin = "standard: the rate of most screens",
              scope = global, sources = "user, session", writer = player,
              takes_effect = reload(host, reason = "the rate is read at the opening"))]
    pub(crate) assumed_rate_hz: u32,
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

/// What a measured run holds its images to (`editor.measure.*`): the self-test, `--spin`.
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
    /// Either key Option (Alt).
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

    /// The key held that makes a flight faster: `shift` or `alt`; never Control nor Command,
    /// which never take the flight.
    #[reflect(editor(title = "Key of the boost", category = "view"))]
    #[setting(default = BoostKey::Shift, machine = none,
              origin = "trillion3d: the web editor holds Shift (shared/domain/shortcut.ts, commit 7a9fe9d0); here either Shift",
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
    /// The appearance of the system, read at the opening.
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
              origin = "trillion3d: the dark theme of the web editor, its default (docs/references/trillion3d-interface.md §2)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) theme: Theme,

    /// The density: `comfortable` or `compact`.
    #[reflect(editor(title = "Density", category = "appearance"))]
    #[setting(default = Density::Comfortable, machine = none,
              origin = "trillion3d: the comfortable density of the web editor, its default (docs/references/trillion3d-interface.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) density: Density,

    /// Whether the motions of the interface are cut: `system`, as the accessibility of the
    /// system says, or `on` or `off`, set by hand, which wins.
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
/// presentation.md 16.7 and 16.17), served by the editor until the service of the system of the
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
              origin = "reasoning: the ask of the maintainer (presentation.md 16.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) hold_head: bool,

    /// The band of the menu bar kept free where the system leaves none.
    #[reflect(editor(title = "Keep the band of the menu bar", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the ask of the maintainer (presentation.md 16.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) reserve_menu_band: bool,

    /// Close and zoom show their signs while the pointer is over the three buttons.
    #[reflect(editor(title = "Signs of the buttons", category = "general"))]
    #[setting(default = true, machine = none,
              origin = "reasoning: the ask of the maintainer (presentation.md 16.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) hover_signs: bool,

    /// What the band is painted with: `black` or `header`.
    #[reflect(editor(title = "Fill of the band", category = "general"))]
    #[setting(default = BandFillChoice::Black, machine = none,
              origin = "reasoning: the ask of the maintainer (presentation.md 16.7)",
              scope = user, sources = "user, session", writer = player)]
    pub(crate) band_fill: BandFillChoice,

    /// How long an exit asked holds « exit under way » while the window keeps the full screen,
    /// in milliseconds; past it, the exit is sent again.
    #[reflect(range(100..=5000), unit = "ms", editor(title = "Wait of an exit", category = "general"))]
    #[setting(default = 500, machine = none,
              origin = "to_measure: a wide margin over the time the style of the window takes to lose the full screen, for a slower machine (presentation.md 16.17 (d)); the benches of the editor, step 1",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) exit_answer_wait_ms: u64,

    /// How long after its first send an exit the system did not take is sent again, in
    /// milliseconds; 0, never.
    #[reflect(range(0..=10_000), unit = "ms", editor(title = "Span of the resends of an exit", category = "general"))]
    #[setting(default = 2000, machine = none,
              origin = "reasoning: four resends at the default wait (presentation.md 16.17 (n))",
              scope = global, sources = "user, session", writer = player)]
    pub(crate) exit_resend_span_ms: u64,
}
