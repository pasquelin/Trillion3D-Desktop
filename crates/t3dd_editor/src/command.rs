//! The commands of the editor, declared once in the engine's registry of commands
//! (`t3dd_command`, module `editor`): every action of the window is one of them, whether a key,
//! a button, a row of a menu or a gesture of the mouse plays it. The window is a client of the
//! registry: it names a call by an [`Action`], which gives the name of its command and its
//! arguments, lent ([`Action::with_args`]); the registry applies it at the boundary of the next
//! image on the session (`session.rs`). The same commands answer a terminal, MCP and UTCP once the
//! editor opens those surfaces.
//!
//! Here too: the keys that play an action and the session's shortcuts that change them
//! ([`Shortcuts`], `editor.shortcut.set`), the words of each action ([`Action::label`]), and the
//! log of the commands played ([`Log`]).

use std::fmt::Write as _;

use t3dd_command::{Envelope, Status};
use t3dd_ecs::EntityHandle;
use t3dd_math::Vec3;
use t3dd_platform::{KeyModifiers, KeyPlace, LogicalKey, NamedKey};
use t3dd_project_settings::codes as project;
use t3dd_reflect::Reflect;

use crate::labels::{Label, Language};
use crate::navigation::Way;
use crate::navigation_profile::ProfileKey;
use crate::pose::PoseWay;
use crate::session::{PanelId, PanelZone, WindowKind};
use crate::settings::{CameraSettings, NavigationSettings};
use crate::space::ViewSide;

/// The bounds of the numbers the arguments carry, read from the lists they name: the last panel,
/// the last search, the last window of the editor.
const LAST_PANEL: u64 = crate::session::PANEL_COUNT as u64 - 1;
const LAST_SEARCH: u64 = crate::session::SEARCH_COUNT as u64 - 1;
const LAST_WINDOW: u64 = crate::session::WINDOW_KINDS as u64 - 1;

/// The number of a zone past the zones: a window of its own.
const DETACHED: u64 = crate::session::ZONE_COUNT as u64;

/// The proof that a write of what the editor keeps ([`crate::session::Kept`]) is the application
/// of a command (`009-editeur`): its one field is private to this
/// module, so that only the handlers of the commands, in [`commands`], make one; the loop of the
/// window cannot, and a write of what is kept outside a command does not build.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Writ(());

#[cfg(test)]
impl Writ {
    /// A proof for a test that puts the editor in a state before it plays what it checks.
    pub(crate) fn for_tests() -> Self {
        Self(())
    }
}

/// Every level and every subject of the log, a bit each.
const EVERY_LEVEL: u32 = (1 << LogLevel::ALL.len()) - 1;
const EVERY_TOPIC: u32 = (1 << LogTopic::ALL.len()) - 1;

/// An entity named in the arguments of a command: its index and its generation.
#[t3dd_command::command_args]
#[reflect(name = "editor.entity_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntityArgs {
    /// The index of the entity.
    pub index: u32,
    /// Its generation.
    #[reflect(range(1..=u32::MAX))]
    pub generation: u32,
}

/// An object of the scene, by its handle or by its name as the tree of the scene shows it; the
/// one chosen when neither is given.
#[t3dd_command::command_args]
#[reflect(name = "editor.object_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectArgs {
    pub entity: Option<EntityArgs>,
    pub name: Option<String>,
}

/// A point, in metres: x across, y up, z towards the viewer at the start.
#[t3dd_command::command_args]
#[reflect(name = "editor.point_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointArgs {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// An object to make: its shape (a cube when none is said), where (over the middle of the floor)
/// and its name (that of its shape, with a number).
#[t3dd_command::command_args]
#[reflect(name = "editor.object_make_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectMakeArgs {
    pub kind: crate::swarm::EntityKind,
    pub position: Option<PointArgs>,
    pub name: Option<String>,
}

/// What `editor.mcp_config.copy` put on the clipboard.
#[t3dd_command::command_result]
#[reflect(name = "editor.mcp_config", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct McpConfigState {
    /// The configuration, as JSON.
    #[reflect(trusted)]
    pub config: String,
}

/// The words of the tool of the terminal that serve MCP to the host of a project.
///
/// Fixed (format): its program, the mode that serves MCP, the option that names the host.
const MCP_TOOL: (&str, &str, &str) = (t3dd_command::grammar::TOOL_NAME, "mcp", "--attach");

/// Where the tool of the terminal is, beside the program of the editor `program`: built with it, or
/// put with it in its bundle.
pub(crate) fn tool_beside(program: &std::path::Path) -> std::path::PathBuf {
    program.with_file_name(format!("{}{}", MCP_TOOL.0, std::env::consts::EXE_SUFFIX))
}

/// The configuration that connects a client of MCP to the editor of `project`: the tool beside
/// the program of the editor when it is there (read once), else the one of the search path.
fn mcp_config(project: &str) -> String {
    static TOOL: std::sync::LazyLock<Option<String>> = std::sync::LazyLock::new(|| {
        let beside = tool_beside(&std::env::current_exe().ok()?);
        beside
            .is_file()
            .then(|| beside.to_string_lossy().into_owned())
    });
    let (tool, mode, attach) = MCP_TOOL;
    let mut words = vec![mode.to_owned()];
    // Without a project, the only host that answers is taken.
    if !project.is_empty() {
        words.extend([attach.to_owned(), project.to_owned()]);
    }
    t3dd_mcp::client_config("", TOOL.as_deref().unwrap_or(tool), &words)
}

/// An object of the scene as it stands: `entity` names it in the other commands.
#[t3dd_command::command_result]
#[reflect(name = "editor.object", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectState {
    pub entity: EntityArgs,
    /// Its name, as the tree of the scene shows it.
    #[reflect(untrusted)]
    pub name: String,
    pub kind: crate::swarm::EntityKind,
    /// Where its centre is, in metres.
    pub position: PointArgs,
    /// Its whole size on each of its own axes, its scale counted, in metres; zero for a light or a
    /// camera.
    pub size: PointArgs,
    /// Its angles, in degrees, as `editor.rotation.set` takes them.
    pub rotation: PointArgs,
    /// Its scale on each of its own axes, as `editor.scale.set` takes it.
    pub scale: PointArgs,
    /// Its colour, 0 to 255.
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    /// Whether the view shows it.
    pub shown: bool,
    /// Whether it is the one chosen.
    pub chosen: bool,
}

/// What an image of the editor shows.
#[t3dd_command::command_args]
#[reflect(name = "editor.capture_what", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaptureWhat {
    /// The view of the scene alone.
    #[default]
    View,
    /// The whole main window, its panels included.
    Window,
}

/// The image asked: the view of the scene, unless `what` says the window.
#[t3dd_command::command_args]
#[reflect(name = "editor.capture_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptureArgs {
    pub what: CaptureWhat,
}

/// An entity and a point, in metres.
#[t3dd_command::command_args]
#[reflect(name = "editor.place_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaceArgs {
    pub entity: EntityArgs,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Whether a gesture goes on: the calls that say so are one step of undo together. Left out,
    /// the call is a step of its own, or ends the gesture.
    pub ongoing: bool,
    /// The others chosen go with it, each as far, when it is chosen too.
    pub together: bool,
}

/// An entity and its angles, in degrees.
#[t3dd_command::command_args]
#[reflect(name = "editor.rotation_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RotationArgs {
    pub entity: EntityArgs,
    /// About each axis of the world; left out, as it is.
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub z: Option<f32>,
    /// Whether a gesture goes on, as for `editor.position.set`.
    pub ongoing: bool,
    /// The others chosen turn around it, by as much, when it is chosen too.
    pub together: bool,
}

/// An entity and its scale.
#[t3dd_command::command_args]
#[reflect(name = "editor.scale_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScaleArgs {
    pub entity: EntityArgs,
    /// On each of its own axes, over the size of its shape; left out, as it is.
    #[reflect(range(crate::pose::SCALE_LEAST..=crate::pose::SCALE_MOST))]
    pub x: Option<f32>,
    #[reflect(range(crate::pose::SCALE_LEAST..=crate::pose::SCALE_MOST))]
    pub y: Option<f32>,
    #[reflect(range(crate::pose::SCALE_LEAST..=crate::pose::SCALE_MOST))]
    pub z: Option<f32>,
    /// Whether a gesture goes on, as for `editor.position.set`.
    pub ongoing: bool,
    /// The others chosen are scaled about it, by as much, when it is chosen too.
    pub together: bool,
}

/// What a drag in the view does to what is chosen.
#[t3dd_command::command_args]
#[reflect(name = "editor.tool_choice", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolChoice {
    /// Nothing: a click chooses.
    #[default]
    Choose,
    /// It moves along an axis of the world.
    Move,
    /// It turns about an axis of the world.
    Rotate,
    /// It is scaled along one of its own axes.
    Scale,
}

impl ToolChoice {
    /// The name `editor.tool.set` takes for the tool that changes `way`, or chooses.
    fn name(way: Option<PoseWay>) -> &'static str {
        match way {
            None => "choose",
            Some(PoseWay::Move) => "move",
            Some(PoseWay::Turn) => "rotate",
            Some(PoseWay::Scale) => "scale",
        }
    }

    /// What it changes of the entities chosen.
    fn way(self) -> Option<PoseWay> {
        match self {
            Self::Choose => None,
            Self::Move => Some(PoseWay::Move),
            Self::Rotate => Some(PoseWay::Turn),
            Self::Scale => Some(PoseWay::Scale),
        }
    }
}

/// The tool of the mouse in the view.
#[t3dd_command::command_args]
#[reflect(name = "editor.tool_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ToolArgs {
    pub tool: ToolChoice,
}

/// An entity moved to a point, in metres.
#[t3dd_command::command_args]
#[reflect(name = "editor.move_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MoveArgs {
    pub entity: EntityArgs,
    /// Where the caller believes it is, each optional: left out, it is read in the world; given,
    /// the move is refused when the entity is no longer there.
    pub from_x: Option<f32>,
    pub from_y: Option<f32>,
    pub from_z: Option<f32>,
    pub to_x: f32,
    pub to_y: f32,
    pub to_z: f32,
    /// The others chosen go with it, each as far, when it is chosen too.
    pub together: bool,
}

/// An entity given a name.
#[t3dd_command::command_args]
#[reflect(name = "editor.name_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NameArgs {
    pub entity: EntityArgs,
    pub name: String,
}

/// An entity shown in the view, or hidden.
#[t3dd_command::command_args]
#[reflect(name = "editor.show_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShowArgs {
    pub entity: EntityArgs,
    pub shown: bool,
}

/// A move of the camera: a turn across and up, in radians, and steps closer (farther when
/// negative).
#[t3dd_command::command_args]
#[reflect(name = "editor.camera_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraArgs {
    pub across: f32,
    pub up: f32,
    pub closer: f32,
}

/// A rectangle of the view, in shares of its width and of its height, from its top left corner (0)
/// to its bottom right one (1).
#[t3dd_command::command_args]
#[reflect(name = "editor.within_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WithinArgs {
    #[reflect(range(0.0..=1.0))]
    pub left: f32,
    #[reflect(range(0.0..=1.0))]
    pub top: f32,
    #[reflect(range(0.0..=1.0))]
    pub right: f32,
    #[reflect(range(0.0..=1.0))]
    pub bottom: f32,
    /// What was chosen stays chosen.
    pub add: bool,
}

/// A turn of the camera around a point, across and up, in radians, and that point, in metres.
#[t3dd_command::command_args]
#[reflect(name = "editor.turn_around_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TurnAroundArgs {
    pub across: f32,
    pub up: f32,
    pub around: PointArgs,
}

/// The side the camera looks from.
#[t3dd_command::command_args]
#[reflect(name = "editor.view_side_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewSideArgs {
    pub side: ViewSide,
}

/// The most a turn of the head of the camera goes at a call, each way, in radians: a full turn.
const TURN_LEAST: f32 = -std::f32::consts::TAU;
const TURN_MOST: f32 = std::f32::consts::TAU;

/// The most the camera travels at a call, each way, in metres, as the schema says it: the highest
/// value of `editor.camera.travel_most_m`; a distance past its value now is refused at its
/// application (`TOO_FAR`).
const TRAVEL_LEAST: f32 = -TRAVEL_MOST;
const TRAVEL_MOST: f32 = *CameraSettings::TRAVEL_MOST_M_RANGE.end() as f32;

/// Fixed (math): the least a way of a flight weighs: wholly back.
const WAY_LEAST: f32 = -1.0;
/// Fixed (math): the most a way of a flight weighs: wholly forward.
const WAY_MOST: f32 = 1.0;

/// Fixed (format): the most bytes a character takes in UTF-8.
pub(crate) const UTF8_MOST: usize = 4;

/// A colour, its red, green and blue.
pub(crate) type Rgb = [u8; crate::numbers::RGB_CHANNELS];

/// The least and the most speed of the camera, in metres a second: the bounds of
/// `editor.navigation.fly_speed`, one source.
const SPEED_LEAST: f32 = *NavigationSettings::FLY_SPEED_RANGE.start() as f32;
const SPEED_MOST: f32 = *NavigationSettings::FLY_SPEED_RANGE.end() as f32;

/// A turn of the head of the camera where it stands, across (to the left for more) and up, in
/// radians; then a walk along the floor the way it looks, in metres (back when negative).
#[t3dd_command::command_args]
#[reflect(name = "editor.look_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LookArgs {
    #[reflect(range(TURN_LEAST..=TURN_MOST))]
    pub across: f32,
    #[reflect(range(TURN_LEAST..=TURN_MOST))]
    pub up: f32,
    #[reflect(range(TRAVEL_LEAST..=TRAVEL_MOST))]
    pub forward: f32,
}

/// A flight of the camera: the ways it goes, each weighed from -1 to 1 (forward where it looks,
/// to its right, straight up), and the metres it travels along their sum.
#[t3dd_command::command_args]
#[reflect(name = "editor.fly_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlyArgs {
    #[reflect(range(WAY_LEAST..=WAY_MOST))]
    pub forward: f32,
    #[reflect(range(WAY_LEAST..=WAY_MOST))]
    pub right: f32,
    #[reflect(range(WAY_LEAST..=WAY_MOST))]
    pub rise: f32,
    #[reflect(range(TRAVEL_LEAST..=TRAVEL_MOST))]
    pub metres: f32,
}

/// A slide of the camera in the plane of its view: metres to its right and to its top.
#[t3dd_command::command_args]
#[reflect(name = "editor.slide_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlideArgs {
    #[reflect(range(TRAVEL_LEAST..=TRAVEL_MOST))]
    pub right: f32,
    #[reflect(range(TRAVEL_LEAST..=TRAVEL_MOST))]
    pub up: f32,
}

/// The speed the camera flies and walks at, in metres a second.
#[t3dd_command::command_args]
#[reflect(name = "editor.speed_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpeedArgs {
    #[reflect(range(SPEED_LEAST..=SPEED_MOST))]
    pub speed: f32,
}

/// A window of the editor, by its number, opened or closed.
#[t3dd_command::command_args]
#[reflect(name = "editor.window_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowArgs {
    #[reflect(range(0..=LAST_WINDOW))]
    pub window: u32,
    pub open: bool,
}

/// A window of the editor by its name (`settings`, `modules`, `new_document`, `licences`, `about`,
/// `picker`, `panel_<number>` for a panel in a window of its own). None: every one open.
#[t3dd_command::command_args]
#[reflect(name = "editor.window_get_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowGetArgs {
    pub window: Option<String>,
}

/// A part of a window of the editor to play, both by their names as `editor.window.get` gives them:
/// pressed, or given `text` (a field typed whole, a line of a list or a choice by its words, a
/// colour as `#rrggbb`). `name`: the words `editor.window.get` gives the part; a part with other
/// words since is not played. A program gives it, for the person who agrees to read it.
#[t3dd_command::command_args]
#[reflect(name = "editor.window_part_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowPartArgs {
    pub window: String,
    pub part: String,
    pub name: Option<String>,
    pub text: Option<String>,
}

/// A part of a window that is played: its name (`part`), what it is, its words, what it holds, the
/// choices it is picked among, whether it can be played now, whether the keys are on it.
#[t3dd_command::command_result]
#[reflect(name = "editor.window_part", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowPartState {
    #[reflect(trusted)]
    pub part: String,
    #[reflect(trusted)]
    pub role: String,
    #[reflect(untrusted)]
    pub name: String,
    #[reflect(untrusted)]
    pub value: String,
    #[reflect(untrusted)]
    pub choices: Vec<String>,
    pub enabled: bool,
    pub focused: bool,
}

/// What a window of the editor shows: its title, that of its page, the words that explain it, its
/// parts in the order Tab walks them.
#[t3dd_command::command_result]
#[reflect(name = "editor.window_state", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowState {
    #[reflect(trusted)]
    pub window: String,
    #[reflect(untrusted)]
    pub title: String,
    #[reflect(trusted)]
    pub page: String,
    #[reflect(trusted)]
    pub help: String,
    pub parts: Vec<WindowPartState>,
}

/// The windows of the editor open, other than the main one.
#[t3dd_command::command_result]
#[reflect(name = "editor.windows_state", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowsState {
    pub windows: Vec<WindowState>,
}

/// A module of the engine, by its number, switched on or off.
#[t3dd_command::command_args]
#[reflect(name = "editor.module_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModuleArgs {
    pub module: u32,
    pub on: bool,
}

/// A part of the scene, by the place of its section among those of the properties of the scene,
/// switched on or off.
#[t3dd_command::command_args]
#[reflect(name = "editor.part_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PartArgs {
    pub part: u32,
    pub on: bool,
}

/// A branch of the column of folders of the file browser, by its number (0 the collections, 1
/// the project), opened or folded.
#[t3dd_command::command_args]
#[reflect(name = "editor.branch_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BranchArgs {
    pub branch: u32,
    pub on: bool,
}

/// A panel, by its number, opened or closed.
#[t3dd_command::command_args]
#[reflect(name = "editor.panel_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelArgs {
    #[reflect(range(0..=LAST_PANEL))]
    pub panel: u32,
    pub open: bool,
}

/// A panel, by its number, moved to a zone, by its number ([`crate::session::PanelZone::ALL`]),
/// at a rank among the icons of that zone (past the last: last); or, past the zones
/// ([`crate::session::ZONE_COUNT`]), to a window of its own, its content at `x`, `y` on the
/// screens and `width` by `height` large, in points (its icon stays where it stood).
#[t3dd_command::command_args]
#[reflect(name = "editor.panel_move_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelMoveArgs {
    #[reflect(range(0..=LAST_PANEL))]
    pub panel: u32,
    #[reflect(range(0..=DETACHED))]
    pub zone: u32,
    pub rank: u32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A count of lines of a wheel (up for a positive count), and the panel it scrolls, by its number
/// (past the panels: the column of the folders of the file browser); none: the tree of the
/// scene.
#[t3dd_command::command_args]
#[reflect(name = "editor.scroll_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollArgs {
    pub lines: f32,
    pub panel: Option<u32>,
}

/// The last rank of a handle between two zones ([`crate::ui::Edge::ALL`]).
const LAST_EDGE: u64 = crate::ui::Edge::ALL.len() as u64 - 1;

/// A handle between two zones, by its rank ([`crate::ui::Edge::ALL`]: the left column, the right
/// column, the low band, then the handles between two halves), and the size it sets: the width
/// of a column or the height of the low band in points, or the share of the zone its first half
/// takes.
#[t3dd_command::command_args]
#[reflect(name = "editor.layout_size_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutSizeArgs {
    #[reflect(range(0..=LAST_EDGE))]
    pub edge: u32,
    pub size: f64,
}

/// A document of the project, by its place among them.
#[t3dd_command::command_args]
#[reflect(name = "editor.document_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DocumentArgs {
    pub document: u32,
}

/// A test scene to open in the calibrator, by its name (`test-image` for the test image, with the
/// name of its backend, the reference when none), and where: `pane` (the next free pane, the
/// default) or `window` (a window of its own).
#[t3dd_command::command_args]
#[reflect(name = "editor.test_scene_open_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestSceneOpenArgs {
    pub name: String,
    pub backend: Option<String>,
    pub place: Option<String>,
}

/// A view of the calibrator, by its number.
#[t3dd_command::command_args]
#[reflect(name = "editor.view_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewArgs {
    pub view: u32,
}

/// A view of the calibrator, by its number, and where it goes: `window` (a window of its own) or
/// `pane` (back in the next free pane of its tab).
#[t3dd_command::command_args]
#[reflect(name = "editor.view_move_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewMoveArgs {
    pub view: u32,
    pub place: String,
}

/// A view of the calibrator to close, by its number; or, `all`, every view.
#[t3dd_command::command_args]
#[reflect(name = "editor.view_close_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewCloseArgs {
    pub view: Option<u32>,
    pub all: bool,
}

/// A view of the calibrator, by its number, and whether the window of settings opens on the
/// settings of the test scenes themselves (`own`) rather than on those of the systems it judges.
#[t3dd_command::command_args]
#[reflect(name = "editor.view_settings_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewSettingsArgs {
    pub view: u32,
    pub own: bool,
}

/// The layout of the tab of the calibrator, by its name: `one`, `two_across`, `two_down`,
/// `three`, `four`.
#[t3dd_command::command_args]
#[reflect(name = "editor.calibrator_layout_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalibratorLayoutArgs {
    pub layout: String,
}

/// A boundary of the tab of the calibrator, by its name (`across`, between its columns; `down`,
/// between its rows), and the share of its room the first column or row takes.
#[t3dd_command::command_args]
#[reflect(name = "editor.calibrator_split_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalibratorSplitArgs {
    pub edge: String,
    #[reflect(range(0.0..=1.0))]
    pub share: f64,
}

/// What a command that opens a view answers: its number.
#[t3dd_command::command_result]
#[reflect(name = "editor.view_result", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewResult {
    pub view: u32,
}

/// A row of Tools › Debug: its words (a row greyed says why after its name), its kind (`row`,
/// `heading`, `rule`), whether it can be played, and why not.
#[t3dd_command::command_result]
#[reflect(name = "editor.debug_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugRow {
    #[reflect(trusted)]
    pub words: String,
    #[reflect(trusted)]
    pub kind: String,
    pub enabled: bool,
    #[reflect(trusted)]
    pub why: Option<String>,
}

/// The rows of Tools › Debug, in their order.
#[t3dd_command::command_result]
#[reflect(name = "editor.debug_menu", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugMenu {
    pub rows: Vec<DebugRow>,
}

/// A view of the calibrator: its number, its test scene, its backend (a test image), where it is
/// (`pane`, `window`), what its program does (`describing`, `making`, `shown`, `failed`) and why it
/// plays nothing or failed, how many times its program was asked to start.
#[t3dd_command::command_result]
#[reflect(name = "editor.view_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewStatus {
    pub view: u32,
    #[reflect(trusted)]
    pub name: String,
    #[reflect(trusted)]
    pub backend: Option<String>,
    #[reflect(trusted)]
    pub place: String,
    #[reflect(trusted)]
    pub state: String,
    #[reflect(trusted)]
    pub why: Option<String>,
    pub launches: u32,
}

/// What the calibrator shows: its layout, the view chosen, its views.
#[t3dd_command::command_result]
#[reflect(name = "editor.calibrator_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalibratorStatus {
    #[reflect(trusted)]
    pub layout: String,
    pub chosen: Option<u32>,
    pub views: Vec<ViewStatus>,
}

/// A tab of the band of the documents, by its rank.
#[t3dd_command::command_args]
#[reflect(name = "editor.tab_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabArgs {
    pub tab: u32,
}

/// A tab of the band of the documents to close, by its rank; `discard`, to close the scene with
/// changes not saved, forgetting them.
#[t3dd_command::command_args]
#[reflect(name = "editor.tab_close_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabCloseArgs {
    pub tab: u32,
    pub discard: bool,
}

/// The editor closed; `discard`, with the scene's changes not saved forgotten; `unwaited`, without
/// waiting for the savings under way, which may then be lost.
#[t3dd_command::command_args]
#[reflect(name = "editor.close_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CloseArgs {
    pub discard: bool,
    pub unwaited: bool,
}

/// A file of a scene, by its path (in the folder of the project when it is not absolute);
/// `discard`, to open it in place of a scene with changes not saved, forgetting them; `outside`, for
/// a file out of the folder of the project: the person says whether it opens alone or with its folder.
#[t3dd_command::command_args]
#[reflect(name = "editor.scene_open_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneOpenArgs {
    #[reflect(path)]
    pub path: String,
    pub discard: bool,
    pub outside: bool,
}

/// The file a scene is saved to, by its path (in the folder of the project when it is not
/// absolute); the end of a scene is added when it lacks.
#[t3dd_command::command_args]
#[reflect(name = "editor.scene_path_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScenePathArgs {
    #[reflect(path)]
    pub path: String,
}

/// What `editor.scene.save`, `editor.scene.save_as` and `editor.scene_file.restore` answer: the
/// number of the saving asked, which its writing, off the images, is known by.
#[t3dd_command::command_result]
#[reflect(name = "editor.scene_saving", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SceneSaving {
    /// Bounded as the argument it is given back as: both are written the same way.
    #[reflect(range(0..=t3dd_reflect::EXACT_JSON_INTEGER))]
    pub save: u64,
}

/// The saving whose version replaced is put back, by the number it answered.
#[t3dd_command::command_args]
#[reflect(name = "editor.scene_saving_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SceneSavingArgs {
    #[reflect(range(0..=t3dd_reflect::EXACT_JSON_INTEGER))]
    pub save: u64,
}

/// What `editor.scene.get` answers: the file of the scene (empty for the scene of example), its
/// name, whether it has changes not saved, its entities written by a saving, and the savings not
/// yet written.
#[t3dd_command::command_result]
#[reflect(name = "editor.scene_state", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneState {
    #[reflect(path)]
    pub file: String,
    pub name: String,
    pub modified: bool,
    pub objects: u64,
    pub saving: u32,
}

/// The rescue copy restored; `discard`, in place of a scene with changes not saved, forgetting
/// them.
#[t3dd_command::command_args]
#[reflect(name = "editor.rescue_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RescueArgs {
    pub discard: bool,
}

/// What `editor.rescue.get` answers: the file of the rescue copy offered, the file of its scene
/// (empty for a scene never saved), whether that file changed or went since, and whether the copy
/// is offered without its lock, on a disk that keeps none: another editor may offer it too.
#[t3dd_command::command_result]
#[reflect(name = "editor.rescue_offer", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RescueOffer {
    #[reflect(path)]
    pub copy: String,
    #[reflect(path)]
    pub file: String,
    pub changed: bool,
    pub unlocked: bool,
}

/// What `editor.rescue.get_kept` answers: the file of the rescue copy of the scene shown (empty while
/// there is none), whether every change not saved is in it or in the file of the scene, and why the
/// last writing was refused (empty when it was not).
#[t3dd_command::command_result]
#[reflect(name = "editor.rescue_kept", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RescueKept {
    #[reflect(path)]
    pub copy: String,
    pub whole: bool,
    pub refused: String,
}

/// Fixed (structure): the last place that folds: past the panels, the welcome
/// ([`crate::panels::FOLD_PLACES`]).
const LAST_FOLD_PLACE: u64 = crate::panels::FOLD_PLACES as u64 - 1;

/// Fixed (structure): the last section of a place that folds: a bit each in the word of its place
/// ([`crate::panels::Folds::folded_at`]); a section past it is refused at once, by the bounds of
/// the arguments of `editor.fold.set`.
const LAST_FOLD_SECTION: u64 = u32::BITS as u64 - 1;

/// A section of a place that folds, by their numbers (a panel, by its number; past the panels,
/// the welcome, whose one section is the family of the recent documents; the categories of the
/// palette are its sections), opened or folded.
#[t3dd_command::command_args]
#[reflect(name = "editor.fold_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FoldArgs {
    #[reflect(range(0..=LAST_FOLD_PLACE))]
    pub panel: u32,
    #[reflect(range(0..=LAST_FOLD_SECTION))]
    pub section: u32,
    pub open: bool,
}

/// The last item of the row bar over the view ([`crate::view_tools`]).
const LAST_VIEW_ITEM: u64 = crate::view_tools::ROW_ITEMS as u64 - 1;

/// A list of the row bar over the view, by its rank among the items of the bar, and the line it
/// keeps.
#[t3dd_command::command_args]
#[reflect(name = "editor.view_tool_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewToolArgs {
    #[reflect(range(0..=LAST_VIEW_ITEM))]
    pub list: u32,
    pub line: u32,
}

/// How the file browser shows its files: in a grid of tiles, or in a list; and the side of its
/// tiles, in points (0: the chart's).
#[t3dd_command::command_args]
#[reflect(name = "editor.files_view_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FilesViewArgs {
    pub grid: bool,
    pub tile: f64,
}

/// A name.
#[t3dd_command::command_args]
#[reflect(name = "editor.name_given_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NamedArgs {
    pub name: String,
}

/// What a command that makes a thing of a list answers: its rank there.
#[t3dd_command::command_result]
#[reflect(name = "editor.rank_result", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RankResult {
    pub rank: u32,
}

/// A field of a panel that carries no setting of the engine, by its name, and its value in words;
/// for an axis held, the entity it is held for (an index and a generation of 0: none).
#[t3dd_command::command_args]
#[reflect(name = "editor.field_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldArgs {
    pub field: String,
    pub value: String,
    pub entity_index: u32,
    pub entity_generation: u32,
}

/// What the window of settings opens on: a page, by its name; the words of its search; a line, by
/// the name of its setting (its page, scrolled to it, the focus on it). None: as it is.
#[t3dd_command::command_args]
#[reflect(name = "editor.settings_open_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingsOpenArgs {
    pub page: Option<String>,
    pub search: Option<String>,
    pub name: Option<String>,
    /// Whether the window, open, stays where it stands among the others rather than coming to
    /// the front: what the window asks of itself (a page chosen, a search typed in it).
    pub in_place: bool,
}

/// How the debugging of the engine shows: its size (`closed`, `pill`: the pill over the view,
/// `open`: the panel), the section it opens on alone, the line it points out, by their names as
/// `editor.debug.get` gives them, and whether it shows the lines to watch alone. None: as it is; a
/// section, a line or the lines to watch open the panel.
#[t3dd_command::command_args]
#[reflect(name = "editor.debug_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugSetArgs {
    pub size: Option<String>,
    pub section: Option<String>,
    pub line: Option<String>,
    pub only_problems: Option<bool>,
}

/// A line of the debugging of the engine.
#[t3dd_command::command_result]
#[reflect(name = "editor.debug_line", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugLine {
    /// Its name, which `editor.debug.set` takes.
    #[reflect(trusted)]
    pub name: String,
    /// Its section, which `editor.debug.set` takes.
    #[reflect(trusted)]
    pub section: String,
    /// Its name as the panel shows it.
    #[reflect(trusted)]
    pub label: String,
    /// What the panel reads: its value and its unit, `--` when it has none.
    pub text: String,
    /// Its number (milliseconds, bytes, a count), none for words or when it was not measured.
    pub value: Option<f64>,
    /// `good`, `watch` or `bad`; empty when that is not said of it.
    #[reflect(trusted)]
    pub state: String,
    /// Why it stands so, or has no value, as its bubble says it; empty: nothing more to say.
    pub why: String,
    /// Whether the engine publishes it: else it has no value yet, whatever the scene.
    pub published: bool,
    /// The command that reads its detail.
    #[reflect(trusted)]
    pub command: String,
    /// The arguments of that command, in JSON.
    #[reflect(trusted)]
    pub args: String,
    /// The setting it hangs on; empty: none.
    #[reflect(trusted)]
    pub setting: String,
}

/// A step of the last image the graphics card timed, as the panel shows it.
#[t3dd_command::command_result]
#[reflect(name = "editor.debug_step", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugStep {
    /// Its name as the panel shows it.
    pub label: String,
    /// The passes of the engine it is made of, as `gpu.timing.get` names them.
    pub passes: String,
    /// Its time in milliseconds; none when the last image had not this step.
    pub value: Option<f64>,
}

/// An image of the chart of the images, as the pointer over it says it.
#[t3dd_command::command_result]
#[reflect(name = "editor.debug_image", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugImage {
    /// Its number, as `frame.history.read` gives it.
    pub image: u64,
    /// The images a second it makes; none when it ended a rest: it follows no other.
    pub images_per_second: Option<f64>,
    /// Its time in milliseconds; none as well.
    pub milliseconds: Option<f64>,
}

/// The debugging of the engine as the panel shows it.
#[t3dd_command::command_result]
#[reflect(name = "editor.debug_state", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugState {
    /// `closed`, `pill` or `open`; closed, nothing is read: its lines are those last read.
    #[reflect(trusted)]
    pub size: String,
    /// What limits the image: `cpu`, `gpu`, `both` (both are late, either may wait for the other),
    /// `display`, `memory`, `nothing`, `still` (the view is still, the measures are of its last
    /// images: the sentence says what limited them), `hidden` (the window is hidden: the editor
    /// draws nothing, and the measures are paused), `stopped` (the engine stopped, nothing is
    /// measured) or `unknown` (not enough measures to say).
    #[reflect(trusted)]
    pub limited_by: String,
    /// What limited the last movement, by the same words: while the view is `still`, what to correct.
    /// Empty: none was measured.
    #[reflect(trusted)]
    pub last_limited_by: String,
    /// What limits the image in a sentence, with its value.
    pub sentence: String,
    pub only_problems: bool,
    /// The window whose measures these are, as `window.list` names it: that of the editor, or the first
    /// one measured while the engine does not know it. Empty: none is measured.
    pub window: String,
    /// The line pointed out; empty: none.
    #[reflect(trusted)]
    pub line: String,
    pub lines: Vec<DebugLine>,
    /// The steps of the last image: those with an ink of their own, then the others together.
    pub steps: Vec<DebugStep>,
    /// The last images, `editor.debug.step_images` at most, the oldest first.
    pub images: Vec<DebugImage>,
}

/// A folder, by its path.
#[t3dd_command::command_args]
#[reflect(name = "editor.folder_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderArgs {
    pub folder: String,
}

/// The folder of a project, by its path.
#[t3dd_command::command_args]
#[reflect(name = "editor.project_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectArgs {
    pub folder: String,
    /// Whether the folder was read already (the window sends it once its thread read the
    /// folder): it then only comes first among the projects opened, nothing asked again.
    pub opened: bool,
    /// Forgets the changes of the scene not saved, which another project closes.
    pub discard: bool,
    /// Opens it in a window of its own, a second editor: the project shown stays as it is.
    pub window: bool,
    /// Opens it in a tab of this window: the project shown stays open in its own, its engine stopped,
    /// its changes not saved kept.
    pub tab: bool,
    /// Stops the work under way in the engine of the project shown (an import, a preparation).
    pub stop_work: bool,
}

/// A new project: its name, its place, what it starts from, and where it opens.
#[t3dd_command::command_args]
#[reflect(name = "editor.project_create_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectCreateArgs {
    /// The name of the project, that of its folder.
    pub name: String,
    /// The folder that is to hold it, which exists; empty, the one the editor proposes
    /// (`editor.project.new_folder`).
    pub folder: String,
    /// What it starts from: `empty`, a scene without an object; no name: that one.
    pub template: String,
    /// Forgets the changes of the scene not saved, which another project closes.
    pub discard: bool,
    /// Opens it in a window of its own, a second editor: the project shown stays as it is.
    pub window: bool,
    /// Opens it in a tab of this window: the project shown stays open in its own.
    pub tab: bool,
    /// Stops the work under way in the engine of the project shown (an import, a preparation).
    pub stop_work: bool,
}

/// Which project closes, and how.
#[t3dd_command::command_args]
#[reflect(name = "editor.project_close_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectCloseArgs {
    /// The folder of a project open in a tab; the one shown when empty.
    pub folder: String,
    /// Forgets the changes of its scene not saved.
    pub discard: bool,
    /// Stops the work under way in its engine (an import, a preparation).
    pub stop_work: bool,
}

/// Which tab beside the one shown is shown next.
#[t3dd_command::command_args]
#[reflect(name = "editor.project_next_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProjectNextArgs {
    /// The tab before, in place of the one after.
    pub back: bool,
    /// Stops the work under way in the engine of the project shown (an import, a preparation).
    pub stop_work: bool,
}

/// Which projects to list.
#[t3dd_command::command_args]
#[reflect(name = "editor.project_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectListArgs {
    /// Words the name or the folder of the projects hold; every project when empty.
    pub search: String,
}

/// A project opened before.
#[t3dd_command::command_args]
#[reflect(name = "editor.project_listed", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectListed {
    pub name: String,
    pub folder: String,
    /// Whether it is the project shown.
    pub open: bool,
    /// Whether its folder was no longer there the last time the window of the projects looked.
    pub gone: bool,
    /// Whether it is open in a tab of this window, shown or not.
    pub tab: bool,
    /// Whether it is open with changes not saved.
    pub unsaved: bool,
}

/// What `editor.project.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "editor.projects_listed", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectsListed {
    /// The projects opened before, the most recent first.
    pub projects: Vec<ProjectListed>,
    /// The folder of the project of example.
    pub example: String,
}

/// The call a reading is about.
#[t3dd_command::command_args]
#[reflect(name = "editor.change_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChangeArgs {
    /// The number of the call that asked the change, as its answer gives it; the change asked last
    /// is answered whatever it is.
    pub invocation: u64,
}

/// What `editor.project.get_change` answers: where the change of project asked last is.
#[t3dd_command::command_result]
#[reflect(name = "editor.project_change", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectChangeState {
    /// `reading` (its folder), `stopping` (the engine of the project before), `starting` (its own);
    /// `ready` once an engine serves the project; `failed`, for `error`; `closing` a project asked to
    /// close, `closed` once none is open.
    pub state: String,
    /// What holds a change whose folder is read: `box`, a box of the system the person has not
    /// answered yet; `world`, a world being made. Empty otherwise.
    pub waits_for: String,
    /// The number of the call that asked it: another call than the reader's asked since when it is
    /// not its own.
    pub invocation: u64,
    /// The folder of the project asked last.
    pub project: String,
    /// The folder of the project whose engine served last.
    pub served: String,
    /// Whether an engine serves the editor.
    pub engine: bool,
    /// How the project runs: `whole`; `limited`, fewer images without the focus; `paused_unseen`, its
    /// window put away or covered; `paused_elsewhere`, another window of the editor chosen since.
    pub runs: String,
    /// Why the project did not open; empty otherwise.
    pub error: String,
    /// The code of `error`, when the engine refused the project: `engine.file_refused` for a file of
    /// its settings that cannot be read, `engine.project_unreadable` for its folder. Empty otherwise.
    pub error_code: String,
    /// The file of the project to correct, its whole path; empty when no file is why.
    pub file: String,
    /// The line of the fault in `file`, from 1; 0 when there is none to name.
    pub line: u32,
    /// The column of the fault, beside `line`.
    pub column: u32,
    /// What to do before `editor.project.open` is called again; empty otherwise.
    pub remedy: String,
}

/// A row of a list.
#[t3dd_command::command_args]
#[reflect(name = "editor.row_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowArgs {
    pub row: u32,
}

/// A switch.
#[t3dd_command::command_args]
#[reflect(name = "editor.switch_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SwitchArgs {
    pub on: bool,
}

/// An entity and a colour: its red, green and blue, 0 to 255.
#[t3dd_command::command_args]
#[reflect(name = "editor.colour_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColourArgs {
    pub entity: EntityArgs,
    #[reflect(range(0..=u8::MAX))]
    pub red: u32,
    #[reflect(range(0..=u8::MAX))]
    pub green: u32,
    #[reflect(range(0..=u8::MAX))]
    pub blue: u32,
}

/// An entity and the colour it shows: its red, green and blue, 0 to 255.
#[t3dd_command::command_args]
#[reflect(name = "editor.colour_shown_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColourShownArgs {
    pub entity: EntityArgs,
    #[reflect(range(0..=u8::MAX))]
    pub red: u32,
    #[reflect(range(0..=u8::MAX))]
    pub green: u32,
    #[reflect(range(0..=u8::MAX))]
    pub blue: u32,
    /// Whether a gesture goes on: the calls that say so are one step of undo together. Left out,
    /// the call is a step of its own, or ends the gesture.
    pub ongoing: bool,
}

/// The words a panel's search keeps, and the panel, by its place among the searches.
#[t3dd_command::command_args]
#[reflect(name = "editor.filter_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilterArgs {
    #[reflect(range(0..=LAST_SEARCH))]
    pub panel: u32,
    pub words: String,
}

/// The levels and the subjects the log keeps, one bit each in the order of [`LogLevel::ALL`] and
/// [`LogTopic::ALL`]; none set keeps them all.
#[t3dd_command::command_args]
#[reflect(name = "editor.log_filter_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LogFilterArgs {
    #[reflect(range(0..=EVERY_LEVEL))]
    pub levels: u32,
    #[reflect(range(0..=EVERY_TOPIC))]
    pub topics: u32,
}

/// A setting, by its name, and its new value, in words (`true`, `0.5`, the rank of a choice, a
/// text, a color `#rrggbb`).
#[t3dd_command::command_args]
#[reflect(name = "editor.setting_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingArgs {
    pub name: String,
    pub value: String,
}

/// A setting, by its name.
#[t3dd_command::command_args]
#[reflect(name = "editor.setting_name_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingNameArgs {
    pub name: String,
}

/// A press the profile of the navigation reads, and what it does.
#[t3dd_command::command_result]
#[reflect(name = "editor.navigation_gesture", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavigationGesture {
    /// What it is for: `orbit`, `pan`, `dolly`, `walk`, `look`, or `rectangle` (it
    /// chooses what it touches).
    #[reflect(trusted)]
    pub gesture: String,
    /// The keys held and the button.
    #[reflect(trusted)]
    pub press: String,
    /// What it does, in words.
    #[reflect(trusted)]
    pub does: String,
}

/// A key the profile of the navigation gives an action in the place of the editor's.
#[t3dd_command::command_result]
#[reflect(name = "editor.navigation_key", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavigationKey {
    /// The action, as `editor.shortcut.set` names it.
    #[reflect(trusted)]
    pub action: String,
    /// The place of its shortcut.
    pub slot: u32,
    /// The keys, as the page of the shortcuts writes them.
    #[reflect(trusted)]
    pub keys: String,
}

/// A profile of the navigation.
#[t3dd_command::command_result]
#[reflect(name = "editor.navigation_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavigationRow {
    /// Its name, as `setting.set` gives it to `editor.navigation.profile`.
    #[reflect(trusted)]
    pub name: String,
    /// Its name as the lists show it.
    #[reflect(trusted)]
    pub shown: String,
    /// Whether it is the one chosen.
    pub active: bool,
    /// When the keys of movement fly: `any_button`, `right_button` or `always`.
    #[reflect(trusted)]
    pub fly: String,
    /// What each press does.
    pub gestures: Vec<NavigationGesture>,
    /// The keys it changes.
    pub keys: Vec<NavigationKey>,
}

/// The profiles of the navigation, and the one chosen.
#[t3dd_command::command_result]
#[reflect(name = "editor.navigation_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavigationList {
    /// The name of the one chosen.
    #[reflect(trusted)]
    pub active: String,
    /// Each, in the order they are offered.
    pub profiles: Vec<NavigationRow>,
}

/// The shortcut of an action as it stands.
#[t3dd_command::command_result]
#[reflect(name = "editor.shortcut_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShortcutRow {
    /// The action, as `editor.shortcut.set` names it.
    #[reflect(trusted)]
    pub action: String,
    /// The keys of each place, as `editor.shortcut.set` takes them; empty: none.
    #[reflect(trusted)]
    pub keys: Vec<String>,
    /// The same as the menus write them: the keys of the flight, read by their place, by the sign
    /// they type on the keyboard of the person (`Z` for `W` on a French one).
    #[reflect(trusted)]
    pub shown: Vec<String>,
    /// Whether a person gave one of its places other keys than the profile's.
    pub given: bool,
}

/// The shortcut of every action a key plays.
#[t3dd_command::command_result]
#[reflect(name = "editor.shortcut_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShortcutList {
    /// Each, in the order of the page of the shortcuts.
    pub shortcuts: Vec<ShortcutRow>,
}

/// An action a key plays, by its name ([`binding_name`]), a place of its shortcut,
/// and the keys that place is given, written as the page writes them (`⇧⌘Z`, `P`, `Esc`; empty:
/// none); or, `default`, its keys by default given back (the keys then unread); or, `taken`, those
/// keys lost where they are its keys by default, given to another action: a profile of the
/// navigation that gives it others still does.
#[t3dd_command::command_args]
#[reflect(name = "editor.shortcut_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShortcutArgs {
    pub action: String,
    #[reflect(range(0..=LAST_SLOT))]
    pub slot: u32,
    pub keys: String,
    pub default: bool,
    pub taken: bool,
}

/// Fixed (format): the name of the window of settings in the list of what is not built yet.
pub(crate) const UNBUILT_SETTINGS_PANEL: &str = "Settings";

/// A field the editor shows but cannot apply yet (`unbuilt`).
#[t3dd_command::command_result]
#[reflect(name = "editor.unbuilt_field", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnbuiltField {
    /// Its panel.
    #[reflect(trusted)]
    pub panel: String,
    /// Its section, in English.
    #[reflect(trusted)]
    pub section: String,
    /// Its name, in English.
    #[reflect(trusted)]
    pub field: String,
}

/// Every field the editor shows but cannot apply yet, and their count.
#[t3dd_command::command_result]
#[reflect(name = "editor.unbuilt_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnbuiltList {
    /// How many.
    pub count: u32,
    /// Each, by panel and section.
    pub fields: Vec<UnbuiltField>,
}

/// What the editor shows and holds now, as `editor.state.get` reads it (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md
/// §9, « Ce que le pas 3 ajoute »): the entity chosen, the tool of the mouse, the document in
/// front, the way the readout counts, the window of settings with its page, its search and its
/// line.
#[t3dd_command::command_result]
#[reflect(name = "editor.state", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditorState {
    /// Whether an entity is chosen.
    pub chosen: bool,
    /// How many are; `editor.entity.list` says which.
    pub chosen_count: u32,
    /// The index of the entity chosen; 0 when none is.
    pub chosen_index: u32,
    /// Its generation; 0 when none is.
    pub chosen_generation: u32,
    /// The tool of the mouse in the view, as `editor.tool.set` takes it: `choose`, `move`,
    /// `rotate` or `scale`.
    #[reflect(trusted)]
    pub tool: String,
    /// Whether its gestures go by the steps of the bar of the view (`editor.snapping.set`).
    pub snapping: bool,
    /// Whether the person walks in the view, the pointer held (`editor.camera_walk.set`).
    pub walking: bool,
    /// The document in front, by its name; `calibrator` when the tab of the calibrator is in
    /// front; empty for the welcome (no document open).
    pub document: String,
    /// Its place, as `editor.document.open` takes it: among the documents of the project, or, for
    /// the calibrator, the place that follows them; 0, and `document` empty, for the welcome.
    pub document_rank: u32,
    /// How the readout of the header counts: `image` or `period`.
    #[reflect(trusted)]
    pub readout: String,
    /// Whether the window of settings is open.
    pub settings_open: bool,
    /// The page the window of settings was last asked to show, by its name; empty when none was.
    #[reflect(trusted)]
    pub settings_page: String,
    /// The words of its search last asked; empty when none were.
    pub settings_search: String,
    /// The line it was last asked to go to, by the name of its setting; empty when none was.
    pub settings_line: String,
    /// Why the engine does not draw the 3D view, and what comes of it, as the view says it over
    /// itself; empty while it draws it, or is not to.
    pub view_undrawn: String,
    /// The writings no font has letters of, a box standing in the place of each, by their names in
    /// Unicode with the first letter that lacked (`Thai (U+0E01), Hebrew (U+05D0)`), then what to
    /// do, as the view says it; empty while every letter drawn has a font.
    #[reflect(trusted)]
    pub letters_lacking: String,
}

/// The codes the commands of the editor refuse with.
pub(crate) mod codes {
    t3dd_base::error_codes! {
        /// The swarm already has the most boxes, or the fewest.
        pub AT_BOUND = "editor.at_bound";
        /// A world is being made: one at a time.
        pub MAKING = "editor.making";
        /// Another project is being opened: one at a time.
        pub CHANGING_PROJECT = "editor.changing_project";
        /// No project is open: the call needs one.
        pub NO_PROJECT = "editor.no_project";
        /// No entity is chosen.
        pub NONE_CHOSEN = "editor.none_chosen";
        /// More entities to choose than a selection holds (`editor.chosen_most`).
        pub TOO_MANY_CHOSEN = "editor.too_many_chosen";
        /// Nothing to undo.
        pub NOTHING_TO_UNDO = "editor.nothing_to_undo";
        /// Nothing to redo.
        pub NOTHING_TO_REDO = "editor.nothing_to_redo";
        /// The document in front keeps no history to undo or redo: the welcome, or a document
        /// the engine does not edit yet.
        pub NO_HISTORY = "editor.no_history";
        /// A flight of the camera given no way to go: forward, right and up all naught.
        pub NO_WAY = "editor.no_way";
        /// A move of the camera farther than `editor.camera.travel_most_m` allows now.
        pub TOO_FAR = "editor.too_far";
        /// The entity named is gone.
        pub GONE = "editor.gone";
        /// The entity has no shape to move or colour.
        pub NO_SHAPE = "editor.no_shape";
        /// The value does not fit the setting named.
        pub SETTING_REFUSED = "editor.setting_refused";
        /// No setting has the name given.
        pub SETTING_UNKNOWN = "editor.setting_unknown";
        /// A name given is empty (spaces alone count as none), or no more names can be kept.
        pub NO_NAME = "editor.no_name";
        /// Nothing has the number given: a module, a branch of folders, a part of the scene.
        pub UNKNOWN = "editor.unknown";
        /// A panel moved to a window of its own needs a place and a size, finite, the size above
        /// zero.
        pub BAD_FRAME = "editor.bad_frame";
        /// The keys given write no combination a shortcut plays: none a key pressed makes, or one
        /// a row of the menus of the system keeps; or keys given with their default.
        pub BAD_KEYS = "editor.bad_keys";
        /// A size a handle between two zones does not take: not a number, a column narrower than
        /// `editor.chart.column_least`, a share outside `editor.chart.split_least` and
        /// `split_most`.
        pub BAD_SIZE = "editor.bad_size";
        /// Nothing has the name given: a field, a page or a line of the settings, an action a
        /// key plays.
        pub UNKNOWN_NAME = "editor.unknown_name";
        /// A list the editor keeps holds its most already: the collections of the file browser
        /// (`editor.collections_most`).
        pub FULL = "editor.full";
        /// No view of the calibrator has the number given.
        pub NO_VIEW = "editor.no_view";
        /// The layout of the calibrator asked holds fewer panes than its views in panes, or its
        /// four panes are taken.
        pub TOO_FEW_PANES = "editor.too_few_panes";
        /// A project said read that the window did not read: only the window says a folder it read
        /// is opened (`editor.project.open` with `opened`).
        pub NOT_READ = "editor.not_read";
        /// A file named as a scene does not end as one (`.scene.toml`).
        pub NOT_A_SCENE = "editor.not_a_scene";
        /// The scene has no file yet: it is saved under a name (`editor.scene.save_as`).
        pub NO_FILE = "editor.no_file";
        /// The scene has changes not saved, and the call did not ask to forget them (`discard`).
        pub UNSAVED = "editor.unsaved";
        /// A file of a scene out of the folder of the project open (`..` resolved; the thread of
        /// the files follows the links too).
        pub OUTSIDE_PROJECT = "editor.outside_project";
        /// The engine of the project shown has work under way (an import, a preparation), and the
        /// call did not ask to stop it (`stop_work`).
        pub WORK_UNDER_WAY = "editor.work_under_way";
        /// The scene could not be written, asked while the editor closes: told to the caller, who
        /// has no log left to read.
        pub NOT_WRITTEN = "editor.not_written";
        /// The engine has not the module yet: its switch in the window of the modules turns
        /// nothing.
        pub MODULE_ABSENT = "editor.module_absent";
        /// The engine does not draw the part of the scene yet: its switch turns nothing.
        pub PART_ABSENT = "editor.part_absent";
        /// No rescue copy of a scene of the project is offered.
        pub NO_RESCUE = "editor.no_rescue";
    }

    /// The codes a write of a line of example answers with: no such line (or a setting of the
    /// engine, written by its host), a value that does not fit.
    pub(crate) static SETTING: &[&t3dd_base::ErrorCode] = &[&SETTING_UNKNOWN, &SETTING_REFUSED];
}

/// What the person reads of a refusal with `code`, when the editor has words for it.
pub(crate) fn refusal_label(code: t3dd_base::ErrorCode) -> Option<Label> {
    let mut known = REFUSALS.iter();
    known
        .find(|(known, _)| **known == code)
        .map(|(_, label)| *label)
}

/// Every code of the editor and the words the log writes for it.
static REFUSALS: &[(&t3dd_base::ErrorCode, Label)] = &[
    (&codes::BAD_KEYS, Label::RefusedKeys),
    (&codes::NO_WAY, Label::RefusedNoWay),
    (&codes::TOO_FAR, Label::RefusedTooFar),
    (&codes::AT_BOUND, Label::RefusedMost),
    (&codes::MAKING, Label::RefusedMaking),
    (&codes::NONE_CHOSEN, Label::RefusedNoneChosen),
    (&codes::TOO_MANY_CHOSEN, Label::RefusedTooManyChosen),
    (&codes::NOTHING_TO_UNDO, Label::RefusedNothingToUndo),
    (&codes::NOTHING_TO_REDO, Label::RefusedNothingToRedo),
    (&codes::NO_HISTORY, Label::RefusedNoHistory),
    (&codes::GONE, Label::RefusedGone),
    (&codes::NO_SHAPE, Label::RefusedNotMovable),
    (&codes::SETTING_REFUSED, Label::RefusedSetting),
    (&codes::SETTING_UNKNOWN, Label::RefusedSettingUnknown),
    (&codes::NO_NAME, Label::RefusedNoName),
    (&codes::UNKNOWN, Label::RefusedUnknown),
    (&codes::BAD_FRAME, Label::RefusedFrame),
    (&codes::BAD_SIZE, Label::RefusedSize),
    (&codes::UNKNOWN_NAME, Label::RefusedUnknownName),
    (&codes::FULL, Label::RefusedFull),
    (&codes::NOT_READ, Label::RefusedNotRead),
    (&codes::NO_VIEW, Label::RefusedNoView),
    (&codes::TOO_FEW_PANES, Label::RefusedTooFewPanes),
    (&codes::NOT_A_SCENE, Label::RefusedNotAScene),
    (&codes::NO_FILE, Label::RefusedNoFile),
    (&codes::UNSAVED, Label::RefusedUnsaved),
    (&codes::OUTSIDE_PROJECT, Label::RefusedOutsideProject),
    (&codes::CHANGING_PROJECT, Label::RefusedChangingProject),
    (&codes::WORK_UNDER_WAY, Label::RefusedWorkUnderWay),
    (&codes::NO_PROJECT, Label::RefusedNoProject),
    (&codes::NOT_WRITTEN, Label::RefusedNotWritten),
    (&codes::NO_RESCUE, Label::RefusedNoRescue),
    (
        &t3dd_command::codes::UNKNOWN_COPY,
        Label::RefusedUnknownCopy,
    ),
    (&t3dd_command::codes::CONFLICT, Label::RefusedConflict),
    (&codes::MODULE_ABSENT, Label::RefusedModuleAbsent),
    (&codes::PART_ABSENT, Label::RefusedPartAbsent),
    (&project::NAME_INVALID, Label::RefusedProjectName),
    (&project::ALREADY_EXISTS, Label::RefusedProjectTaken),
    (&project::NO_FOLDER, Label::RefusedProjectNoFolder),
    (&project::PATH_TOO_LONG, Label::RefusedProjectPathLong),
    (&project::DISK_FULL, Label::RefusedDiskFull),
    (&project::NOT_WRITABLE, Label::RefusedNotWritable),
];

/// The commands of the editor.
#[t3dd_command::command_set(module = "editor")]
pub mod commands {
    use std::time::Duration;

    use t3dd_command::{
        Applied, CommandError, ControlCtx, DestroyCtx, HandlerResult, ImageAnswer, JobCtx, JobStep,
        NoArgs, NoResult, ObserveCtx, Plan, Prepared, WorldAccess,
    };
    use t3dd_ecs::EntityHandle;
    use t3dd_math::Vec3;
    use t3dd_project_settings::{NewProject, StartScene};

    use super::{
        BranchArgs, CameraArgs, CaptureArgs, CaptureWhat, ColourArgs, ColourShownArgs,
        DocumentArgs, EditorState, EntityArgs, FilterArgs, FlyArgs, FoldArgs, LayoutSizeArgs,
        LogFilterArgs, LookArgs, McpConfigState, ModuleArgs, MoveArgs, NameArgs, NavigationList,
        ObjectArgs, ObjectMakeArgs, ObjectState, PanelArgs, PanelMoveArgs, PartArgs, PlaceArgs,
        PointArgs, RowArgs, ScrollArgs, SettingArgs, SettingNameArgs, ShortcutArgs, ShortcutList,
        ShowArgs, SlideArgs, SpeedArgs, SwitchArgs, TabArgs, UnbuiltField, UnbuiltList, WindowArgs,
        Writ, codes, mcp_config,
    };
    use super::{
        CalibratorLayoutArgs, CalibratorSplitArgs, CalibratorStatus, DebugMenu, DebugRow,
        TestSceneOpenArgs, ViewArgs, ViewCloseArgs, ViewMoveArgs, ViewResult, ViewSettingsArgs,
        ViewStatus, WindowGetArgs, WindowPartArgs, WindowPartState, WindowState, WindowsState,
    };
    use super::{
        ChangeArgs, FieldArgs, FilesViewArgs, FolderArgs, NamedArgs, ProjectArgs,
        ProjectChangeState, ProjectCloseArgs, ProjectCreateArgs, ProjectListArgs, ProjectListed,
        ProjectNextArgs, ProjectsListed, RankResult, SceneSavingArgs, SettingsOpenArgs,
        ViewToolArgs,
    };
    use super::{
        CloseArgs, RescueArgs, RescueKept, RescueOffer, SceneOpenArgs, ScenePathArgs, SceneSaving,
        SceneState, TabCloseArgs, project,
    };
    use super::{DebugImage, DebugLine, DebugSetArgs, DebugState, DebugStep};
    use super::{
        RotationArgs, ScaleArgs, ToolArgs, ToolChoice, TurnAroundArgs, ViewSideArgs, WithinArgs,
    };
    use crate::display::CaptureWait;
    use crate::engine_settings::Refusal;
    use crate::history::Edit;
    use crate::history::Edits;
    use crate::pose::{Pose, PoseWay};
    use crate::session::{PanelId, PanelZone, Session, WindowKind};
    use crate::settings::EditorSettings;
    use crate::swarm::{BASE_ENTITIES, EntityKind, EntityValues};
    use crate::window_said::PartRefusal;

    /// The session the commands play on; its absence is a fault of the host, answered with the
    /// engine's general code.
    fn session<'a>(ctx: &'a mut ControlCtx<'_>) -> Result<&'a mut Session, CommandError> {
        session_in(ctx.world()?)
    }

    /// The proof that a write of what the editor keeps is the application of a command: made
    /// here, by the handlers, alone.
    fn writ() -> Writ {
        Writ(())
    }

    /// The session in `world`, the world of a command of any class ([`session`]).
    fn session_in(world: &mut dyn WorldAccess) -> Result<&mut Session, CommandError> {
        world
            .as_any_mut()
            .downcast_mut::<Session>()
            .ok_or_else(session_missing)
    }

    /// The refusal of a world that holds no session of the editor.
    fn session_missing() -> CommandError {
        refuse(
            &t3dd_command::codes::INTERNAL,
            t3dd_base::message!("the session of the editor is missing"),
        )
    }

    /// A refusal of `code`, saying `what`.
    fn refuse(code: &t3dd_base::ErrorCode, what: t3dd_base::ErrorMessage) -> CommandError {
        CommandError::new(*code, what)
    }

    /// Refuses a move of the camera of which one distance, `distances`, is farther than
    /// `editor.camera.travel_most_m` allows now, saying how far it may go.
    fn within_travel(session: &Session, distances: &[f32]) -> Result<(), CommandError> {
        let most = session.settings.followed().camera.now().travel_most_m;
        match distances
            .iter()
            .find(|distance| f64::from(distance.abs()) > most)
        {
            Some(distance) => Err(refuse(
                &codes::TOO_FAR,
                t3dd_base::message!(
                    "{distance} metres is farther than the camera goes at once, up to {most} \
                     metres (editor.camera.travel_most_m)",
                    distance = distance,
                    most = most
                ),
            )),
            None => Ok(()),
        }
    }

    /// The refusal of an entity named that is gone.
    fn entity_gone() -> CommandError {
        refuse(&codes::GONE, t3dd_base::message!("the entity is gone"))
    }

    /// Points the camera at `entity`: its middle, from the side it looked from, as near as its
    /// whole box stays in view; refused for an entity gone.
    fn frame_entity(session: &mut Session, entity: EntityHandle) -> Result<(), CommandError> {
        let values = session.swarm.read(entity).ok_or_else(entity_gone)?;
        session
            .editor
            .camera
            .frame(values.position.at, values.stands().half);
        Ok(())
    }

    /// The handle `args` names.
    fn handle(args: &EntityArgs) -> Result<EntityHandle, CommandError> {
        let generation = std::num::NonZeroU32::new(args.generation).ok_or_else(|| {
            refuse(
                &codes::GONE,
                t3dd_base::message!("a generation of zero names no entity"),
            )
        })?;
        Ok(EntityHandle::from_raw(t3dd_base::RawHandle::new(
            args.index, generation,
        )))
    }

    /// A world is being made, or asked earlier in the same image: no edit until it is ready
    /// ([`crate::session::Editor::edits_refused`]).
    /// First of all, a project is open: there is nothing to edit without one.
    fn not_making(editor: &crate::session::Editor) -> Result<(), CommandError> {
        project_open_now(editor)?;
        no_world_made(editor)
    }

    /// A project is open; refused (`editor.no_project`) otherwise, whatever the call needs of it.
    fn project_open_now(editor: &crate::session::Editor) -> Result<(), CommandError> {
        if editor.change.closed() {
            return Err(refuse(
                &codes::NO_PROJECT,
                t3dd_base::message!(
                    "no project is open: `editor.project.list` gives those opened before, \
                     `editor.project.open` opens one"
                ),
            ));
        }
        Ok(())
    }

    /// No world is being made ([`not_making`]), a project open or not.
    fn no_world_made(editor: &crate::session::Editor) -> Result<(), CommandError> {
        if editor.edits_refused().is_some() {
            return Err(refuse(
                &codes::MAKING,
                t3dd_base::message!("a world is being made"),
            ));
        }
        Ok(())
    }

    /// The entity `entity` names and the session, for an edit: refused for a handle that names no
    /// entity, then while a world is made.
    fn editable<'a>(
        entity: &EntityArgs,
        ctx: &'a mut ControlCtx<'_>,
    ) -> Result<(EntityHandle, &'a mut Session), CommandError> {
        let entity = handle(entity)?;
        let session = session(ctx)?;
        not_making(&session.editor)?;
        Ok((entity, session))
    }

    /// Plays `edit`, an edit of the scene, and names `editor.edit.undo` in its answer when it made a
    /// step of undo, or changed the one of a gesture.
    fn stepped(
        ctx: &mut ControlCtx<'_>,
        edit: impl FnOnce(&mut ControlCtx<'_>) -> Result<NoResult, CommandError>,
    ) -> Result<NoResult, CommandError> {
        let next = session(ctx)?.editor.history.next_stamp();
        let answer = edit(ctx)?;
        if session(ctx)?.editor.history.stepped_since(next) {
            ctx.site().undone_by(EditUndoCommand::NAME, &NoArgs {});
        }
        Ok(answer)
    }

    /// Says what shows again the scene a call left: `back`, or nothing once it `forgot` changes
    /// not saved.
    fn scene_left(
        ctx: &mut ControlCtx<'_>,
        forgot: bool,
        back: Option<(&'static str, &dyn t3dd_reflect::Reflect)>,
    ) {
        if forgot {
            let lost = t3dd_base::message!("the changes not saved of the scene");
            ctx.site().not_undone(lost.to_string(), true);
        } else if let Some((command, args)) = back {
            ctx.site().undone_by(command, args);
        }
    }

    /// The call that opens the project of `folder` again.
    fn reopening(folder: &std::path::Path) -> ProjectArgs {
        ProjectArgs {
            folder: folder.display().to_string(),
            ..ProjectArgs::default()
        }
    }

    /// Says how a call that opens the project of `folder` is undone: the one shown before, `left`,
    /// opens again, unless its changes not saved were forgotten.
    fn project_left(
        ctx: &mut ControlCtx<'_>,
        (left, forgot): (Option<std::path::PathBuf>, bool),
        folder: &str,
    ) {
        let left = left.filter(|left| !same_folder(left, std::path::Path::new(folder)));
        let back = left.as_deref().map(reopening);
        scene_left(
            ctx,
            forgot,
            back.as_ref()
                .map(|back| (ProjectOpenCommand::NAME, back as &dyn t3dd_reflect::Reflect)),
        );
    }

    /// The folder of the project shown, and whether opening another one forgets changes not saved:
    /// none is when it is `kept` in a tab.
    fn project_shown(
        editor: &crate::session::Editor,
        kept: bool,
    ) -> (Option<std::path::PathBuf>, bool) {
        let shown = (!editor.change.closed()).then(|| editor.scene.project.clone());
        (shown, !kept && editor.history.unsaved())
    }

    /// The author of the call: the interface, or a program linked, each its own. The history keeps
    /// the gesture of one whole while another edits the scene.
    fn author(ctx: &mut ControlCtx<'_>) -> t3dd_command::SourceId {
        ctx.site().invocation().source
    }

    /// The entity chosen: refused (`editor.none_chosen`) when none is.
    fn chosen_or_refused(editor: &crate::session::Editor) -> Result<EntityHandle, CommandError> {
        editor
            .kept()
            .selection
            .lead()
            .ok_or_else(|| refuse(&codes::NONE_CHOSEN, t3dd_base::message!("no entity chosen")))
    }

    /// The entity `args` names, its colour now and the colour `args` gives it: refused while a
    /// world is made, for an entity gone, or for one without a shape.
    fn recolouring(
        session: &mut Session,
        args: &ColourArgs,
    ) -> Result<(EntityHandle, crate::swarm::Tint, crate::swarm::Tint), CommandError> {
        not_making(&session.editor)?;
        let entity = handle(&args.entity)?;
        let values = session.swarm.read(entity).ok_or_else(entity_gone)?;
        if !EntityKind::of(values.kind).has_shape() {
            return Err(refuse(
                &codes::NO_SHAPE,
                t3dd_base::message!("the entity has no shape"),
            ));
        }
        let channel = |value: u32| u8::try_from(value).unwrap_or(u8::MAX);
        let to = crate::swarm::Tint {
            red: channel(args.red),
            green: channel(args.green),
            blue: channel(args.blue),
        };
        Ok((entity, values.tint, to))
    }

    /// Nothing to plan beyond the call itself: the editor plans no dry run.
    fn nothing<A>(_args: &A) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// The boxes of the world asked by more boxes (`more`) or fewer, with `session` as it stands:
    /// ten times more by default (`editor.growth`), up to `editor.most_boxes`, or ten times
    /// fewer, none below the first size. Refused while a world is being made, and at the bound
    /// already. **The one rule** the commands and the caller that validates what is typed before
    /// a world is called read ([`super::Action::asks_world`]).
    pub(crate) fn boxes_asked(session: &Session, more: bool) -> Result<u64, CommandError> {
        not_making(&session.editor)?;
        let EditorSettings {
            most_boxes, growth, ..
        } = *session.settings.editor();
        let boxes = session.swarm.swarm();
        if more {
            if boxes >= most_boxes {
                return Err(refuse(
                    &codes::AT_BOUND,
                    t3dd_base::message!("the swarm has the most boxes already"),
                ));
            }
            let asked = if boxes == 0 {
                BASE_ENTITIES
            } else {
                boxes.saturating_mul(growth)
            };
            return Ok(asked.min(most_boxes));
        }
        if boxes == 0 {
            return Err(refuse(
                &codes::AT_BOUND,
                t3dd_base::message!("the swarm has no box"),
            ));
        }
        Ok(if boxes <= BASE_ENTITIES {
            0
        } else {
            boxes / growth
        })
    }

    /// The world paused when `paused`, moving again otherwise; nothing changes when it is so.
    fn paused_at(ctx: &mut ControlCtx<'_>, paused: bool) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        if session.swarm.paused() != paused {
            session.swarm.toggle_pause();
        }
        Ok(NoResult::default())
    }

    /// Stop the world: what moves stays where it is.
    #[command(name = "editor.world.pause", effect = control, example(args = "{}"))]
    pub(crate) fn pause(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        paused_at(ctx, true)
    }
    #[plan]
    fn pause_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// List the fields not developed yet.
    ///
    /// Every field the editor shows but cannot apply yet (`unbuilt`), by panel and section, and
    /// their count; in the window of settings, each line greyed with what it says, the settings of
    /// the engine the editor does not apply yet among them (read from the session, at the
    /// boundary).
    #[command(name = "editor.unbuilt.list", effect = observe, example(args = "{}"))]
    pub(crate) fn unbuilt_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<UnbuiltList, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let english = crate::labels::Language::English;
        // The window of settings: the choices the engine has not yet, the lines with nothing to
        // act on yet, each with what it says.
        let settings = crate::config::BLOCKED_CHOICES
            .iter()
            .map(|(setting, _, said)| (*setting, said.text(english)))
            .chain(crate::config::GREYED_LINES.iter().map(|(line, why)| {
                let setting = crate::sample_data::Samples::rank(line)
                    .and_then(crate::sample_data::Samples::setting_of)
                    .unwrap_or(line);
                (setting, why.text(english))
            }))
            .chain(
                session
                    .settings
                    .all_greyed()
                    .map(|(setting, why)| (setting, why.text(english))),
            )
            .map(|(section, field)| (super::UNBUILT_SETTINGS_PANEL.to_owned(), section, field));
        let fields: Vec<UnbuiltField> = crate::panels::unbuilt_fields(english)
            .map(|(panel, section, field)| (format!("{panel:?}"), section, field))
            .chain(settings)
            .map(|(panel, section, field)| UnbuiltField {
                panel,
                section: section.to_owned(),
                field: field.to_owned(),
            })
            .collect();
        Ok(UnbuiltList {
            count: t3dd_base::saturated_u32(fields.len()),
            fields,
        })
    }

    /// What the editor shows and holds now.
    ///
    /// The entity chosen, the tool of the mouse, the document in front, the way the readout
    /// counts, the window of settings, its page, its search and its line.
    #[command(name = "editor.state.get", effect = observe, example(args = "{}"))]
    pub(crate) fn state_get(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<EditorState, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let kept = session.editor.kept();
        let (chosen_index, chosen_generation) = kept.selection.lead().map_or((0, 0), |entity| {
            let args = super::entity_args(entity);
            (args.index, args.generation)
        });
        let shown = kept.documents.shown();
        let readout = crate::readout::ReadoutMode::NAMED
            .iter()
            .find(|(mode, _)| *mode == kept.readout)
            .map_or("", |(_, name)| *name);
        let view = &kept.settings_view;
        Ok(EditorState {
            chosen: kept.selection.lead().is_some(),
            chosen_count: t3dd_base::saturated_u32(kept.selection.all().len()),
            chosen_index,
            chosen_generation,
            tool: ToolChoice::name(kept.tool).to_owned(),
            snapping: kept.snapping,
            walking: session.editor.walking,
            document: shown.and_then(document_name).unwrap_or_default().to_owned(),
            document_rank: shown.map_or(0, t3dd_base::saturated_u32),
            readout: readout.to_owned(),
            settings_open: kept.settings_open,
            settings_page: view.page.map_or_else(String::new, |page| {
                crate::config::page_name(page).to_owned()
            }),
            settings_search: view.search.clone().unwrap_or_default(),
            settings_line: view.name.clone().unwrap_or_default(),
            view_undrawn: session.editor.view_undrawn.clone(),
            letters_lacking: session.editor.letters_lacking.clone(),
        })
    }

    /// Start the world again.
    #[command(name = "editor.world.resume", effect = control, example(args = "{}"))]
    pub(crate) fn resume(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        paused_at(ctx, false)
    }
    #[plan]
    fn resume_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// More boxes in the swarm, made on a thread of their own.
    ///
    /// Ten times more by default (`editor.growth`), up to `editor.most_boxes`; refused at that
    /// size, or past it.
    #[command(name = "editor.swarm.add", effect = control, undone_by(command = "editor.swarm.remove", while = "no box was changed, and no object removed"),
              errors(codes::MAKING, codes::AT_BOUND),
              example(args = "{}"))]
    pub(crate) fn swarm_add(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        swarm_asked(true, ctx)
    }
    #[plan]
    fn swarm_add_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        swarm_plan(true, ctx)
    }

    /// Fewer boxes in the swarm, ten times fewer by default (`editor.growth`); none below the
    /// first size.
    #[command(name = "editor.swarm.remove", effect = control, undone_by(command = "editor.swarm.add", while = "no box was changed, and no object removed"),
              errors(codes::MAKING, codes::AT_BOUND),
              example(args = "{}"))]
    pub(crate) fn swarm_remove(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        swarm_asked(false, ctx)
    }
    #[plan]
    fn swarm_remove_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        swarm_plan(false, ctx)
    }

    /// Asks a swarm of more boxes (`more`) or of fewer, and says that the other command takes it back,
    /// unless a change of a box, or the way back to an object removed, is lost with it.
    fn swarm_asked(more: bool, ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        session.editor.asked_world = Some(boxes_asked(session, more)?);
        let swarm = &session.swarm;
        let forgets = (session.editor.history).forgets_without(|entity| swarm.carries_over(entity));
        if forgets || (swarm.swarm() > 0 && swarm.changes() > 0) {
            let lost = t3dd_base::message!(
                "the changes made to the boxes of the swarm, and the way back to the objects removed"
            );
            ctx.site().not_undone(lost.to_string(), false);
        } else {
            let back = if more {
                SwarmRemoveCommand::NAME
            } else {
                SwarmAddCommand::NAME
            };
            ctx.site().undone_by(back, &NoArgs {});
        }
        Ok(NoResult::default())
    }

    /// What more boxes (`more`) or fewer would do: the swarm is made again, and what is kept to undo of
    /// anything but the objects of the scene is lost. The gate, which has no session, says it with a
    /// condition; so does a session whose steps to undo no longer reach every change of a box.
    fn swarm_plan(more: bool, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let loss = t3dd_base::message!(
            "the changes made to its boxes, and the way back to the objects removed, are lost: \
             this cannot be undone"
        )
        .to_string();
        let if_changed = format!("if one of its boxes was changed, or an object removed, {loss}");
        let Some(session) = observed(ctx) else {
            let made = t3dd_base::message!("the swarm is made again with another number of boxes");
            return Ok(losing(plan_of(made.to_string()), if_changed));
        };
        let boxes = boxes_asked(session, more)?;
        let made = t3dd_base::message!("the swarm is made again with {boxes} boxes", boxes = boxes);
        let plan = plan_of(made.to_string());
        let swarm = &session.swarm;
        let steps = &session.editor.history;
        Ok(
            if steps.forgets_without(|entity| swarm.carries_over(entity)) {
                losing(plan, loss)
            } else if swarm.swarm() > 0 && swarm.changes() > 0 {
                losing(plan, if_changed)
            } else {
                plan
            },
        )
    }

    /// Put the camera back where it started.
    #[command(name = "editor.camera.restore", effect = control, example(args = "{}"))]
    pub(crate) fn camera_restore(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.camera.restart();
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_restore_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Turn the camera around the scene, raise it, bring it closer.
    #[command(name = "editor.camera.move", effect = control,
              example(args = r#"{"across": 0.1, "up": 0.0, "closer": 0.0}"#))]
    pub(crate) fn camera_move(
        args: &CameraArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let camera = &mut session(ctx)?.editor.camera;
        camera.turn(args.across, args.up);
        camera.approach(args.closer);
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_move_plan(args: &CameraArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Turn the camera around a point, which stays where it is in the view.
    ///
    /// `editor.camera.move` turns it around what it looks at.
    #[command(name = "editor.camera.move_around", effect = control,
              example(args = r#"{"across": 0.1, "up": 0.0, "around": {"x": 1.0, "y": 0.5, "z": 0.0}}"#))]
    pub(crate) fn camera_around(
        args: &TurnAroundArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let around = Vec3::new(args.around.x, args.around.y, args.around.z);
        (session(ctx)?.editor.camera).turn_around(around, args.across, args.up);
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_around_plan(
        args: &TurnAroundArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Look at the same point from a side: front, back, right, left, top or bottom.
    #[command(name = "editor.camera_view.set", effect = control,
              example(args = r#"{"side": "top"}"#))]
    pub(crate) fn camera_view_set(
        args: &ViewSideArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.camera.face(args.side);
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_view_set_plan(
        args: &ViewSideArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Walk in the view with the pointer held, or stop.
    ///
    /// The mouse turns the head, the keys of the flight move, the wheel changes the speed. Escape
    /// or a button of the mouse ends it, and so does another window that has the keys, at once.
    #[command(name = "editor.camera_walk.set", effect = control,
              example(args = r#"{"on": true}"#))]
    pub(crate) fn camera_walk_set(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.walking = args.on;
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_walk_set_plan(
        args: &SwitchArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Turn the head of the camera where it stands, then walk it along the floor.
    ///
    /// `across` (to the left for more) and `up` in radians; `forward` in metres the way it looks,
    /// never up nor down (back when negative). What it looks at goes along.
    #[command(name = "editor.camera.move_head", effect = control, errors(codes::TOO_FAR),
              example(args = r#"{"across": 0.1, "up": 0.0, "forward": 1.0}"#))]
    pub(crate) fn camera_look(
        args: &LookArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        within_travel(session, &[args.forward])?;
        session
            .editor
            .camera
            .look(args.across, args.up, args.forward);
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_look_plan(args: &LookArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Fly the camera.
    ///
    /// `metres` along the sum of the ways given, each weighed from -1 to 1: `forward` where it
    /// looks, `right` to its right along the floor, `rise` straight up. What it looks at goes
    /// along. Refused with no way given (all three naught).
    #[command(name = "editor.camera.step", effect = control, errors(codes::NO_WAY, codes::TOO_FAR),
              example(args = r#"{"forward": 1.0, "right": 0.0, "rise": 0.0, "metres": 2.0}"#))]
    pub(crate) fn camera_fly(
        args: &FlyArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        if [args.forward, args.right, args.rise] == [0.0; crate::numbers::AXES] {
            return Err(refuse(
                &codes::NO_WAY,
                t3dd_base::message!("no way to fly: forward, right and up are naught"),
            ));
        }
        let session = session(ctx)?;
        within_travel(session, &[args.metres])?;
        session
            .editor
            .camera
            .fly((args.forward, args.right, args.rise), args.metres);
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_fly_plan(args: &FlyArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Slide the camera in the plane of its view, `right` and `up` metres, nothing turned.
    #[command(name = "editor.camera.move_across", effect = control, errors(codes::TOO_FAR),
              example(args = r#"{"right": 1.0, "up": 0.0}"#))]
    pub(crate) fn camera_slide(
        args: &SlideArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        within_travel(session, &[args.right, args.up])?;
        session.editor.camera.slide(args.right, args.up);
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_slide_plan(args: &SlideArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// The speed the camera flies and walks at, in metres a second.
    #[command(name = "editor.camera_speed.set", effect = control,
              example(args = r#"{"speed": 8.0}"#))]
    pub(crate) fn camera_speed_set(
        args: &SpeedArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.camera.set_speed(args.speed);
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_speed_set_plan(
        args: &SpeedArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Point the camera at an entity.
    ///
    /// It looks at its middle from the side it looked from, as near as its whole box stays in
    /// view; one with no shape, on where it stands.
    #[command(name = "editor.camera_target.set", effect = control, errors(codes::GONE),
              example(args = r#"{"index": 1, "generation": 1}"#))]
    pub(crate) fn camera_target_set(
        args: &EntityArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let entity = handle(args)?;
        frame_entity(session(ctx)?, entity)?;
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_target_set_plan(
        args: &EntityArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Point the camera at what is chosen, as `editor.camera_target.set` points it at one entity.
    #[command(name = "editor.camera_target.set_chosen", effect = control,
              errors(codes::NONE_CHOSEN, codes::GONE),
              example(args = "{}"))]
    pub(crate) fn camera_target_set_chosen(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        chosen_or_refused(&session.editor)?;
        // One alone, as `editor.camera_target.set` frames it, however it is turned.
        if let [entity] = *session.editor.kept().selection.all() {
            return frame_entity(session, entity).map(|()| NoResult::default());
        }
        // The box that holds them all.
        let boxes = session
            .editor
            .kept()
            .selection
            .all()
            .iter()
            .filter_map(|entity| {
                let values = session.swarm.look(*entity)?;
                let (at, half) = (values.position.at, values.stands().reach());
                Some((at - half, at + half))
            });
        let (least, most) = boxes
            .reduce(|(least, most), (low, high)| (least.min(low), most.max(high)))
            .ok_or_else(entity_gone)?;
        let half = (most - least) / crate::numbers::TWICE_F32;
        session.editor.camera.frame(least + half, half);
        Ok(NoResult::default())
    }
    #[plan]
    fn camera_target_set_chosen_plan(
        args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Close the editor.
    ///
    /// Refused while the scene has changes not saved (`editor.unsaved`), unless `discard` asks to
    /// forget them: a person agrees to it first, asked by the window or, called by a program, by its
    /// alert. A saving asked before is waited for: refused
    /// by the disk, the editor stays open and its log says why. `unwaited` closes without waiting
    /// for it, for a disk that answers no more: the saving may be lost, and its changes, not saved
    /// yet, ask for `discard` too. The changes of the projects open in tabs count as those of the scene
    /// shown. `editor.app.cancel_close` gives up a close that waits.
    #[command(name = "editor.app.close", effect = control, undone_by(command = "editor.app.cancel_close", while = "no change not saved was forgotten"),
              errors(codes::UNSAVED),
              example(args = "{}"))]
    pub(crate) fn app_close(
        args: &CloseArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let by = ctx.site().invocation();
        let discard = Discard::called(args.discard, ctx);
        let editor = &mut session(ctx)?.editor;
        kept_or_forgotten(editor, discard)?;
        tabs_kept_or_forgotten(editor, discard)?;
        editor.close = Some(crate::closing::CloseCall {
            by,
            forgets: args.discard.then(|| editor.history.point()),
            unwaited: args.unwaited,
        });
        let forgot = crate::tabs::unsaved_state(editor).is_some();
        scene_left(ctx, forgot, Some((AppCancelCloseCommand::NAME, &NoArgs {})));
        Ok(NoResult::default())
    }
    #[plan]
    fn app_close_plan(args: &CloseArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        if let Some(session) = observed(ctx) {
            let discard = Discard::planned(args.discard);
            kept_or_forgotten(&session.editor, discard)?;
            tabs_kept_or_forgotten(&session.editor, discard)?;
        }
        let plan = plan_of(t3dd_base::message!("the editor closes").to_string());
        Ok(saying_the_loss(plan, (args.discard, Some(true)), ctx))
    }

    /// Give up the close of the editor.
    ///
    /// A close asked waits for the savings under way: the editor stays open, they go on.
    #[command(name = "editor.app.cancel_close", effect = control, example(args = "{}"))]
    pub(crate) fn app_cancel_close(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        editor.close = None;
        editor.close_given_up = true;
        editor.tabs.keep_all();
        Ok(NoResult::default())
    }
    #[plan]
    fn app_cancel_close_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Whether closing the tab `tab` closes the scene: the one rule the window asks by before it
    /// closes it, and its command refuses by.
    pub(crate) fn closes_scene(editor: &crate::session::Editor, tab: u32) -> bool {
        editor
            .kept()
            .documents
            .document(usize::try_from(tab).unwrap_or(usize::MAX))
            == Some(crate::documents::SCENE)
    }

    /// Whether closing the tab `tab` forgets the changes of the scene not saved, its file
    /// then read again: refused when it closes the scene with changes not saved and no `discard`
    /// (`editor.unsaved`), or with `discard` while a world is made (`editor.making`). The one
    /// check of the command and of its plan.
    fn forgets_the_scene(
        editor: &crate::session::Editor,
        tab: u32,
        discard: Discard,
    ) -> Result<bool, CommandError> {
        if !closes_scene(editor, tab) {
            return Ok(false);
        }
        kept_or_forgotten(editor, discard)?;
        if !editor.history.unsaved() {
            return Ok(false);
        }
        not_making(editor)?;
        Ok(true)
    }

    /// Whether a call forgets the changes not saved of the scene (its `discard`).
    #[derive(Clone, Copy)]
    enum Discard {
        /// It keeps them.
        No,
        /// It forgets them, and may: a person agreed to it, or it is a plan, which loses nothing.
        Agreed,
        /// It forgets them, and nobody agreed: they were made after the gate let the call pass.
        Unasked,
    }

    impl Discard {
        /// That of a call made, as the gate let it pass.
        fn called(discard: bool, ctx: &ControlCtx<'_>) -> Self {
            let agreed = ctx.caller_grants().loss_agreed();
            match (discard, agreed) {
                (false, _) => Self::No,
                (true, true) => Self::Agreed,
                (true, false) => Self::Unasked,
            }
        }

        /// That of a plan.
        fn planned(discard: bool) -> Self {
            if discard { Self::Agreed } else { Self::No }
        }
    }

    /// The scene has no change not saved, or `discard` forgets them: the one check of what
    /// closes or replaces the scene; refused (`editor.unsaved`) otherwise.
    fn kept_or_forgotten(
        editor: &crate::session::Editor,
        discard: Discard,
    ) -> Result<(), CommandError> {
        if !editor.history.unsaved() {
            return Ok(());
        }
        may_forget(&editor.scene.name, discard)
    }

    /// The projects open in tabs not shown have no change not saved, or `discard` forgets them, or the
    /// person agreed to it; refused (`editor.unsaved`) otherwise, the scene named.
    fn tabs_kept_or_forgotten(
        editor: &crate::session::Editor,
        discard: Discard,
    ) -> Result<(), CommandError> {
        match editor.tabs.unsaved() {
            Some((_, place)) => may_forget(&place.editor.scene.name, discard),
            None => Ok(()),
        }
    }

    /// The changes not saved of the scene `name` may be forgotten, as `discard` says; refused
    /// (`editor.unsaved`) otherwise.
    fn may_forget(name: &str, discard: Discard) -> Result<(), CommandError> {
        let name = name.to_owned();
        match discard {
            Discard::Agreed => Ok(()),
            Discard::Unasked => Err(refuse(
                &codes::UNSAVED,
                t3dd_base::message!(
                    "the scene {name} was changed as this call came, and nobody agreed to lose \
                     that: nothing was done; save it, or call again with `discard` alone, out of a \
                     batch: a person is asked",
                    name = name
                ),
            )),
            Discard::No => Err(refuse(
                &codes::UNSAVED,
                t3dd_base::message!(
                    "the scene {name} has changes not saved: save it, or call again with \
                     `discard` to forget them",
                    name = name
                ),
            )),
        }
    }

    /// `plan`, that of a call which closes the scene, saying what is lost for good when its `discard`
    /// forgets changes not saved (DEC-270): the one place where such a command says it, to a dry run
    /// and to the person who agrees. `closes`, whether the call closes the scene (one with no change
    /// to lose may count as not closed); none at the gate, which knows that there is work to lose
    /// (`Grants::loss_agreed`) but not the scene.
    fn saying_the_loss(
        plan: Plan,
        (discard, closes): (bool, Option<bool>),
        ctx: &ObserveCtx<'_>,
    ) -> Plan {
        let unsaved = observed(ctx).map_or_else(
            || ctx.caller_grants().loss_agreed(),
            |session| crate::tabs::unsaved_state(&session.editor).is_some(),
        );
        if !(discard && unsaved && closes.unwrap_or(true)) {
            return plan;
        }
        let mut loss = t3dd_base::message!(
            "the changes not saved of the scene are lost: this cannot be undone"
        )
        .to_string();
        if closes.is_none() {
            loss = format!("if this closes the scene, {loss}");
        }
        losing(plan, loss)
    }

    /// `plan`, saying `loss`, what its call loses for good.
    fn losing(mut plan: Plan, loss: String) -> Plan {
        plan.summary = format!("{}; {loss}", plan.summary);
        plan.changes.push(loss);
        plan
    }

    /// The file `text` names, in the folder of the project when it is not absolute: refused
    /// (`editor.no_name`) when nothing is named.
    fn scene_path(
        scene: &crate::session::SceneDocument,
        text: &str,
    ) -> Result<std::path::PathBuf, CommandError> {
        let text = given(
            text,
            t3dd_base::message!("a file of a scene is named first"),
        )?;
        Ok(scene.project.join(text))
    }

    /// `path`, refused (`editor.not_a_scene`) when it does not end as a scene.
    fn a_scene(path: std::path::PathBuf) -> Result<std::path::PathBuf, CommandError> {
        if !crate::scene_file::is_scene(&path) {
            return Err(refuse(
                &codes::NOT_A_SCENE,
                t3dd_base::message!(
                    "{path} is not a scene: its name ends with {end}",
                    path = path.display().to_string(),
                    end = crate::scene_file::SCENE_EXTENSION
                ),
            ));
        }
        Ok(path)
    }

    /// The file `text` names to save into, the end of a scene added when it lacks: refused
    /// (`editor.no_name`) when it names a folder (`Scenes/`), no file.
    fn with_scene_end(
        scene: &crate::session::SceneDocument,
        text: &str,
    ) -> Result<std::path::PathBuf, CommandError> {
        let path = scene_path(scene, text)?;
        // The last element as written: empty (`Scenes/`), `.` or `..` names a folder.
        let last = text
            .trim()
            .rsplit(|end: char| end == '/' || std::path::is_separator(end))
            .next()
            .unwrap_or_default();
        let folder = matches!(last, "" | "." | "..");
        if folder || path.file_name().is_none() {
            return Err(refuse(
                &codes::NO_NAME,
                t3dd_base::message!(
                    "{path} names a folder: name the file of the scene",
                    path = path.display().to_string()
                ),
            ));
        }
        if crate::scene_file::is_scene(&path) {
            return Ok(path);
        }
        let mut named = path.into_os_string();
        named.push(crate::scene_file::SCENE_EXTENSION);
        Ok(std::path::PathBuf::from(named))
    }

    /// Open a file of a scene: its entities in the tree of the scene and in the view.
    ///
    /// `path` is read in the folder of the project when it is not absolute. The file is read off
    /// the images; once read, its world takes the place of the one shown, its history empty,
    /// nothing chosen; a file that cannot be read is refused in the log, the scene shown kept.
    /// Refused while the scene shown has changes not saved (`editor.unsaved`), unless `discard`
    /// asks to forget them: called by a program, a person agrees to it first, by every way in.
    /// Refused too for a file that does not end as a scene (`editor.not_a_scene`), and for one out of
    /// the folder of the project (`editor.outside_project`) unless `outside` asks for it: the person
    /// in front of the editor then says how it opens, alone or its folder as the project
    /// (asked each time, whatever `editor.project.outside_file` keeps for the files she chooses
    /// herself), and `editor.scene.get` says the scene shown.
    #[command(name = "editor.scene.open", effect = control, undone_by(command = "editor.scene.open", while = "no change not saved was forgotten"),
              errors(codes::NO_NAME, codes::NOT_A_SCENE, codes::UNSAVED, codes::MAKING, codes::OUTSIDE_PROJECT),
              example(args = r#"{"path": "Scenes/Main.scene.toml"}"#))]
    pub(crate) fn scene_open(
        args: &SceneOpenArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let discard = Discard::called(args.discard, ctx);
        let session = session(ctx)?;
        if let Some(outside) = outside_target(&session.editor, args)? {
            session.editor.outside_asked = Some(outside);
            return Ok(NoResult::default());
        }
        let path = open_target(&session.editor, &args.path, discard)?;
        let forgot = session.editor.history.unsaved();
        let back = scene_again(&session.editor, false);
        session.editor.scene.open_asked = Some(Some(path));
        session.editor.scene.forgetting = false;
        session
            .editor
            .kept_mut(writ())
            .documents
            .open_document(crate::documents::SCENE);
        scene_reopened(ctx, forgot, back);
        Ok(NoResult::default())
    }
    #[plan]
    fn scene_open_plan(args: &SceneOpenArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let path = match observed(ctx) {
            Some(session) => {
                if let Some(outside) = outside_target(&session.editor, args)? {
                    return Ok(plan_of(format!(
                        "the person is asked how the file {outside}, out of the project, opens",
                        outside = outside.display()
                    )));
                }
                let discard = Discard::planned(args.discard);
                let path = open_target(&session.editor, &args.path, discard)?;
                path.display().to_string()
            }
            None => args.path.clone(),
        };
        let plan = plan_of(format!("the scene {path} is read, then shown"));
        Ok(saying_the_loss(plan, (args.discard, Some(true)), ctx))
    }

    /// The call that opens again the scene shown; none for one that has no file. `discard`, that it
    /// forgets what is shown in its place.
    fn scene_again(editor: &crate::session::Editor, discard: bool) -> Option<SceneOpenArgs> {
        editor.scene.file.as_deref().map(|file| SceneOpenArgs {
            path: file.display().to_string(),
            discard,
            // Opened from out of the project, it is asked about again.
            outside: in_project(editor, file.to_path_buf()).is_err(),
        })
    }

    /// Says that `back` opens again the scene a call replaced ([`scene_left`]).
    fn scene_reopened(ctx: &mut ControlCtx<'_>, forgot: bool, back: Option<SceneOpenArgs>) {
        scene_left(
            ctx,
            forgot,
            back.as_ref()
                .map(|back| (SceneOpenCommand::NAME, back as &dyn t3dd_reflect::Reflect)),
        );
    }

    /// The file `args` names, when it lies out of the project and the person is to be asked about it:
    /// not one she already agreed to open alone.
    fn outside_target(
        editor: &crate::session::Editor,
        args: &SceneOpenArgs,
    ) -> Result<Option<std::path::PathBuf>, CommandError> {
        if !args.outside {
            return Ok(None);
        }
        not_making(editor)?;
        let path = resolved(&a_scene(scene_path(&editor.scene, &args.path)?)?);
        Ok(in_project(editor, path.clone()).is_err().then_some(path))
    }

    /// The file `editor.scene.open` reads, by its checks: refused while a world is made, for a
    /// file that is no scene, and while the scene has changes not saved and not forgotten.
    fn open_target(
        editor: &crate::session::Editor,
        path: &str,
        discard: Discard,
    ) -> Result<std::path::PathBuf, CommandError> {
        not_making(editor)?;
        let path = a_scene(scene_path(&editor.scene, path)?)?;
        let path = in_project(editor, path)?;
        kept_or_forgotten(editor, discard)?;
        Ok(path)
    }

    /// `path`, its `.` and `..` resolved by its words (no file read: a command runs on the thread
    /// of the images), refused (`editor.outside_project`) when it lies out of the folder of the
    /// project open; any path without a project. The thread of the files checks it again, its
    /// links followed.
    fn in_project(
        editor: &crate::session::Editor,
        path: std::path::PathBuf,
    ) -> Result<std::path::PathBuf, CommandError> {
        let file = resolved(&path);
        let Some(project) = editor.scene.bounds_of(Some(&file)) else {
            return Ok(path);
        };
        if file.starts_with(resolved(&project)) {
            return Ok(file);
        }
        if let Some(tab) = editor.tabs.holding(&file) {
            return Err(refuse(
                &codes::OUTSIDE_PROJECT,
                t3dd_base::message!(
                    "{path} lies in the project {tab}, open in a tab that is not shown, its engine \
                     stopped: show it first, by `editor.project.open` with `folder` {tab}",
                    path = file.display().to_string(),
                    tab = tab.display().to_string()
                ),
            ));
        }
        Err(refuse(
            &codes::OUTSIDE_PROJECT,
            t3dd_base::message!(
                "{path} lies out of the project {project}: a scene is saved in its project; to open \
                 it, `editor.scene.open` with `outside` asks the person, or `editor.project.open` \
                 opens its folder",
                path = file.display().to_string(),
                project = project.display().to_string()
            ),
        ))
    }

    /// `path` with its `.` left out and its `..` taken back, by its words alone.
    pub(crate) fn resolved(path: &std::path::Path) -> std::path::PathBuf {
        let mut out = std::path::PathBuf::new();
        for part in path.components() {
            match part {
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    out.pop();
                }
                other => out.push(other),
            }
        }
        out
    }

    /// Asks the window to write the scene as it stands into `path`: the components of its
    /// entities that stay still (the boxes of the swarm, which move, are never written), read in
    /// one walk of the world, and the names given; their names are written in words by the thread
    /// of the files, off the images.
    fn save_into(
        ctx: &mut ControlCtx<'_>,
        path: std::path::PathBuf,
    ) -> Result<SceneSaving, CommandError> {
        let session = session(ctx)?;
        let mut values = Vec::new();
        session.swarm.still_values(&mut values).map_err(|why| {
            refuse(
                &t3dd_command::codes::INTERNAL,
                t3dd_base::message!("the world of the scene: {why}", why = why),
            )
        })?;
        let given = session.names.all().to_vec();
        let point = session.editor.history.point();
        let scene = &mut session.editor.scene;
        scene.last_save = Some((scene.next_save, path.clone()));
        scene.asked_at = Some(point);
        let ask = crate::session::SaveAsk {
            id: scene.next_save,
            path,
            values,
            given,
            point,
            back: None,
        };
        asked_to_write(ctx, ask)
    }

    /// Asks the window the writing `ask` of a file of a scene, and says what puts back the version it
    /// replaces: `editor.scene_file.restore` with its number. None without copies kept, and the answer
    /// says so. Whether a file is there is known off the images only: for a file the scene did not
    /// have, the declaration says what the way back stands on. While the editor closes, it is written
    /// before the answer, which says why when it could not be (`editor.not_written`).
    fn asked_to_write(
        ctx: &mut ControlCtx<'_>,
        ask: crate::session::SaveAsk,
    ) -> Result<SceneSaving, CommandError> {
        let session = session(ctx)?;
        let (id, putting_back) = (ask.id, ask.back.is_some());
        let copies = session.settings.followed().scene_file.now().copies_kept;
        let scene = &mut session.editor.scene;
        scene.next_save += 1;
        // A version put back always leaves a copy of what it takes the place of.
        let copies = copies.max(u32::from(putting_back));
        if copies > 0 {
            scene.written.push((id, ask.path.clone()));
        }
        scene.save_asked.push(ask);
        if let Some(why) = crate::scene_thread::ClosingFiles::write_now(session, id) {
            return Err(refuse(
                &codes::NOT_WRITTEN,
                t3dd_base::message!("the scene is not written: {why}", why = why),
            ));
        }
        // Written already while the editor closes, it may have replaced nothing.
        let known = (session.editor.scene.written.iter()).any(|(by, _)| *by == id);
        if known {
            let back = SceneSavingArgs { save: id };
            ctx.site().undone_by(SceneFileRestoreCommand::NAME, &back);
        } else {
            let lost = t3dd_base::message!(
                "the version of the file it replaces, if any: no copy of it is kept \
                 (`editor.scene_file.copies_kept`)"
            );
            ctx.site().not_undone(lost.to_string(), false);
        }
        Ok(SceneSaving { save: id })
    }

    /// Save the scene into its file.
    ///
    /// The scene is taken as it stands at the call and written off the images, whole or not at
    /// all; once written, the scene shows no change not saved. Refused for a scene that has no
    /// file yet (`editor.no_file`): `editor.scene.save_as` names one. The answer names what puts back
    /// the version of the file it replaces.
    #[command(name = "editor.scene.save", effect = control, undone_by(command = "editor.scene_file.restore", while = "a file was there and its copy is kept"),
              errors(codes::NO_FILE, codes::MAKING, codes::NOT_WRITTEN),
              example(args = "{}"))]
    pub(crate) fn scene_save(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<SceneSaving, CommandError> {
        let session = session(ctx)?;
        not_making(&session.editor)?;
        let path = file_of(&session.editor.scene)?;
        save_into(ctx, path)
    }
    #[plan]
    fn scene_save_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let Some(session) = observed(ctx) else {
            return Ok(Plan::default());
        };
        not_making(&session.editor)?;
        let path = file_of(&session.editor.scene)?;
        Ok(plan_of(format!(
            "the scene is written into {}",
            path.display()
        )))
    }

    /// The file `editor.scene.save` writes into ([`crate::session::SceneDocument::save_file`]),
    /// refused (`editor.no_file`) when the scene has none.
    fn file_of(scene: &crate::session::SceneDocument) -> Result<std::path::PathBuf, CommandError> {
        scene
            .save_file()
            .map(std::path::Path::to_path_buf)
            .ok_or_else(|| {
                refuse(
                    &codes::NO_FILE,
                    t3dd_base::message!("the scene has no file yet: save it under a name"),
                )
            })
    }

    /// Save the scene into another file, which becomes its file once written.
    ///
    /// `path` is read in the folder of the project when it is not absolute; the end of a scene
    /// (`.scene.toml`) is added when it lacks. A file already there is replaced, whole or not at
    /// all: the answer names what puts its version back.
    #[command(name = "editor.scene.save_as", effect = control, undone_by(command = "editor.scene_file.restore", while = "a file was there and its copy is kept"),
              errors(codes::NO_NAME, codes::MAKING, codes::OUTSIDE_PROJECT,
                     codes::NOT_WRITTEN),
              example(args = r#"{"path": "Scenes/Hall.scene.toml"}"#))]
    pub(crate) fn scene_save_as(
        args: &ScenePathArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<SceneSaving, CommandError> {
        let path = save_as_target(&session(ctx)?.editor, args)?;
        save_into(ctx, path)
    }
    #[plan]
    fn scene_save_as_plan(
        args: &ScenePathArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let path = match observed(ctx) {
            Some(session) => save_as_target(&session.editor, args)?.display().to_string(),
            None => args.path.clone(),
        };
        Ok(plan_of(format!("the scene is written into {path}")))
    }

    /// The file `editor.scene.save_as` writes, by its checks: refused while a world is made; the
    /// end of a scene added when it lacks.
    fn save_as_target(
        editor: &crate::session::Editor,
        args: &ScenePathArgs,
    ) -> Result<std::path::PathBuf, CommandError> {
        not_making(editor)?;
        let path = with_scene_end(&editor.scene, &args.path)?;
        in_project(editor, path)
    }

    /// Put back the version of a file of a scene that a saving replaced.
    ///
    /// `save` is the number the saving answered. The file alone goes back, off the images: the scene
    /// shown stays as it is, with changes not saved. What it takes the place of is kept, and the
    /// answer names what puts it back in turn. Refused when the version is not known
    /// (`backup.unknown_copy`): the copies lie in the folder `.t3dd/backup` beside the scene.
    #[command(name = "editor.scene_file.restore", effect = control,
              undone_by(command = "editor.scene_file.restore", while = "its copy is kept"),
              errors(t3dd_command::codes::UNKNOWN_COPY, codes::NOT_WRITTEN),
              example(args = r#"{"save": 1}"#))]
    pub(crate) fn scene_file_restore(
        args: &SceneSavingArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<SceneSaving, CommandError> {
        let session = session(ctx)?;
        let copies = session.settings.followed().scene_file.now().copies_kept;
        let editor = &session.editor;
        let ask = crate::session::SaveAsk {
            id: editor.scene.next_save,
            path: written_by((&editor.scene, copies), args.save)?,
            values: Vec::new(),
            given: Vec::new(),
            point: editor.history.point(),
            back: Some(args.save),
        };
        asked_to_write(ctx, ask)
    }
    #[plan]
    fn scene_file_restore_plan(
        args: &SceneSavingArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let Some(session) = observed(ctx) else {
            return Ok(Plan::default());
        };
        let copies = session.settings.followed().scene_file.now().copies_kept;
        let path = written_by((&session.editor.scene, copies), args.save)?;
        Ok(plan_of(format!(
            "the version before is written into {}",
            path.display()
        )))
    }

    /// The file the saving `save` wrote, whose copies are still known, and will be once the savings
    /// asked before this call are written, `copies` kept of each file.
    fn written_by(
        (scene, copies): (&crate::session::SceneDocument, u32),
        save: u64,
    ) -> Result<std::path::PathBuf, CommandError> {
        (scene.written.iter())
            .rfind(|(by, path)| *by == save && !scene.copy_goes(save, path, copies))
            .map(|(_, path)| path.clone())
            .ok_or_else(|| {
                refuse(
                    &t3dd_command::codes::UNKNOWN_COPY,
                    t3dd_base::message!(
                        "no version replaced by the saving {save} is known: the copies kept lie in \
                         the folder `.t3dd/backup` beside the scene",
                        save = save
                    ),
                )
            })
    }

    /// The scene: its file, its name, whether it has changes not saved.
    ///
    /// The file is empty for the scene of example; `objects` counts the entities a saving writes,
    /// `saving` the savings asked and not yet written.
    #[command(name = "editor.scene.get", effect = observe, example(args = "{}"))]
    pub(crate) fn scene_get(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<SceneState, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let scene = &session.editor.scene;
        Ok(SceneState {
            file: scene
                .file
                .as_deref()
                .map(|file| file.display().to_string())
                .unwrap_or_default(),
            name: scene.name.clone(),
            modified: session.editor.history.unsaved(),
            objects: session.swarm.entities() - session.swarm.swarm(),
            saving: t3dd_base::saturated_u32(
                scene.save_asked.len() + usize::try_from(scene.saving).unwrap_or(usize::MAX),
            ),
        })
    }

    /// The rescue copy offered, refused (`editor.no_rescue`) when there is none.
    fn rescue_offered(
        editor: &crate::session::Editor,
    ) -> Result<&crate::rescue::Offer, CommandError> {
        editor.rescue.offered.as_ref().ok_or_else(|| {
            refuse(
                &codes::NO_RESCUE,
                t3dd_base::message!("no rescue copy of a scene of this project is offered"),
            )
        })
    }

    /// The checks of `editor.rescue.restore`, of its call and of its plan.
    fn rescue_restorable(
        editor: &crate::session::Editor,
        discard: Discard,
    ) -> Result<(), CommandError> {
        rescue_offered(editor)?;
        not_making(editor)?;
        kept_or_forgotten(editor, discard)
    }

    /// The rescue copy offered.
    ///
    /// The one the editor wrote of a scene with changes not saved, as it had to close.
    /// Refused when there is none on this project (`editor.no_rescue`).
    #[command(name = "editor.rescue.get", effect = observe, errors(codes::NO_RESCUE),
              example(args = "{}"))]
    pub(crate) fn rescue_get(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<RescueOffer, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let offer = rescue_offered(&session.editor)?;
        Ok(RescueOffer {
            copy: offer.copy.display().to_string(),
            file: offer
                .file
                .as_deref()
                .map(|file| file.display().to_string())
                .unwrap_or_default(),
            changed: offer.changed,
            unlocked: offer.unlocked.is_some(),
        })
    }

    /// The rescue copy of the scene shown, written while you work.
    ///
    /// The editor writes it every `editor.scene_file.rescue_every_s` seconds while the scene has
    /// changes not saved, and removes it once they are saved or forgotten. An editor killed leaves
    /// it: `editor.rescue.get` gives it at the next opening of the project.
    #[command(name = "editor.rescue.get_kept", effect = observe, example(args = "{}"))]
    pub(crate) fn rescue_get_kept(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<RescueKept, CommandError> {
        let editor = &observed(ctx).ok_or_else(session_missing)?.editor;
        let rescue = &editor.rescue;
        let state = rescue
            .keeping
            .state(rescue.restored.as_ref(), &editor.history);
        Ok(RescueKept {
            copy: state
                .copy
                .map(|copy| copy.display().to_string())
                .unwrap_or_default(),
            whole: state.whole,
            refused: state.refused.unwrap_or_default().to_owned(),
        })
    }

    /// Restore the rescue copy offered.
    ///
    /// Its scene is shown in place of the one open, with changes not saved: its file is written
    /// only by a saving, and the copy stays until then. Refused without a copy
    /// (`editor.no_rescue`), and while the scene shown has changes not saved (`editor.unsaved`),
    /// unless `discard` asks to forget them: called by a program, a person agrees to it first.
    /// Called by a command, a scene out of the project is not saved in its place until the person
    /// in front of the editor agrees to it: the saving asks her.
    #[command(name = "editor.rescue.restore", effect = control, undone_by(command = "editor.scene.open", while = "no change not saved was forgotten"),
              errors(codes::NO_RESCUE, codes::MAKING, codes::UNSAVED),
              example(args = "{}"))]
    pub(crate) fn rescue_restore(
        args: &RescueArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let discard = Discard::called(args.discard, ctx);
        let call = ctx.site().invocation();
        let editor = &mut session(ctx)?.editor;
        // Taken whatever comes of the call: refused, it gives no right to the next one.
        let by_person = editor.rescue.persons_call.take_if(|by| *by == call);
        rescue_restorable(editor, discard)?;
        let forgot = editor.history.unsaved();
        // The scene of the copy is shown not saved, and its copy stays: nothing is lost by it.
        let back = scene_again(editor, true);
        editor.rescue.asked = Some(crate::rescue::Asked::Restore {
            by_person: by_person.is_some(),
        });
        editor
            .kept_mut(writ())
            .documents
            .open_document(crate::documents::SCENE);
        scene_reopened(ctx, forgot, back);
        Ok(NoResult::default())
    }
    #[plan]
    fn rescue_restore_plan(args: &RescueArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        if let Some(session) = observed(ctx) {
            rescue_restorable(&session.editor, Discard::planned(args.discard))?;
        }
        let plan = plan_of("the scene of the rescue copy is shown, not saved".to_owned());
        Ok(saying_the_loss(plan, (args.discard, Some(true)), ctx))
    }

    /// Remove the rescue copy offered: this cannot be undone.
    ///
    /// Of the class that loses something for good (DEC-270): called by name, a person agrees
    /// first, as the question of the window asks. Refused without a copy (`editor.no_rescue`).
    #[command(name = "editor.rescue.remove", effect = destroy, no_way_back(reason = "the changes the rescue copy keeps", loses_work), errors(codes::NO_RESCUE),
              example(args = "{}"))]
    pub(crate) fn rescue_remove(
        _args: &NoArgs,
        ctx: &mut DestroyCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session_in(ctx.world()?)?.editor;
        rescue_offered(editor)?;
        editor.rescue.asked = Some(crate::rescue::Asked::Remove);
        Ok(NoResult::default())
    }
    #[plan]
    fn rescue_remove_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        if let Some(session) = observed(ctx) {
            rescue_offered(&session.editor)?;
        }
        Ok(plan_of("the rescue copy is removed".to_owned()))
    }

    /// The history of the document in front can be played now: the one rule undo and redo refuse
    /// by and their rows of a menu grey by ([`super::Action::has_work`]). Refused when the document
    /// in front keeps none (the welcome, or a document the engine does not edit yet), so that
    /// nothing is undone out of sight, and while a world is being made.
    pub(crate) fn history_ready(editor: &crate::session::Editor) -> Result<(), CommandError> {
        if !editor.history.in_front() {
            return Err(refuse(
                &codes::NO_HISTORY,
                t3dd_base::message!("the document in front keeps no history"),
            ));
        }
        not_making(editor)
    }

    /// Undoes (`undo`) or redoes the next step of the history, played back on the scene: whether
    /// there was one.
    fn replay(session: &mut Session, undo: bool) -> Result<bool, CommandError> {
        let history = &mut session.editor.history;
        let Some(edits) = (if undo { history.undo() } else { history.redo() }) else {
            return Ok(false);
        };
        let played = match play_back(session, edits, undo) {
            Ok(played) => played,
            Err(refused) => {
                // Not played: its entity is gone, so it never will be, and is forgotten.
                session.editor.history.forget_in_hand();
                return Err(refused);
            }
        };
        let history = &mut session.editor.history;
        if undo {
            history.undone(played);
        } else {
            history.redone(played);
        }
        Ok(true)
    }

    /// The last edit of the document in front undone (`back`) or redone; refused when the
    /// history has none to replay that way.
    fn replayed(ctx: &mut ControlCtx<'_>, back: bool) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        history_ready(&session.editor)?;
        if !replay(session, back)? {
            return Err(if back {
                refuse(
                    &codes::NOTHING_TO_UNDO,
                    t3dd_base::message!("nothing to undo"),
                )
            } else {
                refuse(
                    &codes::NOTHING_TO_REDO,
                    t3dd_base::message!("nothing to redo"),
                )
            });
        }
        let back = if back {
            EditRedoCommand::NAME
        } else {
            EditUndoCommand::NAME
        };
        ctx.site().undone_by(back, &NoArgs {});
        Ok(NoResult::default())
    }

    /// Undo the last edit of the document in front.
    ///
    /// The scene is the one document that keeps a history: refused while another is in front.
    #[command(name = "editor.edit.undo", effect = control, undone_by = "editor.edit.redo",
              errors(codes::MAKING, codes::NO_HISTORY, codes::NOTHING_TO_UNDO, codes::GONE),
              example(args = "{}"))]
    pub(crate) fn edit_undo(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        replayed(ctx, true)
    }
    #[plan]
    fn edit_undo_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Redo the last edit undone of the document in front.
    ///
    /// Refused while it keeps no history.
    #[command(name = "editor.edit.redo", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::NO_HISTORY, codes::NOTHING_TO_REDO, codes::GONE),
              example(args = "{}"))]
    pub(crate) fn edit_redo(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        replayed(ctx, false)
    }
    #[plan]
    fn edit_redo_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Take an image of the editor, to see what it shows now: a PNG.
    ///
    /// The view of the scene, or the whole main window. Its longest side holds at most
    /// `editor.capture_side_most` pixels. It shows what every command before it did: it waits for the
    /// window to draw that, and for the end of a resize, `editor.capture_wait_ms` at most. Read off the
    /// images, it never slows the window.
    ///
    /// Refused (`command.unavailable`) while the window is covered or put away, for the view while
    /// another document is in front, and when the window did not draw the last change in time.
    #[command(
        name = "editor.capture",
        effect = observe,
        phase = background,
        scope = global,
        priority = interactive,
        requires(gpu),
        prepared_at_boundary = capture_prepare,
        example(args = "{}"),
        example(args = r#"{"what": "window"}"#),
    )]
    pub(crate) fn capture(
        args: &CaptureArgs,
        result: &mut ImageAnswer,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let shape = crate::display::capture_shape();
        // Read again at each step: a window covered meanwhile draws nothing.
        let (_, side_most) = captured(shape, args.what)?;
        let most = Duration::from_millis(shape.map_or(0, |shape| shape.wait_ms).into());
        let wait = ctx.state(|_| Ok(CaptureWait::start(most)))?;
        if let Some(output) = wait.look() {
            let area = output.view.filter(|_| args.what == CaptureWhat::View);
            match t3dd_gpu::output_image(ctx, (output.texture, output.size), area, side_most) {
                Ok(image) => {
                    *result = image;
                    return Ok(JobStep::Done);
                }
                // Resized since: the output is another one.
                Err(error) if error.code() == t3dd_gpu::codes::STALE_HANDLE => {
                    ctx.state(|_| Ok(CaptureWait::start(most)))?.again();
                }
                Err(error) => return Err(error),
            }
        } else if wait.is_late() {
            return Err(refuse(
                &t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!(
                    "the window did not draw the last change in time: take the image again, or \
                     raise `editor.capture_wait_ms`"
                ),
            ));
        }
        // The window draws meanwhile: looked at again a moment later, on the thread of the job.
        std::thread::sleep(CAPTURE_LOOK);
        Ok(JobStep::Continue)
    }

    /// Fixed (structure): how soon a capture looks again at the window that draws for it: about an image
    /// of a fast screen, and only while it waits. Not a setting: the whole wait is one
    /// (`editor.capture_wait_ms`); a longer look only answers later, a shorter one reads the same image.
    const CAPTURE_LOOK: Duration = Duration::from_millis(4);

    /// Where a capture of `what` reads the last image of the window, `None` for the whole of it, and
    /// its longest side. Refused while `shape` says that the window shows nothing, or that another
    /// document is in front of the scene the call asks.
    pub(crate) fn captured(
        shape: Option<crate::display::CaptureShape>,
        what: CaptureWhat,
    ) -> Result<(Option<crate::display::CaptureArea>, u32), CommandError> {
        let shape = shape.ok_or_else(|| {
            refuse(
                &t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!(
                    "the window of the editor is covered or put away: a person brings it in front"
                ),
            )
        })?;
        let area = match what {
            CaptureWhat::View => Some(shape.view.ok_or_else(|| {
                refuse(
                    &t3dd_command::codes::UNAVAILABLE,
                    t3dd_base::message!("another document is in front of the scene"),
                )
            })?),
            CaptureWhat::Window => None,
        };
        Ok((area, shape.side_most))
    }

    fn capture_prepare(
        _args: &CaptureArgs,
        _result: &mut ImageAnswer,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        t3dd_gpu::prepare_output_image(ctx)
    }

    /// The object `args` names: the entity given, the one object of that name, or the one chosen.
    /// Refused for both a handle and a name, for a name no object has, or that several have.
    pub(crate) fn object_named(
        session: &Session,
        args: &ObjectArgs,
    ) -> Result<EntityHandle, CommandError> {
        let name = match (&args.entity, &args.name) {
            (Some(entity), None) => return handle(entity),
            (None, None) => return chosen_or_refused(&session.editor),
            (None, Some(name)) => name,
            (Some(_), Some(_)) => {
                return Err(refuse(
                    &t3dd_command::codes::INVALID_ARGUMENTS,
                    t3dd_base::message!("name the object by its entity or by its name, not both"),
                ));
            }
        };
        match session.swarm.named(name, session.names.all()).as_slice() {
            [] => Err(unknown_name("object of the scene", name)),
            [one] => Ok(*one),
            several => {
                let handles: Vec<String> = several
                    .iter()
                    .map(|entity| {
                        let EntityArgs { index, generation } = super::entity_args(*entity);
                        format!("{{index: {index}, generation: {generation}}}")
                    })
                    .collect();
                Err(refuse(
                    &t3dd_command::codes::CONFLICT,
                    t3dd_base::message!(
                        "several objects are named {name}: give one as entity, among {handles}",
                        name = name,
                        handles = handles.join(", ")
                    ),
                ))
            }
        }
    }

    /// The objects `args` names, as [`object_named`] finds one; every one chosen when it names none,
    /// the one that leads last.
    pub(crate) fn objects_named(
        session: &Session,
        args: &ObjectArgs,
    ) -> Result<Vec<EntityHandle>, CommandError> {
        let named = object_named(session, args)?;
        Ok(if args.entity.is_none() && args.name.is_none() {
            session.editor.kept().selection.all().to_vec()
        } else {
            vec![named]
        })
    }

    /// The object `entity` as it stands; refused for one gone.
    pub(crate) fn object_state(
        session: &Session,
        entity: EntityHandle,
    ) -> Result<ObjectState, CommandError> {
        let values = session.swarm.look(entity).ok_or_else(entity_gone)?;
        let point = |at: Vec3| PointArgs {
            x: at.x,
            y: at.y,
            z: at.z,
        };
        let mut name = String::new();
        crate::panels::write_name(&mut name, values.naming, session.names.all());
        Ok(ObjectState {
            entity: super::entity_args(entity),
            name,
            kind: EntityKind::of(values.kind),
            position: point(values.position.at),
            size: point(values.stands().half * crate::numbers::TWICE_F32),
            rotation: point(values.pose().value(PoseWay::Turn)),
            scale: point(values.scale.by),
            red: values.tint.red,
            green: values.tint.green,
            blue: values.tint.blue,
            shown: values.visibility.shown,
            chosen: session.editor.kept().selection.holds(entity),
        })
    }

    /// Read an object of the scene: its name, shape, place, size, colour and visibility.
    ///
    /// The one named by `entity` or by `name`, else the one chosen. `entity` of the answer names it
    /// in the other commands.
    #[command(name = "editor.entity.get", effect = observe,
              errors(codes::NONE_CHOSEN, codes::GONE, codes::UNKNOWN_NAME, t3dd_command::codes::CONFLICT),
              example(args = r#"{"name": "Box"}"#))]
    pub(crate) fn entity_get(
        args: &ObjectArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ObjectState, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        object_state(session, object_named(session, args)?)
    }

    /// Make an object of the scene and choose it: one step of undo.
    ///
    /// A cube over the middle of the floor, unless `kind`, `position` or `name` say otherwise.
    /// Answers the object made: its `entity` names it in the other commands.
    #[command(name = "editor.entity.create", effect = control,
              errors(codes::MAKING, codes::NO_NAME),
              example(args = r#"{"kind": "cube", "position": {"x": 0.0, "y": 0.5, "z": 0.0}, "name": "Table"}"#))]
    pub(crate) fn entity_create(
        args: &ObjectMakeArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<ObjectState, CommandError> {
        let session = session(ctx)?;
        not_making(&session.editor)?;
        let naming = args
            .name
            .as_deref()
            .map(|name| naming_of(session, name))
            .transpose()?;
        session.editor.made += 1;
        let number = session.editor.made + 1;
        let mut values = EntityValues::newborn_of(args.kind, number, session.ids.next());
        if let Some(PointArgs { x, y, z }) = args.position {
            values.position.at = Vec3::new(x, y, z);
        }
        if let Some(naming) = naming {
            values.naming = naming;
        }
        let entity = session.swarm.create(&values).map_err(|_| {
            refuse(
                &t3dd_command::codes::INTERNAL,
                t3dd_base::message!("the world refused the entity"),
            )
        })?;
        let none = crate::history::AxesHeld::default();
        session
            .editor
            .history
            .record(Edit::Made(values, entity, none));
        session.editor.kept_mut(writ()).selection.choose(entity);
        object_state(session, entity)
    }
    #[plan]
    fn entity_create_plan(
        args: &ObjectMakeArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// What is kept of `entity`, removed, is forgotten: chosen no more, its axes held let go,
    /// written only when it was chosen or held an axis. The axes it held, for its edit to give
    /// back.
    pub(super) fn forget_entity(
        editor: &mut crate::session::Editor,
        entity: EntityHandle,
    ) -> crate::history::AxesHeld {
        let kept = editor.kept();
        let axes = kept
            .fields
            .held_axes
            .iter()
            .find(|(held, _)| *held == entity)
            .map(|(_, axes)| *axes);
        if !kept.selection.holds(entity) && axes.is_none() {
            return crate::history::AxesHeld::default();
        }
        let kept = editor.kept_mut(writ());
        kept.selection.take_out(entity);
        crate::panels::carry_axes(&mut kept.fields.held_axes, |held| {
            (held != entity).then_some(held)
        });
        axes.unwrap_or_default()
    }

    /// Remove an object of the scene: one step of undo.
    ///
    /// The one named by `entity` or by `name`, else all those chosen.
    #[command(name = "editor.entity.remove", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::NONE_CHOSEN, codes::GONE, codes::UNKNOWN_NAME,
                     t3dd_command::codes::CONFLICT),
              example(args = r#"{"name": "Box"}"#))]
    pub(crate) fn entity_remove(
        args: &ObjectArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        stepped(ctx, |ctx| {
            let session = session(ctx)?;
            not_making(&session.editor)?;
            let entities = objects_named(session, args)?;
            if entities.iter().any(|entity| !session.swarm.holds(*entity)) {
                return Err(entity_gone());
            }
            let mut edits = Vec::with_capacity(entities.len());
            for entity in entities {
                let values = session
                    .swarm
                    .remove(entity)
                    .ok()
                    .flatten()
                    .ok_or_else(entity_gone)?;
                let axes = forget_entity(&mut session.editor, entity);
                edits.push(Edit::Removed(values, entity, axes));
            }
            if let Some(edits) = Edits::of(edits) {
                session.editor.history.record(edits);
            }
            Ok(NoResult::default())
        })
    }
    #[plan]
    fn entity_remove_plan(args: &ObjectArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Give an entity a colour: one step of undo.
    #[command(name = "editor.colour.set", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::GONE, codes::NO_SHAPE),
              example(args = r#"{"entity": {"index": 1, "generation": 1}, "red": 230, "green": 90, "blue": 60}"#))]
    pub(crate) fn colour_set(
        args: &ColourArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        stepped(ctx, |ctx| {
            let by = author(ctx);
            let session = session(ctx)?;
            let (entity, from, to) = recolouring(session, args)?;
            if to != from {
                session.swarm.paint(entity, to);
            }
            session
                .editor
                .history
                .end(by, Edit::Recoloured(entity, from, to));
            Ok(NoResult::default())
        })
    }
    #[plan]
    fn colour_set_plan(args: &ColourArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Show an entity in a colour during a gesture, or while the picker of its colour is open.
    ///
    /// The calls of a gesture say `ongoing`; `editor.colour.set`, or a call without it, ends the
    /// gesture as its one step of undo. A call that never said it is a whole step. A gesture nobody
    /// ends loses nothing: the scene is changed, and what comes next makes a step of it.
    #[command(name = "editor.colour_shown.set", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::GONE, codes::NO_SHAPE),
              example(args = r#"{"entity": {"index": 1, "generation": 1}, "red": 230, "green": 90, "blue": 60}"#))]
    pub(crate) fn colour_show(
        args: &ColourShownArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        stepped(ctx, |ctx| {
            let by = author(ctx);
            let session = session(ctx)?;
            let colour = ColourArgs {
                entity: args.entity,
                red: args.red,
                green: args.green,
                blue: args.blue,
            };
            let (entity, from, to) = recolouring(session, &colour)?;
            if to != from {
                session.swarm.paint(entity, to);
            }
            session
                .editor
                .history
                .show(by, Edit::Recoloured(entity, from, to), args.ongoing);
            Ok(NoResult::default())
        })
    }
    #[plan]
    fn colour_show_plan(
        args: &ColourShownArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// The tool of the mouse in the view: choose, or move, rotate or scale what is chosen by its
    /// handles.
    #[command(name = "editor.tool.set", effect = control, example(args = r#"{"tool": "rotate"}"#))]
    pub(crate) fn tool_set(
        args: &ToolArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.kept_mut(writ()).tool = args.tool.way();
        Ok(NoResult::default())
    }
    #[plan]
    fn tool_set_plan(args: &ToolArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Whether the handles of the view go by the steps of its bar (on), or freely (off).
    ///
    /// The steps are those of `editor.view_tool.set`. A command always goes exactly where it says.
    #[command(name = "editor.snapping.set", effect = control, example(args = r#"{"on": true}"#))]
    pub(crate) fn snapping_set(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.kept_mut(writ()).snapping = args.on;
        Ok(NoResult::default())
    }
    #[plan]
    fn snapping_set_plan(args: &SwitchArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Open the root of the tree of the scene, its entities shown under it (on), or fold it.
    #[command(name = "editor.scene_root.set", effect = control,
              example(args = r#"{"on": false}"#))]
    pub(crate) fn scene_root_set(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let kept = session(ctx)?.editor.kept_mut(writ());
        kept.scene_open = args.on;
        kept.tree_first = 0;
        Ok(NoResult::default())
    }
    #[plan]
    fn scene_root_set_plan(args: &SwitchArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Choose an entity.
    #[command(name = "editor.selection.set", effect = control, errors(codes::GONE),
              example(args = r#"{"index": 1, "generation": 1}"#))]
    pub(crate) fn selection_set(
        args: &EntityArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let entity = handle(args)?;
        let session = session(ctx)?;
        if session.swarm.read(entity).is_none() {
            return Err(entity_gone());
        }
        session.editor.kept_mut(writ()).selection.choose(entity);
        Ok(NoResult::default())
    }
    #[plan]
    fn selection_set_plan(args: &EntityArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Choose an entity too, beside those chosen: it leads.
    #[command(name = "editor.selection.add", effect = control,
              errors(codes::GONE, codes::TOO_MANY_CHOSEN),
              example(args = r#"{"index": 1, "generation": 1}"#))]
    pub(crate) fn selection_add(
        args: &EntityArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let entity = handle(args)?;
        let session = session(ctx)?;
        if !session.swarm.holds(entity) {
            return Err(entity_gone());
        }
        let selection = &session.editor.kept().selection;
        let count = selection.all().len() + usize::from(!selection.holds(entity));
        few_enough(count, session.settings.editor())?;
        session.editor.kept_mut(writ()).selection.add(entity);
        Ok(NoResult::default())
    }
    #[plan]
    fn selection_add_plan(args: &EntityArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Choose an entity no more; the others chosen stay so.
    #[command(name = "editor.selection.remove", effect = control, errors(codes::GONE),
              example(args = r#"{"index": 1, "generation": 1}"#))]
    pub(crate) fn selection_remove(
        args: &EntityArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let entity = handle(args)?;
        (session(ctx)?.editor.kept_mut(writ()).selection).take_out(entity);
        Ok(NoResult::default())
    }
    #[plan]
    fn selection_remove_plan(
        args: &EntityArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Choose every entity of the scene that is shown.
    ///
    /// Refused past `editor.chosen_most`.
    #[command(name = "editor.selection.set_all", effect = control,
              errors(codes::TOO_MANY_CHOSEN), example(args = "{}"))]
    pub(crate) fn selection_set_all(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        choose_where(session(ctx)?, false, |_, seen| seen.shown)
    }
    #[plan]
    fn selection_set_all_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Choose the rows of the tree from the entity that leads to another, both included.
    ///
    /// The entity that leads stays so. With nothing chosen, the other alone. Those hidden between
    /// the two are left out. Refused past `editor.chosen_most`.
    #[command(name = "editor.selection.set_to", effect = control,
              errors(codes::GONE, codes::TOO_MANY_CHOSEN),
              example(args = r#"{"index": 1, "generation": 1}"#))]
    pub(crate) fn selection_set_to(
        args: &EntityArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        use crate::panels;
        let to = handle(args)?;
        let session = session(ctx)?;
        if !session.swarm.holds(to) {
            return Err(entity_gone());
        }
        let from = session.editor.kept().selection.lead().unwrap_or(to);
        // The rows the search of the tree hides are not between them, nor those of hidden entities.
        let searched = panels::searched(&session.editor, crate::session::PanelId::SceneTree);
        let (searched, given) = (searched.to_owned(), session.names.all().to_vec());
        let (mut name, mut inside) = (String::new(), false);
        choose_where(session, false, |entity, seen| {
            let ends = usize::from(entity == from) + usize::from(entity == to);
            let between = inside || ends > 0;
            inside ^= ends == 1;
            if ends > 0 || !between || !seen.shown {
                return ends > 0;
            }
            if searched.is_empty() {
                return true;
            }
            panels::write_name(&mut name, seen.naming, &given);
            t3dd_controls::widgets::holds(&name, &searched)
        })?;
        let kept = session.editor.kept_mut(writ());
        if kept.selection.holds(from) {
            kept.selection.add(from);
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn selection_set_to_plan(
        args: &EntityArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Choose the objects a rectangle of the view touches.
    ///
    /// Those it holds whole alone, with `editor.navigation.rectangle_whole`; what hides another
    /// hides nothing from it. Refused past `editor.chosen_most`.
    #[command(name = "editor.selection.set_within", effect = control,
              errors(codes::TOO_MANY_CHOSEN),
              example(args = r#"{"left": 0.25, "top": 0.25, "right": 0.75, "bottom": 0.75, "add": false}"#))]
    pub(crate) fn selection_set_within(
        args: &WithinArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        let whole = session.settings.followed().navigation.now().rectangle_whole;
        let area = crate::space::SharedArea::new(
            &session.editor.camera,
            ((args.left, args.top), (args.right, args.bottom)),
        );
        choose_where(session, args.add, |_, seen| {
            seen.shown && seen.kind.has_shape() && area.takes(seen.solid(), whole)
        })
    }
    #[plan]
    fn selection_set_within_plan(
        args: &WithinArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Refused when `count` entities are more than a selection holds.
    fn few_enough(
        count: usize,
        settings: &crate::settings::EditorSettings,
    ) -> Result<(), CommandError> {
        let most = usize::try_from(settings.chosen_most).unwrap_or(usize::MAX);
        if count <= most {
            return Ok(());
        }
        Err(refuse(
            &codes::TOO_MANY_CHOSEN,
            t3dd_base::message!(
                "{count} entities to choose: more than editor.chosen_most, {most}",
                count = count,
                most = most
            ),
        ))
    }

    /// Chooses the entities that `takes` takes, in the order of the world, read in one walk of
    /// it; those chosen already stay so with `add`. Nothing changes when they are too many.
    fn choose_where(
        session: &mut Session,
        add: bool,
        mut takes: impl FnMut(EntityHandle, &crate::swarm::Seen) -> bool,
    ) -> Result<NoResult, CommandError> {
        let settings = session.settings.editor();
        let room = usize::try_from(settings.chosen_most).unwrap_or(usize::MAX);
        let mut chosen = match add {
            true => session.editor.kept().selection.all().to_vec(),
            false => Vec::new(),
        };
        let already: std::collections::HashSet<EntityHandle> = chosen.iter().copied().collect();
        let mut count = chosen.len();
        session
            .swarm
            .visit(|entity, seen| {
                if takes(entity, &seen) && !already.contains(&entity) {
                    count += 1;
                    if count <= room {
                        chosen.push(entity);
                    }
                }
            })
            .map_err(|_| {
                refuse(
                    &t3dd_command::codes::INTERNAL,
                    t3dd_base::message!("the world refused to be read"),
                )
            })?;
        few_enough(count, settings)?;
        session.editor.kept_mut(writ()).selection.choose_all(chosen);
        Ok(NoResult::default())
    }

    /// Choose nothing.
    #[command(name = "editor.selection.clear", effect = control, example(args = "{}"))]
    pub(crate) fn selection_clear(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.kept_mut(writ()).selection.clear();
        Ok(NoResult::default())
    }
    #[plan]
    fn selection_clear_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Put an entity at a point while a gesture drags it.
    ///
    /// The calls of a gesture say `ongoing`; `editor.entity.move`, or a call without it, ends the
    /// gesture as its one step of undo. A call that never said it is a whole step. A gesture nobody
    /// ends loses nothing: the scene is changed, and what comes next makes a step of it.
    #[command(name = "editor.position.set", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::GONE),
              example(args = r#"{"entity": {"index": 1, "generation": 1}, "x": 0.0, "y": 1.0, "z": 0.0}"#))]
    pub(crate) fn position_set(
        args: &PlaceArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let value = [args.x, args.y, args.z].map(Some);
        pose_shown(
            &args.entity,
            (PoseWay::Move, value),
            (args.ongoing, args.together),
            ctx,
        )
    }
    #[plan]
    fn position_set_plan(args: &PlaceArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Makes `entity` stand as `to`: how it stood, and how the world says it stands now.
    fn placed(
        session: &mut Session,
        entity: EntityHandle,
        to: Pose,
    ) -> Result<(Pose, Pose), CommandError> {
        let stands = |session: &mut Session| session.swarm.read(entity).map(|values| values.pose());
        let from = stands(session).ok_or_else(entity_gone)?;
        if !session.swarm.stand(entity, to) {
            return Err(entity_gone());
        }
        let to = stands(session).unwrap_or(to);
        Ok((from, to))
    }

    /// The others that go with `entity` when `by` changes `way` of it `together` with them: those
    /// the gesture under way carries, whatever is chosen meanwhile; else those chosen, none when it
    /// is not chosen itself.
    fn going_with(
        session: &Session,
        by: t3dd_command::SourceId,
        (entity, way): (EntityHandle, PoseWay),
        together: bool,
    ) -> Vec<EntityHandle> {
        if !together {
            return Vec::new();
        }
        let selection = &session.editor.kept().selection;
        let others = match session.editor.history.carrying(by, way, entity) {
            Some(edits) => edits.others.iter().map(|edit| edit.entity()).collect(),
            None if selection.holds(entity) => selection.all().to_vec(),
            None => Vec::new(),
        };
        others
            .into_iter()
            .filter(|other| *other != entity && session.swarm.holds(*other))
            .collect()
    }

    /// Gives what `way` changes of `entity` the axes of `value` that say one, and takes `others`
    /// with it ([`Pose::following`]), each from how the gesture of `by` that carries them found it,
    /// or from how it stands without one; along an axis held for it, it stays. The edits of the
    /// step.
    fn posed_together(
        session: &mut Session,
        by: t3dd_command::SourceId,
        (entity, way, value): (EntityHandle, PoseWay, [Option<f32>; crate::numbers::AXES]),
        others: &[EntityHandle],
    ) -> Result<Edits, CommandError> {
        let stood = |of: EntityHandle| {
            let values = session.swarm.look(of).ok_or_else(entity_gone)?;
            Ok::<Pose, CommandError>(values.pose())
        };
        let mut all = Vec::with_capacity(others.len() + 1);
        for of in others.iter().copied().chain([entity]) {
            all.push((of, stood(of)?));
        }
        let stands = stood(entity)?;
        let gesture = session.editor.history.moving(by, way, (entity, others));
        if let Some(edits) = gesture {
            for ((_, stood), edit) in all.iter_mut().zip(edits.iter()) {
                *stood = edit.before(*stood);
            }
        }
        let (_, mut began) = all.pop().ok_or_else(entity_gone)?;
        if way != PoseWay::Move {
            // It turns and scales where it is: a box of the swarm moves on meanwhile.
            began.at = stands.at;
        }
        // An axis left out stays as the gesture left it, not as it began.
        let mut asked = match way {
            PoseWay::Turn => (session.editor.turned)
                .filter(|(of, turn, _)| gesture.is_some() && *of == entity && *turn == stands.turn)
                .map_or_else(|| stands.value(way), |(.., angles)| angles),
            PoseWay::Move | PoseWay::Scale => stands.value(way),
        }
        .to_array();
        for (axis, given) in asked.iter_mut().zip(value) {
            *axis = given.unwrap_or(*axis);
        }
        let asked = Vec3::from_array(asked);
        let (from, to) = placed(session, entity, began.with(way, asked))?;
        if way == PoseWay::Turn {
            session.editor.turned = Some((entity, to.turn, crate::pose::kept_place(asked)));
        }
        let mut edits = Vec::with_capacity(all.len());
        for (other, stood) in all {
            let held = &session.editor.kept().fields.held_axes;
            let goes = crate::panels::gone_with(held, (other, stood), (way, began, to));
            let (was, now) = placed(session, other, goes)?;
            edits.push(Edit::posed(way, other, was, now));
        }
        Ok(Edits {
            lead: Edit::posed(way, entity, from, to),
            others: edits,
        })
    }

    /// Turn an entity to these angles, or show it so while a gesture turns it.
    ///
    /// In degrees, about the axis x of the world, then y, then z; an axis left out keeps its angle.
    /// One step of undo, none when it is so already; the calls of a gesture say `ongoing`, and one
    /// without it ends the gesture.
    #[command(name = "editor.rotation.set", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::GONE),
              example(args = r#"{"entity": {"index": 1, "generation": 1}, "y": 45.0}"#))]
    pub(crate) fn rotation_set(
        args: &RotationArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let value = [args.x, args.y, args.z];
        pose_shown(
            &args.entity,
            (PoseWay::Turn, value),
            (args.ongoing, args.together),
            ctx,
        )
    }
    #[plan]
    fn rotation_set_plan(args: &RotationArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Scale an entity on each of its own axes, or show it so while a gesture scales it.
    ///
    /// 1 is its own size; an axis left out keeps its scale. One step of undo, none when it is so
    /// already; the calls of a gesture say `ongoing`, and one without it ends the gesture.
    #[command(name = "editor.scale.set", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::GONE),
              example(args = r#"{"entity": {"index": 1, "generation": 1}, "x": 2.0, "y": 2.0, "z": 2.0}"#))]
    pub(crate) fn scale_set(
        args: &ScaleArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let value = [args.x, args.y, args.z];
        pose_shown(
            &args.entity,
            (PoseWay::Scale, value),
            (args.ongoing, args.together),
            ctx,
        )
    }
    #[plan]
    fn scale_set_plan(args: &ScaleArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Gives `entity`, `together` with those chosen, `value` for what `way` changes: a step of a
    /// gesture that goes on (`ongoing`), or its end.
    fn pose_shown(
        entity: &EntityArgs,
        (way, value): (PoseWay, [Option<f32>; crate::numbers::AXES]),
        (ongoing, together): (bool, bool),
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        stepped(ctx, |ctx| {
            let by = author(ctx);
            let (entity, session) = editable(entity, ctx)?;
            let others = going_with(session, by, (entity, way), together);
            let edits = posed_together(session, by, (entity, way, value), &others)?;
            session.editor.history.show(by, edits, ongoing);
            Ok(NoResult::default())
        })
    }

    /// Move an entity to a point: one step of undo, none when it is there already.
    ///
    /// Where it starts is read in the world; `from_x`, `from_y` and `from_z`, when given, are
    /// checked against it: the move is refused (`command.conflict`) if the entity moved since.
    #[command(name = "editor.entity.move", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::GONE, t3dd_command::codes::CONFLICT),
              example(args = r#"{"entity": {"index": 1, "generation": 1}, "to_x": 1.0, "to_y": 0.5, "to_z": 0.0}"#))]
    pub(crate) fn entity_move(
        args: &MoveArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        stepped(ctx, |ctx| {
            let by = author(ctx);
            let (entity, session) = editable(&args.entity, ctx)?;
            let others = going_with(session, by, (entity, PoseWay::Move), args.together);
            let believed = [args.from_x, args.from_y, args.from_z];
            if believed.iter().any(Option::is_some) {
                let values = session.swarm.read(entity).ok_or_else(entity_gone)?;
                let pose = values.pose();
                let at = pose.at;
                let stands = |at: Vec3| {
                    believed
                        .into_iter()
                        .zip([at.x, at.y, at.z])
                        .all(|(believed, is)| believed.is_none_or(|believed| believed == is))
                };
                // The end of a gesture says where the gesture began, any other move where it is.
                let gesture = (session.editor.history).moving(by, PoseWay::Move, (entity, &others));
                let began = gesture.map(|edits| edits.lead.before(pose).at);
                if !stands(at) && !began.is_some_and(stands) {
                    return Err(refuse(
                        &t3dd_command::codes::CONFLICT,
                        t3dd_base::message!(
                            "the entity is at {x}, {y}, {z}, not where the call says: leave out \
                         from_x, from_y and from_z, or give these",
                            x = at.x,
                            y = at.y,
                            z = at.z
                        ),
                    ));
                }
            }
            let to = [args.to_x, args.to_y, args.to_z].map(Some);
            let edits = posed_together(session, by, (entity, PoseWay::Move, to), &others)?;
            session.editor.history.end(by, edits);
            Ok(NoResult::default())
        })
    }
    #[plan]
    fn entity_move_plan(args: &MoveArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Show an entity in the view, or hide it.
    ///
    /// One step of undo; none when it is so already. Hidden, it is chosen no more; undoing shows
    /// it and chooses it again.
    #[command(name = "editor.visibility.set", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::GONE),
              example(args = r#"{"entity": {"index": 1, "generation": 1}, "shown": false}"#))]
    pub(crate) fn visibility_set(
        args: &ShowArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        stepped(ctx, |ctx| {
            let (entity, session) = editable(&args.entity, ctx)?;
            let values = session.swarm.read(entity).ok_or_else(entity_gone)?;
            // As it stands already: no step, so that undoing never gives it the other state; hidden,
            // it is chosen no more all the same.
            if values.visibility.shown == args.shown {
                if !args.shown {
                    session.editor.kept_mut(writ()).selection.take_out(entity);
                }
                return Ok(NoResult::default());
            }
            if !session.swarm.show(entity, args.shown) {
                return Err(entity_gone());
            }
            // What is hidden is chosen no more, in the same step: nothing then frames, removes or
            // hides again an entity no one sees; undoing shows it and chooses it again.
            if !args.shown {
                session.editor.kept_mut(writ()).selection.take_out(entity);
            }
            session
                .editor
                .history
                .record(Edit::Shown(entity, args.shown));
            Ok(NoResult::default())
        })
    }
    #[plan]
    fn visibility_set_plan(args: &ShowArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Show the entities chosen in the view (`on`), or hide them, as `editor.visibility.set` does.
    ///
    /// One step of undo for all.
    #[command(name = "editor.visibility.set_chosen", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::NONE_CHOSEN, codes::GONE),
              example(args = r#"{"on": false}"#))]
    pub(crate) fn visibility_set_chosen(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        stepped(ctx, |ctx| {
            let session = session(ctx)?;
            not_making(&session.editor)?;
            chosen_or_refused(&session.editor)?;
            // Hidden, they are chosen no more, in the same step.
            let mut edits = Vec::new();
            for entity in session.editor.kept().selection.all().to_vec() {
                let values = session.swarm.read(entity).ok_or_else(entity_gone)?;
                if values.visibility.shown != args.on && session.swarm.show(entity, args.on) {
                    edits.push(Edit::Shown(entity, args.on));
                }
            }
            if !args.on {
                session.editor.kept_mut(writ()).selection.clear();
            }
            if let Some(edits) = Edits::of(edits) {
                session.editor.history.record(edits);
            }
            Ok(NoResult::default())
        })
    }
    #[plan]
    fn visibility_set_chosen_plan(
        args: &SwitchArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Give an entity a name.
    ///
    /// Its spaces at both ends are left out; past the longest name, it is cut. The same name
    /// again changes nothing; one step of undo otherwise.
    #[command(name = "editor.entity_name.set", effect = control, undone_by = "editor.edit.undo",
              errors(codes::MAKING, codes::GONE, codes::NO_NAME),
              example(args = r#"{"entity": {"index": 1, "generation": 1}, "name": "Table"}"#))]
    pub(crate) fn entity_name_set(
        args: &NameArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        stepped(ctx, |ctx| {
            let (entity, session) = editable(&args.entity, ctx)?;
            let from = session
                .swarm
                .read(entity)
                .map(|values| values.naming)
                .ok_or_else(entity_gone)?;
            let to = naming_of(session, &args.name)?;
            if to != from {
                session.swarm.name(entity, to);
                session
                    .editor
                    .history
                    .record(Edit::Renamed(entity, from, to));
            }
            Ok(NoResult::default())
        })
    }
    #[plan]
    fn entity_name_set_plan(args: &NameArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// The naming of the name `given`, its spaces at both ends left out, cut past the longest name;
    /// refused for an empty one, or once no more names can be kept.
    fn naming_of(session: &mut Session, given: &str) -> Result<crate::swarm::Naming, CommandError> {
        let words = cut_name(given.trim());
        if words.is_empty() {
            return Err(refuse(
                &codes::NO_NAME,
                t3dd_base::message!("a name is needed"),
            ));
        }
        session.names.naming(words).ok_or_else(|| {
            refuse(
                &codes::NO_NAME,
                t3dd_base::message!("no more names can be kept"),
            )
        })
    }

    /// `words` within the longest name, cut on a letter.
    fn cut_name(words: &str) -> &str {
        let mut end = words.len().min(crate::swarm::NAME_BYTES);
        while !words.is_char_boundary(end) {
            end -= 1;
        }
        &words[..end]
    }

    /// Open a panel, or close it.
    #[command(name = "editor.panel.set", effect = control,
              example(args = r#"{"panel": 4, "open": true}"#))]
    pub(crate) fn panel_set(
        args: &PanelArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        if let Some(panel) = crate::session::by_place(PanelId::from_rank, args.panel) {
            editor.set_open(writ(), panel, args.open);
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn panel_set_plan(args: &PanelArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Move a panel to a zone, at a rank among the icons of that zone on its rail.
    ///
    /// Open, it opens there. Past the zones, the panel moves to a window of its own, open, at
    /// the place and the size given (finite, the size above zero); its icon stays where it comes
    /// back.
    #[command(name = "editor.panel.move", effect = control, errors(codes::BAD_FRAME),
              example(args = r#"{"panel": 0, "zone": 3, "rank": 0}"#))]
    pub(crate) fn panel_move(
        args: &PanelMoveArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        let Some(panel) = crate::session::by_place(PanelId::from_rank, args.panel) else {
            return Ok(NoResult::default());
        };
        if u64::from(args.zone) == super::DETACHED {
            let frame = t3dd_math::Rect {
                left: f64::from(args.x),
                top: f64::from(args.y),
                width: f64::from(args.width),
                height: f64::from(args.height),
            };
            let finite = [frame.left, frame.top, frame.width, frame.height]
                .iter()
                .all(|value| value.is_finite());
            if !finite || frame.width <= 0.0 || frame.height <= 0.0 {
                return Err(refuse(
                    &codes::BAD_FRAME,
                    t3dd_base::message!("a window of its own needs a place and a size"),
                ));
            }
            // Out of its zone first: the panel open there in turn, if it was, closes.
            if editor.kept().layout.window(panel).is_none() {
                editor.set_open(writ(), panel, false);
            }
            editor.kept_mut(writ()).layout.detach(panel, frame);
            editor.set_open(writ(), panel, true);
        } else if let Some(zone) = crate::session::by_place(PanelZone::from_rank, args.zone) {
            let open = editor.open(panel);
            editor.set_open(writ(), panel, false);
            let rank = usize::try_from(args.rank).unwrap_or(usize::MAX);
            editor.kept_mut(writ()).layout.place(panel, zone, rank);
            if open {
                editor.set_open(writ(), panel, true);
            }
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn panel_move_plan(args: &PanelMoveArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Put a panel's icon on its rail, or take it off (the panel closes; the menu Window keeps
    /// it).
    #[command(name = "editor.panel_rail.set", effect = control,
              example(args = r#"{"panel": 4, "open": false}"#))]
    pub(crate) fn panel_rail(
        args: &PanelArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        if let Some(panel) = crate::session::by_place(PanelId::from_rank, args.panel) {
            if !args.open {
                editor.set_open(writ(), panel, false);
            }
            editor.kept_mut(writ()).layout.set_railed(panel, args.open);
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn panel_rail_plan(args: &PanelArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Show a panel: its icon back on its rail if it was taken off, the panel open in its zone.
    #[command(name = "editor.panel.open", effect = control,
              example(args = r#"{"panel": 4, "open": true}"#))]
    pub(crate) fn panel_show(
        args: &PanelArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        if let Some(panel) = crate::session::by_place(PanelId::from_rank, args.panel) {
            editor.kept_mut(writ()).layout.set_railed(panel, true);
            editor.set_open(writ(), panel, true);
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn panel_show_plan(args: &PanelArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// What a call that changes `what` would do: the summary and its one change, the plan of a
    /// command of the editor.
    fn plan_of(what: String) -> Plan {
        Plan {
            changes: vec![what.clone()],
            summary: what,
            ..Plan::default()
        }
    }

    /// The sizes of the zones `kept` with what `args` sets ([`crate::editor::Sizes::with`]):
    /// refused for no handle of its rank, or a size it does not take.
    fn sized(
        kept: crate::editor::Sizes,
        args: &LayoutSizeArgs,
    ) -> Result<(crate::ui::Edge, crate::editor::Sizes), CommandError> {
        let edge = usize::try_from(args.edge)
            .ok()
            .and_then(crate::ui::Edge::from_rank)
            .ok_or_else(|| unknown("handle", args.edge))?;
        let sizes = kept.with(edge, args.size).ok_or_else(|| {
            refuse(
                &codes::BAD_SIZE,
                t3dd_base::message!(
                    "{size} is no size of this handle: a column at least \
                     editor.chart.column_least points, a share within editor.chart.split_least \
                     and split_most",
                    size = args.size
                ),
            )
        })?;
        Ok((edge, sizes))
    }

    /// Set the size a handle between two zones gives them.
    ///
    /// `size` is the width of a column or the height of the low band, in points (at least
    /// `editor.chart.column_least`), or, for a handle between two halves, the share of the zone
    /// its first half takes (within `editor.chart.split_least` and `split_most`). The layout
    /// follows at the image; a handle dragged in the window sends one call an image, the last
    /// size. Kept with the layout, never undone (a choice of the editor, not of a document).
    #[command(name = "editor.layout.size.set", effect = control, errors(codes::UNKNOWN, codes::BAD_SIZE),
              example(args = r#"{"edge": 0, "size": 320.0}"#))]
    pub(crate) fn layout_size_set(
        args: &LayoutSizeArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        let (_, sizes) = sized(editor.kept().layout.sizes, args)?;
        editor.kept_mut(writ()).layout.sizes = sizes;
        Ok(NoResult::default())
    }
    #[plan]
    fn layout_size_set_plan(
        args: &LayoutSizeArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        // The bounds are the chart's: the plan refuses what the application would.
        let (edge, sizes) = sized(crate::editor::Sizes::opening(), args)?;
        Ok(plan_of(format!(
            "the handle {edge:?} sets {size}",
            size = sizes.of(edge)
        )))
    }

    /// The session in the world of a plan, when the plan is made where the world is lent.
    fn observed<'a>(ctx: &'a ObserveCtx<'_>) -> Option<&'a Session> {
        ctx.world()
            .and_then(|world| world.as_any().downcast_ref::<Session>())
    }

    /// The name of the document at `place`: one of the project, or the calibrator past them; none
    /// past it.
    fn document_name(place: usize) -> Option<&'static str> {
        match crate::sample_data::DOCUMENTS.get(place) {
            Some((_, name)) => Some(*name),
            None if place == crate::calibrator::CALIBRATOR_DOCUMENT => Some("calibrator"),
            None => None,
        }
    }

    /// The refusal of a number that names nothing: `what` of `number`.
    fn unknown(what: &'static str, number: u32) -> CommandError {
        refuse(
            &codes::UNKNOWN,
            t3dd_base::message!(
                "no {what} has the number {number}",
                what = what,
                number = number
            ),
        )
    }

    /// The refusal of a name that names nothing: `what` named `name`.
    fn unknown_name(what: &'static str, name: &str) -> CommandError {
        refuse(
            &codes::UNKNOWN_NAME,
            t3dd_base::message!("no {what} is named {name}", what = what, name = name),
        )
    }

    /// The action a key plays named `name` ([`super::binding_rank`]), refused when none is.
    fn bound_action(name: &str) -> Result<super::Action, CommandError> {
        super::binding_rank(name)
            .and_then(|rank| super::BOUND.get(rank).copied())
            .ok_or_else(|| unknown_name("action a key plays", name))
    }

    /// The tab `tab` of the documents kept, refused when there is none.
    fn tab_of(
        documents: &crate::documents::DocumentsKept,
        tab: u32,
    ) -> Result<usize, CommandError> {
        usize::try_from(tab)
            .ok()
            .filter(|tab| *tab < documents.count())
            .ok_or_else(|| unknown("tab", tab))
    }

    /// Open a document of the project, or choose its tab if it is open.
    ///
    /// `document` is its place among the documents of the project; it becomes the most recent
    /// of them (`File › Recent documents`, the welcome). The document in front changes at the
    /// image: the scene shows the view, another kind its editor.
    #[command(name = "editor.document.open", effect = control, errors(codes::UNKNOWN),
              example(args = r#"{"document": 2}"#))]
    pub(crate) fn document_open(
        args: &DocumentArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let documents = &mut session(ctx)?.editor.kept_mut(writ()).documents;
        let document = usize::try_from(args.document).unwrap_or(usize::MAX);
        if !documents.open_document(document) {
            return Err(unknown("document", args.document));
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn document_open_plan(
        args: &DocumentArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let place = usize::try_from(args.document).unwrap_or(usize::MAX);
        let name = document_name(place).ok_or_else(|| unknown("document", args.document))?;
        Ok(plan_of(format!("the document {name} opens in front")))
    }

    /// Choose the tab of a document open: it comes in front.
    #[command(name = "editor.document.set_chosen", effect = control, errors(codes::UNKNOWN),
              example(args = r#"{"tab": 0}"#))]
    pub(crate) fn document_choose(
        args: &TabArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let documents = &mut session(ctx)?.editor.kept_mut(writ()).documents;
        if !documents.choose(usize::try_from(args.tab).unwrap_or(usize::MAX)) {
            return Err(unknown("tab", args.tab));
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn document_choose_plan(args: &TabArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        if let Some(session) = observed(ctx) {
            tab_of(&session.editor.kept().documents, args.tab)?;
        }
        Ok(plan_of(format!("the tab {} comes in front", args.tab)))
    }

    /// Close the tab of a document open.
    ///
    /// The tab after it comes in front in its place, else the one before; with none left, the
    /// welcome. The tab of the scene with changes not saved is refused (`editor.unsaved`), unless
    /// `discard` asks to forget them (called by a program, a person agrees to it first): its file is
    /// then read again, so that opening it shows what
    /// is saved. The tab of the calibrator closes its views with it.
    #[command(name = "editor.document.close", effect = control, undone_by(command = "editor.document.open", while = "no change not saved was forgotten"),
              errors(codes::UNKNOWN, codes::UNSAVED, codes::MAKING),
              example(args = r#"{"tab": 0}"#))]
    pub(crate) fn document_close(
        args: &TabCloseArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let discard = Discard::called(args.discard, ctx);
        let session = session(ctx)?;
        let tab = usize::try_from(args.tab).unwrap_or(usize::MAX);
        let forgot = forgets_the_scene(&session.editor, args.tab, discard)?;
        if forgot {
            let scene = &mut session.editor.scene;
            scene.open_asked = Some(scene.file.clone());
            scene.forgetting = true;
        }
        let kept = session.editor.kept_mut(writ());
        let document = kept.documents.document(tab);
        let calibrator = document == Some(crate::calibrator::CALIBRATOR_DOCUMENT);
        if !kept.documents.close(tab) {
            return Err(unknown("tab", args.tab));
        }
        // The calibrator closed costs nothing: its views close with it, their programs stopped
        // and their images let go.
        if calibrator {
            kept.calibrator.close_all();
        }
        // The centre empty: the welcome's library back on the scenes.
        if kept.documents.none_open() {
            let welcome = crate::panels::library_rank(crate::ui::LibraryPlace::Start).0;
            kept.fields.libraries[welcome] =
                crate::panels::FieldValues::opening().libraries[welcome];
        }
        let back = DocumentArgs {
            document: t3dd_base::saturated_u32(document.unwrap_or_default()),
        };
        scene_left(ctx, forgot, Some((DocumentOpenCommand::NAME, &back)));
        Ok(NoResult::default())
    }
    #[plan]
    fn document_close_plan(
        args: &TabCloseArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let closes = match observed(ctx) {
            Some(session) => {
                tab_of(&session.editor.kept().documents, args.tab)?;
                let discard = Discard::planned(args.discard);
                Some(forgets_the_scene(&session.editor, args.tab, discard)?)
            }
            None => None,
        };
        let plan = plan_of(format!("the tab {} closes", args.tab));
        Ok(saying_the_loss(plan, (args.discard, closes), ctx))
    }

    /// The refusal of a command of the calibrator that names a view or a layout that does not fit.
    fn calibrator_refused(
        refusal: crate::calibrator::CalibratorRefusal,
        view: u32,
    ) -> CommandError {
        match refusal {
            crate::calibrator::CalibratorRefusal::NoView => refuse(
                &codes::NO_VIEW,
                t3dd_base::message!(
                    "no view of the calibrator has the number {view}",
                    view = view
                ),
            ),
            crate::calibrator::CalibratorRefusal::TooFewPanes => refuse(
                &codes::TOO_FEW_PANES,
                t3dd_base::message!(
                    "the layout holds fewer panes than the views in panes: close one, or put one \
                     in a window of its own"
                ),
            ),
            crate::calibrator::CalibratorRefusal::PanesTaken => refuse(
                &codes::TOO_FEW_PANES,
                t3dd_base::message!(
                    "the {most} panes of the calibrator are taken: close a view in a pane first",
                    most = t3dd_controls::widgets::MOST_PANES
                ),
            ),
        }
    }

    /// The subject `args` names, refused when nothing has that name, or a backend is given to a
    /// test scene or names none the test image is written for.
    fn subject_of(args: &TestSceneOpenArgs) -> Result<crate::calibrator::Subject, CommandError> {
        crate::calibrator::Subject::named(&args.name, args.backend.as_deref())
            .ok_or_else(|| unknown_name("test scene", &args.name))
    }

    /// The place `args` names, refused when it names none.
    fn place_of(
        args: &TestSceneOpenArgs,
    ) -> Result<Option<crate::calibrator::Place>, CommandError> {
        args.place.as_deref().map(place_named).transpose()
    }

    /// The rows of Tools › Debug.
    ///
    /// Each row in its order, its words in English (a row greyed says why after its name), its
    /// kind, whether it can be played as the calibrator stands, and why not.
    #[command(name = "editor.calibrator.menu.get", effect = observe, example(args = "{}"))]
    pub(crate) fn calibrator_menu(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<DebugMenu, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let kept = &session.editor.kept().calibrator;
        let english = crate::labels::Language::English;
        let rows = crate::calibrator::MENU
            .iter()
            .map(|row| {
                use crate::calibrator::MenuRow;
                let kind = match row {
                    MenuRow::Rule => "rule",
                    MenuRow::Heading(_) => "heading",
                    _ => "row",
                };
                let why = match row {
                    MenuRow::Open(subject) => subject.greyed().map(|greyed| greyed.words(english)),
                    _ => None,
                };
                DebugRow {
                    words: row.words(english),
                    kind: kind.to_owned(),
                    enabled: row.enabled(kept),
                    why,
                }
            })
            .collect();
        Ok(DebugMenu { rows })
    }

    /// Open a test scene in the calibrator.
    ///
    /// `name` is a test scene of the catalogue, or `test-image` with its `backend` (the reference
    /// when none). It opens in the next free pane of the tab of the calibrator, which passes to
    /// the layout that holds it, or past four panes, or with `place` `window`, in a window of its
    /// own; asked in a `pane` while the four are taken, it is refused. A test scene the engine does
    /// not play yet, or a backend the program of the test image does not take, opens a pane that describes it and says why, launching nothing. The tab of
    /// the calibrator comes in front. Answers the number of the view.
    #[command(name = "editor.calibrator.open", effect = control,
              errors(codes::UNKNOWN_NAME, codes::TOO_FEW_PANES),
              example(args = r#"{"name": "test-image", "backend": "reference"}"#))]
    pub(crate) fn calibrator_open(
        args: &TestSceneOpenArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<ViewResult, CommandError> {
        let subject = subject_of(args)?;
        let place = place_of(args)?;
        let session = session(ctx)?;
        session
            .editor
            .kept()
            .calibrator
            .room_for(place)
            .map_err(|refusal| calibrator_refused(refusal, 0))?;
        let kept = session.editor.kept_mut(writ());
        let view = kept.calibrator.open(subject, place);
        kept.documents
            .open_document(crate::calibrator::CALIBRATOR_DOCUMENT);
        Ok(ViewResult { view })
    }
    #[plan]
    fn calibrator_open_plan(
        args: &TestSceneOpenArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let subject = subject_of(args)?;
        let place = place_of(args)?;
        if let Some(session) = observed(ctx) {
            session
                .editor
                .kept()
                .calibrator
                .room_for(place)
                .map_err(|refusal| calibrator_refused(refusal, 0))?;
        }
        Ok(plan_of(format!(
            "the test scene {name} opens in the calibrator",
            name = subject.name()
        )))
    }

    /// Close a view of the calibrator, or every view (`all`).
    ///
    /// Its program is stopped, its file of image removed; the views after it in panes move up a
    /// pane, the tab keeps its layout.
    #[command(name = "editor.calibrator.close", effect = control, errors(codes::NO_VIEW),
              example(args = r#"{"all": true}"#))]
    pub(crate) fn calibrator_close(
        args: &ViewCloseArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let kept = &mut session(ctx)?.editor.kept_mut(writ()).calibrator;
        match args.view {
            _ if args.all => {
                kept.close_all();
            }
            Some(view) if kept.close(view) => {}
            view => {
                return Err(calibrator_refused(
                    crate::calibrator::CalibratorRefusal::NoView,
                    view.unwrap_or_default(),
                ));
            }
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn calibrator_close_plan(
        args: &ViewCloseArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        if !args.all {
            view_known(ctx, args.view.unwrap_or_default())?;
        }
        let views = match args.view {
            Some(view) if !args.all => view.to_string(),
            _ => "all".to_owned(),
        };
        Ok(plan_of(format!(
            "the views {views} of the calibrator close"
        )))
    }

    /// Launch the program of a view of the calibrator again, with the values of the moment.
    #[command(name = "editor.calibrator.program.launch", effect = control, errors(codes::NO_VIEW),
              example(args = r#"{"view": 1}"#))]
    pub(crate) fn calibrator_restart(
        args: &ViewArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?
            .editor
            .kept_mut(writ())
            .calibrator
            .restart(args.view)
            .map_err(|refusal| calibrator_refused(refusal, args.view))?;
        Ok(NoResult::default())
    }
    #[plan]
    fn calibrator_restart_plan(
        args: &ViewArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        view_known(ctx, args.view)?;
        Ok(plan_of(format!(
            "the program of the view {} starts again",
            args.view
        )))
    }

    /// Refused when the session `ctx` lends holds no view `view`.
    fn view_known(ctx: &ObserveCtx<'_>, view: u32) -> Result<(), CommandError> {
        match observed(ctx) {
            Some(session) if session.editor.kept().calibrator.view(view).is_none() => Err(
                calibrator_refused(crate::calibrator::CalibratorRefusal::NoView, view),
            ),
            _ => Ok(()),
        }
    }

    /// Move a view of the calibrator to a window of its own, or back to a pane.
    ///
    /// `place` `window` puts it in a window of its own; `pane` puts it back in the next free pane
    /// of its tab, which passes to the layout that holds it: refused while its four panes are
    /// taken.
    #[command(name = "editor.calibrator.view.move", effect = control,
              errors(codes::NO_VIEW, codes::TOO_FEW_PANES, codes::UNKNOWN_NAME),
              example(args = r#"{"view": 1, "place": "window"}"#))]
    pub(crate) fn calibrator_view_move(
        args: &ViewMoveArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let apart = apart_named(&args.place)?;
        session(ctx)?
            .editor
            .kept_mut(writ())
            .calibrator
            .set_apart(args.view, apart)
            .map_err(|refusal| calibrator_refused(refusal, args.view))?;
        Ok(NoResult::default())
    }
    #[plan]
    fn calibrator_view_move_plan(
        args: &ViewMoveArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let apart = apart_named(&args.place)?;
        view_known(ctx, args.view)?;
        // Back to a pane from a window of its own: refused, as the call is, while the four panes
        // are taken.
        if let Some(session) = observed(ctx) {
            let calibrator = &session.editor.kept().calibrator;
            let in_window = calibrator.view(args.view).is_some_and(|view| view.apart);
            if !apart && in_window {
                calibrator
                    .room_for(Some(crate::calibrator::Place::Pane))
                    .map_err(|refusal| calibrator_refused(refusal, args.view))?;
            }
        }
        Ok(plan_of(format!(
            "the view {} goes to the {}",
            args.view, args.place
        )))
    }

    /// The place named `name`.
    fn place_named(name: &str) -> Result<crate::calibrator::Place, CommandError> {
        crate::calibrator::named(&crate::calibrator::PLACE_NAMES, name)
            .ok_or_else(|| unknown_name("place", name))
    }

    /// Whether the place named `name` is a window of its own.
    fn apart_named(name: &str) -> Result<bool, CommandError> {
        Ok(place_named(name)? == crate::calibrator::Place::Window)
    }

    /// The window of settings `args` asks for a view: the page of the first domain its test scene
    /// judges, or (`own`) the page of the settings of the test scenes themselves.
    fn view_settings(
        session: &Session,
        args: &ViewSettingsArgs,
    ) -> Result<SettingsOpenArgs, CommandError> {
        let view = session
            .editor
            .kept()
            .calibrator
            .view(args.view)
            .ok_or_else(|| {
                calibrator_refused(crate::calibrator::CalibratorRefusal::NoView, args.view)
            })?;
        let domain = if args.own {
            crate::calibrator::OWN_DOMAIN
        } else {
            view.subject.concerns().first().copied().unwrap_or_default()
        };
        let page = crate::config::domain_page(domain);
        Ok(SettingsOpenArgs {
            page: Some(crate::config::page_name(page).to_owned()),
            ..SettingsOpenArgs::default()
        })
    }

    /// Open the window of settings on the settings a view of the calibrator judges.
    ///
    /// The page that ranges the first domain of settings its test scene judges; with `own`, the
    /// page of the settings of the test scenes themselves.
    #[command(name = "editor.calibrator.settings.open", effect = control, errors(codes::NO_VIEW),
              example(args = r#"{"view": 1}"#))]
    pub(crate) fn calibrator_settings(
        args: &ViewSettingsArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        let open = view_settings(session, args)?;
        open_settings(session, &open)
    }
    #[plan]
    fn calibrator_settings_plan(
        args: &ViewSettingsArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        view_known(ctx, args.view)?;
        Ok(plan_of(format!(
            "the window of settings opens on what the view {} judges",
            args.view
        )))
    }

    /// The layout of the tab of the calibrator: `one`, `two_across`, `two_down`, `three`, `four`.
    ///
    /// Refused for a layout that holds fewer panes than the views in panes.
    #[command(name = "editor.calibrator.layout.set", effect = control,
              errors(codes::UNKNOWN_NAME, codes::TOO_FEW_PANES),
              example(args = r#"{"layout": "two_across"}"#))]
    pub(crate) fn calibrator_layout_set(
        args: &CalibratorLayoutArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let layout = layout_named(&args.layout)?;
        session(ctx)?
            .editor
            .kept_mut(writ())
            .calibrator
            .set_layout(layout)
            .map_err(|refusal| calibrator_refused(refusal, 0))?;
        Ok(NoResult::default())
    }
    #[plan]
    fn calibrator_layout_set_plan(
        args: &CalibratorLayoutArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let layout = layout_named(&args.layout)?;
        if let Some(session) = observed(ctx) {
            session
                .editor
                .kept()
                .calibrator
                .fits(layout)
                .map_err(|refusal| calibrator_refused(refusal, 0))?;
        }
        Ok(plan_of(format!(
            "the calibrator takes the layout {}",
            args.layout
        )))
    }

    /// Move a boundary of the tab of the calibrator.
    ///
    /// `across` (between its columns) or `down` (between its rows), at the share of its room the
    /// first column or row takes, from 0 to 1.
    #[command(name = "editor.calibrator.split.set", effect = control, errors(codes::UNKNOWN_NAME),
              example(args = r#"{"edge": "across", "share": 0.5}"#))]
    pub(crate) fn calibrator_split_set(
        args: &CalibratorSplitArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let edge = edge_named(&args.edge)?;
        session(ctx)?
            .editor
            .kept_mut(writ())
            .calibrator
            .set_share(edge, args.share);
        Ok(NoResult::default())
    }
    #[plan]
    fn calibrator_split_set_plan(
        args: &CalibratorSplitArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        edge_named(&args.edge)?;
        Ok(plan_of(format!(
            "the boundary {} of the calibrator moves to {}",
            args.edge, args.share
        )))
    }

    /// The layout named `name`.
    fn layout_named(name: &str) -> Result<t3dd_controls::widgets::PaneLayout, CommandError> {
        crate::calibrator::named(&crate::calibrator::LAYOUT_NAMES, name)
            .ok_or_else(|| unknown_name("layout", name))
    }

    /// The boundary named `name`.
    fn edge_named(name: &str) -> Result<t3dd_controls::widgets::SplitEdge, CommandError> {
        crate::calibrator::named(&crate::calibrator::EDGE_NAMES, name)
            .ok_or_else(|| unknown_name("boundary", name))
    }

    /// Choose a view of the calibrator: the panel of the details shows its test scene.
    #[command(name = "editor.calibrator.set_chosen", effect = control, errors(codes::NO_VIEW),
              example(args = r#"{"view": 1}"#))]
    pub(crate) fn calibrator_choose(
        args: &ViewArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?
            .editor
            .kept_mut(writ())
            .calibrator
            .choose(args.view)
            .map_err(|refusal| calibrator_refused(refusal, args.view))?;
        Ok(NoResult::default())
    }
    #[plan]
    fn calibrator_choose_plan(args: &ViewArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        view_known(ctx, args.view)?;
        Ok(plan_of(format!("the view {} is chosen", args.view)))
    }

    /// What the calibrator shows.
    ///
    /// Its layout, the view chosen, and each view: its test scene, its backend, where it is, what
    /// its program does and why it plays nothing or failed, how many times its program was asked
    /// to start.
    #[command(name = "editor.calibrator.status", effect = observe, example(args = "{}"))]
    pub(crate) fn calibrator_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<CalibratorStatus, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let kept = &session.editor.kept().calibrator;
        let english = crate::labels::Language::English;
        let views = kept
            .views()
            .iter()
            .map(|view| {
                let state = session.editor.calibrator_state(view.id);
                let why = match state {
                    Some(crate::calibrator::ViewState::Failed(why)) => Some(why.words(english)),
                    _ => view.subject.greyed().map(|greyed| greyed.words(english)),
                };
                let place =
                    crate::calibrator::name_of(&crate::calibrator::PLACE_NAMES, view.place());
                ViewStatus {
                    view: view.id,
                    name: view.subject.name().to_owned(),
                    backend: view.subject.backend().map(|one| one.as_str().to_owned()),
                    place: place.to_owned(),
                    // Not yet heard by the window: what it will show at its next boundary.
                    state: state
                        .map_or(
                            if view.plays() {
                                crate::calibrator::ViewState::Making.name()
                            } else {
                                crate::calibrator::ViewState::Describing.name()
                            },
                            crate::calibrator::ViewState::name,
                        )
                        .to_owned(),
                    why,
                    launches: view.launches,
                }
            })
            .collect();
        Ok(CalibratorStatus {
            layout: crate::calibrator::name_of(&crate::calibrator::LAYOUT_NAMES, kept.layout())
                .to_owned(),
            chosen: kept.chosen(),
            views,
        })
    }

    /// Open a section of a panel, or fold it.
    ///
    /// `panel` is the panel's number; past the panels, the welcome, whose one section (0) is the
    /// family of the recent documents. The sections are those of the properties, of the game
    /// setup, of the quality, of the generation, and the categories of the palette. A way of
    /// looking kept for the session, never undone.
    #[command(name = "editor.fold.set", effect = control, errors(codes::UNKNOWN),
              example(args = r#"{"panel": 2, "section": 3, "open": true}"#))]
    pub(crate) fn fold_set(
        args: &FoldArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let place = fold_place(args)?;
        let folds = &mut session(ctx)?.editor.kept_mut(writ()).folds;
        if !folds.set(place, args.section, args.open) {
            return Err(unknown("place that folds", args.panel));
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn fold_set_plan(args: &FoldArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        fold_place(args)?;
        let what = if args.open { "opens" } else { "folds" };
        Ok(plan_of(format!(
            "the section {section} of the place {panel} {what}",
            section = args.section,
            panel = args.panel
        )))
    }

    /// The place `args` folds, among the places that fold: the one check of the call and of its
    /// plan; refused (`editor.unknown`) for no such place. A section past the bits of a word is
    /// refused at once by the bounds of the arguments (`LAST_FOLD_SECTION`).
    fn fold_place(args: &FoldArgs) -> Result<usize, CommandError> {
        let place = usize::try_from(args.panel).unwrap_or(usize::MAX);
        if crate::panels::Folds::OPENING
            .open_at(place, args.section)
            .is_none()
        {
            return Err(unknown("place that folds", args.panel));
        }
        Ok(place)
    }

    /// Keep a line of a list of the row bar over the view.
    ///
    /// `list` is the rank of the list among the items of the bar: the mode, the field of view,
    /// the step of the grid, of the angle, of the scale (the speed is the camera's:
    /// `editor.camera_speed.set`); `line` its line. The view follows at the image.
    #[command(name = "editor.view_tool.set", effect = control, errors(codes::UNKNOWN),
              example(args = r#"{"list": 7, "line": 2}"#))]
    pub(crate) fn view_tool_set(
        args: &ViewToolArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        let mut choices = editor.kept().view_tools;
        view_choice(&mut choices, args)?;
        editor.kept_mut(writ()).view_tools = choices;
        Ok(NoResult::default())
    }
    #[plan]
    fn view_tool_set_plan(
        args: &ViewToolArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        view_choice(&mut crate::view_tools::ViewChoices::default(), args)?;
        Ok(plan_of(format!(
            "the list {list} of the bar over the view keeps its line {line}",
            list = args.list,
            line = args.line
        )))
    }

    /// `choices` with what `args` keeps: refused for no list that keeps a line, or no such line.
    fn view_choice(
        choices: &mut crate::view_tools::ViewChoices,
        args: &ViewToolArgs,
    ) -> Result<(), CommandError> {
        let item = usize::try_from(args.list).unwrap_or(usize::MAX);
        let line = usize::try_from(args.line).unwrap_or(usize::MAX);
        // The list first: an item that keeps no line is named, not the line asked of it.
        if crate::view_tools::ViewChoices::lines_of(item).is_none() {
            return Err(unknown("list of the bar over the view", args.list));
        }
        if choices.set(item, line) {
            Ok(())
        } else {
            Err(unknown("line of this list of the bar", args.line))
        }
    }

    /// How the file browser shows its files: a grid of tiles, or a list.
    ///
    /// `tile` is the side of the tiles, in points; 0 keeps the chart's (`editor.chart.tile`).
    #[command(name = "editor.files_view.set", effect = control, errors(codes::BAD_SIZE),
              example(args = r#"{"grid": true, "tile": 96.0}"#))]
    pub(crate) fn files_view_set(
        args: &FilesViewArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        let tile = tile_side(args, &session.settings.followed().look_values(false))?;
        let kept = session.editor.kept_mut(writ());
        kept.files_grid = args.grid;
        kept.files_tile = tile;
        Ok(NoResult::default())
    }
    #[plan]
    fn files_view_set_plan(
        args: &FilesViewArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let look = observed(ctx)
            .map_or_else(t3dd_controls::settings::LookValues::default, |session| {
                session.settings.followed().look_values(false)
            });
        tile_side(args, &look)?;
        Ok(plan_of(format!(
            "the files are shown in a grid: {grid}; tiles of {tile} points (0: the chart's)",
            grid = args.grid,
            tile = args.tile
        )))
    }

    /// The side of the tiles `args` gives: 0 (the chart's), or within the bounds of the tiles
    /// (`controls.look.tile_least` and `tile_most`, as `look` holds them); refused otherwise.
    fn tile_side(
        args: &FilesViewArgs,
        look: &t3dd_controls::settings::LookValues,
    ) -> Result<f64, CommandError> {
        if args.tile == 0.0 || (look.tile_least..=look.tile_most).contains(&args.tile) {
            Ok(args.tile)
        } else {
            Err(refuse(
                &codes::BAD_SIZE,
                t3dd_base::message!(
                    "{tile} is no side of a tile: 0, or from {least} to {most} points \
                     (controls.look.tile_least, tile_most)",
                    tile = args.tile,
                    least = look.tile_least,
                    most = look.tile_most
                ),
            ))
        }
    }

    /// The entity `args` holds an axis for, none without one: refused (`editor.gone`) when it is
    /// not in the world of `swarm`, the one check of the call and of its plan (none where the
    /// world is not lent).
    fn field_entity(
        args: &FieldArgs,
        swarm: Option<&crate::swarm::Swarm>,
    ) -> Result<Option<EntityHandle>, CommandError> {
        let entity = (args.entity_generation != 0)
            .then(|| {
                handle(&EntityArgs {
                    index: args.entity_index,
                    generation: args.entity_generation,
                })
            })
            .transpose()?;
        if let (Some(entity), Some(swarm)) = (entity, swarm)
            && !swarm.holds(entity)
        {
            return Err(entity_gone());
        }
        Ok(entity)
    }

    /// Writes the value `args` gives its field into `fields`, which change only when it is
    /// taken: refused for no field of that name (`editor.unknown_name`; a field that carries a
    /// setting of the engine is written by `setting.set`), a value that does not fit it
    /// (`editor.setting_refused`), an axis held for no entity (`editor.gone`).
    fn field_written(
        fields: &mut crate::panels::FieldValues,
        args: &FieldArgs,
        entity: Option<EntityHandle>,
    ) -> Result<(), CommandError> {
        use crate::panels::FieldRefusal;
        fields
            .set(&args.field, &args.value, entity)
            .map_err(|refusal| match refusal {
                FieldRefusal::Unknown => refuse(
                    &codes::UNKNOWN_NAME,
                    t3dd_base::message!(
                        "no field of the panels is named {field} (a field that shows a setting \
                         of the engine is written by setting.set)",
                        field = args.field
                    ),
                ),
                FieldRefusal::Unfit => refuse(
                    &codes::SETTING_REFUSED,
                    t3dd_base::message!(
                        "{value} does not fit the field {field}",
                        value = args.value,
                        field = args.field
                    ),
                ),
                FieldRefusal::NoEntity => refuse(
                    &codes::GONE,
                    t3dd_base::message!("an axis is held for an entity: none is named"),
                ),
            })
    }

    /// Give a field of a panel that carries no setting of the engine its value.
    ///
    /// `field` names it: `list.<name>` (a rank), `asset.<rank>` (a rank, or `none`), `model` (a
    /// rank), `palette.category` (a rank, or `all`), `library.<band|welcome>.kind` (a rank, or
    /// `recent`), `library.<band|welcome>.template` (a rank, or `none`), `form.<form>.<field>`
    /// (`true`, a number, a text, `#rrggbb`, two numbers for a span), `axis_held.<axis>` (`true`
    /// or `false`, for the entity named). The panels show it at the image. Data of example until
    /// the engine has them; never undone.
    #[command(name = "editor.field.set", effect = control, errors(codes::UNKNOWN_NAME, codes::SETTING_REFUSED, codes::GONE),
              example(args = r#"{"field": "list.generation.family", "value": "1"}"#))]
    pub(crate) fn field_set(
        args: &FieldArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        // An axis is held for an entity that is there.
        let entity = field_entity(args, Some(&session.swarm))?;
        // The values change only when the value is taken: written in place.
        field_written(&mut session.editor.kept_mut(writ()).fields, args, entity)?;
        Ok(NoResult::default())
    }
    #[plan]
    fn field_set_plan(args: &FieldArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        // Judged as the call judges: the entity an axis is held for, then the field and its
        // value, against what is kept (where the world is lent), else the values of the opening.
        let session = observed(ctx);
        let entity = field_entity(args, session.map(|session| &session.swarm))?;
        let mut fields = session.map_or_else(crate::panels::FieldValues::opening, |session| {
            session.editor.kept().fields.clone()
        });
        field_written(&mut fields, args, entity)?;
        Ok(plan_of(format!(
            "the field {field} takes {value}",
            field = args.field,
            value = args.value
        )))
    }

    /// `text`, its spaces at the ends left out: refused, saying `first`, when nothing is left.
    fn given(text: &str, first: t3dd_base::ErrorMessage) -> Result<&str, CommandError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(refuse(&codes::NO_NAME, first));
        }
        Ok(text)
    }

    /// The folder `folder` names ([`given`]), made absolute from the folder the editor runs in
    /// (`std::path::absolute`, which reads no disk): what the projects opened and
    /// `editor.project.path` keep, whatever folder a terminal asked from.
    fn project_folder(folder: &str) -> Result<String, CommandError> {
        let folder = given(
            folder,
            t3dd_base::message!("a folder of a project is named first"),
        )?;
        Ok(std::path::absolute(folder)
            .ok()
            .and_then(|path| path.to_str().map(str::to_owned))
            .unwrap_or_else(|| folder.to_owned()))
    }

    /// Forget a project among the projects opened.
    ///
    /// Its folder leaves File › Recent projects and the window of the projects; no file is removed.
    /// Refused for a folder that is not among them (`editor.unknown_name`).
    #[command(name = "editor.recent_project.remove", effect = control, no_way_back(reason = "the place of the project among those opened"),
              errors(codes::NO_NAME, codes::UNKNOWN_NAME),
              example(args = r#"{"folder": "Games/Castle"}"#))]
    pub(crate) fn recent_project_remove(
        args: &FolderArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let folder = project_folder(&args.folder)?;
        let session = session(ctx)?;
        let at = recent_project(&session.editor, &folder)?;
        session.editor.kept_mut(writ()).recent_projects.remove(at);
        Ok(NoResult::default())
    }
    #[plan]
    fn recent_project_remove_plan(
        args: &FolderArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let folder = project_folder(&args.folder)?;
        if let Some(session) = observed(ctx) {
            recent_project(&session.editor, &folder)?;
        }
        Ok(plan_of(format!(
            "the project at {folder} leaves the projects opened"
        )))
    }

    /// Show the folder of a project in the program of the files of the system.
    ///
    /// Its folder alone is shown: nothing of it is opened. For a project opened before or the one
    /// shown; refused for another folder (`editor.unknown_name`).
    #[command(name = "editor.project.open_files", effect = control,
              errors(codes::NO_NAME, codes::UNKNOWN_NAME),
              example(args = r#"{"folder": "Games/Castle"}"#))]
    pub(crate) fn project_open_files(
        args: &FolderArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let folder = project_folder(&args.folder)?;
        let editor = &mut session(ctx)?.editor;
        project_known(editor, &folder)?;
        editor.files_asked = Some(folder);
        Ok(NoResult::default())
    }
    #[plan]
    fn project_open_files_plan(
        args: &FolderArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let folder = project_folder(&args.folder)?;
        if let Some(session) = observed(ctx) {
            project_known(&session.editor, &folder)?;
        }
        Ok(plan_of(format!("the system shows the folder {folder}")))
    }

    /// `folder` is that of the project shown, or of one opened before; refused otherwise
    /// ([`recent_project`]).
    fn project_known(editor: &crate::session::Editor, folder: &str) -> Result<(), CommandError> {
        if !same_folder(&editor.scene.project, std::path::Path::new(folder)) {
            recent_project(editor, folder)?;
        }
        Ok(())
    }

    /// Where `folder` is among the projects opened: the one check of the call and of its plan;
    /// refused (`editor.unknown_name`) for one not there.
    fn recent_project(
        editor: &crate::session::Editor,
        folder: &str,
    ) -> Result<usize, CommandError> {
        editor
            .kept()
            .recent_projects
            .iter()
            .position(|known| known == folder)
            .ok_or_else(|| unknown_name("project opened", folder))
    }

    /// Open the folder of a project.
    ///
    /// The editor and its windows stay open. The folder is read off the images; then the scene
    /// closes, the engine of the project before stops, and another starts on the project. The answer
    /// is `pending`: `editor.project.get_change` says where the change is, and its end. The link of a
    /// program is cut meanwhile: it attaches to the same process again, as `t3dd` does by itself. A
    /// scene with changes not saved is refused (`editor.unsaved`), unless `discard` forgets them
    /// (called by a program, a person agrees to it first, by every way in), and
    /// another change under way too (`editor.changing_project`). The project already open is read
    /// again, its engine kept, and the answer is `done`; without an engine, one starts on it. With
    /// `window`, a second editor opens on it and nothing here changes. With `tab`, the project shown
    /// stays open in its tab, its engine stopped, its changes not saved kept in memory: none is asked
    /// about. A project open in a tab is shown again by the same call, as it was left: this is how a
    /// program reaches one that is not shown. Refused while the engine has work under way
    /// (`editor.work_under_way`), unless `stop_work` stops it. Once
    /// read, the window says so with `opened` (only it: a folder it did not just read is refused,
    /// `editor.not_read`): the project comes first among the projects opened, what the browser chose
    /// and scrolled in the one before goes, and `editor.project.path` is written for it.
    #[command(name = "editor.project.open", effect = control, undone_by(command = "editor.project.open", while = "no change not saved was forgotten"),
              errors(codes::NO_NAME, codes::NOT_READ, codes::UNSAVED, codes::MAKING, codes::CHANGING_PROJECT,
                     codes::WORK_UNDER_WAY),
              example(args = r#"{"folder": "Games/Castle"}"#))]
    pub(crate) fn project_open(
        args: &ProjectArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let folder = project_folder(&args.folder)?;
        let invocation = ctx.site().invocation().number();
        let discard = Discard::called(args.discard, ctx);
        let work = work_left(ctx.registry(), args.stop_work);
        let session = session(ctx)?;
        if args.opened {
            // Only the folder the window just read: taken once.
            let at = project_read(&folder, &session.editor.project_read)?;
            session.editor.project_read.remove(at);
            let most = session.recent_projects_most();
            let came_back = session.editor.tabs.settled();
            let kept = session.editor.kept_mut(writ());
            // Another project shown: what the browser chose and scrolled in the one before goes
            // with it; one that came back from its tab has its own.
            if !came_back {
                kept.folder = None;
                kept.folders_open = [true; crate::session::FOLDER_BRANCHES];
                kept.scrolls[crate::session::FOLDERS_SCROLL] = 0.0;
                kept.scrolls[PanelId::Files.rank()] = 0.0;
            }
            // Among the projects opened, the most recent first, the oldest forgotten past
            // `editor.recent_projects_most`.
            kept.recent_projects.retain(|known| *known != folder);
            kept.recent_projects.insert(0, folder);
            kept.recent_projects.truncate(most);
            return Ok(Applied::Done);
        }
        if args.window {
            session.editor.apart_asked = Some(folder);
            return Ok(Applied::Done);
        }
        let editor = &mut session.editor;
        let changes = may_open_project(editor, (&folder, args.tab), discard, work)?;
        if !changes {
            ask_project(editor, folder);
            return Ok(Applied::Done);
        }
        let keeps = keeps_place(editor, &folder, args.tab);
        let shown = project_shown(editor, keeps);
        editor.tabs.asked(keeps && !never_opened(editor), false);
        let answer = start_change(editor, folder.clone(), invocation);
        project_left(ctx, shown, &folder);
        Ok(answer)
    }

    /// Whether the project shown never opened, with nothing to lose: it leaves no tab behind it.
    /// One still served while another was not read, or not made, did open.
    fn never_opened(editor: &crate::session::Editor) -> bool {
        editor.change.step() == crate::project_change::ChangeStep::Failed
            && same_folder(
                &editor.scene.project,
                std::path::Path::new(editor.change.project()),
            )
            && !editor.tabs.returned()
            && !editor.history.unsaved()
    }

    /// The window is to read the folder `folder` of a project.
    fn ask_project(editor: &mut crate::session::Editor, folder: String) {
        let kept = editor.kept_mut(writ());
        kept.project = Some(folder);
        kept.project_asked = kept.project_asked.wrapping_add(1);
    }

    /// The change to the project of `folder` begins, asked by the call `invocation`: its folder read
    /// first.
    fn start_change(
        editor: &mut crate::session::Editor,
        folder: String,
        invocation: u64,
    ) -> Applied {
        let point = editor.history.point();
        editor.change.ask(folder.clone(), point, invocation);
        ask_project(editor, folder);
        Applied::ReadLater(ProjectGetChangeCommand::REF.name)
    }

    /// Whether the scene shown is kept, and none of its changes lost, as the project of `folder`
    /// opens: it has a tab, or is asked one (`tab`); or it is shown already, back from its tab, its
    /// engine not started.
    pub(crate) fn keeps_place(editor: &crate::session::Editor, folder: &str, tab: bool) -> bool {
        let folder = std::path::Path::new(folder);
        if same_folder(&editor.scene.project, folder) {
            return editor.tabs.returned();
        }
        tab || editor.tabs.place(folder).is_some()
    }

    /// How many works of the engine a call that leaves it would stop without a word: none when it
    /// says it stops them (`stops`).
    fn work_left(registry: &t3dd_command::Registry, stops: bool) -> usize {
        if stops { 0 } else { registry.jobs_under_way() }
    }

    /// No work is under way in the engine; refused (`editor.work_under_way`) otherwise.
    fn no_work_left(work: usize) -> Result<(), CommandError> {
        if work == 0 {
            return Ok(());
        }
        Err(refuse(
            &codes::WORK_UNDER_WAY,
            t3dd_base::message!(
                "the engine of the project has {work} works under way: `job.list` names them; call \
                 again once they end, or with `stop_work` to stop them",
                work = work
            ),
        ))
    }
    #[plan]
    fn project_open_plan(args: &ProjectArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let folder = project_folder(&args.folder)?;
        if args.opened {
            if let Some(session) = observed(ctx) {
                project_read(&folder, &session.editor.project_read)?;
            }
            return Ok(plan_of(format!(
                "the project at {folder}, read, comes first among the projects opened"
            )));
        }
        if args.window {
            return Ok(plan_of(format!(
                "another editor opens on the folder {folder}, this one stays as it is"
            )));
        }
        let changes = match observed(ctx) {
            Some(session) => {
                let discard = Discard::planned(args.discard);
                let work = work_left(ctx.registry(), args.stop_work);
                let editor = &session.editor;
                let changes = may_open_project(editor, (&folder, args.tab), discard, work)?;
                if changes && keeps_place(editor, &folder, args.tab) {
                    return Ok(plan_of(format!(
                        "the folder {folder} is read, then an engine starts on it; the project shown \
                         stays in its tab, its changes kept"
                    )));
                }
                Some(changes)
            }
            None => None,
        };
        let plan = plan_of(if changes.unwrap_or(true) {
            format!("the folder {folder} is read, then an engine starts on it in place of this one")
        } else {
            format!("the folder {folder}, already open, is read again")
        });
        Ok(saying_the_loss(plan, (args.discard, changes), ctx))
    }

    /// Make a new project, then open it.
    ///
    /// It goes in a folder of its name, in `folder`, or in the one the editor proposes: the folders
    /// of a project, an empty scene it opens with, its settings, and its files for git as
    /// `project.vcs.*` says. Made whole or not at all, off the images; a folder that holds something is
    /// refused (`project.already_exists`), never written. Then it opens as `editor.project.open`
    /// does, `tab`, `window`, `discard` and `stop_work` the same: the answer is `pending`, and
    /// `editor.project.get_change` says the end, or why it was not made, by its code: a disk full, a
    /// folder nobody may write in. A name no system takes is refused at once
    /// (`project.name_invalid`). `t3dd project create` makes one without an editor.
    #[command(name = "editor.project.create", effect = control, undone_by(command = "editor.project.open", while = "no change not saved was forgotten"),
              errors(project::NAME_INVALID, project::ALREADY_EXISTS, project::PATH_TOO_LONG,
                     codes::UNKNOWN_NAME, codes::UNSAVED, codes::MAKING, codes::CHANGING_PROJECT,
                     codes::WORK_UNDER_WAY),
              example(args = r#"{"name": "Castle", "folder": "Games"}"#))]
    pub(crate) fn project_create(
        args: &ProjectCreateArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let invocation = ctx.site().invocation().number();
        let discard = Discard::called(args.discard, ctx);
        let work = work_left(ctx.registry(), args.stop_work);
        let session = session(ctx)?;
        let (project, folder) = project_to_make(args, &session.new_project_folder())?;
        let git = session.settings.followed().vcs.now();
        let make = crate::project_change::ToMake {
            project,
            git: git.prepare.then(|| git.clone()),
        };
        let editor = &mut session.editor;
        may_create_project(editor, (&folder, args), discard, work)?;
        editor.make_asked = Some(make);
        if args.window {
            let point = editor.history.point();
            editor.change.ask_apart(folder.clone(), point, invocation);
            ask_project(editor, folder);
            return Ok(Applied::ReadLater(ProjectGetChangeCommand::REF.name));
        }
        let parks = args.tab && !never_opened(editor);
        let shown = project_shown(editor, args.tab);
        editor.tabs.asked(parks, false);
        let answer = start_change(editor, folder.clone(), invocation);
        project_left(ctx, shown, &folder);
        Ok(answer)
    }
    #[plan]
    fn project_create_plan(
        args: &ProjectCreateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let Some(session) = observed(ctx) else {
            let (_, folder) = project_to_make(args, std::path::Path::new(""))?;
            let plan = plan_of(format!("the project {folder} is made, then opens"));
            return Ok(saying_the_loss(plan, (args.discard, None), ctx));
        };
        let (_, folder) = project_to_make(args, &session.new_project_folder())?;
        let discard = Discard::planned(args.discard);
        let work = work_left(ctx.registry(), args.stop_work);
        may_create_project(&session.editor, (&folder, args), discard, work)?;
        let plan = plan_of(if args.window {
            format!("the project {folder} is made, then another editor opens on it")
        } else if args.tab {
            format!(
                "the project {folder} is made, then an engine starts on it; the project shown stays \
                 in its tab, its changes kept"
            )
        } else {
            format!(
                "the project {folder} is made, then an engine starts on it in place of this one"
            )
        });
        let closes = !args.window && !args.tab;
        Ok(saying_the_loss(plan, (args.discard, Some(closes)), ctx))
    }

    /// The project `args` asks to make, and its folder in words: in `proposed` unless it names one.
    /// The one check of the call and of its plan, on no disk.
    fn project_to_make(
        args: &ProjectCreateArgs,
        proposed: &std::path::Path,
    ) -> Result<(NewProject, String), CommandError> {
        let start = StartScene::named(&args.template)
            .ok_or_else(|| unknown_name("template of a project", &args.template))?;
        let parent = if args.folder.trim().is_empty() {
            proposed.to_path_buf()
        } else {
            std::path::PathBuf::from(project_folder(&args.folder)?)
        };
        let project = NewProject::new(&args.name, parent, start)
            .map_err(|refused| CommandError(refused.error()))?;
        let folder = project.folder().display().to_string();
        Ok((project, folder))
    }

    /// The project of `folder`, which `args` asks to make, may open: refused as `editor.project.open`
    /// refuses it, and when it is open already, in the window or in a tab.
    fn may_create_project(
        editor: &crate::session::Editor,
        (folder, args): (&str, &ProjectCreateArgs),
        discard: Discard,
        work: usize,
    ) -> Result<(), CommandError> {
        let path = std::path::Path::new(folder);
        let shown = !editor.change.closed() && same_folder(&editor.scene.project, path);
        if shown || editor.tabs.place(path).is_some() {
            let taken = t3dd_project_settings::NotCreated::Taken(path.to_path_buf());
            return Err(CommandError(taken.error()));
        }
        if args.window {
            return no_change_under_way(editor);
        }
        may_open_project(editor, (folder, args.tab), discard, work).map(|_| ())
    }

    /// Whether opening `folder` changes the project, checked for the call and its plan: refused while
    /// another change is under way; one that closes the scene, while a world is made or a work is
    /// under way (`work`, how many), and with changes not saved, not forgotten and not kept in a tab.
    fn may_open_project(
        editor: &crate::session::Editor,
        (folder, tab): (&str, bool),
        discard: Discard,
        work: usize,
    ) -> Result<bool, CommandError> {
        no_change_under_way(editor)?;
        let changes = changes_project(editor, folder);
        if changes {
            no_world_made(editor)?;
            no_work_left(work)?;
            if !keeps_place(editor, folder, tab) {
                kept_or_forgotten(editor, discard)?;
            }
        }
        Ok(changes)
    }

    /// No change of project is under way; refused (`editor.changing_project`) otherwise.
    fn no_change_under_way(editor: &crate::session::Editor) -> Result<(), CommandError> {
        if editor.change.step().under_way() {
            return Err(refuse(
                &codes::CHANGING_PROJECT,
                t3dd_base::message!(
                    "the project {project} is being opened or closed: call again once it is",
                    project = editor.change.project().to_owned()
                ),
            ));
        }
        Ok(())
    }

    /// Close a project.
    ///
    /// The one shown, or the one of `folder`, open in a tab. The editor does not quit. The project
    /// shown closed, its engine stops and that of the tab beside it starts; the last one closed, the
    /// window of the projects shows (`editor.project.after_last_close`). The answer is then `pending`:
    /// `editor.project.get_change` says `ready`, or `closed` for the last one, at its end. The link of a
    /// program is cut meanwhile: it attaches to the same process again. A project in a tab not shown
    /// has no engine: it closes at once, and the answer is `done`. A scene with changes not saved is
    /// refused (`editor.unsaved`), unless `discard` forgets them (called by a program, a person agrees
    /// to it first); work under way in the engine too (`editor.work_under_way`), unless `stop_work`
    /// stops it. Refused when none is open (`editor.no_project`), when `folder` is not open
    /// (`editor.unknown_name`), and while another change is under way (`editor.changing_project`).
    #[command(name = "editor.project.close", effect = control, undone_by(command = "editor.project.open", while = "no change not saved was forgotten"),
              errors(codes::NO_PROJECT, codes::UNSAVED, codes::MAKING, codes::CHANGING_PROJECT,
                     codes::NO_NAME, codes::UNKNOWN_NAME, codes::WORK_UNDER_WAY),
              example(args = "{}"))]
    pub(crate) fn project_close(
        args: &ProjectCloseArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let invocation = ctx.site().invocation().number();
        let discard = Discard::called(args.discard, ctx);
        let work = work_left(ctx.registry(), args.stop_work);
        let editor = &mut session(ctx)?.editor;
        if let Some(folder) = may_close_project(editor, &args.folder, discard, work)? {
            let forgot = (editor.tabs.place(&folder)).is_some_and(crate::tabs::Place::unsaved);
            let _closed = editor.tabs.close(&folder);
            // Shown again in a tab of its own: the project in front stays open.
            let back = ProjectArgs {
                tab: true,
                ..reopening(&folder)
            };
            scene_left(ctx, forgot, Some((ProjectOpenCommand::NAME, &back)));
            return Ok(Applied::Done);
        }
        let back = reopening(&editor.scene.project);
        let forgot = editor.history.unsaved();
        let beside = editor.tabs.neighbour(&editor.scene.project);
        if let Some(beside) = beside.map(|folder| folder.display().to_string()) {
            editor.tabs.asked(false, true);
            let answer = start_change(editor, beside, invocation);
            let back = ProjectArgs { tab: true, ..back };
            scene_left(ctx, forgot, Some((ProjectOpenCommand::NAME, &back)));
            return Ok(answer);
        }
        let point = editor.history.point();
        editor.change.ask_close(point, invocation);
        scene_left(ctx, forgot, Some((ProjectOpenCommand::NAME, &back)));
        Ok(Applied::ReadLater(ProjectGetChangeCommand::REF.name))
    }
    #[plan]
    fn project_close_plan(
        args: &ProjectCloseArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        if let Some(session) = observed(ctx) {
            let discard = Discard::planned(args.discard);
            let work = work_left(ctx.registry(), args.stop_work);
            may_close_project(&session.editor, &args.folder, discard, work)?;
        }
        let plan = plan_of(
            t3dd_base::message!("the project closes, its engine stops, the editor stays")
                .to_string(),
        );
        Ok(saying_the_loss(plan, (args.discard, Some(true)), ctx))
    }

    /// The project of `folder` may close, the one shown when it is empty: the one check of the call
    /// and of its plan. Its folder when it lies in a tab not shown, none for the one shown.
    fn may_close_project(
        editor: &crate::session::Editor,
        folder: &str,
        discard: Discard,
        work: usize,
    ) -> Result<Option<std::path::PathBuf>, CommandError> {
        no_change_under_way(editor)?;
        if !folder.is_empty() {
            let folder = std::path::PathBuf::from(project_folder(folder)?);
            if editor.change.closed() || !same_folder(&editor.scene.project, &folder) {
                let place = editor
                    .tabs
                    .place(&folder)
                    .ok_or_else(|| unknown_name("project open", &folder.display().to_string()))?;
                if place.unsaved() {
                    may_forget(&place.editor.scene.name, discard)?;
                }
                return Ok(Some(folder));
            }
        }
        not_making(editor)?;
        no_work_left(work)?;
        kept_or_forgotten(editor, discard)?;
        Ok(None)
    }

    /// Show the project of the next tab, or of the one before with `back`, around the ends.
    ///
    /// As `editor.project.open` with its folder: the project shown stays in its tab, its engine
    /// stopped, its changes kept. Refused when no other project is open in a tab
    /// (`editor.no_project`).
    #[command(name = "editor.project.open_next", effect = control,
              errors(codes::NO_PROJECT, codes::MAKING, codes::CHANGING_PROJECT, codes::WORK_UNDER_WAY),
              example(args = r#"{"back": true}"#))]
    pub(crate) fn project_open_next(
        args: &ProjectNextArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let invocation = ctx.site().invocation().number();
        let work = work_left(ctx.registry(), args.stop_work);
        let editor = &mut session(ctx)?.editor;
        let folder = tab_beside(editor, args.back, work)?;
        editor.tabs.asked(true, false);
        Ok(start_change(editor, folder, invocation))
    }
    #[plan]
    fn project_open_next_plan(
        args: &ProjectNextArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let folder = match observed(ctx) {
            Some(session) => {
                let work = work_left(ctx.registry(), args.stop_work);
                tab_beside(&session.editor, args.back, work)?
            }
            None => String::new(),
        };
        Ok(plan_of(format!(
            "the project of the tab beside is shown, an engine starts on it: {folder}"
        )))
    }

    /// The folder of the tab beside the one shown, which may be shown now.
    fn tab_beside(
        editor: &crate::session::Editor,
        back: bool,
        work: usize,
    ) -> Result<String, CommandError> {
        no_change_under_way(editor)?;
        let beside = editor.tabs.beside(&editor.scene.project, back);
        let folder = beside.ok_or_else(|| {
            refuse(
                &codes::NO_PROJECT,
                t3dd_base::message!(
                    "no other project is open in a tab: `editor.project.open` with `tab` opens one"
                ),
            )
        })?;
        no_world_made(editor)?;
        no_work_left(work)?;
        Ok(folder.display().to_string())
    }

    /// List the projects opened before, the most recent first.
    ///
    /// With `search`, those whose name or folder holds these words, letters of any case alike. `open`
    /// is the project shown; `gone` a folder the window of the projects no longer found the last time
    /// it looked. `tab`, one open in a tab of this window, shown or not; `unsaved`, one open with
    /// changes not saved. `example` is the folder of the project of example, which
    /// `editor.project.open` opens as any other.
    #[command(name = "editor.project.list", effect = observe,
              example(args = r#"{"search": "castle"}"#))]
    pub(crate) fn project_list(
        args: &ProjectListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ProjectsListed, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let editor = &session.editor;
        let searched = args.search.trim();
        let open = |folder: &str| {
            !editor.change.closed()
                && same_folder(&editor.scene.project, std::path::Path::new(folder))
        };
        let projects = session
            .recent_projects_shown()
            .iter()
            .map(|folder| {
                let shown = open(folder);
                let place = editor.tabs.place(std::path::Path::new(folder));
                ProjectListed {
                    name: project_name(folder),
                    folder: folder.clone(),
                    open: shown,
                    gone: editor.projects_gone.contains(folder),
                    tab: shown || place.is_some(),
                    unsaved: (shown && editor.history.unsaved())
                        || place.is_some_and(crate::tabs::Place::unsaved),
                }
            })
            .filter(|project| {
                let holds = |words: &str| t3dd_controls::widgets::holds(words, searched);
                searched.is_empty() || holds(&project.name) || holds(&project.folder)
            })
            .collect();
        Ok(ProjectsListed {
            projects,
            example: crate::args::SAMPLE_PROJECT.to_owned(),
        })
    }

    /// The name of the project in `folder`: that of the folder.
    pub(crate) fn project_name(folder: &str) -> String {
        crate::panels::Project::named(std::path::Path::new(folder)).name
    }

    /// Whether an engine starts for the project of `folder`: it is not the one open, or none serves
    /// it.
    pub(crate) fn changes_project(editor: &crate::session::Editor, folder: &str) -> bool {
        editor.change.no_engine()
            || !same_folder(&editor.scene.project, std::path::Path::new(folder))
    }

    /// Whether `one` and `other` name one folder, by their words alone ([`resolved`]).
    pub(crate) fn same_folder(one: &std::path::Path, other: &std::path::Path) -> bool {
        // As written first: the common case, asked at each turn, takes no memory.
        one == other || resolved(one) == resolved(other)
    }

    /// Where the change of project asked last is.
    ///
    /// What follows `editor.project.open`, whose answer is `pending`: read again until `state` is
    /// `ready` or `failed`. Without an engine (a project that did not start), the editor answers it
    /// all the same, and `editor.project.open` tries again or goes back to the project `served`.
    #[command(name = "editor.project.get_change", effect = observe,
              example(args = r#"{"invocation": "0"}"#))]
    pub(crate) fn project_get_change(
        _args: &ChangeArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ProjectChangeState, CommandError> {
        let editor = &observed(ctx).ok_or_else(session_missing)?.editor;
        let change = &editor.change;
        let faulty = change.faulty_file().unwrap_or_default();
        Ok(ProjectChangeState {
            state: change.step().name().to_owned(),
            waits_for: change.waits_for().to_owned(),
            invocation: change.invocation(),
            project: change.project().to_owned(),
            served: change.served().to_owned(),
            engine: !change.no_engine(),
            runs: editor.runs.name().to_owned(),
            error: change.error().to_owned(),
            error_code: change.error_code().to_owned(),
            file: faulty.path,
            line: faulty.line,
            column: faulty.column,
            remedy: change.remedy(),
        })
    }

    /// Where `folder` is among the folders the window read and no call took yet (`read`): the one
    /// check of the call with `opened` and of its plan; refused (`editor.not_read`) for any other.
    fn project_read(folder: &str, read: &[String]) -> Result<usize, CommandError> {
        if let Some(at) = read.iter().position(|known| known == folder) {
            return Ok(at);
        }
        Err(refuse(
            &codes::NOT_READ,
            t3dd_base::message!(
                "the window did not read {folder}: `opened` is the window's own, once it read it",
                folder = folder
            ),
        ))
    }

    /// Make a collection, in the column of the folders of the file browser.
    ///
    /// Answers its rank among the collections. Refused for an empty name (spaces alone count as
    /// none), and once the collections kept hold `editor.collections_most` (`editor.full`).
    #[command(name = "editor.collection.create", effect = control, errors(codes::NO_NAME, codes::FULL),
              example(args = r#"{"name": "Rocks"}"#))]
    pub(crate) fn collection_create(
        args: &NamedArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<RankResult, CommandError> {
        let name = named(args)?;
        let session = session(ctx)?;
        collection_room(session)?;
        let collections = &mut session.editor.kept_mut(writ()).collections;
        collections.push(name.to_owned());
        Ok(RankResult {
            rank: t3dd_base::saturated_u32(collections.len() - 1),
        })
    }
    #[plan]
    fn collection_create_plan(
        args: &NamedArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let name = named(args)?;
        if let Some(session) = observed(ctx) {
            collection_room(session)?;
        }
        Ok(plan_of(format!("the collection {name} is made")))
    }

    /// Whether `session` keeps room for one more collection: refused (`editor.full`) once its
    /// collections hold `editor.collections_most`; the one check of the call and of its plan.
    fn collection_room(session: &Session) -> Result<(), CommandError> {
        let most =
            usize::try_from(session.settings.editor().collections_most).unwrap_or(usize::MAX);
        if session.editor.kept().collections.len() < most {
            return Ok(());
        }
        Err(refuse(
            &codes::FULL,
            t3dd_base::message!(
                "no more collections are kept: {most} at most (editor.collections_most)",
                most = most
            ),
        ))
    }

    /// The name `args` gives ([`given`]).
    fn named(args: &NamedArgs) -> Result<&str, CommandError> {
        given(&args.name, t3dd_base::message!("a name is given first"))
    }

    /// Put every panel back where it lay at the opening, at its size, open or closed as it was.
    #[command(name = "editor.layout.restore", effect = control, no_way_back(reason = "the places and the sizes a person gave to the panels"),
              example(args = "{}"))]
    pub(crate) fn layout_reset(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.reset_layout(writ());
        Ok(NoResult::default())
    }
    #[plan]
    fn layout_reset_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Hide every panel of the main window so that the view takes its room, or give them back.
    ///
    /// The rails, the header and the status bar stay, and a panel in a window of its own stays
    /// open there. Given back, the panels are those open before, as they were: one opened
    /// meanwhile closes. Asked as it stands, nothing changes.
    #[command(name = "editor.view_maximized.set", effect = control,
              example(args = r#"{"on": true}"#))]
    pub(crate) fn view_maximized_set(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        if args.on != editor.maximized() {
            editor.toggle_maximized(writ());
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn view_maximized_set_plan(
        args: &SwitchArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Scroll a panel by lines of a wheel.
    ///
    /// `panel` is its number (past the panels, the column of the folders of the file browser);
    /// without it, the tree of the scene, whose line is `editor.wheel_rows` rows, three by
    /// default. A positive count scrolls up; a panel goes no higher than its top, and its content
    /// keeps it within its end at the image.
    #[command(name = "editor.scroll.move", effect = control, errors(codes::UNKNOWN, codes::BAD_SIZE),
              example(args = r#"{"lines": -1.0, "panel": 2}"#))]
    pub(crate) fn scroll_move(
        args: &ScrollArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let place = scroll_place(args)?;
        let session = session(ctx)?;
        match place {
            None => {
                let rows = usize::try_from(session.swarm.entities()).unwrap_or(usize::MAX);
                let moved = super::wheel_rows(args.lines, session.settings.editor().wheel_rows)
                    .round() as i64;
                let kept = session.editor.kept_mut(writ());
                let first = i64::try_from(kept.tree_first)
                    .unwrap_or(0)
                    .saturating_add(moved);
                kept.tree_first = usize::try_from(first.max(0))
                    .unwrap_or(0)
                    .min(rows.saturating_sub(1));
            }
            Some(place) => {
                let end = session.editor.scroll_ends[place];
                let unknown_most = session.settings.editor().scroll_unknown_most;
                let at = &mut session.editor.kept_mut(writ()).scrolls[place];
                *at = crate::session::scrolled(*at, args.lines, (end, unknown_most));
            }
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn scroll_move_plan(args: &ScrollArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        scroll_place(args)?;
        Ok(plan_of(format!(
            "the panel {panel:?} scrolls by {lines} lines",
            panel = args.panel,
            lines = args.lines
        )))
    }

    /// The place `args` scrolls among [`crate::session::SCROLL_PLACES`]; none for the tree of
    /// the scene (named, or by default): refused for no such place, or a count that is no
    /// number.
    fn scroll_place(args: &ScrollArgs) -> Result<Option<usize>, CommandError> {
        if !args.lines.is_finite() {
            return Err(refuse(
                &codes::BAD_SIZE,
                t3dd_base::message!("{lines} is no count of lines", lines = args.lines),
            ));
        }
        let Some(panel) = args.panel else {
            return Ok(None);
        };
        let place = usize::try_from(panel)
            .ok()
            .filter(|place| *place < crate::session::SCROLL_PLACES)
            .ok_or_else(|| unknown("place that scrolls", panel))?;
        Ok((place != PanelId::SceneTree.rank()).then_some(place))
    }

    /// Keep only what holds these words in a panel: its search.
    ///
    /// The search of the tree of the scene shows the tree from its first row again.
    #[command(name = "editor.filter.set", effect = control,
              example(args = r#"{"panel": 1, "words": "light"}"#))]
    pub(crate) fn filter_set(
        args: &FilterArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let kept = session(ctx)?.editor.kept_mut(writ());
        if let Some(place) = usize::try_from(args.panel)
            .ok()
            .filter(|place| *place < kept.filters.len())
        {
            let filter = &mut kept.filters[place];
            filter.clear();
            filter.push_str(&args.words);
            kept.filters_set[place] = kept.filters_set[place].wrapping_add(1);
        }
        let tree = crate::ui::search_of(PanelId::SceneTree).map(u32::from);
        if tree == Some(args.panel) {
            kept.tree_first = 0;
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn filter_set_plan(args: &FilterArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Show only the lines of these levels and subjects in the log.
    ///
    /// A bit by level, a bit by subject; none set in a family keeps the whole family. The lines
    /// stay: only what the log shows changes.
    #[command(name = "editor.log_filter.set", effect = control,
              example(args = r#"{"levels": 6, "topics": 0}"#))]
    pub(crate) fn log_filter_set(
        args: &LogFilterArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let kept = session(ctx)?.editor.kept_mut(writ());
        kept.log_levels = args.levels;
        kept.log_topics = args.topics;
        Ok(NoResult::default())
    }
    #[plan]
    fn log_filter_set_plan(
        args: &LogFilterArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Clear every line of the log; its filters stay as they are.
    #[command(name = "editor.log.clear", effect = control, no_way_back(reason = "the lines of the log"), example(args = "{}"))]
    pub(crate) fn log_clear(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.log_cleared = true;
        Ok(NoResult::default())
    }
    #[plan]
    fn log_clear_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Go back, or forward, to a step of the history of the document in front.
    ///
    /// Its row in the history: 0 the oldest the history reaches (the scene as it opened, or the
    /// oldest step kept), then a row an edit, the oldest first. The scene then stands on it, every
    /// edit after it undone, every one up to it done, as many undos or redos as that takes, each
    /// played as `editor.edit.undo` or `.redo` plays it. Refused while the scene is not in front,
    /// or for a row the history does not hold.
    #[command(name = "editor.history_step.set", effect = control, undone_by = "editor.history_step.set",
              errors(codes::MAKING, codes::NO_HISTORY, codes::UNKNOWN, codes::GONE),
              example(args = r#"{"row": 0}"#))]
    pub(crate) fn history_go(
        args: &RowArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        history_ready(&session.editor)?;
        let (done, undone) = session.editor.history.depths();
        let wanted = usize::try_from(args.row)
            .ok()
            .filter(|row| *row <= done + undone)
            .ok_or_else(|| unknown("step of the history", args.row))?;
        for _ in wanted..done {
            replay(session, true)?;
        }
        for _ in done..wanted {
            replay(session, false)?;
        }
        if wanted != done {
            let row = t3dd_base::saturated_u32(done);
            ctx.site()
                .undone_by(HistoryGoCommand::NAME, &RowArgs { row });
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn history_go_plan(args: &RowArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Forget every step of undo and redo of the scene: this cannot be undone.
    ///
    /// The scene stays as it is, but nothing before can be undone. Of the class that loses
    /// something for good (DEC-270): called by name, a person agrees first, as the alert of the
    /// window asks; its answer done says it cannot be undone. Refused when there is nothing to
    /// forget.
    #[command(name = "editor.history.clear", effect = destroy, no_way_back(reason = "the steps of undo and redo of the scene"), errors(codes::NOTHING_TO_UNDO),
              example(args = "{}"))]
    pub(crate) fn history_clear(
        _args: &NoArgs,
        ctx: &mut DestroyCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let history = &mut session_in(ctx.world()?)?.editor.history;
        something_to_forget(history)?;
        history.clear();
        Ok(NoResult::default())
    }
    #[plan]
    fn history_clear_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        if let Some(session) = observed(ctx) {
            something_to_forget(&session.editor.history)?;
        }
        let forgotten = t3dd_base::message!(
            "every step to undo and to redo of the scene is forgotten: this cannot be undone"
        );
        Ok(plan_of(forgotten.to_string()))
    }

    /// `history` has a step to forget; refused (`editor.nothing_to_undo`) otherwise.
    fn something_to_forget(history: &crate::history::History) -> Result<(), CommandError> {
        if history.depths() == (0, 0) {
            return Err(refuse(
                &codes::NOTHING_TO_UNDO,
                t3dd_base::message!("the history is empty"),
            ));
        }
        Ok(())
    }

    /// Choose a folder of the files of the project.
    #[command(name = "editor.folder.set", effect = control, example(args = r#"{"row": 0}"#))]
    pub(crate) fn folder_set(
        args: &RowArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.kept_mut(writ()).folder = Some(args.row);
        Ok(NoResult::default())
    }
    #[plan]
    fn folder_set_plan(args: &RowArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// The switch numbered `number` of `switches` put `on`; `refused` when none has that number.
    fn switched_at(
        switches: &mut [bool],
        number: u32,
        on: bool,
        refused: impl FnOnce() -> CommandError,
    ) -> Result<NoResult, CommandError> {
        let switch = usize::try_from(number)
            .ok()
            .and_then(|place| switches.get_mut(place))
            .ok_or_else(refused)?;
        *switch = on;
        Ok(NoResult::default())
    }

    /// Open a branch of the folders of the file browser (on), or fold it.
    ///
    /// Its number: 0 the collections, 1 the project; what it holds is shown under it while open.
    #[command(name = "editor.folder_branch.set", effect = control, errors(codes::UNKNOWN),
              example(args = r#"{"branch": 1, "on": false}"#))]
    pub(crate) fn folder_branch_set(
        args: &BranchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        switched_at(
            &mut editor.kept_mut(writ()).folders_open,
            args.branch,
            args.on,
            || unknown("branch", args.branch),
        )
    }
    #[plan]
    fn folder_branch_set_plan(
        args: &BranchArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Sort the files from Z to A (on), or from A to Z.
    #[command(name = "editor.sort.set", effect = control, example(args = r#"{"on": true}"#))]
    pub(crate) fn sort_set(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.kept_mut(writ()).descending = args.on;
        Ok(NoResult::default())
    }
    #[plan]
    fn sort_set_plan(args: &SwitchArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Count the readout image by image (on), or over a window of time.
    ///
    /// The way of counting is kept with the layout, for the next launch.
    #[command(name = "editor.readout.set", effect = control, example(args = r#"{"on": true}"#))]
    pub(crate) fn readout_set(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.kept_mut(writ()).readout = if args.on {
            crate::readout::ReadoutMode::Image
        } else {
            crate::readout::ReadoutMode::Period
        };
        Ok(NoResult::default())
    }
    #[plan]
    fn readout_set_plan(args: &SwitchArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Fill the screen with the window, or give it back its size.
    #[command(name = "editor.fullscreen.set", effect = control,
              example(args = r#"{"on": true}"#))]
    pub(crate) fn fullscreen_set(
        args: &SwitchArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.kept_mut(writ()).fullscreen = args.on;
        Ok(NoResult::default())
    }
    #[plan]
    fn fullscreen_set_plan(args: &SwitchArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Show the debugging of the engine as a pill, open its panel, or close it.
    ///
    /// A section named opens alone and a line named is pointed out; `editor.debug.get` gives their
    /// names and says the effect.
    #[command(name = "editor.debug.set", effect = control,
              errors(codes::UNKNOWN_NAME, codes::SETTING_REFUSED, codes::SETTING_UNKNOWN),
              example(args = r#"{"size": "open", "section": "steps"}"#))]
    pub(crate) fn debug_set(
        args: &DebugSetArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        use crate::debug::{Focus, Shown};
        let session = session(ctx)?;
        let asked = debug_asked(session, args)?;
        let shown = asked.shown;
        // The setting the menu writes too: one switch for the pill, the menu and the commands. The
        // panel opens whatever it says; closed, it gives way to the pill if it is on.
        if shown != Shown::Open && session.settings.measures_shown() != (shown == Shown::Pill) {
            session
                .settings
                .toggle_measures()
                .map_err(setting_refused)?;
        }
        let panel = PanelId::Debug;
        let open = shown == Shown::Open;
        if open {
            session
                .editor
                .kept_mut(writ())
                .layout
                .set_railed(panel, true);
        }
        if session.editor.open(panel) != open {
            session.editor.set_open(writ(), panel, open);
        }
        if shown == Shown::Pill {
            session.debug.want();
        }
        if !open {
            // What was pointed out is put away with the panel.
            session.debug.focus = None;
        }
        if let Some(only) = args.only_problems {
            session.debug.only_problems = only;
        }
        let section = match asked.focus {
            Some(Focus::Section(section)) => Some(section),
            Some(Focus::Line(row)) => {
                crate::debug::rows::Row::of_rank(row).map(|spec| spec.section)
            }
            None => None,
        };
        if let Some(section) = section {
            session.debug.focus = asked.focus;
            session.debug.scroll = t3dd_controls::widgets::Scroller::default();
            let kept = session.editor.kept_mut(writ());
            // From its top: the place it was scrolled to goes with the sections folded.
            kept.scrolls[panel.rank()] = 0.0;
            let folds = &mut kept.folds;
            for other in crate::debug::rows::Section::ALL {
                folds.set(panel.rank(), u32::from(other as u8), other == section);
            }
        }
        session.debug.version += 1;
        Ok(NoResult::default())
    }
    #[plan]
    fn debug_set_plan(args: &DebugSetArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let shown = debug_asked(session, args)?.shown;
        Ok(plan_of(format!("debugging shown: {}", shown.key())))
    }

    /// What `editor.debug.set` is asked, its names read.
    struct DebugAsked {
        shown: crate::debug::Shown,
        focus: Option<crate::debug::Focus>,
    }

    /// Reads `args` for `session`: refused for a size, a section or a line of no such name.
    fn debug_asked(session: &Session, args: &DebugSetArgs) -> Result<DebugAsked, CommandError> {
        use crate::debug::{Focus, Shown, rows};
        let section = args.section.as_deref().map(|name| {
            rows::Section::ALL
                .into_iter()
                .find(|section| section.key() == name)
                .map(Focus::Section)
                .ok_or_else(|| unknown_name("section", name))
        });
        let line = args.line.as_deref().map(|name| {
            rows::ROWS
                .iter()
                .find(|spec| spec.key == name)
                .map(|spec| Focus::Line(spec.row as u8))
                .ok_or_else(|| unknown_name("line", name))
        });
        let focus = line.or(section).transpose()?;
        let shown = match args.size.as_deref() {
            Some(name) => Shown::NAMED
                .iter()
                .find(|(_, known)| *known == name)
                .map(|(shown, _)| *shown)
                .ok_or_else(|| unknown_name("size", name))?,
            None if focus.is_some() || args.only_problems == Some(true) => Shown::Open,
            None => session.debug_shown(),
        };
        Ok(DebugAsked { shown, focus })
    }

    /// The debugging of the engine: what limits the image, and every line of its panel.
    ///
    /// The values are those the panel and the pill show, read again every
    /// `editor.debug.refresh_ms` while one of them shows and images are drawn.
    #[command(name = "editor.debug.get", effect = observe, example(args = "{}"))]
    pub(crate) fn debug_get(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<DebugState, CommandError> {
        use crate::debug::{Cause, Focus, rows};
        use t3dd_controls::widgets::MeasureState;
        let session = observed(ctx).ok_or_else(session_missing)?;
        let debug = &session.debug;
        let images = session.settings.followed().debug.now().step_images;
        let images = usize::try_from(images).unwrap_or(usize::MAX);
        let line = match debug.focus {
            Some(Focus::Line(row)) => rows::Row::of_rank(row).map_or("", |spec| spec.key),
            Some(Focus::Section(_)) | None => "",
        };
        Ok(DebugState {
            size: session.debug_shown().key().to_owned(),
            limited_by: debug.cause.key().to_owned(),
            last_limited_by: debug.last_cause().map_or("", Cause::key).to_owned(),
            sentence: debug.sentence().to_owned(),
            only_problems: debug.only_problems,
            window: debug.view_read().to_owned(),
            line: line.to_owned(),
            lines: rows::ROWS
                .iter()
                .map(|spec| DebugLine {
                    name: spec.key.to_owned(),
                    section: spec.section.key().to_owned(),
                    label: spec.name.text(debug.language()).to_owned(),
                    text: debug.text(spec.row).to_owned(),
                    value: debug.number(spec.row),
                    state: match debug.state(spec.row) {
                        Some(MeasureState::Good) => "good",
                        Some(MeasureState::Watch) => "watch",
                        Some(MeasureState::Bad) => "bad",
                        None => "",
                    }
                    .to_owned(),
                    why: debug.why(spec.row as u8).unwrap_or_default().to_owned(),
                    published: spec.published,
                    command: spec.command.to_owned(),
                    args: rows::args_of(spec.command, debug.history_at(), debug.output()),
                    setting: spec.setting.unwrap_or_default().to_owned(),
                })
                .collect(),
            steps: debug
                .steps_shown()
                .map(|(_, step, millis)| DebugStep {
                    label: step.name.clone(),
                    passes: step.passes.clone(),
                    value: millis.map(f64::from),
                })
                .collect(),
            images: debug
                .last_images(images)
                .map(|(image, rate, millis)| DebugImage {
                    image,
                    images_per_second: rate.map(f64::from),
                    milliseconds: millis.map(f64::from),
                })
                .collect(),
        })
    }

    /// Open the window of settings.
    #[command(name = "editor.settings.open", effect = control, errors(codes::UNKNOWN_NAME),
              example(args = r#"{"name": "general.autosave"}"#))]
    pub(crate) fn settings_open(
        args: &SettingsOpenArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        open_settings(session(ctx)?, args)
    }

    /// Opens the window of settings of `session` as `args` asks.
    fn open_settings(
        session: &mut Session,
        args: &SettingsOpenArgs,
    ) -> Result<NoResult, CommandError> {
        let view = settings_view(Some(session), args)?;
        let editor = &mut session.editor;
        // Asked again while open, the window comes to the front, unless asked to stay in place
        // (by itself): never a second one. An ask of its own never takes back one from elsewhere
        // in the same boundary.
        editor.settings_front |= editor.kept().settings_open && !args.in_place;
        let kept = editor.kept_mut(writ());
        kept.settings_open = true;
        if let Some(view) = view {
            kept.settings_view = view;
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn settings_open_plan(
        args: &SettingsOpenArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        settings_view(observed(ctx), args)?;
        Ok(plan_of(format!(
            "the window of settings opens on the page {page:?}, the search {search:?}, the line \
             {name:?}",
            page = args.page,
            search = args.search,
            name = args.name
        )))
    }

    /// What `args` asks the window of settings to show, none when it asks nothing: refused for a
    /// page or, with `session`, a line no setting has (a line of the engine named before its
    /// schema came is taken, and shown once it comes).
    fn settings_view(
        session: Option<&Session>,
        args: &SettingsOpenArgs,
    ) -> Result<Option<crate::session::SettingsView>, CommandError> {
        if args.page.is_none() && args.search.is_none() && args.name.is_none() {
            return Ok(None);
        }
        let page = match args.page.as_deref() {
            Some(name) => {
                Some(crate::config::page_named(name).ok_or_else(|| unknown_name("page", name))?)
            }
            None => None,
        };
        if let (Some(name), Some(session)) = (args.name.as_deref(), session) {
            let known = crate::sample_data::Samples::rank(name).is_some()
                || session.settings.key(name).is_some()
                || session.settings.schema_pending();
            if !known {
                return Err(unknown_name("line of the settings", name));
            }
        }
        let asked = session.map_or(1, |session| {
            session.editor.kept().settings_view.asked.wrapping_add(1)
        });
        Ok(Some(crate::session::SettingsView {
            page,
            search: args.search.clone(),
            name: args.name.clone(),
            asked,
        }))
    }

    /// Close the window of settings.
    #[command(name = "editor.settings.close", effect = control, example(args = "{}"))]
    pub(crate) fn settings_close(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?.editor.kept_mut(writ()).settings_open = false;
        Ok(NoResult::default())
    }
    #[plan]
    fn settings_close_plan(args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Open a window of the editor, or close it.
    ///
    /// By its number: 0 the modules, 1 a new document, 2 the licences, 3 about the editor, 4 the
    /// projects. Asked again while open, the window comes to the front: never a second one. The window
    /// of the projects stays while no project is open (`editor.no_project`).
    #[command(name = "editor.window.set", effect = control, errors(codes::NO_PROJECT),
              example(args = r#"{"window": 0, "open": true}"#))]
    pub(crate) fn window_set(
        args: &WindowArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let editor = &mut session(ctx)?.editor;
        if let Some(kind) = crate::session::by_place(WindowKind::from_rank, args.window) {
            if kind == WindowKind::Projects && !args.open {
                project_open_now(editor)?;
            }
            let place = kind.rank();
            editor.windows_front[place] = args.open && editor.kept().windows[place];
            editor.kept_mut(writ()).windows[place] = args.open;
        }
        Ok(NoResult::default())
    }
    #[plan]
    fn window_set_plan(args: &WindowArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Read what the windows of the editor show, as last drawn.
    ///
    /// Each window open other than the main one: its title, its page, and its parts in the order
    /// Tab walks them (`part`, its name; `role`: `button`, `switch`, `check`, `section`, `swatch`,
    /// `choice`, `field`, `slider`, `list`), with their words, what they hold and their choices.
    /// `editor.window.part.run` plays one.
    #[command(name = "editor.window.get", effect = observe, errors(codes::UNKNOWN_NAME),
              example(args = r#"{"window": "settings"}"#))]
    pub(crate) fn window_get(
        args: &WindowGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<WindowsState, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let mut windows = Vec::new();
        for (name, said) in session.editor.windows_said.iter() {
            if args.window.as_deref().is_none_or(|asked| asked == name) {
                windows.push(window_state(name, said));
            }
        }
        match args.window.as_deref() {
            Some(asked) if windows.is_empty() => Err(unknown_name("window open", asked)),
            _ => Ok(WindowsState { windows }),
        }
    }

    /// The window `name` that shows `said`, as a command gives it.
    fn window_state(name: &str, said: &crate::window_said::WindowSaid) -> WindowState {
        let part = |part: &crate::window_said::PartSaid| WindowPartState {
            part: part.id.to_string(),
            role: part.role.to_owned(),
            name: part.name.clone(),
            value: part.value.clone(),
            choices: part.choices().map(str::to_owned).collect(),
            enabled: part.enabled,
            focused: part.focused,
        };
        WindowState {
            window: name.to_owned(),
            title: said.title.clone(),
            page: said.page.clone(),
            help: said.help.clone(),
            parts: said.parts().iter().map(part).collect(),
        }
    }

    /// Play a part of a window of the editor, as the pointer and the keys do.
    ///
    /// The window and the part by the names `editor.window.get` gives them: pressed, or given
    /// `text`. Refused (`editor.unknown_name`) for a window not open, a part it has not or that
    /// cannot be played now, words it does not take. What it plays counts as done by the person in
    /// front of the editor: asked by a program, it gives `name`, the words of the part, and waits
    /// for that person each time. No program plays the line of a setting marked `admin`, nor the
    /// button that would write one (`command.permission_denied`): `setting.set` writes it, named to
    /// the person.
    #[command(name = "editor.window.part.run", effect = control,
              errors(codes::UNKNOWN_NAME),
              checked_by = window_part_run_check,
              example(args = r#"{"window": "settings", "part": "foot.3", "name": "OK"}"#))]
    pub(crate) fn window_part_run(
        args: &WindowPartArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let person = ctx.caller_grants().approve();
        let editor = &mut session(ctx)?.editor;
        let ask = part_asked(args, person)?;
        editor
            .windows_said
            .find(&ask)
            .map_err(|why| window_part_refused(why, args))?;
        editor.windows_said.asked.push(ask);
        Ok(NoResult::default())
    }
    #[plan]
    fn window_part_run_plan(
        args: &WindowPartArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let ask = part_asked(args, ctx.caller_grants().approve())?;
        // What the person who agrees reads: the words of the window and of its part.
        let found = session.editor.windows_said.find(&ask);
        let (window, part) = found.map_err(|why| window_part_refused(why, args))?;
        let (title, name) = (&window.title, &part.name);
        Ok(plan_of(match args.text.as_deref() {
            Some(words) => format!("{title}: \"{words}\" given to \"{name}\""),
            None => format!("{title}: \"{name}\" pressed"),
        }))
    }

    /// Whether the call must be confirmed: always, unless a person makes it. The part is played
    /// with the rights of the person in front of the editor (a file changed): a program never
    /// borrows them, and names the part to the person it asks.
    fn window_part_run_check(
        _commands: &t3dd_command::Registry,
        args: &WindowPartArgs,
        grants: t3dd_command::Grants,
    ) -> Result<bool, CommandError> {
        if grants.admits(t3dd_command::Effect::Control).is_none() {
            return Err(CommandError::new(
                t3dd_command::codes::PERMISSION_DENIED,
                t3dd_base::message!(
                    "this session is not granted the class control this call needs"
                ),
            ));
        }
        let person = grants.approve();
        if !person && args.name.is_none() {
            return Err(CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "a program gives `name`, the words of the part as `editor.window.get` gives \
                     them: the person who agrees reads them"
                ),
            ));
        }
        Ok(!person)
    }

    /// What `args` asks to play, by a `person` or by a program.
    fn part_asked(
        args: &WindowPartArgs,
        person: bool,
    ) -> Result<crate::window_said::PartAsk, CommandError> {
        let part = args.part.parse();
        Ok(crate::window_said::PartAsk {
            window: args.window.clone(),
            part: part.map_err(|_| window_part_refused(PartRefusal::Part, args))?,
            name: args.name.clone(),
            words: args.text.clone(),
            person,
        })
    }

    /// The refusal of the part `args` asks, for `why`.
    fn window_part_refused(why: PartRefusal, args: &WindowPartArgs) -> CommandError {
        match why {
            PartRefusal::Window => unknown_name("window open", &args.window),
            PartRefusal::Part => unknown_name("part that can be played", &args.part),
            PartRefusal::Words => {
                unknown_name("choice of this part", args.text.as_deref().unwrap_or(""))
            }
            PartRefusal::Person => CommandError::new(
                t3dd_command::codes::PERMISSION_DENIED,
                t3dd_base::message!(
                    "no program plays this part: it changes a setting marked `admin`, which \
                     `setting.set` writes once the person agrees"
                ),
            ),
        }
    }

    /// Switch a module of the engine on or off, for the whole project.
    ///
    /// Refused (`editor.module_absent`) while the engine has not the modules the window lists: the
    /// modules it has are listed by `module.list`, switched by `module.enable` and
    /// `module.disable`.
    #[command(name = "editor.module.set", effect = control,
              errors(codes::UNKNOWN, codes::MODULE_ABSENT),
              example(args = r#"{"module": 0, "on": false}"#))]
    pub(crate) fn module_set(
        args: &ModuleArgs,
        _ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        module_refused(args.module)
    }
    #[plan]
    fn module_set_plan(args: &ModuleArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        module_refused(args.module)
    }

    /// Why the switch of the module `number` turns nothing, and what to do.
    fn module_refused<T>(number: u32) -> Result<T, CommandError> {
        let place = usize::try_from(number).unwrap_or(usize::MAX);
        if crate::sample_data::MODULES.get(place).is_none() {
            return Err(unknown("module", number));
        }
        Err(refuse(
            &codes::MODULE_ABSENT,
            t3dd_base::message!(
                "the engine has not this module yet, nothing was switched: `module.list` gives \
                 the modules it has, `module.enable` and `module.disable` switch them"
            ),
        ))
    }

    /// Switch a part of the scene on or off.
    ///
    /// A part is its atmosphere, its sun, its light of the sky, its fog or its clouds, by the
    /// place of its section among those of the properties of the scene. Refused
    /// (`editor.part_absent`) while the engine draws none of them: the light it draws with is set
    /// by `setting.set`, on the settings `render.plain_light.*`.
    #[command(name = "editor.scene_part.set", effect = control,
              errors(codes::UNKNOWN, codes::PART_ABSENT),
              example(args = r#"{"part": 3, "on": true}"#))]
    pub(crate) fn scene_part_set(
        args: &PartArgs,
        _ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        part_refused(args.part)
    }
    #[plan]
    fn scene_part_set_plan(args: &PartArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        part_refused(args.part)
    }

    /// Why the switch of the part `number` of the scene turns nothing, and what to do.
    fn part_refused<T>(number: u32) -> Result<T, CommandError> {
        if crate::panels::part_title(number).is_none() {
            return Err(unknown("part of the scene", number));
        }
        Err(refuse(
            &codes::PART_ABSENT,
            t3dd_base::message!(
                "the engine does not draw this part of the scene yet, nothing was switched: \
                 `setting.set` on `render.plain_light.sun_direction`, `.sun_color`, `.sky_color` or \
                 `.ground_color` sets the light it draws with"
            ),
        ))
    }

    /// Give a line of example of the window of settings a value.
    ///
    /// The lines of example wait for their setting (DEC-266): a setting of the engine is written
    /// by the commands of its host, `setting.set` and `setting.clear`, never by this one, which
    /// refuses its name, and a line that shows a setting is written by the setting's name.
    #[command(name = "editor.sample.set", effect = control, errors = codes::SETTING,
              example(args = r#"{"name": "general.autosave", "value": "true"}"#))]
    pub(crate) fn sample_set(
        args: &SettingArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?
            .set_sample(&args.name, &args.value)
            .map_err(setting_refused)?;
        Ok(NoResult::default())
    }

    /// The answer of a setting's refusal: its code says why.
    fn setting_refused(refusal: Refusal) -> CommandError {
        match refusal {
            Refusal::Unknown => refuse(
                &codes::SETTING_UNKNOWN,
                t3dd_base::message!(
                    "no line of example has this name: a setting of the engine is written by setting.set"
                ),
            ),
            // A line of example is never fixed, and needs no host: what the setting refuses.
            Refusal::Unfit | Refusal::Fixed | Refusal::NoHost => refuse(
                &codes::SETTING_REFUSED,
                t3dd_base::message!("the line does not take this value"),
            ),
            Refusal::Shown(setting) => refuse(
                &codes::SETTING_UNKNOWN,
                t3dd_base::message!(
                    "this line of the window shows the setting {setting}: write it by that name",
                    setting = setting
                ),
            ),
        }
    }
    #[plan]
    fn sample_set_plan(args: &SettingArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Put a line of example of the window of settings back to its default.
    ///
    /// Refused for a setting of the engine (`setting.clear` of its host) and for a line that
    /// shows a setting, as `editor.sample.set`.
    #[command(name = "editor.sample.clear", effect = control, errors = codes::SETTING,
              example(args = r#"{"name": "general.autosave"}"#))]
    pub(crate) fn sample_reset(
        args: &SettingNameArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        session(ctx)?
            .reset_sample(&args.name)
            .map_err(setting_refused)?;
        Ok(NoResult::default())
    }
    #[plan]
    fn sample_reset_plan(
        args: &SettingNameArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        nothing(args)
    }

    /// Put on the clipboard of the system what connects an AI to this editor.
    ///
    /// The configuration a client of MCP takes, as JSON: it starts the tool of the terminal, which
    /// finds the editor by the folder of its project, so that it holds after a restart of the editor. The client
    /// then reads, and asks the person before each change. What « Connect an AI (MCP) » of the
    /// menu of tools plays.
    #[command(name = "editor.mcp_config.copy", effect = control, example(args = "{}"))]
    pub(crate) fn mcp_config_copy(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<McpConfigState, CommandError> {
        // The folder of the project, which no other project has; its name when it has no text.
        let registry = ctx.registry();
        let folder = registry.project_folder();
        let config = mcp_config(if folder.is_empty() {
            registry.project()
        } else {
            folder
        });
        // Put on the clipboard by the editor once the command is played, off the images.
        session(ctx)?.editor.copied = Some(config.clone());
        Ok(McpConfigState { config })
    }
    #[plan]
    fn mcp_config_copy_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(plan_of(
            "the configuration that connects an AI goes on the clipboard".to_owned(),
        ))
    }

    /// Put the name of a setting on the clipboard of the system.
    ///
    /// Its technical name, as a terminal types it (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.5): what
    /// « Copy the name » of the menu of a line of the window of settings plays.
    ///
    /// Refused for a name no setting has, of the host or of the example lines of the window.
    #[command(name = "editor.setting.copy_name", effect = control, errors = codes::SETTING,
              example(args = r#"{"name": "general.autosave"}"#))]
    pub(crate) fn setting_copy_name(
        args: &SettingNameArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        let session = session(ctx)?;
        setting_named(session, &args.name)?;
        // Put on the clipboard by the editor once the command is played, off the images.
        session.editor.copied = Some(args.name.clone());
        Ok(NoResult::default())
    }
    #[plan]
    fn setting_copy_name_plan(
        args: &SettingNameArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        if let Some(session) = observed(ctx) {
            setting_named(session, &args.name)?;
        }
        Ok(plan_of(format!(
            "the name {} goes on the clipboard",
            args.name
        )))
    }

    /// Refuses `name` when no setting has it, of the host or of the example lines of the window.
    fn setting_named(session: &Session, name: &str) -> Result<(), CommandError> {
        let known = session.settings.key(name).is_some()
            || crate::sample_data::Samples::rank(name).is_some();
        if known {
            return Ok(());
        }
        Err(refuse(
            &codes::SETTING_UNKNOWN,
            t3dd_base::message!("no setting, of the host or of example, has this name"),
        ))
    }

    /// List the profiles of the navigation, the one chosen, their gestures and their keys.
    ///
    /// `setting.set` changes them: `editor.navigation.profile`, and for the profile `custom` each
    /// gesture (`editor.navigation.custom_orbit`, `custom_pan`, `custom_dolly`,
    /// `custom_left_drag`, `custom_fly`).
    #[command(name = "editor.navigation.list", effect = observe, example(args = "{}"))]
    pub(crate) fn navigation_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<NavigationList, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        Ok(crate::navigation_profile::listed(
            session.settings.followed().navigation.now(),
        ))
    }

    /// List the shortcut of every action a key plays.
    #[command(name = "editor.shortcut.list", effect = observe, example(args = "{}"))]
    pub(crate) fn shortcut_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ShortcutList, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        Ok(session.shortcuts.listed())
    }

    /// Put back the keys of the profile of the navigation for every action.
    ///
    /// The keys a person gave are forgotten. Unchanged when none was given.
    #[command(name = "editor.shortcut.restore", effect = control, no_way_back(reason = "the keys a person gave"), example(args = "{}"))]
    pub(crate) fn shortcut_restore(
        _args: &NoArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        Ok(if session(ctx)?.shortcuts.restore() {
            Applied::Done
        } else {
            Applied::Unchanged
        })
    }
    #[plan]
    fn shortcut_restore_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let session = observed(ctx).ok_or_else(session_missing)?;
        let rows = session.shortcuts.listed().shortcuts;
        let given = rows.iter().filter(|row| row.given).count();
        Ok(plan_of(format!(
            "{given} shortcuts a person changed take back the keys of the profile of the navigation"
        )))
    }

    /// Give a place of the shortcut of an action a combination of keys, or empty it.
    ///
    /// The action by its name (that of its command, and `:` and a variant where two play the
    /// same: `editor.camera.step:forward`), the place 0 or 1, the keys as the
    /// page writes them (`⇧⌘Z`, `P`, `Esc`; empty: none), or `default` to give the place back its
    /// keys by default (keys the same as those by default are a combination given, read by the
    /// sign its key types). The keys pressed play it from the next press, and the menus write
    /// them. Keys a row of the menus of the system keeps (its own, or those a field of text
    /// edits with) are refused: the system would play that row. A way of the flight takes a key
    /// alone, a letter or a key of a name: keys held with it, or a sign Shift makes another, are
    /// refused. Keys given with `default` are refused too: one or the other. `taken` says the
    /// place lost these keys by default to another action, which giving them there does already:
    /// refused without keys, or with keys the place has by default in no profile. Unchanged when
    /// no place changes.
    #[command(name = "editor.shortcut.set", effect = control, undone_by(command = "editor.shortcut.set", while = "no other place lost the keys given"),
              errors(codes::BAD_KEYS, codes::UNKNOWN_NAME),
              example(args = r#"{"action": "editor.edit.undo", "slot": 0, "keys": "⌘U"}"#))]
    pub(crate) fn shortcut_set(
        args: &ShortcutArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let boost = session(ctx)?.settings.followed().navigation.now().boost_key;
        let (action, held) = shortcut_held(args, boost)?;
        let slot = usize::try_from(args.slot).unwrap_or(usize::MAX);
        let shortcuts = &mut session(ctx)?.shortcuts;
        let before = shortcuts.clone();
        let changed = shortcuts.set(action, slot, held);
        let back = before.giving_back(shortcuts, action, slot);
        Ok(if changed {
            match back {
                Some(back) => ctx.site().undone_by(ShortcutSetCommand::NAME, &back),
                None => {
                    let lost = t3dd_base::message!("the keys given, lost by another place");
                    ctx.site().not_undone(lost.to_string(), false);
                }
            }
            Applied::Done
        } else {
            Applied::Unchanged
        })
    }
    #[plan]
    fn shortcut_set_plan(args: &ShortcutArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let boost = observed(ctx).map_or_else(crate::settings::BoostKey::default, |session| {
            session.settings.followed().navigation.now().boost_key
        });
        // Judged as the call judges, by the one rule.
        let (_, held) = shortcut_held(args, boost)?;
        let (slot, name) = (args.slot, &args.action);
        Ok(plan_of(match held {
            super::Held::Default => {
                format!("the place {slot} of the shortcut of {name} takes back its keys by default")
            }
            super::Held::Given(None) => {
                format!("the place {slot} of the shortcut of {name} empties")
            }
            super::Held::Taken(_) => format!(
                "the place {slot} of the shortcut of {name} loses {keys}",
                keys = args.keys.trim()
            ),
            super::Held::Given(Some(_)) => format!(
                "the place {slot} of the shortcut of {name} takes {keys}",
                keys = args.keys.trim()
            ),
        }))
    }

    /// The action `args` names and what the place of its shortcut is to hold, `boost` the key of
    /// the boost of a flight: **the one rule** the call and its plan judge by. Refused for no
    /// action of that name (`editor.unknown_name`); for keys given with their default, keys no
    /// press makes, keys a row of the menus of the system keeps, and for a way of the flight
    /// keys with Command, Control or the key of the boost, or a sign at no place it is read by
    /// (`editor.bad_keys`).
    fn shortcut_held(
        args: &ShortcutArgs,
        boost: crate::settings::BoostKey,
    ) -> Result<(super::Action, super::Held), CommandError> {
        let keys = args.keys.trim();
        let action = bound_action(&args.action)?;
        // Both would leave the client believing the place holds the keys it gave.
        if args.default && (args.taken || !keys.is_empty()) {
            return Err(refuse(
                &codes::BAD_KEYS,
                t3dd_base::message!("keys and their default both given: one or the other"),
            ));
        }
        if args.taken && keys.is_empty() {
            return Err(refuse(
                &codes::BAD_KEYS,
                t3dd_base::message!("keys taken, and none said"),
            ));
        }
        if args.default {
            return Ok((action, super::Held::Default));
        }
        if keys.is_empty() {
            return Ok((action, super::Held::Given(None)));
        }
        // Keys no press makes would leave the place unplayable.
        let combination = super::read_combination(keys).ok_or_else(|| {
            refuse(
                &codes::BAD_KEYS,
                t3dd_base::message!("these keys write no combination a key pressed makes"),
            )
        })?;
        // The place plays none of them: nothing else to judge.
        if args.taken {
            if !super::by_default(action, args.slot, combination) {
                return Err(refuse(
                    &codes::BAD_KEYS,
                    t3dd_base::message!("the place holds these keys by default in no profile"),
                ));
            }
            return Ok((action, super::Held::Taken(combination)));
        }
        // A row of the menus of the system plays them first: the place would never play.
        if crate::sysmenu::kept_by_bar(combination).is_some() {
            return Err(refuse(
                &codes::BAD_KEYS,
                t3dd_base::message!("a row of the menus of the system keeps these keys"),
            ));
        }
        // A way of the flight is read by the place of its key, never with Command, Control nor
        // the key of the boost (the speed).
        if !super::may_hold(action, combination, boost) {
            return Err(refuse(
                &codes::BAD_KEYS,
                t3dd_base::message!(
                    "a way of the flight takes no keys with Command, Control nor the key of the \
                     boost (editor.navigation.boost_key), and a key at a place it reads: a \
                     letter, a digit, the comma, or a key of a name"
                ),
            ));
        }
        Ok((action, super::Held::Given(Some(combination))))
    }

    /// Plays `edits` backwards (`undo`) or again: the edits as they now stand (an entity made
    /// again has a new handle). What it shows is chosen.
    fn play_back(session: &mut Session, edits: Edits, undo: bool) -> Result<Edits, CommandError> {
        let mut renamed = std::collections::HashMap::new();
        let mut shown = Vec::new();
        let mut played = Vec::with_capacity(edits.others.len() + 1);
        let mut refused = None;
        for edit in edits.iter() {
            match play_one(session, edit, undo) {
                Ok((edit, seen)) => {
                    if let Edit::Made(_, old, _) | Edit::Removed(_, old, _) = edit
                        && let Some(new) = seen
                    {
                        renamed.insert(old, new);
                    }
                    shown.extend(seen);
                    played.push(seen.map_or(edit, |seen| edit.of(seen)));
                }
                Err(error) => refused = Some(error),
            }
        }
        session.editor.history.rename(&renamed);
        if !shown.is_empty() {
            (session.editor.kept_mut(writ()).selection).choose_all(shown);
        }
        // One gone says so; those that are not were played.
        match (refused, Edits::of(played)) {
            (None, Some(edits)) => Ok(edits),
            (refused, _) => Err(refused.unwrap_or_else(entity_gone)),
        }
    }

    /// Plays `edit` backwards (`undo`) or again: the edit, and the entity it shows, if it shows one.
    /// One hidden or removed is chosen no more.
    fn play_one(
        session: &mut Session,
        edit: Edit,
        undo: bool,
    ) -> Result<(Edit, Option<EntityHandle>), CommandError> {
        let gone = || {
            refuse(
                &codes::GONE,
                t3dd_base::message!("the entity of the edit is gone"),
            )
        };
        let editor = &mut session.editor;
        let swarm = &mut session.swarm;
        Ok(match (edit, undo) {
            (Edit::Made(values, entity, _), true) | (Edit::Removed(values, entity, _), false) => {
                swarm.remove(entity).map_err(|_| gone())?;
                let axes = forget_entity(editor, entity);
                let edit = if undo {
                    Edit::Made(values, entity, axes)
                } else {
                    Edit::Removed(values, entity, axes)
                };
                (edit, None)
            }
            (Edit::Removed(values, _, axes), true) | (Edit::Made(values, _, axes), false) => {
                let entity = swarm.create(&values).map_err(|_| gone())?;
                // The axes it held, held again under its new handle.
                for (axis, on) in axes.into_iter().enumerate() {
                    if on {
                        let kept = editor.kept_mut(writ());
                        crate::panels::hold_axis(&mut kept.fields.held_axes, (entity, axis), true);
                    }
                }
                (edit, Some(entity))
            }
            (Edit::Moved(entity, from, to), undo) => {
                if !swarm.place(entity, if undo { from } else { to }) {
                    return Err(gone());
                }
                (edit, Some(entity))
            }
            (Edit::Posed(entity, _, from, to), undo) => {
                let (from, to) = if undo { (to, from) } else { (from, to) };
                let now = swarm.look(entity).ok_or_else(gone)?.pose();
                if !swarm.stand(entity, now.taken(from, to)) {
                    return Err(gone());
                }
                (edit, Some(entity))
            }
            (Edit::Recoloured(entity, from, to), undo) => {
                if !swarm.paint(entity, if undo { from } else { to }) {
                    return Err(gone());
                }
                (edit, Some(entity))
            }
            (Edit::Shown(entity, shown), undo) => {
                let visible = shown != undo;
                if !swarm.show(entity, visible) {
                    return Err(gone());
                }
                if !visible {
                    editor.kept_mut(writ()).selection.take_out(entity);
                }
                (edit, visible.then_some(entity))
            }
            (Edit::Renamed(entity, from, to), undo) => {
                if !swarm.name(entity, if undo { from } else { to }) {
                    return Err(gone());
                }
                (edit, Some(entity))
            }
        })
    }
}

/// The lines of the wheel that scroll the tree of the scene down by `rows` rows, a line being
/// `rows_per_line` rows (`editor.wheel_rows`): what [`Action::Scroll`] carries when the tree
/// scrolled by itself (its wheel, its bar, its keys).
pub(crate) fn wheel_lines(rows: i64, rows_per_line: f32) -> f32 {
    -(rows as f32) / rows_per_line
}

/// The rows `lines` lines of the wheel scroll the tree of the scene down by, a line being
/// `rows_per_line` rows (`editor.wheel_rows`): what the wheel turned over the tree scrolls it,
/// the inverse of [`wheel_lines`].
pub(crate) fn wheel_rows(lines: f32, rows_per_line: f32) -> f32 {
    -lines * rows_per_line
}

/// `editor.tool.set` with `tool`, given to `visit`.
fn set_tool<R>(visit: impl FnOnce(&'static str, &dyn Reflect) -> R, tool: ToolChoice) -> R {
    visit(commands::ToolSetCommand::REF.name, &ToolArgs { tool })
}

/// `editor.entity.move` of `entity` to a point, `together` with the others chosen, given to
/// `visit`.
fn moved<R>(
    visit: impl FnOnce(&'static str, &dyn Reflect) -> R,
    (entity, to): (EntityHandle, Vec3),
    together: bool,
) -> R {
    let args = MoveArgs {
        entity: entity_args(entity),
        to_x: to.x,
        to_y: to.y,
        to_z: to.z,
        together,
        ..MoveArgs::default()
    };
    visit(commands::EntityMoveCommand::REF.name, &args)
}

/// The command that gives `value` to what `way` changes of `entity`, a step of a gesture that goes
/// on or not, together with the others chosen or not, given to `visit`.
fn posed<R>(
    visit: impl FnOnce(&'static str, &dyn Reflect) -> R,
    (entity, way): (EntityHandle, PoseWay),
    value: Vec3,
    (ongoing, together): (bool, bool),
) -> R {
    let entity = entity_args(entity);
    let Vec3 { x, y, z } = value;
    let [some_x, some_y, some_z] = [x, y, z].map(Some);
    match way {
        PoseWay::Move => visit(
            commands::PositionSetCommand::REF.name,
            &PlaceArgs {
                entity,
                x,
                y,
                z,
                ongoing,
                together,
            },
        ),
        PoseWay::Turn => visit(
            commands::RotationSetCommand::REF.name,
            &RotationArgs {
                entity,
                x: some_x,
                y: some_y,
                z: some_z,
                ongoing,
                together,
            },
        ),
        PoseWay::Scale => visit(
            commands::ScaleSetCommand::REF.name,
            &ScaleArgs {
                entity,
                x: some_x,
                y: some_y,
                z: some_z,
                ongoing,
                together,
            },
        ),
    }
}

/// The label of what `way` changes.
pub(crate) fn pose_label(way: PoseWay) -> Label {
    match way {
        PoseWay::Move => Label::MoveAlong,
        PoseWay::Turn => Label::ToolRotate,
        PoseWay::Scale => Label::FieldScale,
    }
}

/// What the window asks of the registry: a command and its arguments, named the window's way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Action {
    /// Stop the world, or start it again, as it stands.
    TogglePause,
    /// Ten times more boxes in the swarm, or fewer.
    MoreBoxes,
    FewerBoxes,
    /// The camera back where it started.
    CameraBack,
    /// The camera turned, raised, brought closer.
    Camera(f32, f32, f32),
    /// The head of the camera turned across and up where it stands, then walked forward along
    /// the floor ([`crate::space::Camera::look`]).
    Look(f32, f32, f32),
    /// The camera flown: the ways forward, right and up, weighed, and the metres along their sum.
    Fly(f32, f32, f32, f32),
    /// The camera slid in the plane of its view, metres right and up.
    Slide(f32, f32),
    /// The camera turned across and up around a point.
    TurnAround(f32, f32, Vec3),
    /// The camera looks from that side.
    View(ViewSide),
    /// The walk, the pointer held, begun or ended; begun when it is not, ended when it is.
    Walk(bool),
    ToggleWalk,
    /// The speed of the camera, in metres a second.
    CameraSpeed(f32),
    /// Close the editor.
    Quit,
    /// Close the project open; the editor stays.
    ProjectClose,
    /// Show the project of the next tab, or of the one before.
    ProjectNext(bool),
    Undo,
    Redo,
    /// A box made, chosen.
    CreateBox,
    /// The entity chosen removed.
    Remove,
    /// An entity given a colour: its red, green and blue.
    Colour(EntityHandle, Rgb),
    /// An entity shown in a colour during a gesture, no step of undo.
    ColourShown(EntityHandle, Rgb),
    /// The tool that chooses, moves, turns or scales.
    ToolSelect,
    ToolMove,
    ToolRotate,
    ToolScale,
    /// The gestures of the tools go by the steps of the bar of the view, or freely.
    Snapping(bool),
    ToggleSnapping,
    /// Point the camera at an entity.
    Frame(EntityHandle),
    /// Point the camera at the entity chosen.
    FrameChosen,
    /// Choose an entity, or none.
    Choose(EntityHandle),
    ChooseNone,
    /// An entity chosen too, or chosen no more.
    ChooseToo(EntityHandle),
    ChooseNoMore(EntityHandle),
    /// Every entity shown chosen.
    ChooseAll,
    /// The rows of the tree chosen, from the entity that leads to this one.
    ChooseTo(EntityHandle),
    /// What a rectangle of the view touches chosen: left, top, right, bottom, in shares of the
    /// view; what was chosen stays so when it says so.
    ChooseWithin([f32; crate::space::SIDES], bool),
    /// An entity moved, turned or scaled to these numbers ([`Pose::value`]) by the tool of the
    /// view, the others chosen with it; the gesture goes on, or ends.
    Carry(EntityHandle, PoseWay, Vec3, bool),
    /// An entity shown so during a gesture.
    Place(EntityHandle, PoseWay, Vec3),
    /// An entity moved, turned or scaled so from how it stands, one step of undo.
    Move(EntityHandle, PoseWay, Vec3),
    /// An entity shown or hidden.
    Show(EntityHandle, bool),
    /// The entity chosen hidden.
    HideChosen,
    /// A panel opened or closed.
    Panel(PanelId, bool),
    /// A panel moved to a zone, at a rank among its icons.
    PanelMove(PanelId, PanelZone, u32),
    /// A panel's icon put on its rail, or taken off.
    PanelRail(PanelId, bool),
    /// A panel shown: back on its rail, open.
    PanelShow(PanelId),
    /// A panel moved to a window of its own, at that place and size on the screens, in points.
    PanelDetach(PanelId, t3dd_math::Rect),
    /// The size a handle between two zones sets ([`crate::editor::Sizes::with`]).
    LayoutSize(crate::ui::Edge, f64),
    /// A list of the row bar over the view, by its rank among the items, keeps a line.
    ViewTool(u32, u32),
    /// The files shown in a grid of tiles, or a list; the side of the tiles, in points.
    FilesView(bool, f64),
    /// A section of a place that folds ([`crate::panels::FOLD_PLACES`]) opened, or folded.
    Fold(u32, u32, bool),
    /// A document of the project opened, by its place; a tab chosen, a tab closed, by its rank.
    DocumentOpen(u32),
    DocumentChoose(u32),
    DocumentClose(u32),
    /// A test scene, or the test image of a backend, opened in the calibrator.
    CalibratorOpen(crate::calibrator::Subject),
    /// A view of the calibrator closed, by its number; every view closed.
    CalibratorClose(u32),
    CalibratorCloseAll,
    /// The program of a view of the calibrator started again.
    CalibratorRestart(u32),
    /// The window of settings opened on what a view of the calibrator judges.
    CalibratorSettings(u32),
    /// A view of the calibrator in a window of its own brought back to a pane.
    CalibratorToPane(u32),
    /// The layout of the calibrator.
    CalibratorLayout(t3dd_controls::widgets::PaneLayout),
    /// A boundary of the calibrator at a share of its room.
    CalibratorShare(t3dd_controls::widgets::SplitEdge, f64),
    /// A view of the calibrator chosen.
    CalibratorChoose(u32),
    /// Every panel back where it lay at the opening.
    ResetLayout,
    /// What connects an AI goes on the clipboard.
    ConnectAi,
    /// Every panel of the main window hidden for the view, or given back.
    Maximize(bool),
    /// The key and the row of the menu of [`Self::Maximize`]: played as the other state of what
    /// the editor shows ([`Self::now`]); alone, it hides.
    ToggleMaximize,
    /// The tree scrolled by lines of a wheel.
    Scroll(f32),
    /// A place that scrolls ([`crate::session::SCROLL_PLACES`]: a panel, or past them the column
    /// of the folders of the file browser) scrolled by lines of a wheel.
    ScrollPanel(u32, f32),
    /// The root of the tree of the scene opened, or folded.
    SceneOpen(bool),
    /// A folder of the files chosen, by its row.
    Folder(u32),
    /// A branch of the column of folders opened, or folded, by its number.
    FolderBranch(u32, bool),
    /// The files sorted from Z to A, or from A to Z.
    Sort(bool),
    /// The readout of the header counted image by image, or over a window of time.
    ReadoutPerImage(bool),
    /// The window of settings opened, or closed.
    Settings(bool),
    /// The window of settings opened on a page.
    SettingsPage(crate::sample_data::PageId),
    /// The window in the full screen of the system, or out of it.
    FullScreen(bool),
    /// A window of the editor opened, or closed.
    Window(WindowKind, bool),
    /// A module of the engine, by its place, switched on or off.
    Module(u32, bool),
    /// The log keeps the lines of these levels and of these subjects (a bit each; none: all).
    LogFilter(u32, u32),
    /// Every line of the log cleared.
    ClearLog,
    /// Every step of undo and redo forgotten.
    ClearHistory,
    /// The scene back, or forward, to the row of the history of this number (0: before every
    /// edit kept; then just after the edit of that rank).
    HistoryGo(u32),
    /// A place of the shortcut of an action a key plays (both by their numbers, [`BOUND`] and
    /// [`SLOTS`]) given a combination, emptied, or given back its keys by default.
    Shortcut(u32, u32, Held),
}

/// The arguments of `entity` and of the colour of red, green and blue `colour`.
fn colour_args(entity: EntityHandle, [red, green, blue]: Rgb) -> ColourArgs {
    ColourArgs {
        entity: entity_args(entity),
        red: u32::from(red),
        green: u32::from(green),
        blue: u32::from(blue),
    }
}

/// The arguments of `entity` and of the colour `colour` a gesture of the window shows.
fn colour_shown_args(entity: EntityHandle, colour: Rgb) -> ColourShownArgs {
    let ColourArgs {
        entity,
        red,
        green,
        blue,
    } = colour_args(entity, colour);
    ColourShownArgs {
        entity,
        red,
        green,
        blue,
        ongoing: true,
    }
}

/// The number an argument gives the place `place` (of a panel, a zone, a window).
fn number(place: usize) -> u32 {
    u32::try_from(place).unwrap_or_default()
}

/// The arguments of `panel` and of its switch `open`.
fn panel_args(panel: PanelId, open: bool) -> PanelArgs {
    PanelArgs {
        panel: number(panel.rank()),
        open,
    }
}

/// The arguments of `entity`.
pub(crate) fn entity_args(entity: EntityHandle) -> EntityArgs {
    let raw = entity.raw();
    EntityArgs {
        index: raw.index(),
        generation: raw.generation().get(),
    }
}

impl Action {
    /// Gives `visit` the name of its command and its arguments, made on the stack and lent
    /// (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 1b); `paused` says whether the world stands still (the pause
    /// starts it again then). The registry copies lent arguments into the box its source keeps
    /// (`CallRequest::lent`): a step of a continuous gesture, whose arguments are numbers,
    /// allocates nothing; an action whose arguments carry a text (a page, a shortcut) makes it.
    pub(crate) fn with_args<R>(
        self,
        paused: bool,
        visit: impl FnOnce(&'static str, &dyn Reflect) -> R,
    ) -> R {
        let none = t3dd_command::NoArgs::default();
        match self {
            Self::TogglePause if paused => visit(commands::ResumeCommand::REF.name, &none),
            Self::TogglePause => visit(commands::PauseCommand::REF.name, &none),
            Self::MoreBoxes => visit(commands::SwarmAddCommand::REF.name, &none),
            Self::FewerBoxes => visit(commands::SwarmRemoveCommand::REF.name, &none),
            Self::CameraBack => visit(commands::CameraRestoreCommand::REF.name, &none),
            Self::Camera(across, up, closer) => visit(
                commands::CameraMoveCommand::REF.name,
                &CameraArgs { across, up, closer },
            ),
            Self::TurnAround(across, up, at) => visit(
                commands::CameraAroundCommand::REF.name,
                &TurnAroundArgs {
                    across,
                    up,
                    around: PointArgs {
                        x: at.x,
                        y: at.y,
                        z: at.z,
                    },
                },
            ),
            Self::View(side) => visit(
                commands::CameraViewSetCommand::REF.name,
                &ViewSideArgs { side },
            ),
            Self::Walk(on) => visit(commands::CameraWalkSetCommand::REF.name, &SwitchArgs { on }),
            Self::ToggleWalk => visit(
                commands::CameraWalkSetCommand::REF.name,
                &SwitchArgs { on: true },
            ),
            Self::Look(across, up, forward) => visit(
                commands::CameraLookCommand::REF.name,
                &LookArgs {
                    across,
                    up,
                    forward,
                },
            ),
            Self::Fly(forward, right, rise, metres) => visit(
                commands::CameraFlyCommand::REF.name,
                &FlyArgs {
                    forward,
                    right,
                    rise,
                    metres,
                },
            ),
            Self::Slide(right, up) => visit(
                commands::CameraSlideCommand::REF.name,
                &SlideArgs { right, up },
            ),
            Self::CameraSpeed(speed) => visit(
                commands::CameraSpeedSetCommand::REF.name,
                &SpeedArgs { speed },
            ),
            Self::Quit => visit(commands::AppCloseCommand::REF.name, &CloseArgs::default()),
            Self::ProjectClose => visit(
                commands::ProjectCloseCommand::REF.name,
                &ProjectCloseArgs::default(),
            ),
            Self::ProjectNext(back) => visit(
                commands::ProjectOpenNextCommand::REF.name,
                &ProjectNextArgs {
                    back,
                    stop_work: false,
                },
            ),
            Self::Undo => visit(commands::EditUndoCommand::REF.name, &none),
            Self::Redo => visit(commands::EditRedoCommand::REF.name, &none),
            Self::CreateBox => visit(
                commands::EntityCreateCommand::REF.name,
                &ObjectMakeArgs::default(),
            ),
            Self::Remove => visit(
                commands::EntityRemoveCommand::REF.name,
                &ObjectArgs::default(),
            ),
            Self::Colour(entity, colour) => visit(
                commands::ColourSetCommand::REF.name,
                &colour_args(entity, colour),
            ),
            Self::ColourShown(entity, colour) => visit(
                commands::ColourShowCommand::REF.name,
                &colour_shown_args(entity, colour),
            ),
            Self::ToolSelect => set_tool(visit, ToolChoice::Choose),
            Self::ToolMove => set_tool(visit, ToolChoice::Move),
            Self::ToolRotate => set_tool(visit, ToolChoice::Rotate),
            Self::ToolScale => set_tool(visit, ToolChoice::Scale),
            // Its key plays it as the editor stands ([`Self::now`]).
            Self::ToggleSnapping => visit(
                commands::SnappingSetCommand::REF.name,
                &SwitchArgs { on: true },
            ),
            Self::Snapping(on) => visit(commands::SnappingSetCommand::REF.name, &SwitchArgs { on }),
            Self::Frame(entity) => visit(
                commands::CameraTargetSetCommand::REF.name,
                &entity_args(entity),
            ),
            Self::FrameChosen => visit(commands::CameraTargetSetChosenCommand::REF.name, &none),
            Self::Choose(entity) => visit(
                commands::SelectionSetCommand::REF.name,
                &entity_args(entity),
            ),
            Self::ChooseNone => visit(commands::SelectionClearCommand::REF.name, &none),
            Self::ChooseToo(entity) => visit(
                commands::SelectionAddCommand::REF.name,
                &entity_args(entity),
            ),
            Self::ChooseNoMore(entity) => visit(
                commands::SelectionRemoveCommand::REF.name,
                &entity_args(entity),
            ),
            Self::ChooseAll => visit(commands::SelectionSetAllCommand::REF.name, &none),
            Self::ChooseTo(entity) => visit(
                commands::SelectionSetToCommand::REF.name,
                &entity_args(entity),
            ),
            Self::ChooseWithin([left, top, right, bottom], add) => visit(
                commands::SelectionSetWithinCommand::REF.name,
                &WithinArgs {
                    left,
                    top,
                    right,
                    bottom,
                    add,
                },
            ),
            // The end of a move says it by its own command; a turn and a scale end in theirs.
            Self::Carry(entity, PoseWay::Move, to, false) => moved(visit, (entity, to), true),
            Self::Move(entity, PoseWay::Move, to) => moved(visit, (entity, to), false),
            Self::Carry(entity, way, value, ongoing) => {
                posed(visit, (entity, way), value, (ongoing, true))
            }
            Self::Place(entity, way, value) => posed(visit, (entity, way), value, (true, false)),
            Self::Move(entity, way, value) => posed(visit, (entity, way), value, (false, false)),
            Self::Show(entity, shown) => visit(
                commands::VisibilitySetCommand::REF.name,
                &ShowArgs {
                    entity: entity_args(entity),
                    shown,
                },
            ),
            Self::HideChosen => visit(
                commands::VisibilitySetChosenCommand::REF.name,
                &SwitchArgs { on: false },
            ),
            Self::Panel(panel, open) => visit(
                commands::PanelSetCommand::REF.name,
                &panel_args(panel, open),
            ),
            Self::PanelMove(panel, zone, rank) => visit(
                commands::PanelMoveCommand::REF.name,
                &PanelMoveArgs {
                    panel: number(panel.rank()),
                    zone: number(zone.rank()),
                    rank,
                    ..PanelMoveArgs::default()
                },
            ),
            Self::PanelDetach(panel, frame) => visit(
                commands::PanelMoveCommand::REF.name,
                &PanelMoveArgs {
                    panel: number(panel.rank()),
                    zone: t3dd_base::saturated_u32_of(DETACHED),
                    rank: 0,
                    x: frame.left as f32,
                    y: frame.top as f32,
                    width: frame.width as f32,
                    height: frame.height as f32,
                },
            ),
            Self::PanelRail(panel, open) => visit(
                commands::PanelRailCommand::REF.name,
                &panel_args(panel, open),
            ),
            Self::PanelShow(panel) => visit(
                commands::PanelShowCommand::REF.name,
                &panel_args(panel, true),
            ),
            Self::ResetLayout => visit(commands::LayoutResetCommand::REF.name, &none),
            Self::ConnectAi => visit(commands::McpConfigCopyCommand::REF.name, &none),
            Self::ViewTool(list, line) => visit(
                commands::ViewToolSetCommand::REF.name,
                &ViewToolArgs { list, line },
            ),
            Self::FilesView(grid, tile) => visit(
                commands::FilesViewSetCommand::REF.name,
                &FilesViewArgs { grid, tile },
            ),
            Self::Fold(panel, section, open) => visit(
                commands::FoldSetCommand::REF.name,
                &FoldArgs {
                    panel,
                    section,
                    open,
                },
            ),
            Self::DocumentOpen(document) => visit(
                commands::DocumentOpenCommand::REF.name,
                &DocumentArgs { document },
            ),
            Self::DocumentChoose(tab) => {
                visit(commands::DocumentChooseCommand::REF.name, &TabArgs { tab })
            }
            Self::DocumentClose(tab) => visit(
                commands::DocumentCloseCommand::REF.name,
                &TabCloseArgs {
                    tab,
                    discard: false,
                },
            ),
            Self::CalibratorOpen(subject) => visit(
                commands::CalibratorOpenCommand::REF.name,
                &TestSceneOpenArgs {
                    name: subject.name().to_owned(),
                    backend: subject.backend().map(|one| one.as_str().to_owned()),
                    place: None,
                },
            ),
            Self::CalibratorClose(view) => visit(
                commands::CalibratorCloseCommand::REF.name,
                &ViewCloseArgs {
                    view: Some(view),
                    all: false,
                },
            ),
            Self::CalibratorCloseAll => visit(
                commands::CalibratorCloseCommand::REF.name,
                &ViewCloseArgs {
                    view: None,
                    all: true,
                },
            ),
            Self::CalibratorRestart(view) => visit(
                commands::CalibratorRestartCommand::REF.name,
                &ViewArgs { view },
            ),
            Self::CalibratorSettings(view) => visit(
                commands::CalibratorSettingsCommand::REF.name,
                &ViewSettingsArgs { view, own: false },
            ),
            Self::CalibratorToPane(view) => visit(
                commands::CalibratorViewMoveCommand::REF.name,
                &ViewMoveArgs {
                    view,
                    place: crate::calibrator::name_of(
                        &crate::calibrator::PLACE_NAMES,
                        crate::calibrator::Place::Pane,
                    )
                    .to_owned(),
                },
            ),
            Self::CalibratorLayout(layout) => visit(
                commands::CalibratorLayoutSetCommand::REF.name,
                &CalibratorLayoutArgs {
                    layout: crate::calibrator::name_of(&crate::calibrator::LAYOUT_NAMES, layout)
                        .to_owned(),
                },
            ),
            Self::CalibratorShare(edge, share) => visit(
                commands::CalibratorSplitSetCommand::REF.name,
                &CalibratorSplitArgs {
                    edge: crate::calibrator::name_of(&crate::calibrator::EDGE_NAMES, edge)
                        .to_owned(),
                    share,
                },
            ),
            Self::CalibratorChoose(view) => visit(
                commands::CalibratorChooseCommand::REF.name,
                &ViewArgs { view },
            ),
            Self::LayoutSize(edge, size) => visit(
                commands::LayoutSizeSetCommand::REF.name,
                &LayoutSizeArgs {
                    edge: number(edge.rank()),
                    size,
                },
            ),
            Self::Maximize(on) => visit(
                commands::ViewMaximizedSetCommand::REF.name,
                &SwitchArgs { on },
            ),
            Self::ToggleMaximize => visit(
                commands::ViewMaximizedSetCommand::REF.name,
                &SwitchArgs { on: true },
            ),
            Self::Scroll(lines) => visit(
                commands::ScrollMoveCommand::REF.name,
                &ScrollArgs { lines, panel: None },
            ),
            Self::ScrollPanel(place, lines) => visit(
                commands::ScrollMoveCommand::REF.name,
                &ScrollArgs {
                    lines,
                    panel: Some(place),
                },
            ),
            Self::SceneOpen(on) => {
                visit(commands::SceneRootSetCommand::REF.name, &SwitchArgs { on })
            }
            Self::Folder(row) => visit(commands::FolderSetCommand::REF.name, &RowArgs { row }),
            Self::FolderBranch(branch, on) => visit(
                commands::FolderBranchSetCommand::REF.name,
                &BranchArgs { branch, on },
            ),
            Self::Sort(on) => visit(commands::SortSetCommand::REF.name, &SwitchArgs { on }),
            Self::ReadoutPerImage(on) => {
                visit(commands::ReadoutSetCommand::REF.name, &SwitchArgs { on })
            }
            Self::Settings(true) => visit(
                commands::SettingsOpenCommand::REF.name,
                &SettingsOpenArgs::default(),
            ),
            Self::SettingsPage(page) => visit(
                commands::SettingsOpenCommand::REF.name,
                &SettingsOpenArgs {
                    page: Some(crate::config::page_name(page).to_owned()),
                    ..SettingsOpenArgs::default()
                },
            ),
            Self::Settings(false) => visit(commands::SettingsCloseCommand::REF.name, &none),
            Self::FullScreen(on) => {
                visit(commands::FullscreenSetCommand::REF.name, &SwitchArgs { on })
            }
            Self::Window(kind, open) => visit(
                commands::WindowSetCommand::REF.name,
                &WindowArgs {
                    window: number(kind.rank()),
                    open,
                },
            ),
            Self::Module(module, on) => visit(
                commands::ModuleSetCommand::REF.name,
                &ModuleArgs { module, on },
            ),
            Self::LogFilter(levels, topics) => visit(
                commands::LogFilterSetCommand::REF.name,
                &LogFilterArgs { levels, topics },
            ),
            Self::ClearLog => visit(commands::LogClearCommand::REF.name, &none),
            Self::ClearHistory => visit(commands::HistoryClearCommand::REF.name, &none),
            Self::HistoryGo(row) => visit(commands::HistoryGoCommand::REF.name, &RowArgs { row }),
            Self::Shortcut(rank, slot, held) => visit(
                commands::ShortcutSetCommand::REF.name,
                &ShortcutArgs {
                    action: usize::try_from(rank)
                        .ok()
                        .and_then(binding_name)
                        .unwrap_or_default()
                        .to_owned(),
                    slot,
                    keys: match held {
                        Held::Given(Some(combination)) | Held::Taken(combination) => {
                            combination_words(combination)
                        }
                        Held::Given(None) | Held::Default => String::new(),
                    },
                    default: held == Held::Default,
                    taken: matches!(held, Held::Taken(_)),
                },
            ),
        }
    }

    /// The words of its row in a menu, and of its button.
    pub(crate) fn label(self) -> Label {
        match self {
            Self::TogglePause => Label::PauseWorld,
            Self::MoreBoxes => Label::MoreCubes,
            Self::FewerBoxes => Label::FewerCubes,
            Self::CameraBack => Label::CameraBack,
            Self::Camera(_, _, closer) if closer > 0.0 => Label::CameraCloser,
            Self::Camera(_, _, closer) if closer < 0.0 => Label::CameraFarther,
            Self::Camera(across, _, _) if across > 0.0 => Label::TurnLeft,
            Self::Camera(across, _, _) if across < 0.0 => Label::TurnRight,
            Self::Camera(_, up, _) if up < 0.0 => Label::TurnDown,
            Self::Camera(..) => Label::TurnUp,
            Self::Look(..) => Label::CameraLook,
            Self::TurnAround(..) => Label::RowOrbitSelection,
            Self::View(side) => match side {
                ViewSide::Front => Label::ViewFront,
                ViewSide::Back => Label::ViewBack,
                ViewSide::Right => Label::ViewRight,
                ViewSide::Left => Label::ViewLeft,
                ViewSide::Top => Label::ViewTop,
                ViewSide::Bottom => Label::ViewBottom,
            },
            Self::Walk(_) | Self::ToggleWalk => Label::MenuWalk,
            Self::Fly(forward, ..) if forward > 0.0 => Label::FlyForward,
            Self::Fly(forward, ..) if forward < 0.0 => Label::FlyBack,
            Self::Fly(_, right, ..) if right > 0.0 => Label::FlyRight,
            Self::Fly(_, right, ..) if right < 0.0 => Label::FlyLeft,
            Self::Fly(_, _, rise, _) if rise > 0.0 => Label::FlyUp,
            Self::Fly(_, _, rise, _) if rise < 0.0 => Label::FlyDown,
            Self::Fly(..) => Label::CameraFly,
            Self::Slide(..) => Label::CameraSlide,
            Self::CameraSpeed(_) => Label::RowFlySpeed,
            Self::Quit => Label::Quit,
            Self::ProjectClose => Label::ProjectCloseOpen,
            Self::ProjectNext(false) => Label::ProjectNextTab,
            Self::ProjectNext(true) => Label::ProjectPreviousTab,
            Self::Undo => Label::Undo,
            Self::Redo => Label::Redo,
            Self::CreateBox => Label::NewCube,
            Self::Remove => Label::Delete,
            Self::Colour(..) | Self::ColourShown(..) => Label::FieldColour,
            Self::ToolSelect => Label::ToolSelect,
            Self::ToolMove => Label::ToolMove,
            Self::ToolRotate => Label::ToolRotate,
            Self::ToolScale => Label::FieldScale,
            Self::Snapping(_) | Self::ToggleSnapping => Label::MenuSnapping,
            Self::Frame(_) => Label::MenuFrame,
            Self::FrameChosen => Label::FrameSelection,
            Self::Choose(_) => Label::ChooseEntity,
            Self::ChooseNone => Label::ChooseNone,
            Self::Place(_, way, _) | Self::Move(_, way, _) | Self::Carry(_, way, ..) => {
                pose_label(way)
            }
            Self::ChooseToo(_) => Label::ChooseToo,
            Self::ChooseNoMore(_) => Label::ChooseNoMore,
            Self::ChooseAll => Label::MenuSelectAll,
            Self::ChooseTo(_) => Label::ChooseTo,
            Self::ChooseWithin(..) => Label::GestureRectangle,
            Self::Show(..) => Label::ToggleShown,
            Self::HideChosen => Label::MenuHide,
            Self::Panel(panel, _)
            | Self::PanelMove(panel, ..)
            | Self::PanelRail(panel, _)
            | Self::PanelShow(panel)
            | Self::PanelDetach(panel, _) => panel_title(panel),
            Self::ResetLayout | Self::LayoutSize(..) => Label::MenuResetLayout,
            Self::ConnectAi => Label::MenuMcp,
            Self::Fold(..) => Label::FoldAll,
            Self::ViewTool(..) => Label::MenuGrid,
            Self::FilesView(..) => Label::PanelFiles,
            Self::DocumentOpen(_) | Self::DocumentChoose(_) | Self::DocumentClose(_) => {
                Label::TopicDocument
            }
            Self::CalibratorOpen(_)
            | Self::CalibratorClose(_)
            | Self::CalibratorRestart(_)
            | Self::CalibratorChoose(_) => Label::CalibratorTitle,
            Self::CalibratorCloseAll => Label::CloseAllScenes,
            Self::CalibratorSettings(_) => Label::SettingsItJudges,
            Self::CalibratorToPane(_) => Label::BringBackToPane,
            Self::CalibratorLayout(layout) => crate::calibrator::layout_label(layout),
            Self::CalibratorShare(..) => Label::CalibratorTitle,
            Self::Maximize(_) | Self::ToggleMaximize => Label::MenuMaximize,
            Self::Scroll(_) | Self::SceneOpen(_) => Label::PanelOutline,
            Self::ScrollPanel(..) => Label::PanelFiles,
            Self::Folder(_) | Self::FolderBranch(..) => Label::ChooseFolder,
            Self::Sort(_) => Label::SortFolders,
            Self::ReadoutPerImage(_) => Label::ReadoutSwitch,
            Self::Settings(_) | Self::SettingsPage(_) => Label::SetTitle,
            Self::FullScreen(_) => Label::FullScreen,
            Self::Window(kind, _) => window_row(kind),
            Self::Module(..) => Label::ModulesTitle,
            Self::LogFilter(..) => Label::LogFilterHelp,
            Self::ClearLog => Label::LogClear,
            Self::ClearHistory => Label::HistoryClear,
            Self::HistoryGo(_) => Label::PanelHistory,
            Self::Shortcut(action, ..) => usize::try_from(action)
                .ok()
                .and_then(|rank| BOUND.get(rank))
                .map_or(Label::PageShortcuts, |bound| bound.label()),
        }
    }

    /// The action with each distance of the camera within `most` metres each way
    /// (`editor.camera.travel_most_m`): a step of a gesture of the window is cut there, never
    /// refused (a command called by its name, longer, is refused: `TOO_FAR`).
    pub(crate) fn within_travel(self, most: f64) -> Self {
        // The largest single precision distance that is not past `most` as the command compares
        // it, in double precision.
        let mut most_f32 = most as f32;
        while f64::from(most_f32) > most {
            most_f32 = most_f32.next_down();
        }
        let most = most_f32;
        let cut = |metres: f32| metres.clamp(-most, most);
        match self {
            Self::Fly(forward, right, rise, metres) => Self::Fly(forward, right, rise, cut(metres)),
            Self::Look(across, up, forward) => Self::Look(across, up, cut(forward)),
            Self::Slide(right, up) => Self::Slide(cut(right), cut(up)),
            other => other,
        }
    }

    /// The step a gesture plays for `moves` moves of the pointer folded into it, and how many times:
    /// once, unless a distance is past `most` metres ([`Self::within_travel`]); then in as many
    /// equal steps as it takes, one for each move at most, as the moves played one by one would go:
    /// a slow image goes as far as a fast one.
    pub(crate) fn in_steps(self, most: f64, moves: u32) -> (Self, u32) {
        let farthest = match self {
            Self::Look(.., forward) => forward.abs(),
            Self::Slide(right, up) => right.abs().max(up.abs()),
            _ => 0.0,
        };
        let needed = (f64::from(farthest) / most).ceil();
        let steps = needed.clamp(1.0, f64::from(moves.max(1)));
        let part = |whole: f32| (f64::from(whole) / steps) as f32;
        let step = match self {
            Self::Look(across, up, forward) => Self::Look(part(across), part(up), part(forward)),
            Self::Slide(right, up) => Self::Slide(part(right), part(up)),
            other => other,
        };
        (step.within_travel(most), steps as u32)
    }

    /// The turn of the camera of an orbit, around `pivot` if one is; any other action as it is.
    pub(crate) fn around(self, pivot: Option<Vec3>) -> Self {
        match (self, pivot) {
            (Self::Camera(across, up, 0.0), Some(pivot)) => Self::TurnAround(across, up, pivot),
            (other, _) => other,
        }
    }

    /// The action as a key plays it: a step of the camera turned by `editor.key_turn` and
    /// brought closer by `editor.key_steps`; any other as it is.
    pub(crate) fn stepped(self, editor: &crate::settings::EditorSettings) -> Self {
        match self {
            Self::Camera(across, up, closer) => Self::Camera(
                across * editor.key_turn,
                up * editor.key_turn,
                closer * editor.key_steps,
            ),
            other => other,
        }
    }

    /// The call that gives the place `slot` of the shortcut of `action` what `held` says, by
    /// their numbers; none for an action no key plays.
    pub(crate) fn shortcut_of(action: Self, slot: usize, held: Held) -> Option<Self> {
        let rank = u32::try_from(bound_rank(action)?).ok()?;
        Some(Self::Shortcut(rank, u32::try_from(slot).ok()?, held))
    }
}

/// The words of the row of a menu that opens the window `kind`.
pub(crate) fn window_row(kind: WindowKind) -> Label {
    match kind {
        WindowKind::Modules => Label::MenuModules,
        WindowKind::NewDocument => Label::MenuNewDocument,
        WindowKind::Licences => Label::Licences,
        WindowKind::About => Label::MenuAbout,
        WindowKind::Projects => Label::ProjectsTitle,
    }
}

/// The title of `panel`.
pub(crate) const fn panel_title(panel: PanelId) -> Label {
    match panel {
        PanelId::Palette => Label::PanelPlace,
        PanelId::SceneTree => Label::PanelOutline,
        PanelId::Properties => Label::PanelProperties,
        PanelId::Files => Label::PanelFiles,
        PanelId::Log => Label::PanelLog,
        PanelId::Generation => Label::PanelGeneration,
        PanelId::Library => Label::PanelLibrary,
        PanelId::Quality => Label::PanelQuality,
        PanelId::GameSetup => Label::PanelGameSetup,
        PanelId::Problems => Label::PanelProblems,
        PanelId::History => Label::PanelHistory,
        PanelId::Debug => Label::PanelDebug,
    }
}

/// A key that plays an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyMatch {
    /// A key of this name, under any layout of the keyboard.
    Named(NamedKey),
    /// A key that gives this sign, under the layout of the keyboard, without Command, Control
    /// nor Option (Shift may be what types it): a chord of those is another shortcut.
    Sign(&'static str),
    /// The key at this place of the keyboard, without Command, Control, Option nor Shift: a chord
    /// of those is another shortcut (Shift and F follow what is chosen, F alone frames it).
    Place(KeyPlace),
    /// The key at this place, with Command held (and neither Control, Option nor Shift).
    CommandPlace(KeyPlace),
    /// The key that types the sign of this place ([`types_sign_at`]), held as [`Self::Place`].
    Letter(KeyPlace),
    /// The key that types the sign of this place, with Command held (and not Shift).
    CommandLetter(KeyPlace),
    /// The key that types the sign of this place, with Command and Shift held.
    CommandShiftLetter(KeyPlace),
    /// A key of this name, with Command and Option held.
    CommandOptionNamed(NamedKey),
    /// The key at this place, with Shift held and neither Command, Control nor Option.
    ShiftPlace(KeyPlace),
}

impl KeyMatch {
    /// Whether the key `logical`, at `physical`, pressed with `modifiers`, is this one, on a keyboard
    /// whose keys type `signs`.
    fn matches(
        self,
        (logical, physical): (&LogicalKey<'_>, Option<KeyPlace>),
        modifiers: KeyModifiers,
        signs: &t3dd_platform::KeySigns,
    ) -> bool {
        let command = modifiers.holds(KeyModifiers::SUPER);
        let chord =
            command || modifiers.holds(KeyModifiers::CONTROL) || modifiers.holds(KeyModifiers::ALT);
        match self {
            Self::Named(name) => *logical == LogicalKey::Named(name),
            Self::Sign(sign) => {
                !chord && matches!(logical, LogicalKey::Sign(text) if *text == sign)
            }
            Self::Place(code) => {
                !chord && !modifiers.holds(KeyModifiers::SHIFT) && physical == Some(code)
            }
            Self::CommandPlace(code) => {
                command
                    && !modifiers.holds(KeyModifiers::CONTROL)
                    && !modifiers.holds(KeyModifiers::ALT)
                    && !modifiers.holds(KeyModifiers::SHIFT)
                    && physical == Some(code)
            }
            Self::Letter(code) => {
                !chord
                    && !modifiers.holds(KeyModifiers::SHIFT)
                    && types_sign_at(code, (logical, physical), signs)
            }
            Self::CommandLetter(code) => {
                command
                    && !modifiers.holds(KeyModifiers::SHIFT)
                    && types_sign_at(code, (logical, physical), signs)
            }
            Self::CommandShiftLetter(code) => {
                command
                    && modifiers.holds(KeyModifiers::SHIFT)
                    && types_sign_at(code, (logical, physical), signs)
            }
            Self::CommandOptionNamed(name) => {
                command
                    && modifiers.holds(KeyModifiers::ALT)
                    && !modifiers.holds(KeyModifiers::SHIFT)
                    && *logical == LogicalKey::Named(name)
            }
            Self::ShiftPlace(code) => {
                modifiers.holds(KeyModifiers::SHIFT) && !chord && physical == Some(code)
            }
        }
    }
}

/// Whether the key `logical` at `physical` is the one a menu names by the sign of the place `code`
/// of the reference layout ([`PLACE_SIGNS`]): the key that types that sign, wherever the layout puts
/// it (⌘Z is the key Z of a French keyboard, never its W); the key at that place on a keyboard of
/// another alphabet (a Russian, a Greek or a Hebrew one), whose keys carry the Latin letter too: one
/// that types such a letter says it, one that types `;` or `/` there has it said by `signs`. An
/// accented letter is a Latin one: its keyboard has the letter asked elsewhere.
fn types_sign_at(
    code: KeyPlace,
    (logical, physical): (&LogicalKey<'_>, Option<KeyPlace>),
    signs: &t3dd_platform::KeySigns,
) -> bool {
    if let (LogicalKey::Sign(text), Some(sign)) = (logical, sign_at(code)) {
        let mut typed = text.chars();
        if let (Some(typed), None) = (typed.next(), typed.next()) {
            let same = typed.eq_ignore_ascii_case(&sign);
            let latin = t3dd_platform::KeySigns::is_latin_letter(typed);
            if same || latin || (typed.is_ascii() && !signs.of_another_alphabet()) {
                return same;
            }
        }
    }
    physical == Some(code)
}

/// `combination`, held by a shortcut of `action`, as a menu writes it on a keyboard whose keys type
/// `signs`: a way of the flight, kept by the place of its key, takes the sign that key types (`Z` for
/// W on a French keyboard); any other is written as it is, for the sign it names plays it. On a
/// keyboard of another alphabet, or for a key not known, the letter of the reference layout stays:
/// the key carries it too.
pub(crate) fn as_typed(
    action: Action,
    (key, mods): Combination,
    signs: &t3dd_platform::KeySigns,
) -> Combination {
    use t3dd_controls::widgets::Key as Pressed;
    let typed = |sign: char| {
        let (place, ..) = PLACE_SIGNS.iter().find(|(.., known)| *known == sign)?;
        signs.sign_of(*place)
    };
    match key {
        Pressed::Letter(sign)
            if action.context() == KeyContext::Flight && !signs.of_another_alphabet() =>
        {
            (Pressed::Letter(typed(sign).unwrap_or(sign)), mods)
        }
        _ => (key, mods),
    }
}

/// A combination of keys, as a capture reads it and as a shortcut keeps it.
pub(crate) type Combination = (t3dd_controls::widgets::Key, t3dd_controls::widgets::Mods);

/// Fixed (structure): the places of the shortcut of an action, side by side on the page of the
/// shortcuts.
pub(crate) const SLOTS: usize = 2;

/// A step of the camera a key plays, each way: one `editor.key_turn` across or up, one
/// `editor.key_steps` closer ([`Action::stepped`]). No key plays them by default (the letters of
/// the left hand fly the camera while a button holds it, and are the tools' otherwise): the page
/// of the shortcuts gives them one.
pub(crate) const TURN_LEFT: Action = Action::Camera(1.0, 0.0, 0.0);
/// Fixed (math): a step of the camera to the right.
pub(crate) const TURN_RIGHT: Action = Action::Camera(-1.0, 0.0, 0.0);
pub(crate) const TURN_UP: Action = Action::Camera(0.0, 1.0, 0.0);
/// Fixed (math): a step of the camera down.
pub(crate) const TURN_DOWN: Action = Action::Camera(0.0, -1.0, 0.0);
const CLOSER: Action = Action::Camera(0.0, 0.0, 1.0);
/// Fixed (math): a step of the camera farther.
const FARTHER: Action = Action::Camera(0.0, 0.0, -1.0);

/// Fixed (math): the shortcuts of the flight of the camera, each a way and its action: a flight
/// that way, of no length (the flight measures its steps at each image, `navigation.rs`). Their
/// keys fly while a button of the mouse holds the flight, and are no command's then
/// ([`KeyContext::Flight`]).
const FLY_WAYS: [(Way, Action); 6] = [
    (Way::Forward, Action::Fly(1.0, 0.0, 0.0, 0.0)),
    (Way::Back, Action::Fly(-1.0, 0.0, 0.0, 0.0)),
    (Way::Left, Action::Fly(0.0, -1.0, 0.0, 0.0)),
    (Way::Right, Action::Fly(0.0, 1.0, 0.0, 0.0)),
    (Way::Up, Action::Fly(0.0, 0.0, 1.0, 0.0)),
    (Way::Down, Action::Fly(0.0, 0.0, -1.0, 0.0)),
];

/// The keys of each action the session plays by default, and the place of its shortcut each
/// fills, read in this order: **the one place they are written**. The menus of the system, the
/// tooltips and the page of the shortcuts read them through the shortcuts of the session; a row of
/// a menu the engine cannot play yet writes its own key beside it in `shell::MENUS`, which no key
/// here ever takes (charte §5.4: Escape chooses nothing, Cmd+Q closes, Cmd+Z and Cmd+Shift+Z undo
/// and redo, Delete removes, the key every keyboard has first, ⌫, then ⌦, which a laptop types
/// with fn; §5.1-5.3, profile `studio`: F frames, H hides, V chooses, G moves; W or ↑, S or ↓, A
/// or ←, D or →, E and Q fly while a button holds the flight). A key and its other forms (the same
/// key named, or at its place, or on the keypad) fill one place: a place given another combination
/// drops them all.
const KEYS: &[ProfileKey] = &[
    (KeyMatch::CommandLetter(KeyPlace::KeyQ), Action::Quit, 0),
    (
        KeyMatch::CommandLetter(KeyPlace::Comma),
        Action::Settings(true),
        0,
    ),
    (
        KeyMatch::CommandShiftLetter(KeyPlace::KeyZ),
        Action::Redo,
        0,
    ),
    (KeyMatch::CommandLetter(KeyPlace::KeyZ), Action::Undo, 0),
    (
        KeyMatch::CommandOptionNamed(NamedKey::ArrowRight),
        Action::ProjectNext(false),
        0,
    ),
    (
        KeyMatch::CommandOptionNamed(NamedKey::ArrowLeft),
        Action::ProjectNext(true),
        0,
    ),
    (
        KeyMatch::CommandLetter(KeyPlace::KeyA),
        Action::ChooseAll,
        0,
    ),
    (KeyMatch::Named(NamedKey::Escape), Action::ChooseNone, 0),
    (KeyMatch::Named(NamedKey::Backspace), Action::Remove, 0),
    (KeyMatch::Named(NamedKey::Delete), Action::Remove, 1),
    (KeyMatch::Place(KeyPlace::Backspace), Action::Remove, 0),
    (KeyMatch::Place(KeyPlace::Delete), Action::Remove, 1),
    (KeyMatch::Letter(KeyPlace::KeyP), Action::TogglePause, 0),
    (KeyMatch::Sign("+"), Action::MoreBoxes, 0),
    (KeyMatch::Sign("="), Action::MoreBoxes, 1),
    (KeyMatch::Place(KeyPlace::NumpadAdd), Action::MoreBoxes, 0),
    (KeyMatch::Sign("-"), Action::FewerBoxes, 0),
    (
        KeyMatch::Place(KeyPlace::NumpadSubtract),
        Action::FewerBoxes,
        0,
    ),
    (KeyMatch::Letter(KeyPlace::KeyF), Action::FrameChosen, 0),
    (KeyMatch::Letter(KeyPlace::KeyC), Action::CameraBack, 0),
    (KeyMatch::Named(NamedKey::Home), Action::CameraBack, 1),
    (KeyMatch::Letter(KeyPlace::KeyN), Action::CreateBox, 0),
    (KeyMatch::Letter(KeyPlace::KeyV), Action::ToolSelect, 0),
    (KeyMatch::Letter(KeyPlace::KeyG), Action::ToolMove, 0),
    (KeyMatch::Letter(KeyPlace::KeyR), Action::ToolRotate, 0),
    (KeyMatch::Letter(KeyPlace::KeyS), Action::ToolScale, 0),
    (KeyMatch::Letter(KeyPlace::KeyM), Action::ToggleSnapping, 0),
    (
        KeyMatch::ShiftPlace(KeyPlace::Space),
        Action::ToggleMaximize,
        0,
    ),
    (KeyMatch::Letter(KeyPlace::KeyH), Action::HideChosen, 0),
    (KeyMatch::Place(KeyPlace::KeyW), FLY_WAYS[0].1, 0),
    (KeyMatch::Named(NamedKey::ArrowUp), FLY_WAYS[0].1, 1),
    (KeyMatch::Place(KeyPlace::KeyS), FLY_WAYS[1].1, 0),
    (KeyMatch::Named(NamedKey::ArrowDown), FLY_WAYS[1].1, 1),
    (KeyMatch::Place(KeyPlace::KeyA), FLY_WAYS[2].1, 0),
    (KeyMatch::Named(NamedKey::ArrowLeft), FLY_WAYS[2].1, 1),
    (KeyMatch::Place(KeyPlace::KeyD), FLY_WAYS[3].1, 0),
    (KeyMatch::Named(NamedKey::ArrowRight), FLY_WAYS[3].1, 1),
    (KeyMatch::Place(KeyPlace::KeyE), FLY_WAYS[4].1, 0),
    (KeyMatch::Place(KeyPlace::KeyQ), FLY_WAYS[5].1, 0),
];

/// How many actions a key plays: as many as [`BOUND_LIST`] writes.
const BOUND_COUNT: usize = BOUND_LIST.len();

/// The last place of a shortcut: the bound of the argument of `editor.shortcut.set`.
const LAST_SLOT: u64 = SLOTS as u64 - 1;

/// The name of the action of place `rank` among [`BOUND`], as `editor.shortcut.set` and the file
/// of the shortcuts name it (PIL-1): the name of its command, and `:` and its variant where two
/// actions play the same command (`editor.camera.step:forward`).
pub(crate) fn binding_name(rank: usize) -> Option<&'static str> {
    BOUND_NAMES.get(rank).map(String::as_str)
}

/// The name of `action` ([`binding_name`]), if a key plays it.
pub(crate) fn binding_of(action: Action) -> Option<&'static str> {
    binding_name(bound_rank(action)?)
}

/// The place among [`BOUND`] of the action named `name` ([`binding_name`]), if one has it.
pub(crate) fn binding_rank(name: &str) -> Option<usize> {
    BOUND_NAMES.iter().position(|known| known == name)
}

/// The names of the actions of [`BOUND`] ([`binding_name`]): made once, at the first that is
/// asked, so that no lookup builds the request of an action again.
static BOUND_NAMES: std::sync::LazyLock<[String; BOUND_COUNT]> = std::sync::LazyLock::new(|| {
    std::array::from_fn(|rank| {
        let (action, variant) = BOUND_LIST[rank];
        let command = action.with_args(false, |name, _| name);
        match variant {
            "" => command.to_owned(),
            variant => format!("{command}:{variant}"),
        }
    })
});

/// Every action a key plays, each once: the lines of the page of the shortcuts, and the numbers
/// `editor.shortcut.set` and the file of the shortcuts name them by, which never change (an action
/// added comes last; the steps of the camera keep their numbers, though no key plays them by
/// default any more).
pub(crate) const BOUND: [Action; BOUND_COUNT] = {
    let mut bound = [Action::Quit; BOUND_COUNT];
    let mut rank = 0;
    while rank < BOUND_COUNT {
        bound[rank] = BOUND_LIST[rank].0;
        rank += 1;
    }
    bound
};

/// The actions of [`BOUND`], written once (their count follows, [`BOUND_COUNT`]), each with what
/// follows the name of its command in its name where two actions play the same command (empty:
/// its command alone names it); the names never change ([`binding_name`]).
const BOUND_LIST: &[(Action, &str)] = &[
    (Action::Quit, ""),
    (Action::Settings(true), ""),
    (Action::Redo, ""),
    (Action::Undo, ""),
    (Action::ChooseNone, ""),
    (Action::Remove, ""),
    (Action::TogglePause, "toggle"),
    (Action::MoreBoxes, ""),
    (Action::FewerBoxes, ""),
    (Action::FrameChosen, ""),
    (Action::CameraBack, ""),
    (TURN_LEFT, "turn_left"),
    (TURN_RIGHT, "turn_right"),
    (TURN_UP, "turn_up"),
    (TURN_DOWN, "turn_down"),
    (CLOSER, "closer"),
    (FARTHER, "farther"),
    (Action::CreateBox, ""),
    (Action::ToolSelect, "select"),
    (Action::ToolMove, "move"),
    (Action::ToggleMaximize, "toggle"),
    (Action::HideChosen, ""),
    (FLY_WAYS[0].1, "forward"),
    (FLY_WAYS[1].1, "back"),
    (FLY_WAYS[2].1, "left"),
    (FLY_WAYS[3].1, "right"),
    (FLY_WAYS[4].1, "up"),
    (FLY_WAYS[5].1, "down"),
    (Action::View(ViewSide::Front), "front"),
    (Action::View(ViewSide::Back), "back"),
    (Action::View(ViewSide::Right), "right"),
    (Action::View(ViewSide::Left), "left"),
    (Action::View(ViewSide::Top), "top"),
    (Action::View(ViewSide::Bottom), "bottom"),
    (Action::ToggleWalk, "toggle"),
    (Action::ChooseAll, ""),
    (Action::ToolRotate, "rotate"),
    (Action::ToolScale, "scale"),
    (Action::ToggleSnapping, "toggle"),
    (Action::ProjectNext(false), "next"),
    (Action::ProjectNext(true), "back"),
];

/// The place of `action` among [`BOUND`], if a key plays it.
fn bound_rank(action: Action) -> Option<usize> {
    BOUND.iter().position(|known| *known == action)
}

/// The combinations by default of the places of the shortcut of `action`: for each place, the
/// first of its keys a capture reads.
pub(crate) fn defaults(action: Action) -> [Option<Combination>; SLOTS] {
    first_combinations(action, || KEYS.iter())
}

/// [`defaults`], the keys by default those `keys` reads.
fn first_combinations<Keys: Iterator<Item = &'static ProfileKey>>(
    action: Action,
    keys: impl Fn() -> Keys,
) -> [Option<Combination>; SLOTS] {
    std::array::from_fn(|slot| {
        keys()
            .filter(|(_, known, place)| *known == action && *place == slot)
            .find_map(|(key, ..)| key.combination())
    })
}

/// Whether `keys` are those the place `slot` of the shortcut of `action` holds by default, in the
/// editor's own keys or in a profile of the navigation.
fn by_default(action: Action, slot: u32, keys: Combination) -> bool {
    crate::navigation_profile::keys_of_every_profile()
        .chain(KEYS)
        .any(|(key, known, place)| {
            *known == action
                && t3dd_base::saturated_u32(*place) == slot
                && key.combination() == Some(keys)
        })
}

/// The combination of each place of `places`, those at their default reading `defaults`.
pub(crate) fn held_combinations(
    places: [Held; SLOTS],
    defaults: [Option<Combination>; SLOTS],
) -> [Option<Combination>; SLOTS] {
    std::array::from_fn(|slot| match places[slot] {
        Held::Given(combination) => combination,
        place => defaults[slot].filter(|_| place.follows(defaults[slot])),
    })
}

/// Empties each place of `places`, those at their default reading `defaults`, that holds
/// `combination`, but the place `keep`: the combination taken from the places that held it, as
/// the page replaces it (one that held it by default loses those keys alone, [`Held::Taken`]).
/// Whether a place was emptied.
pub(crate) fn drop_combination(
    places: &mut [Held; SLOTS],
    defaults: [Option<Combination>; SLOTS],
    combination: Combination,
    keep: Option<usize>,
) -> bool {
    let shown = held_combinations(*places, defaults);
    let mut dropped = false;
    for (slot, (place, now)) in places.iter_mut().zip(shown).enumerate() {
        if Some(slot) != keep && now == Some(combination) {
            *place = match place {
                Held::Given(_) => Held::Given(None),
                Held::Default | Held::Taken(_) => Held::Taken(combination),
            };
            dropped = true;
        }
    }
    dropped
}

/// What a place of the shortcut of an action holds: its keys by default, or a combination given
/// (none: the place is empty). A combination given is never taken for the default, even when it
/// writes the same: the keys by default are read at their places on the keyboard, a combination
/// captured by the sign its key types, and on another layout the two are different keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Held {
    Default,
    Given(Option<Combination>),
    /// Its keys by default, but these, given to another action: empty where they are its keys by
    /// default, and never so under a profile of the navigation that gives it others.
    Taken(Combination),
}

impl Held {
    /// Whether the place plays its keys by default, `default` the first of them.
    fn follows(self, default: Option<Combination>) -> bool {
        match self {
            Self::Default => true,
            Self::Given(_) => false,
            Self::Taken(lost) => default != Some(lost),
        }
    }
}

/// The first line of the file of the shortcuts: what it is and the version of its writing. A file
/// of another version is not read.
const SHORTCUTS_HEAD: &str = "trillion3d-editor-shortcuts 3";

/// The first line of the file of the shortcuts of the version that wrote a place whose keys another
/// action took as one a person emptied ([`Held::Taken`]): still read.
const SHORTCUTS_HEAD_EMPTIED: &str = "trillion3d-editor-shortcuts 2";

/// Fixed (format): what the file of the shortcuts writes before the keys a place lost
/// ([`Held::Taken`]).
const TAKEN_MARK: &str = "taken ";

/// The first line of the file of the shortcuts of the version before, which named an action by its
/// number on the page of the shortcuts: still read, so that no shortcut a person gave is lost.
const SHORTCUTS_HEAD_NUMBERED: &str = "trillion3d-editor-shortcuts 1";

/// The name of the file of the shortcuts, beside that of the layout, in the folder of the
/// person's preferences of the program: they follow the person in every project.
pub(crate) const SHORTCUTS_FILE: &str = "shortcuts.txt";

/// The shortcuts of the session: what each place of each action a key plays holds, the keys
/// read in that order, and the words a menu writes for each, written again only when a place
/// changes (`editor.shortcut.set`).
#[derive(Clone)]
pub(crate) struct Shortcuts {
    held: [[Held; SLOTS]; BOUND_COUNT],
    words: [t3dd_controls::widgets::Small; BOUND_COUNT],
    /// The keys the profile of the navigation gives in the place of the editor's
    /// (`navigation_profile.rs`): the keys by default are read with them.
    profile: &'static [ProfileKey],
    /// What the keys type under the layout of the keyboard ([`as_typed`]).
    signs: t3dd_platform::KeySigns,
    /// How many times a place changed: what shows them reads them again only when it moved.
    version: u64,
}

impl Shortcuts {
    /// Every action with its keys by default.
    pub(crate) fn new() -> Self {
        let mut shortcuts = Self {
            held: [[Held::Default; SLOTS]; BOUND_COUNT],
            words: [t3dd_controls::widgets::Small::new(); BOUND_COUNT],
            profile: &[],
            signs: t3dd_platform::KeySigns::UNKNOWN,
            version: 0,
        };
        shortcuts.write_words();
        shortcuts
    }

    /// The keys by default become the editor's with those of the profile `keys` over them; what a
    /// person gave stays, and plays first.
    pub(crate) fn follow_profile(&mut self, keys: &'static [ProfileKey]) {
        if std::ptr::eq(self.profile, keys) {
            return;
        }
        self.profile = keys;
        self.write_words();
        self.version += 1;
    }

    /// The keys type `signs` now: what shows the shortcuts writes the keys of the flight by them.
    pub(crate) fn follow_signs(&mut self, signs: &t3dd_platform::KeySigns) {
        if self.signs == *signs {
            return;
        }
        self.signs = *signs;
        self.write_words();
        self.version += 1;
    }

    /// What the keys type.
    pub(crate) fn signs(&self) -> &t3dd_platform::KeySigns {
        &self.signs
    }

    /// Every place back to its keys by default, those of the profile: whether one changed.
    pub(crate) fn restore(&mut self) -> bool {
        let changed = self.held != [[Held::Default; SLOTS]; BOUND_COUNT];
        if changed {
            self.held = [[Held::Default; SLOTS]; BOUND_COUNT];
            self.write_words();
            self.version += 1;
        }
        changed
    }

    /// The keys by default, in the order they are read: those of the profile, then the editor's in
    /// the places the profile leaves alone.
    fn default_keys(&self) -> impl Iterator<Item = &'static ProfileKey> {
        let profile = self.profile;
        let left_alone = move |(_, action, slot): &&ProfileKey| {
            !profile
                .iter()
                .any(|(_, other, place)| other == action && place == slot)
        };
        profile.iter().chain(KEYS.iter().filter(left_alone))
    }

    /// The combinations by default of the places of the shortcut of `action` ([`defaults`]), the
    /// profile's over the editor's.
    pub(crate) fn defaults(&self, action: Action) -> [Option<Combination>; SLOTS] {
        first_combinations(action, || self.default_keys())
    }

    /// How many times a place changed.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// What each place of the shortcut of `action` holds.
    pub(crate) fn places(&self, action: Action) -> [Held; SLOTS] {
        bound_rank(action).map_or([Held::Default; SLOTS], |rank| self.held[rank])
    }

    /// The combination each place of the shortcut of `action` holds: none for keys by default a
    /// person gave another action heard with it, which plays them first.
    pub(crate) fn combinations(&self, action: Action) -> [Option<Combination>; SLOTS] {
        let left =
            |keys: Option<Combination>| keys.filter(|keys| !self.given_elsewhere(action, *keys));
        held_combinations(self.places(action), self.defaults(action).map(left))
    }

    /// Whether a person gave `keys` to another action heard with `action`.
    fn given_elsewhere(&self, action: Action, keys: Combination) -> bool {
        BOUND.iter().zip(&self.held).any(|(other, places)| {
            *other != action
                && other.context().meets(action.context())
                && places.contains(&Held::Given(Some(keys)))
        })
    }

    /// Gives the place `slot` of the shortcut of `action` what `held` says: its keys by default,
    /// or a combination (none: empty). A combination given is taken from every other place that
    /// holds it, in a context that may be active with this one, as the page replaces it: that
    /// place is left empty, its other place stays. Its keys by default given back take nothing.
    /// Whether a place changed.
    pub(crate) fn set(&mut self, action: Action, slot: usize, held: Held) -> bool {
        self.give((action, slot), held, true, |_| {})
    }

    /// The call that gives the place `slot` of `action` back what it held in these shortcuts, those
    /// before the call, once it gave `now`; none when another place changed too.
    fn giving_back(&self, now: &Self, action: Action, slot: usize) -> Option<ShortcutArgs> {
        let rank = bound_rank(action)?;
        let before = self.held.iter().flatten().zip(now.held.iter().flatten());
        if before.filter(|(before, now)| before != now).count() != 1 {
            return None;
        }
        let held = *self.held.get(rank)?.get(slot)?;
        let (default, taken, combination) = match held {
            Held::Default => (true, false, None),
            Held::Given(combination) => (false, false, combination),
            Held::Taken(lost) => (false, true, Some(lost)),
        };
        let mut words = t3dd_controls::widgets::Small::new();
        if let Some(combination) = combination {
            t3dd_controls::widgets::shortcut_words(&mut words, combination, &KEY_WORDS);
        }
        Some(ShortcutArgs {
            action: binding_name(rank)?.to_owned(),
            slot: t3dd_base::saturated_u32(slot),
            keys: words.as_str().to_owned(),
            default,
            taken,
        })
    }

    /// [`Self::set`], each other action the combination given is taken from told to `lost`; the
    /// places at their keys by default emptied too only when `from_defaults`.
    fn give(
        &mut self,
        (action, slot): (Action, usize),
        held: Held,
        from_defaults: bool,
        mut lost: impl FnMut(Action),
    ) -> bool {
        let Some(rank) = bound_rank(action) else {
            return false;
        };
        let Some(place) = self.held[rank].get_mut(slot) else {
            return false;
        };
        let mut changed = *place != held;
        *place = held;
        if let Held::Given(Some(combination)) = held {
            let context = action.context();
            for (other, holder) in BOUND.into_iter().enumerate() {
                if !holder.context().meets(context) {
                    continue;
                }
                let keep = (other == rank).then_some(slot);
                let defaults = if from_defaults {
                    self.defaults(holder)
                } else {
                    [None; SLOTS]
                };
                if drop_combination(&mut self.held[other], defaults, combination, keep) {
                    changed = true;
                    if other != rank {
                        lost(holder);
                    }
                }
            }
        }
        if changed {
            self.write_words();
            self.version += 1;
        }
        changed
    }

    /// The words of the file of the shortcuts: its head, then a line a place not at its keys by
    /// default: the number of its action ([`BOUND`]), the place, and its keys as the page writes
    /// them (none: emptied; after [`TAKEN_MARK`]: lost to another action). Its keys by default write nothing: they follow the defaults of a later
    /// version.
    pub(crate) fn written(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(out, "{SHORTCUTS_HEAD}");
        for (rank, places) in self.held.iter().enumerate() {
            for (slot, held) in places.iter().enumerate() {
                let (mark, combination) = match *held {
                    Held::Default => continue,
                    Held::Given(combination) => ("", combination),
                    Held::Taken(lost) => (TAKEN_MARK, Some(lost)),
                };
                let Some(name) = binding_name(rank) else {
                    continue;
                };
                let mut words = t3dd_controls::widgets::Small::new();
                if let Some(combination) = combination {
                    t3dd_controls::widgets::shortcut_words(&mut words, combination, &KEY_WORDS);
                }
                let _ = writeln!(out, "place {name} {slot} {mark}{}", words.as_str());
            }
        }
        out
    }

    /// The shortcuts the file of the shortcuts `text` says ([`Self::written`]): every place it
    /// writes is put first, then each combination given is taken from another place that still
    /// holds it, as a capture takes it ([`Self::set`]), so that the order of the lines tells
    /// nothing. A file of this version writes every place a capture emptied: keys by default that
    /// a combination given holds too come from another profile of the navigation, and stay for
    /// the return to the first (the combination given plays before them). A combination a row of the menus keeps ([`crate::sysmenu::kept_by_bar`]: its own
    /// keys, those a row the engine cannot play yet keeps), or one its action may not hold
    /// ([`may_hold`]: the flight holds a key alone), is left out, the place keeping its keys by
    /// default. With what was left out, each combination, the action that loses it and why
    /// ([`Label::ShortcutLeftOut`], or [`Label::ShortcutKeyAlone`] for the flight), for the log to
    /// say; and whether a way of the flight was read from a file of the version before, which named
    /// an action by its number and gave a way the sign its key typed (a letter, read now by its
    /// place: another key on another layout). Or what is wrong with the file: a head of another
    /// version, an action or a place unknown, keys no press makes. Nothing is half read.
    pub(crate) fn read(
        text: &str,
        boost: crate::settings::BoostKey,
    ) -> Result<(Self, Vec<LeftOut>, bool), String> {
        let mut lines = text.lines();
        // The version before named an action by its number, which never changed.
        let numbered = match lines.next() {
            Some(SHORTCUTS_HEAD | SHORTCUTS_HEAD_EMPTIED) => false,
            Some(SHORTCUTS_HEAD_NUMBERED) => true,
            _ => return Err(format!("its first line is not « {SHORTCUTS_HEAD} »")),
        };
        let mut shortcuts = Self::new();
        let mut left_out = Vec::new();
        let mut signs_read = false;
        for line in lines {
            let mut words = line.split_whitespace();
            if words.next() != Some("place") {
                return Err(format!("« {line} » is no place"));
            }
            let no_place = || format!("« {line} » names no place");
            let rank = words
                .next()
                .and_then(|word| {
                    if numbered {
                        word.parse::<usize>()
                            .ok()
                            .filter(|rank| *rank < BOUND_COUNT)
                    } else {
                        binding_rank(word)
                    }
                })
                .ok_or_else(no_place)?;
            let slot = words
                .next()
                .and_then(|word| word.parse::<usize>().ok())
                .filter(|slot| *slot < SLOTS)
                .ok_or_else(no_place)?;
            let mut keys = words.next();
            let taken = keys == Some(TAKEN_MARK.trim_end());
            if taken {
                keys = words.next();
                keys.ok_or_else(|| format!("« {line} » says no keys"))?;
            }
            let combination = match keys {
                None => None,
                Some(keys) => Some(
                    read_combination(keys)
                        .ok_or_else(|| format!("« {keys} » are no keys a press makes"))?,
                ),
            };
            if let (true, Some(lost)) = (taken, combination) {
                shortcuts.held[rank][slot] = Held::Taken(lost);
                continue;
            }
            // Put as it is read: a file wrong further down is dropped whole all the same.
            if let Some(combination) = combination {
                let why = if crate::sysmenu::kept_by_bar(combination).is_some() {
                    Some(Label::ShortcutLeftOut)
                } else {
                    (!may_hold(BOUND[rank], combination, boost)).then_some(Label::ShortcutKeyAlone)
                };
                if let Some(why) = why {
                    left_out.push((combination, BOUND[rank], why));
                    continue;
                }
                signs_read |= numbered
                    && BOUND[rank].context() == KeyContext::Flight
                    && matches!(combination.0, t3dd_controls::widgets::Key::Letter(_));
            }
            shortcuts.held[rank][slot] = Held::Given(combination);
        }
        // A place emptied in a file of a version before, its keys by default given to another
        // action, lost those alone.
        if !text.starts_with(SHORTCUTS_HEAD) {
            for (rank, action) in BOUND.into_iter().enumerate() {
                for (slot, default) in shortcuts.defaults(action).into_iter().enumerate() {
                    if shortcuts.held[rank][slot] == Held::Given(None)
                        && let Some(keys) = default
                        && shortcuts.given_elsewhere(action, keys)
                    {
                        shortcuts.held[rank][slot] = Held::Taken(keys);
                    }
                }
            }
        }
        // Every place put: a combination still held twice is taken from the other place.
        for rank in 0..BOUND_COUNT {
            for slot in 0..SLOTS {
                if let given @ Held::Given(Some(combination)) = shortcuts.held[rank][slot] {
                    shortcuts.give((BOUND[rank], slot), given, numbered, |holder| {
                        left_out.push((combination, holder, Label::ShortcutLeftOut));
                    });
                }
            }
        }
        shortcuts.write_words();
        Ok((shortcuts, left_out, signs_read))
    }

    /// The shortcut of every action as it stands: what `editor.shortcut.list` answers.
    fn listed(&self) -> ShortcutList {
        let words = |keys: Option<Combination>| keys.map_or_else(String::new, combination_words);
        let row = |action: Action| ShortcutRow {
            action: binding_of(action).unwrap_or_default().to_owned(),
            keys: self.combinations(action).map(words).into(),
            shown: self
                .combinations(action)
                .map(|keys| words(keys.map(|keys| as_typed(action, keys, &self.signs))))
                .into(),
            given: self.places(action) != [Held::Default; SLOTS],
        };
        ShortcutList {
            shortcuts: BOUND.into_iter().map(row).collect(),
        }
    }

    /// The words a menu or a tooltip writes beside `action`: its first combination, if a key
    /// plays it.
    pub(crate) fn words(&self, action: Action) -> Option<&str> {
        let words = self.words.get(bound_rank(action)?)?.as_str();
        (!words.is_empty()).then_some(words)
    }

    /// Writes again the words of every action: a combination given to one hides the same keys by
    /// default of another.
    fn write_words(&mut self) {
        self.words = BOUND.map(|action| {
            let mut words = t3dd_controls::widgets::Small::new();
            if let Some(combination) = self.combinations(action).into_iter().flatten().next() {
                let combination = as_typed(action, combination, &self.signs);
                t3dd_controls::widgets::shortcut_words(&mut words, combination, &KEY_WORDS);
            }
            words
        });
    }

    /// The action of the key `logical` (its meaning under the layout of the keyboard),
    /// `physical` (its place on the keyboard), pressed with `modifiers`, if one has that key: a
    /// combination given first, then the keys by default of the places that keep them, in their
    /// order. A step of the camera is one step each way ([`Action::stepped`]).
    pub(crate) fn action_of(
        &self,
        logical: &LogicalKey<'_>,
        physical: Option<KeyPlace>,
        modifiers: KeyModifiers,
    ) -> Option<Action> {
        let pressed = pressed(logical, physical, modifiers);
        let played = |action: Action| action.context() != KeyContext::Flight;
        self.action_where(
            (logical, physical, modifiers),
            pressed,
            (played, |_, _| false),
        )
    }

    /// Whether the command the key plays ([`Self::action_of`]) has it by default for the letter it
    /// types: where the keys always fly, a way of the flight at the place of that key has it first
    /// (S scales, and flies back; F at the place of E on a Colemak keyboard). A key a person gave
    /// stays with its command.
    pub(crate) fn yields_to_flight(
        &self,
        logical: &LogicalKey<'_>,
        physical: Option<KeyPlace>,
        modifiers: KeyModifiers,
    ) -> bool {
        let given = pressed(logical, physical, modifiers).map(|keys| Held::Given(Some(keys)));
        if given.is_some_and(|given| self.held.iter().flatten().any(|held| *held == given)) {
            return false;
        }
        let played = self.action_of(logical, physical, modifiers);
        self.default_keys().any(|(key, action, _)| {
            Some(*action) == played
                && matches!(key, KeyMatch::Letter(_))
                && key.matches((logical, physical), modifiers, &self.signs)
        })
    }

    /// The way the key at `physical` (`logical` as it types), pressed with `modifiers`, flies the
    /// camera, if a shortcut of the flight has it: read by the place of the key on the keyboard
    /// ([`placed_key`]), whatever the layout, and by the keys held but the key of the boost
    /// `boost` (the speed); never with Command or Control, which make another shortcut. A
    /// combination given first, held as pressed; then the keys by default, the boost and Option
    /// held or not.
    pub(crate) fn way_of(
        &self,
        (physical, logical): (Option<KeyPlace>, &LogicalKey<'_>),
        modifiers: KeyModifiers,
        boost: crate::settings::BoostKey,
    ) -> Option<Way> {
        if crate::input::makes_shortcut(modifiers) {
            return None;
        }
        let held = match boost {
            crate::settings::BoostKey::Shift => modifiers.without(KeyModifiers::SHIFT),
            crate::settings::BoostKey::Alt => modifiers.without(KeyModifiers::ALT),
        };
        let pressed = placed_key(physical, logical).map(|key| (key, mods_of(held)));
        let flies = |action: Action| action.context() == KeyContext::Flight;
        let plain = held.without(KeyModifiers::SHIFT).without(KeyModifiers::ALT);
        // Given under another key of the boost, a combination the rule refuses now holds nothing.
        let void = |action: Action, combination| !may_hold(action, combination, boost);
        let action = self.action_where((logical, physical, plain), pressed, (flies, void))?;
        FLY_WAYS
            .iter()
            .find(|(_, known)| *known == action)
            .map(|(way, _)| *way)
    }

    /// The action among those `wanted` keeps whose shortcut the key `logical` at `physical`,
    /// pressed with `modifiers`, plays: a combination given (`pressed`, as the key makes it) first,
    /// then the keys by default of the places that keep them, in their order.
    fn action_where(
        &self,
        (logical, physical, modifiers): (&LogicalKey<'_>, Option<KeyPlace>, KeyModifiers),
        pressed: Option<Combination>,
        (wanted, void): (
            impl Fn(Action) -> bool,
            impl Fn(Action, Combination) -> bool,
        ),
    ) -> Option<Action> {
        // A combination given that the rule of its action refuses now (a way of the flight
        // given the key that became the key of the boost) holds nothing: its keys by default
        // play in its place.
        let held = |rank: usize, slot: usize| match self.held[rank][slot] {
            Held::Given(Some(combination)) if void(BOUND[rank], combination) => Held::Default,
            held => held,
        };
        if let Some(pressed) = pressed {
            for (rank, action) in BOUND.into_iter().enumerate() {
                if wanted(action)
                    && (0..SLOTS).any(|slot| held(rank, slot) == Held::Given(Some(pressed)))
                {
                    return Some(action);
                }
            }
        }
        // Every form of keys given to another action is lost, whatever the layout, as a menu says.
        let kept = |action: Action, slot: usize| {
            let default = self.defaults(action)[slot];
            bound_rank(action).is_some_and(|rank| held(rank, slot).follows(default))
                && !default.is_some_and(|keys| self.given_elsewhere(action, keys))
        };
        self.default_keys()
            .find(|(key, action, slot)| {
                wanted(*action)
                    && key.matches((logical, physical), modifiers, &self.signs)
                    && kept(*action, *slot)
            })
            .map(|(_, action, _)| *action)
    }
}

/// A combination of the file of the shortcuts left out at its reading, the action that loses it,
/// and why ([`Shortcuts::read`]).
pub(crate) type LeftOut = (Combination, Action, Label);

/// The combination a key pressed makes, as a capture reads it: a digit of the keypad
/// (`physical`), a key a control reads, or the space bar, with the keys held; else the sign it
/// types, alone or with Shift. None with Control held, which no combination holds.
fn pressed(
    logical: &LogicalKey<'_>,
    physical: Option<KeyPlace>,
    modifiers: KeyModifiers,
) -> Option<Combination> {
    if modifiers.holds(KeyModifiers::CONTROL) {
        return None;
    }
    let mods = mods_of(modifiers);
    if let Some(key) = keypad_typed(logical, physical).or_else(|| control_key(logical, mods)) {
        return Some((key, mods));
    }
    match logical {
        LogicalKey::Named(NamedKey::Space) => Some((t3dd_controls::widgets::Key::Space, mods)),
        LogicalKey::Sign(text) if !mods.command => t3dd_controls::widgets::single_key(text),
        _ => None,
    }
}

/// Whether a shortcut of `action` may hold `combination`: any, but a shortcut of the flight none
/// held with Command or Control (the flight is never taken with them: a shortcut of a menu) nor
/// with the key of the boost `boost` (`editor.navigation.boost_key`: it is the speed, not a way).
/// A way of the flight is read by the place of its key on the keyboard,
/// so that Shift or Option held, which change the sign a key types, never change the way: any
/// other combination is one. What the page and the log say of a key refused
/// ([`Label::ShortcutKeyAlone`]) names that rule.
pub(crate) fn may_hold(
    action: Action,
    (key, mods): Combination,
    boost: crate::settings::BoostKey,
) -> bool {
    use crate::settings::BoostKey;
    let boosted = match boost {
        BoostKey::Shift => mods.shift,
        BoostKey::Alt => mods.alt,
    };
    // A sign at no place of the table is never read by its place: it would never fly.
    let placed = match key {
        t3dd_controls::widgets::Key::Letter(sign) => {
            PLACE_SIGNS.iter().any(|(.., known)| *known == sign)
        }
        _ => true,
    };
    action.context() != KeyContext::Flight || (placed && !(mods.command || mods.control || boosted))
}

/// Fixed (structure): each key at a place of the keyboard a way of the flight is read by, its name
/// on the keyboard (`KeyQ`, as the tables of the menus write it) and its sign, as the reference
/// layout writes it: the letters, the digits, the comma. **The one table** of the places.
const PLACE_SIGNS: [(KeyPlace, &str, char); 37] = [
    (KeyPlace::KeyA, "KeyA", 'a'),
    (KeyPlace::KeyB, "KeyB", 'b'),
    (KeyPlace::KeyC, "KeyC", 'c'),
    (KeyPlace::KeyD, "KeyD", 'd'),
    (KeyPlace::KeyE, "KeyE", 'e'),
    (KeyPlace::KeyF, "KeyF", 'f'),
    (KeyPlace::KeyG, "KeyG", 'g'),
    (KeyPlace::KeyH, "KeyH", 'h'),
    (KeyPlace::KeyI, "KeyI", 'i'),
    (KeyPlace::KeyJ, "KeyJ", 'j'),
    (KeyPlace::KeyK, "KeyK", 'k'),
    (KeyPlace::KeyL, "KeyL", 'l'),
    (KeyPlace::KeyM, "KeyM", 'm'),
    (KeyPlace::KeyN, "KeyN", 'n'),
    (KeyPlace::KeyO, "KeyO", 'o'),
    (KeyPlace::KeyP, "KeyP", 'p'),
    (KeyPlace::KeyQ, "KeyQ", 'q'),
    (KeyPlace::KeyR, "KeyR", 'r'),
    (KeyPlace::KeyS, "KeyS", 's'),
    (KeyPlace::KeyT, "KeyT", 't'),
    (KeyPlace::KeyU, "KeyU", 'u'),
    (KeyPlace::KeyV, "KeyV", 'v'),
    (KeyPlace::KeyW, "KeyW", 'w'),
    (KeyPlace::KeyX, "KeyX", 'x'),
    (KeyPlace::KeyY, "KeyY", 'y'),
    (KeyPlace::KeyZ, "KeyZ", 'z'),
    (KeyPlace::Digit0, "Digit0", '0'),
    (KeyPlace::Digit1, "Digit1", '1'),
    (KeyPlace::Digit2, "Digit2", '2'),
    (KeyPlace::Digit3, "Digit3", '3'),
    (KeyPlace::Digit4, "Digit4", '4'),
    (KeyPlace::Digit5, "Digit5", '5'),
    (KeyPlace::Digit6, "Digit6", '6'),
    (KeyPlace::Digit7, "Digit7", '7'),
    (KeyPlace::Digit8, "Digit8", '8'),
    (KeyPlace::Digit9, "Digit9", '9'),
    (KeyPlace::Comma, "Comma", ','),
];

/// Fixed (format): the digits of the keypad, by their place: the combination a menu writes for
/// them, and a capture reads.
const KEYPAD_DIGITS: [(KeyPlace, char); 10] = [
    (KeyPlace::Numpad0, '0'),
    (KeyPlace::Numpad1, '1'),
    (KeyPlace::Numpad2, '2'),
    (KeyPlace::Numpad3, '3'),
    (KeyPlace::Numpad4, '4'),
    (KeyPlace::Numpad5, '5'),
    (KeyPlace::Numpad6, '6'),
    (KeyPlace::Numpad7, '7'),
    (KeyPlace::Numpad8, '8'),
    (KeyPlace::Numpad9, '9'),
];

/// The digit of the keypad at the place `physical`, if it is one: another key than the same digit
/// of the row of the letters, whatever plays it. Nothing allocated.
fn keypad_digit(physical: Option<KeyPlace>) -> Option<t3dd_controls::widgets::Key> {
    KEYPAD_DIGITS
        .iter()
        .find(|(known, _)| Some(*known) == physical)
        .map(|(_, digit)| t3dd_controls::widgets::Key::Keypad(*digit))
}

/// The digit of the keypad at the place `physical`, pressed as `logical`: none where the keypad
/// moves the cursor in place of writing digits (its lock off), which makes it that other key.
pub(crate) fn keypad_typed(
    logical: &LogicalKey<'_>,
    physical: Option<KeyPlace>,
) -> Option<t3dd_controls::widgets::Key> {
    matches!(logical, LogicalKey::Sign(_))
        .then(|| keypad_digit(physical))
        .flatten()
}

/// The sign of the key at the place `code` ([`PLACE_SIGNS`]), if it is a letter, a digit or the
/// comma. Nothing allocated.
fn sign_at(code: KeyPlace) -> Option<char> {
    PLACE_SIGNS
        .iter()
        .find(|(known, ..)| *known == code)
        .map(|(.., sign)| *sign)
}

/// The key at the place `physical` of the keyboard, as a way of the flight holds it: the sign of
/// its place ([`PLACE_SIGNS`]) or its digit of the keypad, whatever the layout and the keys held
/// type; else a key of a name
/// (`logical`: an arrow, Space). Nothing allocated.
pub(crate) fn placed_key(
    physical: Option<KeyPlace>,
    logical: &LogicalKey<'_>,
) -> Option<t3dd_controls::widgets::Key> {
    let placed = physical
        .and_then(sign_at)
        .map(t3dd_controls::widgets::Key::Letter);
    placed
        .or_else(|| keypad_digit(physical))
        .or_else(|| match logical {
            LogicalKey::Named(NamedKey::Space) => Some(t3dd_controls::widgets::Key::Space),
            _ => control_key(logical, t3dd_controls::widgets::Mods::NONE),
        })
}

/// Whether a key pressed makes `combination` ([`pressed`]): a shortcut given it can play. Not a
/// letter with Option and without Command (the key types another sign), nor a sign with Shift
/// that types another (Shift and 1 type `!`).
fn pressable((key, mods): Combination) -> bool {
    use t3dd_controls::widgets::Key as Read;
    let modifiers = KeyModifiers::NONE
        .with(KeyModifiers::SHIFT, mods.shift)
        .with(KeyModifiers::SUPER, mods.command)
        .with(KeyModifiers::ALT, mods.alt);
    let mut sign = [0; UTF8_MOST];
    let mut physical = None;
    let logical = match key {
        Read::Letter(letter) => {
            let typed = if mods.shift {
                t3dd_controls::widgets::capital_letter(letter)
            } else {
                letter
            };
            LogicalKey::Sign(typed.encode_utf8(&mut sign))
        }
        Read::Keypad(digit) => {
            let place = KEYPAD_DIGITS.iter().find(|(_, known)| *known == digit);
            physical = place.map(|(code, _)| *code);
            LogicalKey::Sign(digit.encode_utf8(&mut sign))
        }
        Read::Space => LogicalKey::Named(NamedKey::Space),
        named => match named_key(named) {
            Some(name) => LogicalKey::Named(name),
            None => return false,
        },
    };
    pressed(&logical, physical, modifiers) == Some((key, mods))
}

/// The name on the keyboard of `key`, a key of a name a control reads ([`NAMED_KEYS`]).
pub(crate) fn named_key(key: t3dd_controls::widgets::Key) -> Option<NamedKey> {
    NAMED_KEYS
        .iter()
        .find(|(_, read)| *read == key)
        .map(|(name, _)| *name)
}

/// Whether the shortcuts of the session play `action`: then its keys are theirs, never those a
/// table writes beside it.
pub(crate) fn plays(action: Action) -> bool {
    bound_rank(action).is_some()
}

/// Fixed (structure): the keys of a name a control reads, by their names on the keyboard.
const NAMED_KEYS: [(NamedKey, t3dd_controls::widgets::Key); 14] = [
    (NamedKey::Enter, t3dd_controls::widgets::Key::Enter),
    (NamedKey::Escape, t3dd_controls::widgets::Key::Escape),
    (NamedKey::Tab, t3dd_controls::widgets::Key::Tab),
    (NamedKey::Backspace, t3dd_controls::widgets::Key::Backspace),
    (NamedKey::Delete, t3dd_controls::widgets::Key::Delete),
    (NamedKey::ArrowLeft, t3dd_controls::widgets::Key::Left),
    (NamedKey::ArrowRight, t3dd_controls::widgets::Key::Right),
    (NamedKey::ArrowUp, t3dd_controls::widgets::Key::Up),
    (NamedKey::ArrowDown, t3dd_controls::widgets::Key::Down),
    (NamedKey::Home, t3dd_controls::widgets::Key::Home),
    (NamedKey::End, t3dd_controls::widgets::Key::End),
    (NamedKey::PageUp, t3dd_controls::widgets::Key::PageUp),
    (NamedKey::PageDown, t3dd_controls::widgets::Key::PageDown),
    (NamedKey::F2, t3dd_controls::widgets::Key::Rename),
];

/// The key of a name a control reads whose name on the keyboard is `name` (`Enter`, `Home`), if
/// one is ([`NAMED_KEYS`]).
pub(crate) fn key_named(name: &str) -> Option<t3dd_controls::widgets::Key> {
    NAMED_KEYS
        .iter()
        .find(|(named, _)| format!("{named:?}") == name)
        .map(|(_, key)| *key)
}

/// The modifiers as the controls read them.
pub(crate) fn mods_of(modifiers: KeyModifiers) -> t3dd_controls::widgets::Mods {
    t3dd_controls::widgets::Mods::NONE
        .with_shift(modifiers.holds(KeyModifiers::SHIFT))
        .with_command(modifiers.holds(KeyModifiers::SUPER))
        .with_alt(modifiers.holds(KeyModifiers::ALT))
        .with_control(modifiers.holds(KeyModifiers::CONTROL))
}

/// The key `logical` as a control reads it, if it is one it reads.
pub(crate) fn control_key(
    logical: &LogicalKey<'_>,
    mods: t3dd_controls::widgets::Mods,
) -> Option<t3dd_controls::widgets::Key> {
    match logical {
        LogicalKey::Named(name) => NAMED_KEYS
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, read)| *read),
        // Shift held writes the letter in capitals: its small case, as a capture keeps it.
        LogicalKey::Sign(text) if mods.command => Some(t3dd_controls::widgets::Key::Letter(
            t3dd_controls::widgets::small_letter(text.chars().next()?),
        )),
        _ => None,
    }
}

/// The combination the words `words` write, as the page of the shortcuts writes one: the signs
/// of the keys held, then the key, its name or its letter ([`KEY_WORDS`]); none for words that
/// write none, or keys no press makes ([`pressable`]), which a shortcut given them never plays.
fn read_combination(words: &str) -> Option<Combination> {
    let [shift, command, option] = KEY_WORDS.mods;
    let mut mods = t3dd_controls::widgets::Mods::NONE;
    let mut rest = words;
    loop {
        if let Some(after) = rest.strip_prefix(option) {
            mods = mods.with_alt(true);
            rest = after;
        } else if let Some(after) = rest.strip_prefix(shift) {
            mods = mods.with_shift(true);
            rest = after;
        } else if let Some(after) = rest.strip_prefix(command) {
            mods = mods.with_command(true);
            rest = after;
        } else {
            break;
        }
    }
    let key = match KEY_WORDS.keys.iter().find(|(_, name)| *name == rest) {
        Some((key, _)) => *key,
        None => {
            let mut letters = rest.chars();
            let letter = letters.next()?;
            if letters.next().is_some() {
                return None;
            }
            t3dd_controls::widgets::Key::Letter(t3dd_controls::widgets::small_letter(letter))
        }
    };
    pressable((key, mods)).then_some((key, mods))
}

/// The words of `combination`, as the page of the shortcuts writes it ([`read_combination`]
/// reads them back).
pub(crate) fn combination_words(combination: Combination) -> String {
    let mut words = t3dd_controls::widgets::Small::new();
    t3dd_controls::widgets::shortcut_words(&mut words, combination, &KEY_WORDS);
    words.as_str().to_owned()
}

/// The sign, in small case, of the key at the place of the keyboard named `name` (`KeyQ`,
/// `Digit1`, `Comma`), if it is a letter, a digit or the comma ([`PLACE_SIGNS`]).
pub(crate) fn place_sign(name: &str) -> Option<char> {
    PLACE_SIGNS
        .iter()
        .find(|(_, known, _)| *known == name)
        .map(|(.., sign)| *sign)
}

impl KeyMatch {
    /// The combination of this key as a control reads it (a letter or a sign, a named key, the
    /// keys held), if it has one: what the capture of a shortcut shows.
    pub(crate) fn combination(
        self,
    ) -> Option<(t3dd_controls::widgets::Key, t3dd_controls::widgets::Mods)> {
        use t3dd_controls::widgets::{Key as Pressed, Mods};
        let place = sign_at;
        // A digit of the keypad reads as itself, never as the one of the row of the letters.
        let placed = |code| keypad_digit(Some(code)).or_else(|| place(code).map(Pressed::Letter));
        let (key, mods) = match self {
            Self::Named(name) => (
                control_key(&LogicalKey::Named(name), Mods::NONE)?,
                Mods::NONE,
            ),
            Self::Sign(sign) => (Pressed::Letter(sign.chars().next()?), Mods::default()),
            Self::Place(code) => (placed(code)?, Mods::default()),
            Self::CommandPlace(code) => (placed(code)?, Mods::NONE.with_command(true)),
            Self::Letter(code) => (Pressed::Letter(place(code)?), Mods::default()),
            Self::CommandLetter(code) => {
                (Pressed::Letter(place(code)?), Mods::NONE.with_command(true))
            }
            Self::CommandShiftLetter(code) => (
                Pressed::Letter(place(code)?),
                Mods::NONE.with_command(true).with_shift(true),
            ),
            Self::CommandOptionNamed(name) => (
                control_key(&LogicalKey::Named(name), Mods::NONE)?,
                Mods::NONE.with_command(true).with_alt(true),
            ),
            Self::ShiftPlace(KeyPlace::Space) => (Pressed::Space, Mods::NONE.with_shift(true)),
            Self::ShiftPlace(KeyPlace::Backquote) => {
                (Pressed::Letter('`'), Mods::NONE.with_shift(true))
            }
            Self::ShiftPlace(code) => (Pressed::Letter(place(code)?), Mods::NONE.with_shift(true)),
        };
        Some((key, mods))
    }
}

/// The names of the keys held (Shift, Command, Option) and of the keys that are not a letter, as
/// the capture of a shortcut writes them (the signs of the keyboards of the style).
pub(crate) const KEY_WORDS: t3dd_controls::widgets::KeyWords<'static> =
    t3dd_controls::widgets::KeyWords {
        mods: ["⇧", "⌘", "⌥"],
        keys: &[
            (t3dd_controls::widgets::Key::Escape, "Esc"),
            (t3dd_controls::widgets::Key::Delete, "⌦"),
            (t3dd_controls::widgets::Key::Backspace, "⌫"),
            (t3dd_controls::widgets::Key::Home, "↖"),
            (t3dd_controls::widgets::Key::End, "↘"),
            (t3dd_controls::widgets::Key::Enter, "↩"),
            (t3dd_controls::widgets::Key::Tab, "⇥"),
            (t3dd_controls::widgets::Key::Left, "←"),
            (t3dd_controls::widgets::Key::Right, "→"),
            (t3dd_controls::widgets::Key::Up, "↑"),
            (t3dd_controls::widgets::Key::Down, "↓"),
            (t3dd_controls::widgets::Key::PageUp, "⇞"),
            (t3dd_controls::widgets::Key::PageDown, "⇟"),
            (t3dd_controls::widgets::Key::Rename, "F2"),
            (t3dd_controls::widgets::Key::Keypad('0'), "Num0"),
            (t3dd_controls::widgets::Key::Keypad('1'), "Num1"),
            (t3dd_controls::widgets::Key::Keypad('2'), "Num2"),
            (t3dd_controls::widgets::Key::Keypad('3'), "Num3"),
            (t3dd_controls::widgets::Key::Keypad('4'), "Num4"),
            (t3dd_controls::widgets::Key::Keypad('5'), "Num5"),
            (t3dd_controls::widgets::Key::Keypad('6'), "Num6"),
            (t3dd_controls::widgets::Key::Keypad('7'), "Num7"),
            (t3dd_controls::widgets::Key::Keypad('8'), "Num8"),
            (t3dd_controls::widgets::Key::Keypad('9'), "Num9"),
            (t3dd_controls::widgets::Key::Space, "␣"),
        ],
    };

/// Where the key of a command plays: everywhere in the editor, or only in the 3D view, which lies
/// in the editor (its parent); or while a button of the mouse holds the flight of the camera, when
/// the keys of the flight are the camera's and no command's: it meets no other, so that a letter
/// flies then and plays a command of the view otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyContext {
    Everywhere,
    View,
    Flight,
}

impl KeyContext {
    /// Fixed (structure): every context.
    pub(crate) const ALL: [Self; 3] = [Self::Everywhere, Self::View, Self::Flight];

    /// The context it lies in, if any.
    pub(crate) fn parent(self) -> Option<Self> {
        match self {
            Self::Everywhere | Self::Flight => None,
            Self::View => Some(Self::Everywhere),
        }
    }

    /// Whether a key of this context and one of `other` may both be active: the same context, or
    /// one lies in the other.
    fn meets(self, other: Self) -> bool {
        self == other || self.lies_in(other) || other.lies_in(self)
    }

    /// Whether it lies in `other`, at any depth.
    pub(crate) fn lies_in(self, other: Self) -> bool {
        let mut up = self.parent();
        while let Some(context) = up {
            if context == other {
                return true;
            }
            up = context.parent();
        }
        false
    }
}

impl Action {
    /// Where its key plays: what acts on the view (the camera, the tools, the world, what is
    /// chosen in the scene) in the 3D view; the rest everywhere in the editor. The one list the
    /// keys heard and the page of the shortcuts read.
    pub(crate) fn context(self) -> KeyContext {
        match self {
            Self::Camera(..)
            | Self::TurnAround(..)
            | Self::View(_)
            | Self::Walk(_)
            | Self::ToggleWalk
            | Self::Look(..)
            | Self::Slide(..)
            | Self::CameraSpeed(_)
            | Self::CameraBack
            | Self::ToolSelect
            | Self::ToolMove
            | Self::ToolRotate
            | Self::ToolScale
            | Self::Snapping(_)
            | Self::ToggleSnapping
            | Self::TogglePause
            | Self::MoreBoxes
            | Self::FewerBoxes
            | Self::Remove
            | Self::FrameChosen
            | Self::HideChosen
            | Self::ChooseAll
            | Self::CreateBox
            | Self::ToggleMaximize => KeyContext::View,
            Self::Fly(..) => KeyContext::Flight,
            _ => KeyContext::Everywhere,
        }
    }

    /// Whether it acts on what is chosen in the scene: removes it, frames it, hides it, chooses
    /// nothing instead. Its key plays from every panel of the editor of the scene (`hand.rs`).
    pub(crate) fn acts_on_chosen(self) -> bool {
        matches!(
            self,
            Self::Remove | Self::FrameChosen | Self::HideChosen | Self::ChooseNone
        )
    }

    /// Whether it can play with the scene in front or not (`in_front`) and something chosen in it
    /// or not (`chosen`): **the one rule** its key, its row of a menu and its button of the view
    /// read. What acts on what is chosen, while the scene is in front and something is chosen in
    /// it; the rest of the view while the scene is in front; any other always (undo and redo say
    /// themselves why they refuse; their rows also want a step: [`Self::has_work`]).
    pub(crate) fn key_heard(self, in_front: bool, chosen: bool) -> bool {
        if self.acts_on_chosen() {
            return in_front && chosen;
        }
        match self.context() {
            KeyContext::Everywhere => true,
            KeyContext::View | KeyContext::Flight => in_front,
        }
    }

    /// Whether its row of a menu has anything to do with `editor` as it stands: greyed otherwise
    /// (charte §7.1). The rule of [`Self::key_heard`], undo and redo besides wanting a step to undo
    /// or to redo.
    pub(crate) fn has_work(self, editor: &crate::session::Editor) -> bool {
        // Heard everywhere: undo and redo want the history they refuse without, and a step.
        let ready = || commands::history_ready(editor).is_ok();
        match self {
            Self::Undo => ready() && editor.history.depths().0 > 0,
            Self::Redo => ready() && editor.history.depths().1 > 0,
            _ if self.waits(editor) => false,
            _ => self.key_heard(
                editor.history.in_front(),
                editor.kept().selection.lead().is_some(),
            ),
        }
    }

    /// Whether it waits, its command refusing it for now: what edits the world while one is
    /// being made ([`crate::session::Editor::edits_refused`]).
    pub(crate) fn waits(self, editor: &crate::session::Editor) -> bool {
        self.waits_for(editor.edits_refused()).is_some()
    }

    /// [`Self::waits`], `refused` saying why what edits the world is refused for now, if it is:
    /// why it waits, if it does. For what holds that much of the editor (the bars of tools over
    /// the view, the palette).
    pub(crate) fn waits_for(self, refused: Option<Label>) -> Option<Label> {
        refused.filter(|_| self.edits_the_world())
    }

    /// Whether its command asks a world to be made ([`crate::session::Editor::asked_world`]) that
    /// `session` as it stands accepts ([`commands::boxes_asked`]): what is typed in the fields that
    /// edit the world is validated before it is called, as leaving them does, so that the world
    /// refuses none of it; a world refused validates nothing.
    pub(crate) fn asks_world(self, session: &crate::session::Session) -> bool {
        match self {
            Self::MoreBoxes => commands::boxes_asked(session, true).is_ok(),
            Self::FewerBoxes => commands::boxes_asked(session, false).is_ok(),
            _ => false,
        }
    }

    /// Whether its command edits the world, and so is refused while a world is being made: the
    /// history played back too.
    fn edits_the_world(self) -> bool {
        matches!(
            self,
            Self::Undo
                | Self::Redo
                | Self::HistoryGo(_)
                | Self::MoreBoxes
                | Self::FewerBoxes
                | Self::CreateBox
                | Self::Remove
                | Self::HideChosen
                | Self::Colour(..)
                | Self::ColourShown(..)
                | Self::Place(..)
                | Self::Move(..)
                | Self::Carry(..)
                | Self::Show(..)
        )
    }

    /// The action as it plays with `editor` as it stands: a switch of what the editor shows
    /// flips it.
    pub(crate) fn now(self, editor: &crate::session::Editor) -> Self {
        match self {
            Self::ToggleMaximize => Self::Maximize(!editor.maximized()),
            Self::ToggleWalk => Self::Walk(!editor.walking),
            Self::ToggleSnapping => Self::Snapping(!editor.kept().snapping),
            other => other,
        }
    }
}

/// What played a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Key,
    Button,
    Menu,
    Mouse,
    /// The window itself, with no gesture of the person: what it says once it did a work off the
    /// images (a folder of a project read).
    Window,
}

impl Source {
    fn label(self) -> Label {
        match self {
            Self::Key => Label::ByKey,
            Self::Button => Label::ByButton,
            Self::Menu => Label::ByMenu,
            Self::Mouse => Label::ByMouse,
            Self::Window => Label::ByWindow,
        }
    }
}

/// The most lines the log keeps (`editor.log_lines`, at most): the room of the lists that show
/// them.
pub(crate) const LOG_ROOM: usize = *crate::settings::EditorSettings::LOG_LINES_RANGE.end() as usize;

/// Fixed (structure): the parts of a line noted in the log: its head, its words, its end.
pub(crate) const NOTE_PARTS: usize = 3;

/// Fixed (structure): the first room of a line of the log, in bytes: it grows past it.
const LINE_BYTES: usize = 160;

/// How grave a line of the log is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogLevel {
    /// What was done.
    Info,
    /// What was done, but may surprise.
    Warning,
    /// What failed: a command refused.
    Error,
}

// Every level, in the order of the menu of the log and of the bits of its filter: the bit of a
// level is its rank.
t3dd_base::define_choice_table!(pub(crate) LogLevel { Info, Warning, Error });

impl LogLevel {
    /// Its name, as the menu of the log writes it.
    pub(crate) const fn label(self) -> Label {
        match self {
            Self::Info => Label::LevelInfo,
            Self::Warning => Label::LevelWarning,
            Self::Error => Label::LevelError,
        }
    }
}

/// What a line of the log is about: what the person acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogTopic {
    /// The document open: its entities, the view of it, the world it plays.
    Document,
    /// The files of the project and their folders.
    Library,
    /// What is brought into the project.
    Import,
    /// The project itself.
    Project,
    /// What is generated.
    Generation,
    /// A game running.
    Game,
    /// What an assistant does.
    Assistant,
    /// The editor itself: its panels, its windows, its settings.
    Shell,
}

// Every subject, in the order of the menu of the log and of the bits of its filter: the bit of a
// subject is its rank.
t3dd_base::define_choice_table!(pub(crate) LogTopic {
    Document,
    Library,
    Import,
    Project,
    Generation,
    Game,
    Assistant,
    Shell
});

impl LogTopic {
    /// Its name, as the menu of the log writes it.
    pub(crate) const fn label(self) -> Label {
        match self {
            Self::Document => Label::TopicDocument,
            Self::Library => Label::TopicLibrary,
            Self::Import => Label::TopicImport,
            Self::Project => Label::TopicProject,
            Self::Generation => Label::TopicGeneration,
            Self::Game => Label::TopicGame,
            Self::Assistant => Label::TopicAssistant,
            Self::Shell => Label::TopicShell,
        }
    }

    /// The subject of the command `name` (`editor.<what>.<verb>`): by what it acts on.
    pub(crate) fn of_command(name: &str) -> Self {
        let what = name.split('.').nth(1).unwrap_or_default();
        match what {
            "world" | "swarm" | "camera" | "camera_target" | "camera_speed" | "entity"
            | "entity_name" | "colour" | "colour_shown" | "tool" | "selection" | "position"
            | "visibility" | "edit" | "history" | "history_step" | "scene_part" | "scene_root"
            | "document" | "rescue" => Self::Document,
            "folder" | "folder_branch" | "sort" | "files_view" | "collection" => Self::Library,
            "module" | "project" => Self::Project,
            _ => Self::Shell,
        }
    }
}

/// Whether the filter `chosen` (a bit by place; none set: all) keeps the value at `place`.
fn kept(chosen: u32, place: usize) -> bool {
    chosen == 0 || chosen & t3dd_controls::widgets::bit(place) != 0
}

/// A line of the log: the command, what played it, its answer; how grave it is and what it is
/// about.
#[derive(Debug)]
pub(crate) struct LogLine {
    pub(crate) text: String,
    pub(crate) level: LogLevel,
    pub(crate) topic: LogTopic,
}

impl LogLine {
    /// A line not written yet, its room reserved.
    fn reserved() -> Self {
        Self {
            text: String::with_capacity(LINE_BYTES),
            level: LogLevel::Info,
            topic: LogTopic::Shell,
        }
    }

    /// Whether the log shows it when it keeps the levels `levels` and the subjects `topics` (a
    /// bit each; none: all) and holds the words `searched` (none: all). The bit of a level or a
    /// subject is its rank (`rank`).
    pub(crate) fn shown(&self, (levels, topics): (u32, u32), searched: &str) -> bool {
        kept(levels, self.level.rank())
            && kept(topics, self.topic.rank())
            && t3dd_controls::widgets::holds(&self.text, searched)
    }
}

/// The log of the commands played and their answers, newest last: what the panel « Journal de
/// sortie » shows. Its lines are reserved once and written again in place.
#[derive(Debug)]
pub(crate) struct Log {
    lines: Vec<LogLine>,
    /// The next line to write, and how many are written.
    next: usize,
    count: usize,
    /// The sources of the calls waiting for their answers, in their order, and whether each is a
    /// step of a gesture ([`Self::sent`]).
    sources: std::collections::VecDeque<(Source, bool)>,
    /// Changed since read: the panel paints again.
    pub(crate) version: u64,
    /// The counts of the lines a filter keeps, without words searched and with them, each with
    /// what it was counted for ([`Self::kept_count`]): the status bar and the panel of the log,
    /// drawn at the same image, never count again for each other.
    counted: CountKept,
}

/// A count of the lines of the log ([`Log::kept_count`]): the version of the log and the levels
/// and the subjects of the filter it was counted for (none before the first count), the words
/// searched (written again in place), and the count.
#[derive(Debug, Default)]
struct Counted {
    at: Option<(u64, (u32, u32))>,
    searched: String,
    count: usize,
}

/// The counts kept from one read to the next, taken out and put back by a read that holds the log
/// shared ([`Log::kept_count`]).
#[derive(Default)]
struct CountKept(std::cell::Cell<[Counted; COUNTS_KEPT]>);

/// Fixed (structure): the counts of the log kept, one without words searched (the status bar),
/// one with (the panel): neither counts the other again at each image.
const COUNTS_KEPT: usize = 2;

impl std::fmt::Debug for CountKept {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("CountKept")
    }
}

impl Log {
    /// An empty log that keeps the last `lines` lines (`editor.log_lines`), one at least and
    /// [`LOG_ROOM`] at most.
    pub(crate) fn new(lines: usize) -> Self {
        let lines = lines.clamp(1, LOG_ROOM);
        Self {
            lines: (0..lines).map(|_| LogLine::reserved()).collect(),
            next: 0,
            count: 0,
            sources: std::collections::VecDeque::with_capacity(lines),
            version: 0,
            counted: CountKept::default(),
        }
    }

    /// An empty log that keeps the lines `editor` says.
    pub(crate) fn of(editor: &crate::settings::EditorSettings) -> Self {
        Self::new(Self::lines_of(editor))
    }

    /// The lines `editor` says a log keeps (`editor.log_lines`).
    fn lines_of(editor: &crate::settings::EditorSettings) -> usize {
        usize::try_from(editor.log_lines).unwrap_or(LOG_ROOM)
    }

    /// How many lines it keeps.
    fn room(&self) -> usize {
        self.lines.len()
    }

    /// Keeps from now the lines `editor` says ([`Self::resize`]): read after each command, at
    /// no cost while the setting stands.
    pub(crate) fn follow(&mut self, editor: &crate::settings::EditorSettings) {
        self.resize(Self::lines_of(editor));
    }

    /// Keeps the last `lines` lines from now (`editor.log_lines`), one at least and
    /// [`LOG_ROOM`] at most: the newest written that fit stay, in their order. Nothing when it
    /// keeps that many already; else a reservation, once per change of the setting.
    fn resize(&mut self, lines: usize) {
        let lines = lines.clamp(1, LOG_ROOM);
        let room = self.room();
        if lines == room {
            return;
        }
        // The oldest written first, then those not written.
        self.lines
            .rotate_left((self.next + room - self.count) % room);
        let kept = self.count.min(lines);
        self.lines.drain(..self.count - kept);
        self.lines.resize_with(lines, LogLine::reserved);
        self.count = kept;
        self.next = kept % lines;
        while self.sources.len() > lines {
            self.sources.pop_front();
        }
        self.version += 1;
    }

    /// A call of the command `name` by `source` was sent; `step`, a step of a gesture: a move of
    /// the pointer that turns, slides or walks the camera, a turn of the wheel, an image of a
    /// flight, an entity put or shown in a colour while a drag or a choice of a colour lasts. A
    /// put back (a colour given up, a drag left) is no step. Refused at once (`refused`, its
    /// answer), it is written now, in `language`, the calls waiting left as they are; else it
    /// waits for its answer at the boundary ([`Self::answered`]).
    pub(crate) fn sent(
        &mut self,
        (name, source, step): (&str, Source, bool),
        refused: Option<&Envelope>,
        language: Language,
    ) {
        if let Some(envelope) = refused {
            // Refused: nothing was lost.
            self.write((name, false), envelope, (source, step), language);
            return;
        }
        if self.sources.len() == self.room() {
            self.sources.pop_front();
        }
        self.sources.push_back((source, step));
    }

    /// Writes the answer `envelope` of the command `name` of the oldest call waiting, in
    /// `language`; done, a command that loses something for good (`for_good`,
    /// [`crate::session::Host::loses_for_good`]) says that it cannot be undone (DEC-270).
    pub(crate) fn answered(
        &mut self,
        (name, for_good): (&str, bool),
        envelope: &Envelope,
        language: Language,
    ) {
        let called = self.sources.pop_front().unwrap_or((Source::Mouse, false));
        self.write((name, for_good), envelope, called, language);
    }

    /// Writes the answer `envelope` of the command `name` called by `source`, a step of a
    /// gesture or not (`step`), in `language`; done, one that loses something for good
    /// (`for_good`) says that it cannot be undone. The step of a gesture done writes nothing: one
    /// a pointer move or an image of a flight would fill the log and paint its panel again at
    /// every image.
    fn write(
        &mut self,
        (name, for_good): (&str, bool),
        envelope: &Envelope,
        (source, step): (Source, bool),
        language: Language,
    ) {
        // Under way: its end is said by what follows it.
        let under_way = envelope.status == Status::Pending;
        let done = matches!(envelope.status, Status::Done | Status::Unchanged);
        let refused = !done && !under_way;
        if !refused && step {
            return;
        }
        let level = if refused {
            LogLevel::Error
        } else {
            LogLevel::Info
        };
        let text = self.start(level, LogTopic::of_command(name));
        let _ = write!(text, "{name} · {} · ", source.label().text(language));
        match envelope.error_code() {
            None if under_way => text.push_str(Label::UnderWay.text(language)),
            None => {
                text.push_str(Label::Done.text(language));
                if for_good && envelope.status == Status::Done {
                    let _ = write!(text, " · {}", Label::CannotBeUndone.text(language));
                }
            }
            Some(code) => {
                let label = refusal_label(code);
                match label {
                    Some(label) => text.push_str(label.text(language)),
                    None => text.push_str(code.as_str()),
                }
            }
        }
        self.written();
    }

    /// Writes a line of `parts` parted by a dot, of `level`, about `topic`: what the editor did
    /// without a command (a box of the system answered).
    pub(crate) fn noted(
        &mut self,
        parts: [&str; NOTE_PARTS],
        (level, topic): (LogLevel, LogTopic),
    ) {
        let text = self.start(level, topic);
        for (rank, part) in parts.iter().enumerate() {
            if rank > 0 {
                text.push_str(" · ");
            }
            text.push_str(part);
        }
        self.written();
    }

    /// The words of the next line, emptied, the line made of `level` and about `topic`.
    fn start(&mut self, level: LogLevel, topic: LogTopic) -> &mut String {
        let line = &mut self.lines[self.next];
        line.text.clear();
        line.level = level;
        line.topic = topic;
        &mut line.text
    }

    /// The line begun by [`Self::start`] is written: the next one follows, and the panel paints
    /// again.
    fn written(&mut self) {
        self.next = (self.next + 1) % self.room();
        self.count = (self.count + 1).min(self.room());
        self.version += 1;
    }

    /// Clears every line: the log is empty again; the calls still waiting for their answers are
    /// kept.
    pub(crate) fn clear(&mut self) {
        self.next = 0;
        self.count = 0;
        self.version += 1;
    }

    /// The lines written, oldest first.
    pub(crate) fn lines(&self) -> impl DoubleEndedIterator<Item = &LogLine> + Clone {
        let room = self.room();
        let start = (self.next + room - self.count) % room;
        (0..self.count).map(move |offset| &self.lines[(start + offset) % room])
    }

    /// The lines written the levels and the subjects of `filter` keep ([`LogLine::shown`], no
    /// words searched), oldest first.
    pub(crate) fn kept(
        &self,
        filter: (u32, u32),
    ) -> impl DoubleEndedIterator<Item = &LogLine> + Clone {
        self.lines().filter(move |line| line.shown(filter, ""))
    }

    /// How many lines `filter` and the words `searched` keep ([`LogLine::shown`]): counted again
    /// only once a line was written or cleared, or for another filter or other words, never at
    /// each image while nothing changes.
    pub(crate) fn kept_count(&self, filter: (u32, u32), searched: &str) -> usize {
        let at = Some((self.version, filter));
        // One count without words, one with, taken out and put back: its words written again in
        // place, nothing is allocated once grown.
        let mut counts = self.counted.0.take();
        let counted = &mut counts[usize::from(!searched.is_empty())];
        if counted.at != at || counted.searched != searched {
            counted.count = self
                .lines()
                .filter(|line| line.shown(filter, searched))
                .count();
            counted.at = at;
            counted.searched.clear();
            counted.searched.push_str(searched);
        }
        let count = counted.count;
        self.counted.0.set(counts);
        count
    }

    /// The last line written, if any.
    pub(crate) fn last(&self) -> Option<&LogLine> {
        let room = self.room();
        (self.count > 0).then(|| &self.lines[(self.next + room - 1) % room])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::swarm::Seen;
    use crate::test_kit::{answered, box_made, chosen, first_entity, played};

    /// The action of a key by the shortcuts by default.
    fn key_action(
        logical: &LogicalKey<'_>,
        physical: Option<KeyPlace>,
        modifiers: KeyModifiers,
    ) -> Option<Action> {
        Shortcuts::new().action_of(logical, physical, modifiers)
    }

    /// The registry and the session of the editor over the world of the opening.
    fn opened() -> (crate::session::Host, crate::session::Session) {
        crate::test_kit::opened(0)
    }

    /// The first entity of the world of `session` away from where the camera looks at the start.
    #[track_caller]
    fn entity_away_from_target(session: &mut crate::session::Session) -> (EntityHandle, Seen) {
        let target = crate::space::Camera::start().target();
        first_entity(session, "an entity away from the target", |seen| {
            seen.at != target
        })
    }

    #[test]
    fn keys_give_their_actions_and_escape_chooses_nothing() {
        let none = KeyModifiers::NONE;
        let escape = LogicalKey::Named(NamedKey::Escape);
        let elsewhere = Some(KeyPlace::Escape);
        assert_eq!(
            key_action(&escape, elsewhere, none),
            Some(Action::ChooseNone)
        );
        let q = LogicalKey::Sign("q");
        let q_place = Some(KeyPlace::KeyQ);
        assert_eq!(
            key_action(&q, q_place, KeyModifiers::SUPER),
            Some(Action::Quit)
        );
        assert_eq!(key_action(&q, q_place, none), None);
        let z = LogicalKey::Sign("z");
        let z_place = Some(KeyPlace::KeyZ);
        assert_eq!(
            key_action(&z, z_place, KeyModifiers::SUPER),
            Some(Action::Undo)
        );
        assert_eq!(
            key_action(
                &z,
                z_place,
                KeyModifiers::SUPER.with(KeyModifiers::SHIFT, true)
            ),
            Some(Action::Redo)
        );
        // Z alone is the way the view draws, which the engine has not yet: nothing.
        assert_eq!(key_action(&z, z_place, none), None);
    }

    /// The letters of the profile `studio`: V chooses, G moves, R turns, S scales, M snaps, F frames,
    /// H hides; L (the space of the handles), which the engine has not yet, plays nothing, nor do the letters that fly the camera while a button holds it (W, A, S, D, Q, E). Shift and
    /// a letter is another shortcut.
    #[test]
    fn the_letters_of_the_tools_are_those_of_the_profile_studio() {
        let none = KeyModifiers::NONE;
        let press =
            |letter: &str, code, held| key_action(&LogicalKey::Sign(letter), Some(code), held);
        assert_eq!(press("v", KeyPlace::KeyV, none), Some(Action::ToolSelect));
        assert_eq!(press("g", KeyPlace::KeyG, none), Some(Action::ToolMove));
        assert_eq!(press("r", KeyPlace::KeyR, none), Some(Action::ToolRotate));
        assert_eq!(press("s", KeyPlace::KeyS, none), Some(Action::ToolScale));
        let snaps = Some(Action::ToggleSnapping);
        assert_eq!(press("m", KeyPlace::KeyM, none), snaps);
        assert_eq!(press("f", KeyPlace::KeyF, none), Some(Action::FrameChosen));
        assert_eq!(press("h", KeyPlace::KeyH, none), Some(Action::HideChosen));
        for (letter, code) in [
            ("l", KeyPlace::KeyL),
            ("w", KeyPlace::KeyW),
            ("a", KeyPlace::KeyA),
            ("d", KeyPlace::KeyD),
            ("q", KeyPlace::KeyQ),
            ("e", KeyPlace::KeyE),
            ("x", KeyPlace::KeyX),
        ] {
            assert_eq!(press(letter, code, none), None, "{letter}");
        }
        assert_eq!(press("F", KeyPlace::KeyF, KeyModifiers::SHIFT), None, "⇧F");
        assert_eq!(press("G", KeyPlace::KeyG, KeyModifiers::SHIFT), None, "⇧G");
    }

    /// A step of the camera given a key moves it by the steps its settings give, as the session
    /// plays it.
    #[test]
    fn a_key_given_to_the_camera_turns_and_brings_closer_by_its_settings() {
        let (_turn, _host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        for (name, value) in [("editor.key_turn", "0.25"), ("editor.key_steps", "2")] {
            let written =
                crate::test_kit::write_setting(&mut session, &mut link, name, Some(value));
            assert_eq!(written, Ok(()), "{name}");
        }
        let letter = |sign: char| {
            (
                t3dd_controls::widgets::Key::Letter(sign),
                t3dd_controls::widgets::Mods::NONE,
            )
        };
        for (step, sign) in [(TURN_LEFT, 'j'), (TURN_DOWN, 'k'), (FARTHER, 'u')] {
            assert!(
                session
                    .shortcuts
                    .set(step, 0, Held::Given(Some(letter(sign))))
            );
        }
        let press = |sign: &str, code| {
            let logical = LogicalKey::Sign(sign);
            session.key_action(&logical, Some(code), KeyModifiers::NONE)
        };
        assert_eq!(
            press("j", KeyPlace::KeyJ),
            Some(Action::Camera(0.25, 0.0, 0.0))
        );
        assert_eq!(
            press("k", KeyPlace::KeyK),
            Some(Action::Camera(0.0, -0.25, 0.0))
        );
        assert_eq!(
            press("u", KeyPlace::KeyU),
            Some(Action::Camera(0.0, 0.0, -2.0))
        );
        assert_eq!(press("n", KeyPlace::KeyN), Some(Action::CreateBox));
    }

    /// A shortcut changed by its command plays from the next press, as the window plays it after
    /// a capture; keys that write no combination are refused.
    #[test]
    fn a_shortcut_set_by_its_command_plays_and_keys_that_write_none_are_refused() {
        let (mut host, mut session) = opened();
        let Some(undo) = bound_rank(Action::Undo).and_then(|rank| u32::try_from(rank).ok()) else {
            panic!("a key plays undo");
        };
        let combination = (
            t3dd_controls::widgets::Key::Letter('u'),
            t3dd_controls::widgets::Mods::NONE.with_command(true),
        );
        let set = Action::Shortcut(undo, 0, Held::Given(Some(combination)));
        assert_eq!(played(&mut host, &mut session, set), Some(Status::Done));
        let u = LogicalKey::Sign("u");
        let u_place = Some(KeyPlace::KeyU);
        assert_eq!(
            session.key_action(&u, u_place, KeyModifiers::SUPER),
            Some(Action::Undo)
        );
        assert_eq!(session.shortcuts.words(Action::Undo), Some("⌘U"));
        // The same again changes nothing, and says so.
        assert_eq!(
            played(&mut host, &mut session, set),
            Some(Status::Unchanged)
        );
        assert_eq!(
            shortcut_code((&mut host, &mut session), undo, "⌘⌘?!"),
            Some(codes::BAD_KEYS)
        );
        // An action no key plays: refused by its name.
        let past = r#"{"action": "editor.no_such:action", "slot": 0, "keys": ""}"#;
        assert_eq!(
            code_of((&mut host, &mut session), "editor.shortcut.set", past),
            Some(codes::UNKNOWN_NAME)
        );
    }

    /// Keys a row of the menus of the system keeps, its own or those a field of text edits with,
    /// are refused: the system would play that row, never the shortcut; the place is unchanged.
    #[test]
    fn a_shortcut_is_never_given_keys_a_row_of_the_menus_keeps() {
        let (mut host, mut session) = opened();
        let Some(undo) = bound_rank(Action::Undo) else {
            panic!("a key plays undo");
        };
        for keys in ["⌘I", "⌘C", "⇧⌘S", "⌘↩"] {
            assert_eq!(
                shortcut_code((&mut host, &mut session), undo, keys),
                Some(codes::BAD_KEYS),
                "{keys}"
            );
        }
        assert_eq!(
            session.shortcuts.places(Action::Undo),
            [Held::Default; SLOTS]
        );
        assert_eq!(shortcut_code((&mut host, &mut session), undo, "⌘U"), None);
    }

    /// A way of the flight takes any combination but one with Command or Control and one that
    /// holds the key of the boost (Shift by default: the speed), refused, the place unchanged;
    /// Option and ↑ given to the flight back flies back with Option held,
    /// the key of the boost held or not, and ↑ alone still flies forward; any letter is a way too.
    #[test]
    fn a_way_of_the_flight_is_given_any_keys_but_command_control_and_the_boost() {
        use crate::navigation::Way;
        use crate::settings::BoostKey;
        let (mut host, mut session) = opened();
        let back = FLY_WAYS[1].1;
        let Some(rank) = bound_rank(back) else {
            panic!("a key flies back");
        };
        for keys in ["⌘↑", "⇧↑", "⇧I"] {
            assert_eq!(
                shortcut_code((&mut host, &mut session), rank, keys),
                Some(codes::BAD_KEYS),
                "{keys}"
            );
        }
        assert_eq!(session.shortcuts.places(back), [Held::Default; SLOTS]);
        assert_eq!(shortcut_code((&mut host, &mut session), rank, "⌥↑"), None);
        let up = LogicalKey::Named(NamedKey::ArrowUp);
        let up_place = Some(KeyPlace::ArrowUp);
        let shift = BoostKey::Shift;
        for held in [
            KeyModifiers::ALT,
            KeyModifiers::ALT.with(KeyModifiers::SHIFT, true),
        ] {
            assert_eq!(
                session.shortcuts.way_of((up_place, &up), held, shift),
                Some(Way::Back),
                "{held:?}"
            );
        }
        assert_eq!(
            session
                .shortcuts
                .way_of((up_place, &up), KeyModifiers::NONE, shift),
            Some(Way::Forward),
            "↑ alone, its default"
        );
        assert_eq!(
            shortcut_code((&mut host, &mut session), rank, "j"),
            None,
            "a letter"
        );
    }

    /// Keys given with their default are refused, the place unchanged: the client would believe
    /// the place holds them. The default alone is taken.
    #[test]
    fn a_shortcut_given_keys_and_its_default_together_is_refused() {
        let (mut host, mut session) = opened();
        let Some(undo) = bound_rank(Action::Undo) else {
            panic!("a key plays undo");
        };
        assert_eq!(shortcut_code((&mut host, &mut session), undo, "⌘U"), None);
        let held = session.shortcuts.places(Action::Undo);
        let both = format!(
            r#"{{"action": "{}", "slot": 0, "keys": "⌘J", "default": true}}"#,
            name_of(undo)
        );
        assert_eq!(
            code_of((&mut host, &mut session), "editor.shortcut.set", &both),
            Some(codes::BAD_KEYS)
        );
        assert_eq!(session.shortcuts.places(Action::Undo), held, "unchanged");
        let default = format!(
            r#"{{"action": "{}", "slot": 0, "keys": " ", "default": true}}"#,
            name_of(undo)
        );
        assert_eq!(
            code_of((&mut host, &mut session), "editor.shortcut.set", &default),
            None
        );
        assert_eq!(
            session.shortcuts.places(Action::Undo),
            [Held::Default; SLOTS]
        );
    }

    /// Keys no press makes are refused (a letter with Option alone types another sign; Shift and
    /// 1 type `!`); the space bar, alone or held with others, is a key a shortcut is given; every
    /// key by default is one a press makes.
    #[test]
    fn a_shortcut_is_given_only_keys_a_press_makes() {
        let (mut host, mut session) = opened();
        let Some(pause) = bound_rank(Action::TogglePause) else {
            panic!("a key plays the pause");
        };
        for keys in ["⌥P", "⇧1"] {
            assert_eq!(
                shortcut_code((&mut host, &mut session), pause, keys),
                Some(codes::BAD_KEYS),
                "{keys}"
            );
        }
        assert_eq!(shortcut_code((&mut host, &mut session), pause, "␣"), None);
        let space = LogicalKey::Named(NamedKey::Space);
        let place = Some(KeyPlace::Space);
        assert_eq!(
            session.key_action(&space, place, KeyModifiers::NONE),
            Some(Action::TogglePause)
        );
        for action in BOUND {
            for combination in defaults(action).into_iter().flatten() {
                assert!(pressable(combination), "{action:?}: {combination:?}");
            }
        }
        let option_p = (
            t3dd_controls::widgets::Key::Letter('p'),
            t3dd_controls::widgets::Mods::NONE,
        );
        assert!(!pressable((option_p.0, option_p.1.with_alt(true))));
        assert!(pressable((
            option_p.0,
            option_p.1.with_alt(true).with_command(true)
        )));
    }

    /// A sign that makes more or fewer boxes plays alone or with Shift; with Command, Control or
    /// Option it is another shortcut (the zoom of an application), never a world made again.
    #[test]
    fn a_sign_held_with_command_control_or_option_makes_no_world() {
        let sign = |text: &'static str, code| (LogicalKey::Sign(text), Some(code));
        let (minus, minus_place) = sign("-", KeyPlace::Minus);
        let (plus, plus_place) = sign("+", KeyPlace::Equal);
        let (equal, equal_place) = sign("=", KeyPlace::Equal);
        assert_eq!(
            key_action(&minus, minus_place, KeyModifiers::NONE),
            Some(Action::FewerBoxes)
        );
        assert_eq!(
            key_action(&plus, plus_place, KeyModifiers::SHIFT),
            Some(Action::MoreBoxes)
        );
        for held in [
            KeyModifiers::SUPER,
            KeyModifiers::CONTROL,
            KeyModifiers::ALT,
        ] {
            assert_eq!(key_action(&minus, minus_place, held), None, "{held:?}");
            assert_eq!(key_action(&equal, equal_place, held), None, "{held:?}");
            assert_eq!(
                key_action(&plus, plus_place, held.with(KeyModifiers::SHIFT, true)),
                None,
                "{held:?}"
            );
        }
    }

    /// The menu of a row of the tree writes a shortcut beside each line: those of its live lines
    /// play them (F2 is the tree's own, read by its rows), those of its greyed lines play nothing.
    #[test]
    fn the_shortcuts_of_the_menu_of_a_row_play_its_live_lines_and_nothing_for_the_greyed() {
        let none = KeyModifiers::NONE;
        let place = |sign: &'static str, code| (LogicalKey::Sign(sign), Some(code));
        let (f, f_place) = place("f", KeyPlace::KeyF);
        assert_eq!(key_action(&f, f_place, none), Some(Action::FrameChosen));
        let delete = LogicalKey::Named(NamedKey::Delete);
        assert_eq!(
            key_action(&delete, Some(KeyPlace::Delete), none),
            Some(Action::Remove)
        );
        let command = KeyModifiers::SUPER;
        let shift = KeyModifiers::SHIFT;
        let greyed = [
            ("x", KeyPlace::KeyX, command),
            ("c", KeyPlace::KeyC, command),
            ("v", KeyPlace::KeyV, command),
            ("d", KeyPlace::KeyD, command),
            ("g", KeyPlace::KeyG, command),
            ("g", KeyPlace::KeyG, command.with(shift, true)),
            (
                "d",
                KeyPlace::KeyD,
                KeyModifiers::CONTROL.with(KeyModifiers::ALT, true),
            ),
            ("d", KeyPlace::KeyD, command.with(shift, true)),
            ("a", KeyPlace::KeyA, command.with(shift, true)),
            ("b", KeyPlace::KeyB, command),
            ("/", KeyPlace::Slash, none),
            ("p", KeyPlace::KeyP, command.with(shift, true)),
        ];
        for (sign, code, held) in greyed {
            let (key, at) = place(sign, code);
            assert_eq!(key_action(&key, at, held), None, "{sign} with {held:?}");
        }
        let end = LogicalKey::Named(NamedKey::End);
        assert_eq!(key_action(&end, Some(KeyPlace::End), none), None);
    }

    #[test]
    fn the_keys_on_what_is_chosen_are_heard_only_on_the_scene_with_something_chosen() {
        for action in [Action::Remove, Action::FrameChosen] {
            assert!(action.key_heard(true, true), "{action:?}");
            assert!(
                !action.key_heard(true, false),
                "{action:?} with none chosen"
            );
            assert!(!action.key_heard(false, true), "{action:?} off the scene");
        }
        assert!(Action::Undo.key_heard(false, false));
        assert!(Action::CameraBack.key_heard(true, false));
    }

    #[test]
    fn a_key_of_the_view_is_heard_only_on_the_scene_as_the_page_of_the_shortcuts_says() {
        // Every command a key plays on the view, those on what is chosen among them.
        for action in BOUND {
            let heard_off_the_scene = action.key_heard(false, true);
            let of_the_scene =
                action.context() != KeyContext::Everywhere || action.acts_on_chosen();
            assert_eq!(heard_off_the_scene, !of_the_scene, "{action:?}");
        }
        // Choosing nothing acts on what is chosen in the scene: off the scene, nothing to do.
        assert!(!Action::ChooseNone.key_heard(false, true));
        assert!(Action::ChooseNone.key_heard(true, true));
        // Removing what is chosen plays on the view.
        assert_eq!(Action::Remove.context(), KeyContext::View);
        assert_eq!(Action::CameraBack.context(), KeyContext::View);
        assert_eq!(Action::Undo.context(), KeyContext::Everywhere);
    }

    /// The rank of `action`'s kind among the kinds of actions: the match has no `_`, so a kind
    /// added does not build until it has its rank, and the test below then wants it in its list.
    fn kind_rank(action: Action) -> usize {
        match action {
            Action::TogglePause => 0,
            Action::MoreBoxes => 1,
            Action::FewerBoxes => 2,
            Action::CameraBack => 3,
            Action::Camera(..) => 4,
            Action::Quit => 5,
            Action::Undo => 6,
            Action::Redo => 7,
            Action::CreateBox => 8,
            Action::Remove => 9,
            Action::Colour(..) => 10,
            Action::ColourShown(..) => 11,
            Action::ToolSelect => 12,
            Action::ToolMove => 13,
            Action::Frame(_) => 14,
            Action::FrameChosen => 15,
            Action::Choose(_) => 16,
            Action::ChooseNone => 17,
            Action::Place(..) => 18,
            Action::Move(..) => 19,
            Action::Show(..) => 20,
            Action::Panel(..) => 21,
            Action::PanelMove(..) => 22,
            Action::PanelRail(..) => 23,
            Action::PanelShow(_) => 24,
            Action::PanelDetach(..) => 25,
            Action::ResetLayout => 26,
            Action::Maximize(_) => 27,
            Action::ToggleMaximize => 28,
            Action::Scroll(_) => 29,
            Action::SceneOpen(_) => 30,
            Action::Folder(_) => 31,
            Action::FolderBranch(..) => 32,
            Action::Sort(_) => 33,
            Action::ReadoutPerImage(_) => 34,
            Action::Settings(_) => 35,
            Action::FullScreen(_) => 36,
            Action::Window(..) => 37,
            Action::Module(..) => 38,
            Action::LogFilter(..) => 40,
            Action::ClearLog => 41,
            Action::ClearHistory => 42,
            Action::Shortcut(..) => 43,
            Action::Look(..) => 44,
            Action::Fly(..) => 45,
            Action::Slide(..) => 46,
            Action::CameraSpeed(_) => 47,
            Action::HideChosen => 48,
            Action::HistoryGo(_) => 49,
            Action::LayoutSize(..) => 50,
            Action::DocumentOpen(_) => 51,
            Action::DocumentChoose(_) => 52,
            Action::DocumentClose(_) => 53,
            Action::Fold(..) => 54,
            Action::ViewTool(..) => 55,
            Action::FilesView(..) => 56,
            Action::ScrollPanel(..) => 57,
            Action::SettingsPage(_) => 58,
            Action::CalibratorOpen(_) => 59,
            Action::CalibratorClose(_) => 60,
            Action::CalibratorCloseAll => 61,
            Action::CalibratorRestart(_) => 62,
            Action::CalibratorSettings(_) => 63,
            Action::CalibratorLayout(_) => 64,
            Action::CalibratorShare(..) => 65,
            Action::CalibratorChoose(_) => 66,
            Action::CalibratorToPane(_) => 39,
            Action::ConnectAi => 67,
            Action::TurnAround(..) => 68,
            Action::View(_) => 69,
            Action::Walk(_) => 70,
            Action::ToggleWalk => 71,
            Action::ChooseToo(_) => 72,
            Action::ChooseNoMore(_) => 73,
            Action::ChooseAll => 74,
            Action::ChooseTo(_) => 75,
            Action::ChooseWithin(..) => 76,
            Action::Carry(..) => 77,
            Action::ToolRotate => 78,
            Action::ToolScale => 79,
            Action::Snapping(_) => 80,
            Action::ToggleSnapping => 81,
            Action::ProjectClose => 82,
            Action::ProjectNext(_) => 83,
        }
    }

    /// How many kinds of actions [`kind_rank`] ranks.
    const ACTION_KINDS: usize = 84;

    /// One action of each kind [`kind_rank`] ranks, on an entity that is not there.
    fn one_of_each_action() -> Vec<Action> {
        let entity = EntityHandle::DANGLING;
        let frame = t3dd_math::Rect {
            left: 0.0,
            top: 0.0,
            width: 1.0,
            height: 1.0,
        };
        vec![
            Action::TogglePause,
            Action::MoreBoxes,
            Action::FewerBoxes,
            Action::CameraBack,
            Action::Camera(0.1, 0.0, 0.0),
            Action::TurnAround(0.1, 0.0, Vec3::ONE),
            Action::View(ViewSide::Top),
            Action::Walk(true),
            Action::ToggleWalk,
            Action::ChooseToo(entity),
            Action::ChooseNoMore(entity),
            Action::ChooseAll,
            Action::ChooseTo(entity),
            Action::ChooseWithin([0.0, 0.0, 1.0, 1.0], false),
            Action::Carry(entity, PoseWay::Move, Vec3::ONE, true),
            Action::Quit,
            Action::Undo,
            Action::ProjectClose,
            Action::ProjectNext(false),
            Action::Redo,
            Action::CreateBox,
            Action::Remove,
            Action::Colour(entity, [1, 2, 3]),
            Action::ColourShown(entity, [1, 2, 3]),
            Action::ToolSelect,
            Action::ToolMove,
            Action::ToolRotate,
            Action::ToolScale,
            Action::Snapping(true),
            Action::ToggleSnapping,
            Action::Frame(entity),
            Action::FrameChosen,
            Action::Choose(entity),
            Action::ChooseNone,
            Action::Place(entity, PoseWay::Move, Vec3::ZERO),
            Action::Move(entity, PoseWay::Move, Vec3::ONE),
            Action::Show(entity, false),
            Action::Panel(PanelId::Log, true),
            Action::PanelMove(PanelId::Log, PanelZone::LowEndSecond, 0),
            Action::PanelRail(PanelId::Log, false),
            Action::PanelShow(PanelId::Log),
            Action::PanelDetach(PanelId::Log, frame),
            Action::ResetLayout,
            Action::Maximize(true),
            Action::ToggleMaximize,
            Action::FullScreen(true),
            Action::Scroll(1.0),
            Action::SceneOpen(false),
            Action::Folder(0),
            Action::FolderBranch(1, false),
            Action::Sort(true),
            Action::ReadoutPerImage(false),
            Action::Settings(true),
            Action::Settings(false),
            Action::Window(WindowKind::Modules, true),
            Action::Module(0, false),
            Action::LogFilter(0b100, 0b1),
            Action::ClearLog,
            Action::ClearHistory,
            Action::Shortcut(0, 0, Held::Default),
            Action::Look(0.1, 0.0, 1.0),
            Action::Fly(1.0, 0.0, 0.0, 0.5),
            Action::Slide(1.0, 0.0),
            Action::CameraSpeed(8.0),
            Action::HideChosen,
            Action::HistoryGo(0),
            Action::LayoutSize(crate::ui::Edge::Left, 300.0),
            Action::DocumentOpen(2),
            Action::DocumentChoose(0),
            Action::DocumentClose(0),
            Action::Fold(2, 3, true),
            Action::ViewTool(7, 1),
            Action::FilesView(true, 96.0),
            Action::ScrollPanel(2, -1.0),
            Action::SettingsPage(crate::sample_data::PageId::Shortcuts),
            Action::CalibratorOpen(crate::calibrator::Subject::Scene(0)),
            Action::CalibratorClose(1),
            Action::CalibratorCloseAll,
            Action::CalibratorRestart(1),
            Action::CalibratorSettings(1),
            Action::CalibratorLayout(t3dd_controls::widgets::PaneLayout::SideBySide),
            Action::CalibratorShare(t3dd_controls::widgets::SplitEdge::Down, 0.25),
            Action::CalibratorChoose(1),
            Action::CalibratorToPane(1),
            Action::ConnectAi,
        ]
    }

    /// A world is asked by the actions that say so and by those alone, when the session accepts
    /// it: the rule by which what is typed is validated before the world is called is the rule of
    /// the commands. A world refused (no box to remove, one being made) validates nothing.
    #[test]
    fn a_world_is_asked_by_the_actions_that_say_so_alone() {
        let mut refused = 0;
        for (boxes, making) in [(crate::swarm::BASE_ENTITIES, false), (0, false), (0, true)] {
            for action in one_of_each_action() {
                let (mut host, mut session) = crate::test_kit::opened(boxes);
                session.editor.making = making.then_some(boxes);
                let asks = action.asks_world(&session);
                let (_, at_once) = host.play(action, false);
                if at_once.is_none() {
                    host.boundary(&mut session);
                }
                let asked = session.editor.asked_world.is_some();
                assert_eq!(asked, asks, "{action:?}, {boxes} boxes, making: {making}");
                refused += usize::from(!asked && matches!(action, Action::FewerBoxes));
            }
        }
        assert_eq!(
            refused, 2,
            "fewer boxes refused with none and while a world is made"
        );
    }

    /// An entity hidden already and hidden again changes nothing: no step, so undoing never shows
    /// it when it was hidden before.
    #[test]
    fn hiding_an_entity_hidden_already_is_no_step_and_undoing_gives_back_what_it_was() {
        let (mut host, mut session) = opened();
        let (entity, _) = first_entity(&mut session, "an entity in the world", |_| true);
        let mut play = |session: &mut crate::session::Session, action: Action| {
            played(&mut host, session, action)
        };
        let shown = |session: &mut crate::session::Session| {
            session
                .swarm
                .read(entity)
                .map(|values| values.visibility.shown)
        };
        assert_eq!(shown(&mut session), Some(true));
        play(&mut session, Action::Show(entity, false));
        assert_eq!(
            play(&mut session, Action::Show(entity, false)),
            Some(Status::Done)
        );
        assert_eq!(session.editor.history.depths(), (1, 0), "one step");
        play(&mut session, Action::Undo);
        assert_eq!(shown(&mut session), Some(true), "shown, as before the step");
        play(&mut session, Action::Redo);
        assert_eq!(shown(&mut session), Some(false));
    }

    /// More boxes never means fewer: a swarm at `editor.most_boxes` or past it (from `--swarm`)
    /// refuses; under it, the swarm grows by `editor.growth`, up to that bound.
    #[test]
    fn more_boxes_grows_by_its_setting_up_to_its_bound_and_refuses_past_it() {
        let (_turn, mut host, mut session, mut link) =
            crate::test_kit::opened_on_host(crate::swarm::BASE_ENTITIES);
        let boxes = session.swarm.swarm();
        let mut play = |session: &mut crate::session::Session, setting: (&str, u64)| {
            let (name, value) = setting;
            let words = value.to_string();
            let written = crate::test_kit::write_setting(session, &mut link, name, Some(&words));
            assert_eq!(written, Ok(()), "{name}");
            session.editor.asked_world = None;
            let code = code_of((&mut host, &mut *session), "editor.swarm.add", "{}");
            (code, session.editor.asked_world)
        };
        assert_eq!(
            play(&mut session, ("editor.most_boxes", boxes - 1)),
            (Some(codes::AT_BOUND), None),
            "past the bound: refused, never fewer boxes"
        );
        assert_eq!(
            play(&mut session, ("editor.most_boxes", boxes * 5)),
            (None, Some(boxes * 5)),
            "up to the bound"
        );
        assert_eq!(
            play(&mut session, ("editor.growth", 2)),
            (None, Some(boxes * 2)),
            "by the growth"
        );
    }

    /// What is called before a world, within the same image, is applied before it, by the same
    /// boundary, while no rule refuses it: the name, the colour and the position typed, validated
    /// as the world is called, are all kept, each a step of undo, and the world is asked after
    /// them.
    #[test]
    fn what_is_called_before_a_world_in_the_same_image_is_applied_before_it() {
        let (mut host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
        let entity = box_made(&mut host, &mut session);
        let Some(from) = session.swarm.read(entity).map(|values| values.position.at) else {
            panic!("the box made is there");
        };
        let to = from + Vec3::ONE;
        let named = NameArgs {
            entity: entity_args(entity),
            name: "Lamp".to_owned(),
        };
        assert!(host.lend("editor.entity_name.set", &named).is_none());
        for action in [
            Action::Colour(entity, [255, 0, 0]),
            Action::Move(entity, PoseWay::Move, to),
            Action::MoreBoxes,
        ] {
            let (name, refused) = host.play(action, false);
            assert!(refused.is_none(), "{name} taken");
        }
        crate::test_kit::without_time_limit(&mut host);
        assert_eq!(host.boundary(&mut session), 4, "one image applies them all");
        let codes: Vec<_> = std::iter::from_fn(|| host.answer())
            .map(|envelope| envelope.error_code())
            .collect();
        assert_eq!(codes, [None; 4], "none refused");
        assert!(
            session.editor.asked_world.is_some(),
            "the world asked after"
        );
        let Some(values) = session.swarm.read(entity) else {
            panic!("the box is there");
        };
        assert_eq!(values.position.at, to);
        let tint = [values.tint.red, values.tint.green, values.tint.blue];
        assert_eq!(tint, [255, 0, 0]);
        let mut name = String::new();
        crate::panels::write_name(&mut name, values.naming, session.names.all());
        assert_eq!(name, "Lamp");
        assert_eq!(session.editor.history.depths(), (4, 0), "a step each");
    }

    /// A world asked is refused to what comes after it within the same image, as a world being
    /// made: a second world asked, the other way, an edit of the world, all applied at the one
    /// boundary of that image. The first is the one made.
    #[test]
    fn a_world_asked_refuses_what_follows_it_in_the_same_image() {
        let (mut host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
        let boxes = session.swarm.swarm();
        let calls = [
            "editor.swarm.add",
            "editor.swarm.add",
            "editor.swarm.remove",
            "editor.entity.create",
        ];
        for name in calls {
            assert!(host.call_json(name, "{}").is_none(), "{name} taken");
        }
        crate::test_kit::without_time_limit(&mut host);
        assert_eq!(host.boundary(&mut session), 4, "one image applies them all");
        let codes: Vec<_> = std::iter::from_fn(|| host.answer())
            .map(|envelope| envelope.error_code())
            .collect();
        let refused = Some(codes::MAKING);
        assert_eq!(
            codes,
            [None, refused, refused, refused],
            "the first taken, a second, the other way and an edit refused"
        );
        assert_eq!(
            session.editor.asked_world,
            Some(boxes.saturating_mul(session.settings.editor().growth)),
            "the first is the one asked"
        );
    }

    /// A line of the wheel is `editor.wheel_rows` rows of the tree.
    #[test]
    fn a_line_of_the_wheel_scrolls_the_rows_its_setting_gives() {
        let (_turn, mut host, mut session, mut link) =
            crate::test_kit::opened_on_host(crate::swarm::BASE_ENTITIES);
        let written =
            crate::test_kit::write_setting(&mut session, &mut link, "editor.wheel_rows", Some("1"));
        assert_eq!(written, Ok(()));
        let scroll = r#"{"lines": -2.0}"#;
        assert_eq!(
            code_of((&mut host, &mut session), "editor.scroll.move", scroll),
            None
        );
        assert_eq!(session.editor.kept().tree_first, 2);
        assert_eq!(wheel_lines(2, 1.0), -2.0, "what the tree sends back");
        // The wheel turned over the tree scrolls it the rows of its setting, and the lines the
        // tree sends back are those turned.
        let rows_per_line = 10.0;
        assert_eq!(wheel_rows(-1.0, rows_per_line), 10.0);
        let rows = wheel_rows(-1.0, rows_per_line) as i64;
        assert_eq!(wheel_lines(rows, rows_per_line), -1.0);
    }

    /// A log keeps the lines `editor.log_lines` gives it, the last ones.
    #[test]
    fn a_log_keeps_the_count_of_lines_it_was_given() {
        let mut log = Log::new(8);
        let about = (LogLevel::Info, LogTopic::Shell);
        for rank in 0..10 {
            log.noted(["line", &rank.to_string(), "kept"], about);
        }
        assert_eq!(log.lines().count(), 8);
        assert_eq!(
            log.lines().next().map(|line| line.text.as_str()),
            Some("line · 2 · kept")
        );
        // Given fewer lines, it keeps the newest, in their order, and writes on after them.
        let texts =
            |log: &Log| -> Vec<String> { log.lines().map(|line| line.text.clone()).collect() };
        log.resize(3);
        assert_eq!(
            texts(&log),
            ["line · 7 · kept", "line · 8 · kept", "line · 9 · kept"]
        );
        log.noted(["line", "10", "kept"], about);
        assert_eq!(
            texts(&log).first().map(String::as_str),
            Some("line · 8 · kept")
        );
        // Given more, it keeps them all and fills the room before it drops one.
        log.resize(5);
        log.noted(["line", "11", "kept"], about);
        log.noted(["line", "12", "kept"], about);
        assert_eq!(texts(&log).len(), 5);
        assert_eq!(
            texts(&log).first().map(String::as_str),
            Some("line · 8 · kept")
        );
        assert_eq!(
            texts(&log).last().map(String::as_str),
            Some("line · 12 · kept")
        );
    }

    /// The count of lines of the log set from a terminal takes effect at once: the window gives
    /// it to the log as soon as the setting changes.
    #[test]
    fn the_lines_of_the_log_follow_their_setting_at_once() {
        let (_turn, _host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        let mut log = Log::new(LOG_ROOM);
        let written =
            crate::test_kit::write_setting(&mut session, &mut link, "editor.log_lines", Some("16"));
        assert_eq!(written, Ok(()));
        log.follow(session.settings.editor());
        assert_eq!(log.room(), 16);
    }

    /// The tree scrolled by a count of lines past any number stays within its rows.
    #[test]
    fn a_scroll_past_any_number_of_lines_stops_at_the_last_row() {
        let (mut host, mut session) = opened();
        let rows = usize::try_from(session.swarm.entities()).unwrap_or(usize::MAX);
        assert!(rows > 1, "{rows} rows");
        session.editor.kept_mut(super::Writ::for_tests()).tree_first = 1;
        played(&mut host, &mut session, Action::Scroll(-1e30));
        assert_eq!(session.editor.kept().tree_first, rows - 1);
    }

    /// Typing in a search shows the tree from its first row again only for the tree's own.
    #[test]
    fn typing_in_a_search_moves_the_tree_back_to_its_top_only_for_the_tree_s_search() {
        let (mut host, mut session) = opened();
        let Some(tree) = crate::ui::search_of(PanelId::SceneTree) else {
            panic!("the tree has a search");
        };
        for place in 0..crate::session::SEARCH_COUNT {
            session.editor.kept_mut(super::Writ::for_tests()).tree_first = 1;
            let args = FilterArgs {
                panel: t3dd_base::saturated_u32(place),
                words: "a".to_owned(),
            };
            assert!(host.lend("editor.filter.set", &args).is_none());
            host.boundary(&mut session);
            let top = place == usize::from(tree);
            assert_eq!(session.editor.kept().tree_first == 0, top, "search {place}");
        }
    }

    /// The state of the editor names the document in front: one of the project, and the calibrator
    /// when its tab is in front, as the plan of `editor.document.open` names it. Fault caught: the
    /// calibrator in front read as no document.
    #[test]
    fn the_state_names_the_calibrator_in_front() {
        let (mut host, mut session) = crate::test_kit::opened(0);
        let document = |host: &mut crate::session::Host, session: &mut crate::session::Session| {
            let answered = host.call_json("editor.state.get", "{}").or_else(|| {
                host.boundary(session);
                host.answer()
            });
            let Some(envelope) = answered else {
                panic!("editor.state.get answers");
            };
            match envelope.result_as::<EditorState>() {
                Some(state) => state.document.clone(),
                None => panic!("editor.state.get gives the state: {:?}", envelope.error),
            }
        };
        assert_eq!(document(&mut host, &mut session), "Main");
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.calibrator.open",
                r#"{"name": "idle-core"}"#
            ),
            None
        );
        assert_eq!(document(&mut host, &mut session), "calibrator");
    }

    /// The code `name` answers the arguments `json` with, sent as a terminal sends them, once
    /// applied on `session`; none when it is done.
    fn code_of(
        (host, session): (&mut crate::session::Host, &mut crate::session::Session),
        name: &str,
        json: &str,
    ) -> Option<t3dd_base::ErrorCode> {
        if let Some(refused) = host.call_json(name, json) {
            panic!("{name} {json}, refused at once: {:?}", refused.status);
        }
        assert_eq!(host.boundary(session), 1, "{name} is applied");
        let Some(envelope) = host.answer() else {
            panic!("{name} answers");
        };
        envelope.error_code()
    }

    /// The code `editor.shortcut.set` answers giving the first place of the shortcut of the action
    /// of place `rank` the keys `keys` ([`code_of`]).
    fn shortcut_code<T: TryInto<usize>>(
        host_session: (&mut crate::session::Host, &mut crate::session::Session),
        rank: T,
        keys: &str,
    ) -> Option<t3dd_base::ErrorCode> {
        let json = format!(
            r#"{{"action": "{}", "slot": 0, "keys": "{keys}"}}"#,
            name_of(rank)
        );
        code_of(host_session, "editor.shortcut.set", &json)
    }

    /// The codes `name` answers `json` with, planned by a dry run ([`dry_code_of`]) then applied
    /// ([`code_of`]): the plan refuses what the application would.
    fn codes_planned_and_applied(
        (host, session): (&mut crate::session::Host, &mut crate::session::Session),
        name: &str,
        json: &str,
    ) -> [Option<t3dd_base::ErrorCode>; 2] {
        [
            dry_code_of((&mut *host, &mut *session), name, json),
            code_of((host, session), name, json),
        ]
    }

    /// The code a dry run of the command `name` with `json` is refused with, none when its plan
    /// is made: answered at the boundary, nothing applied.
    fn dry_code_of(
        (host, session): (&mut crate::session::Host, &mut crate::session::Session),
        name: &str,
        json: &str,
    ) -> Option<t3dd_base::ErrorCode> {
        if let Some(refused) = host.dry_json(name, json) {
            return refused.error_code();
        }
        host.boundary(session);
        let Some(envelope) = host.answer() else {
            panic!("{name} answers its dry run");
        };
        envelope.error_code()
    }

    /// A part of a window open is asked by the names `editor.window.get` gives, in its plan as in
    /// its call, and waits in the order asked; a window closed, a part it has not or greyed, words
    /// that are none of its choices are refused, and nothing waits for them.
    #[test]
    fn a_part_of_a_window_is_played_by_its_name_and_refused_when_it_cannot_be() {
        use t3dd_command::{CallRequest, CallTicket, Grants};
        use t3dd_controls::widgets::{StopId, StopRole, WindowStop};
        let (mut host, mut session) = opened();
        let stop = |item: usize, role: StopRole, enabled: bool| WindowStop {
            id: StopId::new(7, item),
            role,
            rect: crate::ui::Rect::default(),
            enabled,
            scrolls: false,
        };
        let said = session.editor.windows_said.of("settings");
        said.begin("Settings", "General", &[]);
        said.part(&stop(0, StopRole::Choice, true), false, ("", "Language"));
        said.choice("English");
        said.part(&stop(1, StopRole::Button, false), false, ("", "Apply"));
        said.part(&stop(2, StopRole::Button, true), false, ("", "Shell"));
        said.guard();
        let registry = std::sync::Arc::clone(host.shared_registry());
        let wake = crate::engine_host::HostWake::new();
        let person = crate::engine_host::local_source(&registry, Grants::interface(), &wake);
        let mut person = person.unwrap_or_else(|why| panic!("{why}"));
        let get = "editor.window.get";
        let run = "editor.window.part.run";
        for (name, json, code) in [
            (get, "{}", None),
            (get, r#"{"window": "settings"}"#, None),
            (get, r#"{"window": "modules"}"#, Some(codes::UNKNOWN_NAME)),
        ] {
            // A read, answered at the boundary with nothing applied.
            assert!(host.call_json(name, json).is_none(), "{name} waits");
            host.boundary(&mut session);
            let Some(answered) = host.answer() else {
                panic!("{name} answers");
            };
            assert_eq!(answered.error_code(), code, "{name} {json}");
        }
        let unknown = Some(codes::UNKNOWN_NAME);
        for (window, part, name, text, code) in [
            ("settings", "7.0", "Language", None, None),
            ("settings", "7.0", "Language", Some("English"), None),
            ("settings", "7.0", "Language", Some("Klingon"), unknown),
            // Another part has its number since the person read its words.
            ("settings", "7.0", "Theme", None, unknown),
            ("settings", "7.1", "Apply", None, unknown),
            ("settings", "9.0", "Language", None, unknown),
            ("settings", "the button", "Language", None, unknown),
            ("modules", "7.0", "Language", None, unknown),
        ] {
            let text = text.map_or(String::new(), |text| format!(r#", "text": "{text}""#));
            let json =
                format!(r#"{{"window": "{window}", "part": "{part}", "name": "{name}"{text}}}"#);
            let planned = dry_code_of((&mut host, &mut session), run, &json);
            assert_eq!(planned, code, "{json} planned");
            // A program waits for the person, who is in front of the editor.
            let Some(held) = host.call_json(run, &json) else {
                panic!("{json}: a program plays nothing alone");
            };
            let waits = Some(t3dd_command::codes::NEEDS_CONFIRMATION);
            assert_eq!(held.error_code(), waits, "{json}");
            let ticket = person.call(&registry, CallRequest::json(run, &json));
            assert!(matches!(ticket, CallTicket::Queued(_)), "{json}");
            host.boundary(&mut session);
            let answer = person.next_answer(&registry);
            let answered = answer.as_ref().map(|answer| answer.error_code());
            assert_eq!(answered, Some(code), "{json} played");
        }
        let asked = &session.editor.windows_said.asked;
        let words: Vec<_> = asked.iter().map(|ask| ask.words.as_deref()).collect();
        assert_eq!(words, [None, Some("English")], "in the order asked");
        // The part of a setting marked `admin`: a program is refused, the person plays it.
        let guarded = r#"{"window": "settings", "part": "7.2", "name": "Shell"}"#;
        let planned = dry_code_of((&mut host, &mut session), run, guarded);
        assert_eq!(planned, Some(t3dd_command::codes::PERMISSION_DENIED));
        let ticket = person.call(&registry, CallRequest::json(run, guarded));
        assert!(matches!(ticket, CallTicket::Queued(_)));
        host.boundary(&mut session);
        let answer = person.next_answer(&registry);
        assert_eq!(answer.map(|answer| answer.error_code()), Some(None));
        assert_eq!(session.editor.windows_said.asked.len(), 3);
    }

    /// A batch asks the person for the part it plays, as a call of its own does: a program never
    /// goes round her by a group of calls. Fault caught: the check of a command left out of its
    /// step.
    #[test]
    fn a_part_played_in_a_batch_waits_for_the_person_too() {
        let (mut host, _session) = opened();
        for atomic in [true, false] {
            let steps = format!(
                r#"{{"atomic": {atomic}, "steps": [{{"name": "editor.window.part.run", "args":
                {{"window": "settings", "part": "foot.3", "name": "OK"}}}}]}}"#
            );
            let Some(held) = host.call_json(t3dd_command::RUN_BATCH, &steps) else {
                panic!("a program plays nothing alone");
            };
            let code = held.error_code();
            if atomic {
                assert_eq!(
                    code,
                    Some(t3dd_command::codes::INVALID_ARGUMENTS),
                    "no undo"
                );
            } else {
                assert_eq!(code, Some(t3dd_command::codes::NEEDS_CONFIRMATION));
            }
        }
    }

    /// A program never plays a part of a window with the rights of the person: whatever it was
    /// granted, `admin` included, the person agrees each time; the person's own call waits for
    /// nobody; a session without the class is refused.
    #[test]
    fn a_part_played_by_a_program_waits_for_the_person_each_time() {
        use t3dd_command::{Effect, Grants};
        let run = decl("editor.window.part.run");
        let Some(check) = run.gate_check else {
            panic!("the gate asks the command");
        };
        let registry = match crate::session::own_registry(60) {
            Ok(registry) => registry,
            Err(message) => panic!("{message}"),
        };
        let named = super::WindowPartArgs {
            name: Some("OK".to_owned()),
            ..super::WindowPartArgs::default()
        };
        let asks = |grants: Grants| check(&registry, &named, grants);
        let unnamed = |grants: Grants| check(&registry, &super::WindowPartArgs::default(), grants);
        assert_eq!(asks(Grants::interface()), Ok(false), "the person");
        assert_eq!(unnamed(Grants::interface()), Ok(false), "the person");
        for program in [
            Grants::NONE.grant(Effect::Control),
            Grants::NONE.grant_all().grant_admin(),
            Grants::interface().without_approve(),
        ] {
            assert_eq!(asks(program), Ok(true), "{program:?}");
            assert!(unnamed(program).is_err(), "{program:?} names the part");
        }
        assert!(asks(Grants::NONE).is_err(), "no class");
    }

    /// The name of a setting no line has is refused by the plan of a dry run as by the call; a
    /// name a line has is planned. Fault caught: a dry run that foresees a copy the call refuses.
    #[test]
    fn copying_the_name_of_a_setting_refuses_in_its_plan_what_its_call_refuses() {
        let (mut host, mut session) = opened();
        let name = "editor.setting.copy_name";
        assert_eq!(
            codes_planned_and_applied(
                (&mut host, &mut session),
                name,
                r#"{"name": "no.such.setting"}"#
            ),
            [Some(codes::SETTING_UNKNOWN); 2],
        );
        let known = r#"{"name": "general.autosave"}"#;
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), name, known),
            [None; 2]
        );
    }

    /// A handle between two zones sets its size by its command (`editor.layout.size.set`): a
    /// column in points, a share of two halves; a size out of the bounds of the chart is refused
    /// (`editor.bad_size`), by the plan of a dry run as by the application, the layout left as
    /// it was; a handle of no rank is refused at once.
    #[test]
    fn a_handle_between_two_zones_sets_its_size_by_its_command_within_its_bounds() {
        let (mut host, mut session) = opened();
        let name = "editor.layout.size.set";
        let chart = crate::theme::chart();
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                name,
                r#"{"edge": 0, "size": 400.0}"#
            ),
            None
        );
        assert_eq!(session.editor.kept().layout.sizes.left, 400.0);
        let narrow = format!(r#"{{"edge": 0, "size": {}}}"#, chart.column_least - 1.0);
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), name, &narrow),
            [Some(codes::BAD_SIZE); 2],
            "narrower than a column"
        );
        assert_eq!(
            session.editor.kept().layout.sizes.left,
            400.0,
            "left as it was"
        );
        let share = format!(r#"{{"edge": 3, "size": {}}}"#, chart.split_range.1 + 0.05);
        assert_eq!(
            code_of((&mut host, &mut session), name, &share),
            Some(codes::BAD_SIZE),
            "a share past its bound"
        );
        let within = format!(r#"{{"edge": 3, "size": {}}}"#, chart.split_range.0);
        assert_eq!(dry_code_of((&mut host, &mut session), name, &within), None);
        assert_ne!(
            session.editor.kept().layout.sizes.split,
            chart.split_range.0,
            "a dry run applies nothing"
        );
        assert_eq!(code_of((&mut host, &mut session), name, &within), None);
        assert_eq!(
            session.editor.kept().layout.sizes.split,
            chart.split_range.0
        );
        let past = format!(r#"{{"edge": {}, "size": 0.5}}"#, crate::ui::Edge::ALL.len());
        assert!(
            host.call_json(name, &past).is_some(),
            "no handle of that rank"
        );
    }

    /// The documents open, come in front and close by their commands (`editor.document.open`,
    /// `.set_chosen`, `.close`), as a terminal plays them: one opened again chooses its tab, not a
    /// second; closed, its neighbour comes in front, the last leaves the welcome; a document or a
    /// tab that is not there is refused (`editor.unknown`), by the plan of a dry run too, and
    /// nothing moves.
    #[test]
    fn the_documents_open_come_in_front_and_close_by_their_commands() {
        let (mut host, mut session) = opened();
        let shown = |session: &crate::session::Session| {
            let documents = &session.editor.kept().documents;
            (documents.count(), documents.shown())
        };
        assert_eq!(shown(&session), (1, Some(0)), "the scene, at the opening");
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.document.open",
                r#"{"document": 2}"#
            ),
            None
        );
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.document.open",
                r#"{"document": 4}"#
            ),
            None
        );
        assert_eq!(shown(&session), (3, Some(4)));
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.document.open",
                r#"{"document": 2}"#
            ),
            None
        );
        assert_eq!(
            shown(&session),
            (3, Some(2)),
            "its tab chosen, not a second"
        );
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.document.set_chosen",
                r#"{"tab": 0}"#
            ),
            None
        );
        assert_eq!(shown(&session), (3, Some(0)));
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.document.close",
                r#"{"tab": 0}"#
            ),
            None
        );
        assert_eq!(
            shown(&session),
            (2, Some(2)),
            "the one after it in its place"
        );
        // Past the documents of the project, the calibrator: the place after it is none.
        let missing = (crate::calibrator::CALIBRATOR_DOCUMENT + 1).to_string();
        let refused = [
            (
                "editor.document.open",
                format!(r#"{{"document": {missing}}}"#),
            ),
            ("editor.document.set_chosen", r#"{"tab": 2}"#.to_owned()),
            ("editor.document.close", r#"{"tab": 2}"#.to_owned()),
        ];
        for (name, json) in &refused {
            assert_eq!(
                codes_planned_and_applied((&mut host, &mut session), name, json),
                [Some(codes::UNKNOWN); 2],
                "{name}"
            );
            assert_eq!(shown(&session), (2, Some(2)), "{name}: nothing moved");
        }
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.document.close",
                r#"{"tab": 1}"#
            ),
            None
        );
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.document.close",
                r#"{"tab": 0}"#
            ),
            None
        );
        assert_eq!(shown(&session), (0, None), "the welcome");
    }

    /// A section of a panel folds and opens by its command (`editor.fold.set`), and the family of
    /// the recent documents of the welcome, past the panels; a place or a section past the last
    /// is refused at once by the bounds of the arguments; a dry run folds nothing.
    #[test]
    fn a_section_folds_and_opens_by_its_command_the_welcome_past_the_panels() {
        let (mut host, mut session) = opened();
        let name = "editor.fold.set";
        let open_at = |session: &crate::session::Session, place: usize, section: u32| {
            session.editor.kept().folds.open_at(place, section)
        };
        let properties = PanelId::Properties.rank();
        assert_eq!(
            open_at(&session, properties, 0),
            Some(true),
            "open at the opening"
        );
        let fold = format!(r#"{{"panel": {properties}, "section": 0, "open": false}}"#);
        assert_eq!(dry_code_of((&mut host, &mut session), name, &fold), None);
        assert_eq!(
            open_at(&session, properties, 0),
            Some(true),
            "a dry run folds nothing"
        );
        assert_eq!(code_of((&mut host, &mut session), name, &fold), None);
        assert_eq!(open_at(&session, properties, 0), Some(false));
        let reopen = format!(r#"{{"panel": {properties}, "section": 0, "open": true}}"#);
        assert_eq!(code_of((&mut host, &mut session), name, &reopen), None);
        assert_eq!(open_at(&session, properties, 0), Some(true));
        let welcome = crate::panels::WELCOME_FOLDS;
        let recent = format!(r#"{{"panel": {welcome}, "section": 0, "open": false}}"#);
        assert_eq!(code_of((&mut host, &mut session), name, &recent), None);
        assert_eq!(
            open_at(&session, welcome, 0),
            Some(false),
            "the recent documents folded"
        );
        for past in [
            format!(
                r#"{{"panel": {}, "section": 0, "open": false}}"#,
                welcome + 1
            ),
            format!(r#"{{"panel": {properties}, "section": 32, "open": false}}"#),
        ] {
            assert!(
                host.call_json(name, &past).is_some(),
                "{past}: refused at once"
            );
        }
    }

    /// A list of the bar over the view keeps its line by its command (`editor.view_tool.set`):
    /// the mode, a list of numbers; the speeds are the camera's, and a line or a list that is not
    /// there are refused (`editor.unknown`), by the plan of a dry run too.
    #[test]
    fn a_list_of_the_bar_over_the_view_keeps_its_line_by_its_command() {
        let (mut host, mut session) = opened();
        let name = "editor.view_tool.set";
        // The step of the grid: the eighth item of the row bar.
        let grid = 7;
        let json = |list: usize, line: usize| format!(r#"{{"list": {list}, "line": {line}}}"#);
        assert_eq!(
            code_of((&mut host, &mut session), name, &json(grid, 1)),
            None
        );
        assert_eq!(code_of((&mut host, &mut session), name, &json(0, 2)), None);
        let mut kept = crate::view_tools::ViewChoices::default();
        assert!(kept.set(grid, 1) && kept.set(0, 2));
        assert_eq!(session.editor.kept().view_tools, kept);
        for (list, line) in [(2, 0), (grid, 999), (0, 3), (1, 0)] {
            let refused = json(list, line);
            assert_eq!(
                codes_planned_and_applied((&mut host, &mut session), name, &refused),
                [Some(codes::UNKNOWN); 2],
                "{refused}"
            );
        }
        assert_eq!(session.editor.kept().view_tools, kept, "nothing moved");
    }

    /// The file browser shows its files in a grid or a list, its tiles at a side, by its command
    /// (`editor.files_view.set`); a side that is no length is refused (`editor.bad_size`).
    #[test]
    fn the_file_browser_shows_its_files_as_its_command_says() {
        let (mut host, mut session) = opened();
        let name = "editor.files_view.set";
        let seen = |session: &crate::session::Session| {
            let kept = session.editor.kept();
            (kept.files_grid, kept.files_tile)
        };
        assert_eq!(seen(&session), (false, 0.0), "a list, the chart's tiles");
        let grid = r#"{"grid": true, "tile": 96.0}"#;
        assert_eq!(code_of((&mut host, &mut session), name, grid), None);
        assert_eq!(seen(&session), (true, 96.0));
        let refused = r#"{"grid": false, "tile": -4.0}"#;
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), name, refused),
            [Some(codes::BAD_SIZE); 2]
        );
        assert_eq!(seen(&session), (true, 96.0), "nothing moved");
    }

    /// A collection is made by its command (`editor.collection.create`), which answers its rank;
    /// an empty name is refused (`editor.no_name`).
    #[test]
    fn a_collection_is_made_by_its_command_and_answers_its_rank() {
        let (mut host, mut session) = opened();
        let name = "editor.collection.create";
        for (rank, words) in ["Rocks", " Trees "].iter().enumerate() {
            let json = format!(r#"{{"name": "{words}"}}"#);
            assert!(host.call_json(name, &json).is_none(), "{words}");
            host.boundary(&mut session);
            let Some(answer) = host.answer() else {
                panic!("{name} answers");
            };
            let made = answer.result_as::<RankResult>().map(|made| made.rank);
            assert_eq!(made, u32::try_from(rank).ok(), "{words}");
        }
        assert_eq!(session.editor.kept().collections, ["Rocks", "Trees"]);
        let empty = r#"{"name": "  "}"#;
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), name, empty),
            [Some(codes::NO_NAME); 2]
        );
        assert_eq!(session.editor.kept().collections.len(), 2, "none made");
    }

    /// The fields of the panels that carry no setting of the engine keep their values by their
    /// command (`editor.field.set`): a list (another family puts its operations back on the
    /// first), a field of a file, the model, the category of the palette, the libraries, a field
    /// of a form, an axis held for an entity; a field of no such name is refused
    /// (`editor.unknown_name`), a value that does not fit (`editor.setting_refused`), an axis held
    /// for no entity (`editor.gone`), by the plan of a dry run too, and nothing moves.
    #[test]
    fn the_fields_of_the_panels_keep_their_values_by_their_command() {
        use crate::panels::{LIST_GEN_FAMILY, LIST_GEN_OPERATION};
        let (mut host, mut session) = opened();
        let name = "editor.field.set";
        let json =
            |field: &str, value: &str| format!(r#"{{"field": "{field}", "value": "{value}"}}"#);
        let fields = |session: &crate::session::Session| session.editor.kept().fields.clone();
        let mut set = |session: &mut crate::session::Session, field: &str, value: &str| {
            code_of((&mut host, session), name, &json(field, value))
        };
        assert_eq!(set(&mut session, "list.generation.operation", "1"), None);
        assert_eq!(set(&mut session, "list.generation.family", "1"), None);
        let kept = fields(&session);
        assert_eq!(kept.lists[usize::from(LIST_GEN_FAMILY)], 1);
        assert_eq!(
            kept.lists[usize::from(LIST_GEN_OPERATION)],
            0,
            "the first operation"
        );
        assert_eq!(set(&mut session, "asset.0", "1"), None);
        assert_eq!(set(&mut session, "model", "1"), None);
        assert_eq!(set(&mut session, "palette.category", "2"), None);
        assert_eq!(set(&mut session, "library.welcome.kind", "recent"), None);
        assert_eq!(set(&mut session, "library.band.kind", "3"), None);
        assert_eq!(set(&mut session, "library.band.template", "0"), None);
        let kept = fields(&session);
        assert_eq!(kept.assets[0], Some(1));
        assert_eq!((kept.model, kept.palette), (1, Some(2)));
        assert!(
            kept.libraries[1].recent,
            "the welcome on its recent documents"
        );
        assert_eq!(
            (kept.libraries[0].kind, kept.libraries[0].template),
            (3, Some(0))
        );
        assert_eq!(set(&mut session, "asset.0", "none"), None);
        assert_eq!(set(&mut session, "palette.category", "all"), None);
        assert_eq!(
            (fields(&session).assets[0], fields(&session).palette),
            (None, None)
        );
        // A field of a form: its words as the field reads them.
        let (form_fields, _) = crate::panels::form_fields(0, crate::labels::Language::English);
        let words = match form_fields[0].kind {
            t3dd_controls::widgets::FormKind::Switch => "true",
            t3dd_controls::widgets::FormKind::Number(_) => "2",
            t3dd_controls::widgets::FormKind::Text(..) => "a castle",
            t3dd_controls::widgets::FormKind::Colour => "#102030",
            t3dd_controls::widgets::FormKind::Span(..) => "1 2",
        };
        assert_eq!(set(&mut session, "form.0.0", words), None);
        assert_eq!(fields(&session).forms, [(0, 0, words.to_owned())]);
        // An axis held, for the box made.
        assert_eq!(
            code_of((&mut host, &mut session), "editor.entity.create", "{}"),
            None
        );
        let entity = chosen(&session);
        let raw = entity_args(entity);
        let held = format!(
            r#"{{"field": "axis_held.1", "value": "true", "entity_index": {}, "entity_generation": {}}}"#,
            raw.index, raw.generation
        );
        assert_eq!(code_of((&mut host, &mut session), name, &held), None);
        assert_eq!(fields(&session).held_axes, [(entity, [false, true, false])]);
        let before = fields(&session);
        for (field, value, code) in [
            ("list.nothing", "0", codes::UNKNOWN_NAME),
            ("nothing", "0", codes::UNKNOWN_NAME),
            ("list.game_setup.view", "99", codes::SETTING_REFUSED),
            ("model", "x", codes::SETTING_REFUSED),
            ("library.welcome.template", "999", codes::SETTING_REFUSED),
            ("axis_held.1", "true", codes::GONE),
        ] {
            let refused = json(field, value);
            assert_eq!(
                dry_code_of((&mut host, &mut session), name, &refused),
                Some(code),
                "{field} {value}, planned"
            );
            assert_eq!(
                code_of((&mut host, &mut session), name, &refused),
                Some(code),
                "{field} {value}"
            );
        }
        assert_eq!(fields(&session), before, "nothing moved");
    }

    /// Any panel scrolls by its command (`editor.scroll.move` with its number), no higher than its
    /// top, and the column of the folders of the file browser past the panels; without a panel,
    /// or the tree's, the tree of the scene by its rows, as before; a place past the last is
    /// refused (`editor.unknown`), by the plan of a dry run too.
    #[test]
    fn a_panel_scrolls_by_its_command_no_higher_than_its_top() {
        let (mut host, mut session) = opened();
        let name = "editor.scroll.move";
        let properties = PanelId::Properties.rank();
        let at =
            |session: &crate::session::Session, place: usize| session.editor.kept().scrolls[place];
        let down = format!(r#"{{"lines": -3.0, "panel": {properties}}}"#);
        assert_eq!(dry_code_of((&mut host, &mut session), name, &down), None);
        assert_eq!(at(&session, properties), 0.0, "a dry run scrolls nothing");
        assert_eq!(code_of((&mut host, &mut session), name, &down), None);
        assert_eq!(at(&session, properties), 3.0);
        let up = format!(r#"{{"lines": 5.0, "panel": {properties}}}"#);
        assert_eq!(code_of((&mut host, &mut session), name, &up), None);
        assert_eq!(at(&session, properties), 0.0, "no higher than its top");
        let folders = crate::session::FOLDERS_SCROLL;
        let column = format!(r#"{{"lines": -2.0, "panel": {folders}}}"#);
        assert_eq!(code_of((&mut host, &mut session), name, &column), None);
        assert_eq!(at(&session, folders), 2.0);
        // The tree of the scene, named or not, by its rows: its first row, of a scene that has
        // entities enough, moves; the places kept for the panels do not.
        let tree = PanelId::SceneTree.rank();
        assert_eq!(at(&session, tree), 0.0);
        let past = format!(
            r#"{{"lines": -1.0, "panel": {}}}"#,
            crate::session::SCROLL_PLACES
        );
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), name, &past),
            [Some(codes::UNKNOWN); 2]
        );
    }

    /// The window of settings opens by its command on a page, a search, a line
    /// (`editor.settings.open {page?, search?, name?}`), each ask counted once; without an
    /// argument, it opens as it is; a page or a line no setting has is refused
    /// (`editor.unknown_name`), by the plan of a dry run too, and nothing is asked.
    #[test]
    fn the_window_of_settings_opens_on_a_page_a_search_or_a_line_by_its_command() {
        use crate::sample_data::PageId;
        let (mut host, mut session) = opened();
        let name = "editor.settings.open";
        let view = |session: &crate::session::Session| session.editor.kept().settings_view.clone();
        assert_eq!(code_of((&mut host, &mut session), name, "{}"), None);
        assert!(session.editor.kept().settings_open);
        assert_eq!(view(&session).asked, 0, "nothing asked but to open");
        let page = format!(
            r#"{{"page": "{}"}}"#,
            crate::config::page_name(PageId::Shortcuts)
        );
        assert_eq!(code_of((&mut host, &mut session), name, &page), None);
        assert_eq!(
            (view(&session).page, view(&session).asked),
            (Some(PageId::Shortcuts), 1)
        );
        let line = r#"{"name": "general.autosave", "search": "count"}"#;
        assert_eq!(code_of((&mut host, &mut session), name, line), None);
        let asked = view(&session);
        assert_eq!(
            (
                asked.page,
                asked.search.as_deref(),
                asked.name.as_deref(),
                asked.asked
            ),
            (None, Some("count"), Some("general.autosave"), 2)
        );
        for refused in [r#"{"page": "no_page"}"#, r#"{"name": "no.setting"}"#] {
            assert_eq!(
                codes_planned_and_applied((&mut host, &mut session), name, refused),
                [Some(codes::UNKNOWN_NAME); 2],
                "{refused}"
            );
        }
        assert_eq!(view(&session), asked, "nothing asked");
    }

    /// The interior parity (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.10, `009-editeur`):
    /// every binding of the interface names a command the registry holds, by the constant of
    /// its command (`REF`): each row of the menus of the system, each key and each action a key
    /// plays, each kind of action (the buttons, the bars of the view, the menus of a right click,
    /// the chooser of the project, the gestures), paused or not. A reference to no command is
    /// refused (the fault posed).
    #[test]
    fn every_row_key_and_button_names_a_command_of_the_registry() {
        let (host, _session) = opened();
        let mut actions: Vec<Action> = one_of_each_action();
        let mut listed = [false; ACTION_KINDS];
        for action in &actions {
            listed[kind_rank(*action)] = true;
        }
        for (rank, listed) in listed.into_iter().enumerate() {
            assert!(listed, "the kind of action of rank {rank} is listed");
        }
        actions.extend(BOUND);
        actions.extend(KEYS.iter().map(|(_, action, _)| *action));
        fn rows(lines: &[crate::shell::Line], into: &mut Vec<Action>) {
            for line in lines {
                if let crate::shell::Row::Sub(sub) = line.row {
                    rows(sub, into);
                }
                into.extend(line.row.action());
            }
        }
        for (_, lines) in crate::shell::MENUS {
            rows(lines, &mut actions);
        }
        for action in actions {
            for paused in [false, true] {
                let name = action.with_args(paused, |name, _| name);
                assert!(
                    host.resolves(name),
                    "{action:?} names {name}, which the registry holds"
                );
            }
        }
        assert!(
            !host.resolves("editor.no_such.command"),
            "a reference to no command"
        );
    }

    /// Each action a key plays has a name of its own (PIL-1), that of its command and a variant
    /// where two play the same, which names it back; the file of the shortcuts writes it.
    #[test]
    fn each_action_a_key_plays_is_named_by_its_command_once() {
        let mut seen = std::collections::BTreeSet::new();
        for (rank, action) in BOUND.into_iter().enumerate() {
            let Some(name) = binding_name(rank) else {
                panic!("{action:?} is named");
            };
            assert!(
                name.starts_with(action.with_args(false, |name, _| name)),
                "{name}: its command's"
            );
            assert_eq!(binding_rank(name), Some(rank), "{name} names it back");
            assert!(seen.insert(name), "{name}: one action");
        }
        assert_eq!(binding_rank("editor.camera.step:sideways"), None);
        let mut shortcuts = Shortcuts::new();
        let Some(undo) = bound_rank(Action::Undo) else {
            panic!("a key plays undo");
        };
        assert!(shortcuts.set(BOUND[undo], 1, Held::Given(None)));
        assert!(shortcuts.written().contains("place editor.edit.undo 1"));
    }

    /// The name of the action of place `rank` among those a key plays, as `editor.shortcut.set`
    /// takes it.
    fn name_of<T: TryInto<usize>>(rank: T) -> String {
        rank.try_into()
            .ok()
            .and_then(binding_name)
            .unwrap_or_default()
            .to_owned()
    }

    /// Every place that scrolls keeps how far it is scrolled by the same command
    /// (`editor.scroll.move {panel}`), each apart from the others: every panel but the tree of
    /// the scene (its rows), the column of the folders of the file browser, the library of the
    /// welcome.
    #[test]
    fn every_place_that_scrolls_keeps_its_own_scroll_by_the_command() {
        let (mut host, mut session) = opened();
        let tree = PanelId::SceneTree.rank();
        for place in (0..crate::session::SCROLL_PLACES).filter(|place| *place != tree) {
            let lines = place as f32 + 1.0;
            let json = format!(r#"{{"lines": -{lines}, "panel": {place}}}"#);
            assert_eq!(
                code_of((&mut host, &mut session), "editor.scroll.move", &json),
                None
            );
        }
        let kept = session.editor.kept().scrolls;
        for (place, at) in kept.iter().enumerate() {
            let wanted = if place == tree {
                0.0
            } else {
                place as f32 + 1.0
            };
            assert_eq!(*at, wanted, "the place {place}");
        }
    }

    /// A project is opened by its command (`editor.project.open`): it comes first among the
    /// projects opened, once, and is asked to be read; a folder not named is refused
    /// (`editor.no_name`), by the plan of a dry run too; a folder that is no project is refused
    /// when it is read, off the images, with what the system says.
    #[test]
    fn a_project_is_opened_by_its_command_and_a_folder_that_is_no_project_is_refused() {
        use crate::test_kit::WHOLE_WALK;
        let (mut host, mut session) = opened();
        let name = "editor.project.open";
        let test_folder = crate::test_kit::HostTestFolder::new(None);
        let folder = test_folder.project();
        let json = format!(r#"{{"folder": "{}"}}"#, folder.display());
        assert_eq!(code_of((&mut host, &mut session), name, &json), None);
        assert_eq!(
            code_of((&mut host, &mut session), name, &json),
            Some(codes::CHANGING_PROJECT),
            "one at a time"
        );
        let kept = session.editor.kept();
        let opened = folder.display().to_string();
        assert_eq!(kept.project.as_deref(), Some(opened.as_str()));
        assert_eq!(kept.project_asked, 1);
        assert!(
            kept.recent_projects.is_empty(),
            "not read yet: no recent project"
        );
        // Asked, not read yet: what the browser chose in the project before stays.
        session
            .editor
            .kept_mut(crate::command::Writ::for_tests())
            .folder = Some(0);
        // Said read by any but the window, which read nothing: refused, planned or applied.
        let read = format!(r#"{{"folder": "{}", "opened": true}}"#, folder.display());
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), name, &read),
            [Some(codes::NOT_READ); 2]
        );
        assert_eq!(session.editor.kept().folder, Some(0), "nothing reset");
        // Read by the window: it says it, and it comes first among the projects opened, once;
        // the folder chosen in the browser of the project before goes with it. Said again, it is
        // refused: the window said it once.
        // A second folder asked, read before the boundary applied the call of the first: both
        // are taken, each once.
        let other = "/another/project".to_owned();
        session.editor.note_project_read(opened.clone());
        session.editor.note_project_read(other.clone());
        assert_eq!(code_of((&mut host, &mut session), name, &read), None);
        let read_other = format!(r#"{{"folder": "{other}", "opened": true}}"#);
        assert_eq!(code_of((&mut host, &mut session), name, &read_other), None);
        session
            .editor
            .kept_mut(crate::command::Writ::for_tests())
            .recent_projects
            .retain(|known| *known != other);
        assert_eq!(
            code_of((&mut host, &mut session), name, &read),
            Some(codes::NOT_READ)
        );
        let kept = session.editor.kept();
        assert_eq!(kept.recent_projects, [opened], "once, the most recent");
        assert_eq!(kept.project_asked, 1, "nothing asked again");
        assert_eq!(kept.folder, None);
        let none = r#"{"folder": "  "}"#;
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), name, none),
            [Some(codes::NO_NAME); 2]
        );
        assert_eq!(session.editor.kept().project_asked, 1, "nothing asked");
        // Read off the images: a folder that can be read is a project; a file, or a folder
        // that is not there, is refused with what the system says.
        assert!(crate::panels::project_found(&folder, WHOLE_WALK).is_ok());
        let file = folder.join("not-a-project.txt");
        assert!(std::fs::write(&file, "a file").is_ok());
        let refused = crate::panels::project_found(&file, WHOLE_WALK);
        let Err(why) = refused else {
            panic!("a file is no project");
        };
        let why = t3dd_engine::error_text(&why);
        assert!(why.contains(&file.display().to_string()), "{why}");
        assert!(crate::panels::project_found(&folder.join("no-such-folder"), WHOLE_WALK).is_err());
    }

    /// A project is made by its command: nothing is written on the thread that plays it; what is to
    /// be made is kept for the reader of the folder, which makes it whole, with its files for git, and
    /// finds its first scene. Refused, planned or applied, before anything is written: a name no
    /// system takes, a template there is not, the project shown. Made a second time, its folder is
    /// refused as it stands. Faults posed: the folder written by the command → an image waits for the
    /// disk; the project shown taken → its files written over.
    #[test]
    fn a_project_is_made_by_its_command_whole_and_never_over_another() {
        use crate::test_kit::WHOLE_WALK;
        use t3dd_project_settings::{FIRST_SCENE, codes as project};
        const NAME: &str = "editor.project.create";
        let (mut host, mut session) = opened();
        let place = crate::test_kit::HostTestFolder::new(None);
        let parent = place.project();
        let shown = parent.join("Shown");
        session.editor.scene.in_project(shown.clone());
        let served = shown.display().to_string();
        session.editor.change.serves(served, false);
        let asks = |name: &str, more: &str| {
            let folder = parent.display();
            format!(r#"{{"name": "{name}", "folder": "{folder}"{more}}}"#)
        };
        for (json, code) in [
            (asks("", ""), project::NAME_INVALID),
            (asks("CON", ""), project::NAME_INVALID),
            (asks("a/b", ""), project::NAME_INVALID),
            (
                asks("Castle", r#", "template": "race""#),
                codes::UNKNOWN_NAME,
            ),
            (asks("Shown", ""), project::ALREADY_EXISTS),
        ] {
            assert_eq!(
                codes_planned_and_applied((&mut host, &mut session), NAME, &json),
                [Some(code); 2],
                "{json}"
            );
            assert_eq!(session.editor.make_asked, None, "{json}");
        }
        let json = asks("Castle", r#", "tab": true"#);
        assert_eq!(code_of((&mut host, &mut session), NAME, &json), None);
        let folder = parent.join("Castle");
        assert!(!folder.exists(), "no disk on the thread of the images");
        let Some(make) = session.editor.make_asked.take() else {
            panic!("kept to be made");
        };
        let named = folder.display().to_string();
        assert!(make.is_at(&named) && session.editor.change.reads(&named));
        assert_eq!(make.make().map_err(|refused| refused.code), Ok(()));
        let found = crate::panels::project_found(&folder, WHOLE_WALK);
        let scenes = found.map(|found| found.scenes).unwrap_or_default();
        assert_eq!(scenes.len(), 1);
        assert_eq!(scenes[0].path, FIRST_SCENE);
        for file in [".gitignore", ".gitattributes", "settings/project.toml"] {
            assert!(folder.join(file).is_file(), "{file}");
        }
        assert_eq!(
            make.make().map_err(|refused| refused.code),
            Err(project::ALREADY_EXISTS)
        );
    }

    /// A program goes the whole way by commands: it finds a project opened before, closes the one
    /// open, reads that none is, shows a folder and forgets it. Faults posed: a project closed listed
    /// as open → a program edits a scene that is gone; a scene not saved closed without a word; a
    /// folder nobody opened shown by the system → any folder of the machine asked by a program.
    #[test]
    fn a_program_lists_closes_shows_and_forgets_projects_by_commands_alone() {
        const CASTLE: &str = r#"{"folder": "/work/Castle"}"#;
        const FOREST: &str = r#"{"folder": "/work/Forest"}"#;
        let (mut host, mut session) = opened();
        let castle = std::path::PathBuf::from("/work/Castle");
        session.editor.scene.in_project(castle.clone());
        session
            .editor
            .change
            .serves(castle.display().to_string(), false);
        session
            .editor
            .kept_mut(crate::command::Writ::for_tests())
            .recent_projects = ["/work/Castle", "/work/Forest"].map(str::to_owned).into();
        let listed = |session: &mut crate::session::Session, host: &mut crate::session::Host| {
            let args = r#"{"search": "WORK"}"#;
            let answer = host.call_json("editor.project.list", args).or_else(|| {
                host.boundary(session);
                host.answer()
            });
            let written = answer.map(|answer| answer.to_json(host.shared_registry()));
            let read: serde_json::Value =
                serde_json::from_str(&written.unwrap_or_default()).unwrap_or_default();
            let projects = read["result"]["projects"].as_array().cloned();
            projects
                .unwrap_or_default()
                .iter()
                .map(|project| (project["name"].to_string(), project["open"] == true))
                .collect::<Vec<_>>()
        };
        let both = |open| {
            vec![
                (r#""Castle""#.to_owned(), open),
                (r#""Forest""#.to_owned(), false),
            ]
        };
        assert_eq!(listed(&mut session, &mut host), both(true));
        let close = "editor.project.close";
        assert_eq!(
            code_of((&mut host, &mut session), "editor.entity.create", "{}"),
            None
        );
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), close, "{}"),
            [Some(codes::UNSAVED); 2]
        );
        let forgets = r#"{"discard": true}"#;
        assert_eq!(code_of((&mut host, &mut session), close, forgets), None);
        assert_eq!(
            code_of((&mut host, &mut session), close, forgets),
            Some(codes::CHANGING_PROJECT),
            "one at a time"
        );
        session.editor.change.engine_stopped();
        session.editor.change.close();
        assert_eq!(listed(&mut session, &mut host), both(false), "none open");
        assert_eq!(
            code_of((&mut host, &mut session), close, "{}"),
            Some(codes::NO_PROJECT)
        );
        let show = "editor.project.open_files";
        assert_eq!(code_of((&mut host, &mut session), show, FOREST), None);
        let asked = session.editor.files_asked.take();
        assert_eq!(asked.as_deref(), Some("/work/Forest"));
        let unknown = r#"{"folder": "/work/Elsewhere"}"#;
        assert_eq!(
            code_of((&mut host, &mut session), show, unknown),
            Some(codes::UNKNOWN_NAME)
        );
        let forget = "editor.recent_project.remove";
        assert_eq!(code_of((&mut host, &mut session), forget, CASTLE), None);
        assert_eq!(session.editor.kept().recent_projects, ["/work/Forest"]);
    }

    /// Another project closes the scene: refused with changes not saved, by the plan too, unless they
    /// are forgotten; its answer is `pending` and names the command that says its end. The project
    /// open is read again without a change, unless no engine serves it. Faults posed: no check of the
    /// scene → its changes lost without a word; `done` answered → a program believes the project
    /// open before it is; a second change taken meanwhile → the first one lost.
    #[test]
    fn another_project_asks_for_the_scene_and_says_where_its_end_is_read() {
        use crate::project_change::ChangeStep;
        const NAME: &str = "editor.project.open";
        let (mut host, mut session) = opened();
        let open = std::path::PathBuf::from("/work/Castle");
        session.editor.scene.in_project(open.clone());
        let served = open.display().to_string();
        session.editor.change.serves(served, false);
        assert_eq!(
            code_of((&mut host, &mut session), "editor.entity.create", "{}"),
            None
        );
        let same = r#"{"folder": "/work/Forest/../Castle"}"#;
        assert_eq!(code_of((&mut host, &mut session), NAME, same), None);
        assert_eq!(
            session.editor.change.step(),
            ChangeStep::Ready,
            "read again"
        );
        let other = r#"{"folder": "/work/Forest"}"#;
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), NAME, other),
            [Some(codes::UNSAVED); 2]
        );
        let forgets = r#"{"folder": "/work/Forest", "discard": true}"#;
        assert!(host.call_json(NAME, forgets).is_none(), "it waits");
        host.boundary(&mut session);
        let Some(answer) = host.answer() else {
            panic!("{NAME} answers");
        };
        assert_eq!(answer.status, Status::Pending);
        assert_eq!(answer.after_pending, Some("editor.project.get_change"));
        // The number its reader is given is the one of the change it reads, written the same.
        let json = |host: &crate::session::Host, envelope: &t3dd_command::Envelope| {
            let written = envelope.to_json(host.shared_registry());
            serde_json::from_str::<serde_json::Value>(&written).unwrap_or_default()
        };
        let begun = json(&host, &answer);
        const READ: &str = "editor.project.get_change";
        let read = host.call_json(READ, "{}").or_else(|| {
            host.boundary(&mut session);
            host.answer()
        });
        let read = read.map(|read| json(&host, &read)).unwrap_or_default();
        assert_eq!(
            read["result"]["invocation"], begun["hint_args"]["invocation"],
            "{read}"
        );
        assert_eq!(session.editor.change.step(), ChangeStep::Reading);
        let point = session.editor.history.point();
        assert!(
            session.editor.change.admits(true, point),
            "those it forgets"
        );
        assert_eq!(
            codes_planned_and_applied((&mut host, &mut session), NAME, forgets),
            [Some(codes::CHANGING_PROJECT); 2],
            "one change at a time"
        );
        session.editor.change.fail("no".to_owned().into());
        session.editor.change.engine_stopped();
        let retried = r#"{"folder": "/work/Castle", "discard": true}"#;
        assert_eq!(code_of((&mut host, &mut session), NAME, retried), None);
        assert_eq!(
            session.editor.change.step(),
            ChangeStep::Reading,
            "without an engine, the same project is a change too"
        );
    }

    /// Every code a command of the step 2 refuses with is declared by it (`errors(...)`): the
    /// record of a call keeps its rank, never the marker of no code; each case played answers
    /// the code its declaration names.
    #[test]
    fn every_code_the_new_commands_refuse_with_is_declared() {
        let (mut host, mut session) = opened();
        let cases: [(&str, &str, t3dd_base::ErrorCode); 12] = [
            (
                "editor.layout.size.set",
                r#"{"edge": 0, "size": 1.0}"#,
                codes::BAD_SIZE,
            ),
            (
                "editor.document.open",
                r#"{"document": 999}"#,
                codes::UNKNOWN,
            ),
            (
                "editor.document.set_chosen",
                r#"{"tab": 9}"#,
                codes::UNKNOWN,
            ),
            ("editor.document.close", r#"{"tab": 9}"#, codes::UNKNOWN),
            (
                "editor.view_tool.set",
                r#"{"list": 0, "line": 99}"#,
                codes::UNKNOWN,
            ),
            (
                "editor.files_view.set",
                r#"{"grid": true, "tile": -1.0}"#,
                codes::BAD_SIZE,
            ),
            (
                "editor.field.set",
                r#"{"field": "nothing", "value": "1"}"#,
                codes::UNKNOWN_NAME,
            ),
            (
                "editor.field.set",
                r#"{"field": "model", "value": "x"}"#,
                codes::SETTING_REFUSED,
            ),
            ("editor.project.open", r#"{"folder": " "}"#, codes::NO_NAME),
            (
                "editor.collection.create",
                r#"{"name": " "}"#,
                codes::NO_NAME,
            ),
            (
                "editor.settings.open",
                r#"{"page": "nothing"}"#,
                codes::UNKNOWN_NAME,
            ),
            (
                "editor.shortcut.set",
                r#"{"action": "nothing", "slot": 0, "keys": ""}"#,
                codes::UNKNOWN_NAME,
            ),
        ];
        for (name, json, code) in cases {
            assert_eq!(
                code_of((&mut host, &mut session), name, json),
                Some(code),
                "{name}"
            );
            assert!(
                decl(name).errors.iter().any(|declared| **declared == code),
                "{name} declares {code:?}"
            );
        }
        for (name, code) in [
            ("editor.field.set", codes::GONE),
            ("editor.scroll.move", codes::UNKNOWN),
            ("editor.scroll.move", codes::BAD_SIZE),
            ("editor.fold.set", codes::UNKNOWN),
            ("editor.layout.size.set", codes::UNKNOWN),
        ] {
            assert!(
                decl(name).errors.iter().any(|declared| **declared == code),
                "{name} declares {code:?}"
            );
        }
    }

    /// A size past its most is refused (`editor.bad_size`), never kept: a column wider than
    /// `editor.chart.column_most`, tiles larger than `controls.look.tile_most`, a size as large as
    /// a float holds (which overflowed the pixels of the zones before).
    #[test]
    fn a_size_past_its_most_is_refused_and_never_overflows() {
        let (mut host, mut session) = opened();
        let most = crate::theme::chart().column_most;
        for size in [most + 1.0, 1e30] {
            let json = format!(r#"{{"edge": 0, "size": {size}}}"#);
            assert_eq!(
                code_of((&mut host, &mut session), "editor.layout.size.set", &json),
                Some(codes::BAD_SIZE),
                "{size}"
            );
        }
        let within = format!(r#"{{"edge": 0, "size": {most}}}"#);
        assert_eq!(
            code_of((&mut host, &mut session), "editor.layout.size.set", &within),
            None
        );
        let tile_most = t3dd_controls::settings::LookValues::default().tile_most;
        for tile in [tile_most + 1.0, 1e30] {
            let json = format!(r#"{{"grid": true, "tile": {tile}}}"#);
            assert_eq!(
                code_of((&mut host, &mut session), "editor.files_view.set", &json),
                Some(codes::BAD_SIZE),
                "{tile}"
            );
        }
        let json = format!(r#"{{"grid": true, "tile": {tile_most}}}"#);
        assert_eq!(
            code_of((&mut host, &mut session), "editor.files_view.set", &json),
            None
        );
    }

    /// A place scrolled past its end stops there (the end its content was last laid with,
    /// `Editor::scroll_ends`): fifty notches down a log of five lines more than it shows keep it
    /// at five, and one notch up brings it to four at once; a count as large as a float holds
    /// keeps it within its end too.
    #[test]
    fn a_place_scrolled_past_its_end_stops_there_and_comes_back_at_once() {
        let (mut host, mut session) = opened();
        let log = PanelId::Log.rank();
        session.editor.scroll_ends[log] = 5.0;
        let name = "editor.scroll.move";
        let mut scroll = |session: &mut crate::session::Session, lines: f32| {
            let json = format!(r#"{{"lines": {lines}, "panel": {log}}}"#);
            assert_eq!(code_of((&mut host, session), name, &json), None, "{lines}");
            session.editor.kept().scrolls[log]
        };
        assert_eq!(scroll(&mut session, -50.0), 5.0, "stopped at its end");
        assert_eq!(scroll(&mut session, 1.0), 4.0, "back at once");
        assert_eq!(scroll(&mut session, -1e30), 5.0);
        assert_eq!(scroll(&mut session, 1e30), 0.0, "its top");
        // Its end not known (its lines not all laid, or not drawn yet): kept no further down
        // than `editor.scroll_unknown_most`, never at a count it would take as long to come back
        // from.
        session.editor.scroll_ends[log] = f32::INFINITY;
        let most = session.settings.editor().scroll_unknown_most;
        assert_eq!(scroll(&mut session, -1e30), most, "an end not known");
        assert_eq!(scroll(&mut session, 1.0), most - 1.0, "back at once");
        // Kept past an end known since (a burst of the wheel while it was not known, a section
        // folded): a notch up goes from where it is shown, its end, as the window shows it.
        session.editor.scroll_ends[log] = 10.0;
        session
            .editor
            .kept_mut(crate::command::Writ::for_tests())
            .scrolls[log] = 20.0;
        assert_eq!(
            scroll(&mut session, 1.0),
            9.0,
            "a notch up from the end shown"
        );
        assert_eq!(
            crate::session::scrolled(20.0, 1.0, (10.0, most)),
            9.0,
            "the window's rule, the same"
        );
    }

    /// A way of the flight is never given a sign at no place it is read by (`.`, `;`, `/`, `-`,
    /// `[`): it would never fly. A letter, a digit, the comma and a key of a name are taken.
    #[test]
    fn a_way_of_the_flight_is_never_given_a_sign_it_cannot_read_by_its_place() {
        use crate::settings::BoostKey;
        use t3dd_controls::widgets::{Key, Mods};

        let back = FLY_WAYS[1].1;
        let alone = |key| (key, Mods::NONE);
        for sign in ['.', ';', '/', '-', '['] {
            assert!(
                !may_hold(back, alone(Key::Letter(sign)), BoostKey::Shift),
                "{sign}"
            );
        }
        for key in [
            Key::Letter('j'),
            Key::Letter('7'),
            Key::Letter(','),
            Key::Up,
            Key::Space,
        ] {
            assert!(may_hold(back, alone(key), BoostKey::Shift), "{key:?}");
        }
        assert!(
            may_hold(Action::Undo, alone(Key::Letter('.')), BoostKey::Shift),
            "the rule is the flight's alone"
        );
    }

    /// The plan of `editor.shortcut.set` judges as the call judges, by one rule: keys with their
    /// default, keys no press makes, keys a row of the menus of the system keeps, a way of the
    /// flight given Command or the key of the boost, are refused by the dry run with the code the
    /// call answers; a place given its keys by default is planned as such.
    #[test]
    fn the_plan_of_a_shortcut_refuses_what_the_call_refuses() {
        let (mut host, mut session) = opened();
        let name = "editor.shortcut.set";
        let undo = binding_name(bound_rank(Action::Undo).unwrap_or(usize::MAX)).unwrap_or_default();
        let back =
            binding_name(bound_rank(FLY_WAYS[1].1).unwrap_or(usize::MAX)).unwrap_or_default();
        let json = |action: &str, keys: &str, default: bool| {
            format!(
                r#"{{"action": "{action}", "slot": 0, "keys": "{keys}", "default": {default}}}"#
            )
        };
        for refused in [
            json(undo, "⌘J", true),
            json(undo, "⌘⌘?!", false),
            json(undo, "⌘X", false),
            json(back, "⌘↑", false),
            json(back, "⇧↑", false),
            json(back, ".", false),
            // Keys taken from a place that holds them by default in no profile, or none said.
            format!(r#"{{"action": "{undo}", "slot": 0, "keys": "⌘U", "taken": true}}"#),
            format!(r#"{{"action": "{undo}", "slot": 0, "taken": true}}"#),
        ] {
            let planned = dry_code_of((&mut host, &mut session), name, &refused);
            assert_eq!(planned, Some(codes::BAD_KEYS), "{refused}, planned");
            assert_eq!(
                code_of((&mut host, &mut session), name, &refused),
                planned,
                "{refused}"
            );
        }
        assert_eq!(
            dry_code_of((&mut host, &mut session), name, &json(undo, "", true)),
            None
        );
    }

    /// The projects opened and the collections are kept within their settings: past
    /// `editor.recent_projects_most`, the oldest project is forgotten; past
    /// `editor.collections_most`, a collection is refused (`editor.full`).
    #[test]
    fn the_projects_opened_and_the_collections_are_kept_within_their_most() {
        let (mut host, mut session) = opened();
        let editor = session.settings.editor().clone();
        let most_projects = session.recent_projects_most();
        for rank in 0..=most_projects {
            let folder = format!("/project/{rank}");
            let json = format!(r#"{{"folder": "{folder}", "opened": true}}"#);
            session.editor.note_project_read(folder);
            assert_eq!(
                code_of((&mut host, &mut session), "editor.project.open", &json),
                None
            );
        }
        let recent = &session.editor.kept().recent_projects;
        assert_eq!(recent.len(), most_projects);
        assert_eq!(
            recent[0],
            format!("/project/{most_projects}"),
            "the most recent first"
        );
        let most_collections = usize::try_from(editor.collections_most).unwrap_or(usize::MAX);
        for rank in 0..most_collections {
            let json = format!(r#"{{"name": "c{rank}"}}"#);
            assert_eq!(
                code_of((&mut host, &mut session), "editor.collection.create", &json),
                None
            );
        }
        // One more: refused, planned or applied, the one rule of both.
        assert_eq!(
            codes_planned_and_applied(
                (&mut host, &mut session),
                "editor.collection.create",
                r#"{"name": "one more"}"#
            ),
            [Some(codes::FULL); 2]
        );
        assert!(
            decl("editor.collection.create")
                .errors
                .iter()
                .any(|declared| **declared == codes::FULL)
        );
        assert_eq!(session.editor.kept().collections.len(), most_collections);
    }

    /// An entity removed lets go of its axes held, and its remove undone holds them again, under
    /// its new handle; a remove of an entity neither chosen nor holding an axis writes nothing kept.
    #[test]
    fn a_remove_undone_gives_back_the_axes_the_entity_held() {
        let (mut host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
        assert_eq!(
            code_of((&mut host, &mut session), "editor.entity.create", "{}"),
            None
        );
        let entity = chosen(&session);
        let args = entity_args(entity);
        let hold = format!(
            r#"{{"field": "axis_held.1", "value": "true", "entity_index": {}, "entity_generation": {}}}"#,
            args.index, args.generation
        );
        assert_eq!(
            code_of((&mut host, &mut session), "editor.field.set", &hold),
            None
        );
        assert_eq!(
            code_of((&mut host, &mut session), "editor.entity.remove", "{}"),
            None
        );
        assert!(session.editor.kept().fields.held_axes.is_empty(), "let go");
        assert_eq!(
            code_of((&mut host, &mut session), "editor.edit.undo", "{}"),
            None
        );
        let kept = session.editor.kept();
        let Some(again) = kept.selection.lead() else {
            panic!("made again, chosen");
        };
        assert_eq!(
            kept.fields.held_axes,
            [(again, [false, true, false])],
            "held again under its new handle"
        );
        // An entity neither chosen nor holding an axis: nothing kept is written for it.
        let mut editor = crate::session::Editor::new(crate::history::DEPTH);
        let before = editor.kept_version();
        let axes = commands::forget_entity(&mut editor, entity);
        assert_eq!((axes, editor.kept_version()), (Default::default(), before));
    }

    /// Every example of every command of the editor is accepted, planned then applied: an example
    /// a terminal copies does what it says. Each is played on a session just opened where what an
    /// example acts on is there: a swarm of the first size, an entity made and chosen (an edit
    /// to undo), that edit undone before a redo, the project the examples name opened. Two switches
    /// turn what the engine has not yet (request 265): theirs are refused, by that very code.
    #[test]
    fn every_example_of_the_commands_of_the_editor_is_accepted() {
        let mut refused = Vec::new();
        for decl in commands::SET.commands {
            for example in decl.examples {
                let (mut host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
                let undone: &[&str] = if decl.name == "editor.edit.redo" {
                    &["editor.edit.undo"]
                } else {
                    &[]
                };
                // A project opened, the one the examples name.
                if let Ok(Some(folder)) =
                    std::path::absolute("Games/Castle").map(|path| path.to_str().map(str::to_owned))
                {
                    session
                        .editor
                        .kept_mut(crate::command::Writ::for_tests())
                        .recent_projects
                        .push(folder);
                }
                for name in ["editor.entity.create"].iter().chain(undone) {
                    assert_eq!(
                        code_of((&mut host, &mut session), name, "{}"),
                        None,
                        "{name}"
                    );
                }
                // The scene has a file and is saved where it stands: what an example of a
                // command of the document closes or saves loses nothing.
                session
                    .editor
                    .scene
                    .shows(Some(std::path::PathBuf::from("Scenes/Main.scene.toml")));
                let point = session.editor.history.point();
                session.editor.history.mark_saved(point);
                // A view of the calibrator open, the one the examples name.
                let view = r#"{"name": "idle-core"}"#;
                assert_eq!(
                    code_of((&mut host, &mut session), "editor.calibrator.open", view),
                    None
                );
                // The window of settings drawn, whose button the examples name.
                let said = session.editor.windows_said.of("settings");
                said.begin("Settings", "General", &[]);
                let keep = t3dd_controls::widgets::WindowStop {
                    id: t3dd_controls::widgets::StopId::foot(t3dd_controls::widgets::FootRole::Act),
                    role: t3dd_controls::widgets::StopRole::Button,
                    rect: crate::ui::Rect::default(),
                    enabled: true,
                    scrolls: false,
                };
                said.part(&keep, false, ("", "OK"));
                // A rescue copy offered, the one its commands act on.
                let test_folder = crate::test_kit::HostTestFolder::new(None);
                super::scene_tests::offer_rescue(&mut session, &test_folder.project());
                // The saving the example of a restore names, known with the version it replaced.
                let saved = (1, std::path::PathBuf::from("Scenes/Main.scene.toml"));
                session.editor.scene.written.push(saved);
                let planned = dry_code_of((&mut host, &mut session), decl.name, example.args);
                // Answered at once (a read), or at the boundary.
                let answered = match host.call_json(decl.name, example.args) {
                    Some(envelope) => envelope.error_code(),
                    None => {
                        host.boundary(&mut session);
                        match host.answer() {
                            Some(envelope) => envelope.error_code(),
                            None => panic!("{} answers", decl.name),
                        }
                    }
                };
                let expected = match decl.name {
                    "editor.module.set" => Some(codes::MODULE_ABSENT),
                    "editor.scene_part.set" => Some(codes::PART_ABSENT),
                    // One project alone: no tab beside it.
                    "editor.project.open_next" => Some(codes::NO_PROJECT),
                    // What needs the card is refused by the gate in a host of test, which has none.
                    _ => (decl.requires != t3dd_command::Capabilities::NONE)
                        .then_some(t3dd_command::codes::UNSUPPORTED_IN_MODE),
                };
                // What is played with the rights of the person waits for that person.
                let played = if decl.name == "editor.window.part.run" {
                    Some(t3dd_command::codes::NEEDS_CONFIRMATION)
                } else {
                    expected
                };
                if (planned, answered) != (expected, played) {
                    refused.push((decl.name, example.args, planned, answered));
                }
            }
        }
        assert!(refused.is_empty(), "{refused:#?}");
    }

    /// The declaration of the command `name`.
    fn decl(name: &str) -> &'static t3dd_command::CommandDecl {
        match commands::SET.commands.iter().find(|decl| decl.name == name) {
            Some(decl) => decl,
            None => panic!("{name} is a command of the set"),
        }
    }

    /// The last value each bounded argument admits is taken as a terminal sends it, and the one
    /// past it is refused at once: the bounds follow the lists the numbers name (the panels, the
    /// zones and the window of its own past them, the windows, the searches, the levels and the
    /// subjects of the log, a channel of a colour).
    #[test]
    fn the_last_number_of_each_list_is_taken_from_a_terminal_and_the_next_is_refused_at_once() {
        use crate::session::{PANEL_COUNT, SEARCH_COUNT, WINDOW_KINDS, ZONE_COUNT};
        let (mut host, mut session) = opened();
        let levels = (1 << LogLevel::ALL.len()) - 1;
        let topics = (1 << LogTopic::ALL.len()) - 1;
        let channel = u32::from(u8::MAX);
        let colour = |red: u32| {
            format!(
                r#"{{"entity": {{"index": 1, "generation": 1}}, "red": {red}, "green": 0, "blue": 0}}"#
            )
        };
        // Each: a command, its arguments at their last values, then past them.
        let cases = [
            (
                "editor.panel.set",
                format!(r#"{{"panel": {}, "open": true}}"#, PANEL_COUNT - 1),
                format!(r#"{{"panel": {PANEL_COUNT}, "open": true}}"#),
            ),
            (
                "editor.panel.move",
                format!(r#"{{"panel": 0, "zone": {}, "rank": 0}}"#, ZONE_COUNT - 1),
                format!(r#"{{"panel": {PANEL_COUNT}, "zone": 0, "rank": 0}}"#),
            ),
            (
                "editor.panel.move",
                format!(
                    r#"{{"panel": 1, "zone": {ZONE_COUNT}, "x": 10, "y": 20, "width": 300, "height": 400}}"#
                ),
                format!(r#"{{"panel": 1, "zone": {}, "rank": 0}}"#, ZONE_COUNT + 1),
            ),
            (
                "editor.window.set",
                format!(r#"{{"window": {}, "open": true}}"#, WINDOW_KINDS - 1),
                format!(r#"{{"window": {WINDOW_KINDS}, "open": true}}"#),
            ),
            (
                "editor.filter.set",
                format!(r#"{{"panel": {}, "words": "light"}}"#, SEARCH_COUNT - 1),
                format!(r#"{{"panel": {SEARCH_COUNT}, "words": "light"}}"#),
            ),
            (
                "editor.log_filter.set",
                format!(r#"{{"levels": {levels}, "topics": {topics}}}"#),
                format!(r#"{{"levels": {}, "topics": 0}}"#, levels + 1),
            ),
            (
                "editor.log_filter.set",
                format!(r#"{{"levels": 0, "topics": {topics}}}"#),
                format!(r#"{{"levels": 0, "topics": {}}}"#, topics + 1),
            ),
            (
                "editor.colour_shown.set",
                colour(channel),
                colour(channel + 1),
            ),
        ];
        for (name, last, past) in &cases {
            assert!(
                host.call_json(name, past).is_some(),
                "{name} {past}: refused at once"
            );
            assert!(host.call_json(name, last).is_none(), "{name} {last}: taken");
            assert_eq!(host.boundary(&mut session), 1, "{name} {last}: applied");
            while host.answer().is_some() {}
        }
        let editor = &session.editor;
        assert_eq!(
            editor.kept().layout.zone(PanelId::Palette),
            PanelZone::ALL[ZONE_COUNT - 1]
        );
        let frame = t3dd_math::Rect {
            left: 10.0,
            top: 20.0,
            width: 300.0,
            height: 400.0,
        };
        assert_eq!(editor.kept().layout.window(PanelId::SceneTree), Some(frame));
        assert!(
            editor.kept().windows[WINDOW_KINDS - 1],
            "the last window opens"
        );
        // Past the zones without a size: no window, said.
        let bare = format!(r#"{{"panel": 2, "zone": {ZONE_COUNT}}}"#);
        assert_eq!(
            code_of((&mut host, &mut session), "editor.panel.move", &bare),
            Some(codes::BAD_FRAME)
        );
        assert_eq!(
            session.editor.kept().layout.window(PanelId::Properties),
            None
        );
    }

    /// Each refusal answers with the code that says why, one its command declares (the catalogue
    /// MCP and UTCP read), and one the log has words for.
    #[test]
    fn every_refusal_answers_with_a_code_its_command_declares_and_the_log_has_words_for() {
        let (mut host, mut session) = opened();
        let shaped = first_entity(&mut session, "an entity with a shape", |seen| {
            seen.kind.has_shape()
        });
        let bare = first_entity(&mut session, "an entity without a shape", |seen| {
            !seen.kind.has_shape()
        });
        let (shaped, bare) = (entity_args(shaped.0), entity_args(bare.0));
        let entity = |args: EntityArgs| {
            format!(
                r#"{{"index": {}, "generation": {}}}"#,
                args.index, args.generation
            )
        };
        let cases: Vec<(&str, String, &t3dd_base::ErrorCode)> = vec![
            (
                "editor.module.set",
                r#"{"module": 99, "on": true}"#.to_owned(),
                &codes::UNKNOWN,
            ),
            (
                "editor.scene_part.set",
                r#"{"part": 30, "on": true}"#.to_owned(),
                &codes::UNKNOWN,
            ),
            (
                "editor.module.set",
                r#"{"module": 0, "on": false}"#.to_owned(),
                &codes::MODULE_ABSENT,
            ),
            (
                "editor.scene_part.set",
                r#"{"part": 3, "on": true}"#.to_owned(),
                &codes::PART_ABSENT,
            ),
            (
                "editor.folder_branch.set",
                r#"{"branch": 9, "on": true}"#.to_owned(),
                &codes::UNKNOWN,
            ),
            (
                "editor.sample.set",
                r#"{"name": "no.such", "value": "1"}"#.to_owned(),
                &codes::SETTING_UNKNOWN,
            ),
            (
                "editor.sample.set",
                r#"{"name": "history.max_steps", "value": "7"}"#.to_owned(),
                &codes::SETTING_UNKNOWN,
            ),
            (
                "editor.sample.set",
                r#"{"name": "general.autosave", "value": "many"}"#.to_owned(),
                &codes::SETTING_REFUSED,
            ),
            (
                "editor.sample.clear",
                r#"{"name": "no.such"}"#.to_owned(),
                &codes::SETTING_UNKNOWN,
            ),
            (
                "editor.selection.set",
                r#"{"index": 99999, "generation": 1}"#.to_owned(),
                &codes::GONE,
            ),
            (
                "editor.camera_target.set_chosen",
                "{}".to_owned(),
                &codes::NONE_CHOSEN,
            ),
            ("editor.entity.remove", "{}".to_owned(), &codes::NONE_CHOSEN),
            ("editor.edit.undo", "{}".to_owned(), &codes::NOTHING_TO_UNDO),
            ("editor.edit.redo", "{}".to_owned(), &codes::NOTHING_TO_REDO),
            (
                "editor.history.clear",
                "{}".to_owned(),
                &codes::NOTHING_TO_UNDO,
            ),
            ("editor.swarm.remove", "{}".to_owned(), &codes::AT_BOUND),
            (
                "editor.entity_name.set",
                format!(r#"{{"entity": {}, "name": "  "}}"#, entity(shaped)),
                &codes::NO_NAME,
            ),
            (
                "editor.colour.set",
                format!(
                    r#"{{"entity": {}, "red": 1, "green": 2, "blue": 3}}"#,
                    entity(bare)
                ),
                &codes::NO_SHAPE,
            ),
        ];
        for (name, json, code) in &cases {
            let answered = code_of((&mut host, &mut session), name, json);
            assert_eq!(answered, Some(**code), "{name} {json}");
            assert!(decl(name).errors.contains(code), "{name} declares {code:?}");
        }
        // While a world is made, no edit.
        session.editor.making = Some(1);
        let making = [
            ("editor.swarm.add", "{}".to_owned()),
            (
                "editor.visibility.set",
                format!(r#"{{"entity": {}, "shown": false}}"#, entity(shaped)),
            ),
            (
                "editor.entity_name.set",
                format!(r#"{{"entity": {}, "name": "Table"}}"#, entity(shaped)),
            ),
        ];
        for (name, json) in &making {
            let answered = code_of((&mut host, &mut session), name, json);
            assert_eq!(answered, Some(codes::MAKING), "{name} {json}");
            assert!(decl(name).errors.contains(&&codes::MAKING), "{name}");
        }
        // Every code a command declares has its words in the log.
        for decl in commands::SET.commands {
            for code in decl.errors {
                assert!(
                    REFUSALS.iter().any(|(known, _)| known == code),
                    "{}: {code:?} has words",
                    decl.name
                );
            }
        }
    }

    #[test]
    fn a_line_of_the_log_is_about_what_its_command_acts_on() {
        assert_eq!(
            LogTopic::of_command("editor.entity.create"),
            LogTopic::Document
        );
        assert_eq!(
            LogTopic::of_command("editor.camera.move"),
            LogTopic::Document
        );
        assert_eq!(LogTopic::of_command("editor.folder.set"), LogTopic::Library);
        // Undoing, redoing, forgetting the steps and the parts of the scene act on the document;
        // the modules on the project.
        for name in [
            "editor.edit.undo",
            "editor.edit.redo",
            "editor.history.clear",
            "editor.scene_part.set",
            "editor.scene_root.set",
        ] {
            assert_eq!(LogTopic::of_command(name), LogTopic::Document, "{name}");
        }
        assert_eq!(LogTopic::of_command("editor.module.set"), LogTopic::Project);
        assert_eq!(
            LogTopic::of_command("editor.camera_speed.set"),
            LogTopic::Document
        );
        assert_eq!(LogTopic::of_command("editor.panel.set"), LogTopic::Shell);
        assert_eq!(LogTopic::of_command("editor.log.clear"), LogTopic::Shell);
        assert_eq!(LogTopic::of_command(""), LogTopic::Shell);
    }

    /// Forgetting the history cannot be undone (DEC-270): its command is of the class that loses
    /// something for good, which a call by name (terminal, MCP) has a person agree to first, as
    /// the alert of the window does; done, its line of the log says it cannot be undone. A command
    /// undone by a step does not.
    #[test]
    fn forgetting_the_history_is_declared_for_good_and_says_so_once_done() {
        let (mut host, mut session) = opened();
        let mut log = Log::new(LOG_ROOM);
        let french = Language::French;
        let undone = Label::CannotBeUndone.text(french);
        for (action, for_good) in [(Action::CreateBox, false), (Action::ClearHistory, true)] {
            let (name, Some(done)) = answered(&mut host, &mut session, action) else {
                panic!("{action:?} answers");
            };
            assert_eq!(done.status, Status::Done, "{name}");
            assert_eq!(host.loses_for_good(&done), for_good, "{name}");
            log.sent((name, Source::Mouse, false), None, french);
            log.answered((name, host.loses_for_good(&done)), &done, french);
            let said = log
                .lines()
                .next_back()
                .is_some_and(|line| line.text.contains(undone));
            assert_eq!(said, for_good, "{name}");
        }
    }

    /// A step of a gesture done writes no line of the log; the same command called as no step
    /// (an entity put back where a drag left it, a colour given up) writes one, and a step
    /// refused does too. A call refused at once is written by its own source, those that wait
    /// keeping theirs.
    #[test]
    fn a_step_of_a_gesture_writes_no_line_and_a_put_back_one() {
        let (mut host, mut session) = opened();
        let entity = box_made(&mut host, &mut session);
        let mut answer = |action: Action, making: Option<u64>| {
            session.editor.making = making;
            match answered(&mut host, &mut session, action) {
                (name, Some(envelope)) => (name, envelope),
                (name, None) => panic!("{name} answers"),
            }
        };
        let mut log = Log::new(LOG_ROOM);
        let (name, done) = answer(Action::Place(entity, PoseWay::Move, Vec3::X), None);
        log.sent((name, Source::Mouse, true), None, Language::French);
        log.answered((name, false), &done, Language::French);
        assert_eq!(log.kept_count((0, 0), ""), 0, "a step of a drag");
        let (name, done) = answer(Action::Place(entity, PoseWay::Move, Vec3::ZERO), None);
        log.sent((name, Source::Mouse, false), None, Language::French);
        log.answered((name, false), &done, Language::French);
        assert_eq!(log.kept_count((0, 0), ""), 1, "put back");
        let (name, refused) = answer(Action::Place(entity, PoseWay::Move, Vec3::X), Some(1));
        log.sent((name, Source::Mouse, true), None, Language::French);
        log.answered((name, false), &refused, Language::French);
        assert_eq!(log.kept_count((0, 0), ""), 2, "a step refused");
        // A call refused at once while steps wait: written by its own source; the steps that wait
        // keep theirs and, done, write nothing.
        log.sent((name, Source::Mouse, true), None, Language::French);
        log.sent((name, Source::Key, false), Some(&refused), Language::French);
        assert_eq!(log.kept_count((0, 0), ""), 3, "refused at once");
        let by_key = Source::Key.label().text(Language::French);
        assert!(
            log.lines()
                .next_back()
                .is_some_and(|line| line.text.contains(by_key))
        );
        log.answered((name, false), &done, Language::French);
        assert_eq!(log.kept_count((0, 0), ""), 3, "the step waiting, done");
    }

    /// The count of the lines a filter keeps is counted once, then read while the log and the
    /// filter stand, with words searched beside it or not; a line written, the log cleared,
    /// another filter, count again.
    #[test]
    fn the_count_of_the_lines_a_filter_keeps_is_counted_again_only_once_it_changed() {
        let mut log = Log::new(LOG_ROOM);
        let import = LogTopic::Import;
        log.noted(["a", "1", "b"], (LogLevel::Info, import));
        log.noted(["c", "2", "d"], (LogLevel::Error, import));
        let failures = (t3dd_controls::widgets::bit(2), 0);
        assert_eq!(log.kept_count(failures, ""), 1);
        // A line changed behind the log's back is not seen: the count is read, not counted.
        log.lines[0].level = LogLevel::Error;
        assert_eq!(log.kept_count(failures, ""), 1, "read again, not counted");
        // Counted with words searched (the panel of the log, at the image the status bar counts
        // without): neither counts again for the other.
        assert_eq!(log.kept_count(failures, "no such words"), 0);
        assert_eq!(log.kept_count(failures, ""), 1, "kept beside a search");
        assert_eq!(log.kept_count((0, 0), ""), 2, "another filter counts again");
        log.noted(["e", "3", "f"], (LogLevel::Info, import));
        assert_eq!(
            log.kept_count(failures, ""),
            2,
            "a line written counts again"
        );
        assert_eq!(log.kept_count((0, 0), ""), 3);
        log.clear();
        assert_eq!(log.kept_count((0, 0), ""), 0, "cleared");
    }

    #[test]
    fn the_log_shows_the_lines_its_levels_its_subjects_and_its_search_keep() {
        let line = LogLine {
            text: "editor.entity.create · par bouton · fait".to_owned(),
            level: LogLevel::Warning,
            topic: LogTopic::Library,
        };
        // None set in a family keeps it whole.
        assert!(line.shown((0, 0), ""));
        assert!(line.shown((0b010, 0), ""), "its level kept");
        assert!(!line.shown((0b101, 0), ""), "its level dropped");
        assert!(line.shown((0, 0b10), ""), "its subject kept");
        assert!(!line.shown((0, 0b01), ""), "its subject dropped");
        assert!(
            line.shown((0, 0), "  ENTITY "),
            "the search, trimmed, in any case"
        );
        assert!(!line.shown((0, 0), "folder"));
    }

    #[test]
    fn undo_and_redo_are_refused_while_the_scene_is_not_in_front_and_their_rows_greyed() {
        let (mut host, mut session) = opened();
        played(&mut host, &mut session, Action::CreateBox);
        assert_eq!(session.editor.history.depths(), (1, 0));
        let editor = &session.editor;
        assert!(Action::Undo.has_work(editor) && !Action::Redo.has_work(editor));
        // The box made is chosen: what acts on it has work.
        for action in [
            Action::Remove,
            Action::FrameChosen,
            Action::HideChosen,
            Action::ChooseNone,
        ] {
            assert!(action.has_work(editor), "{action:?}");
        }
        // The welcome, or another document, in front: Undo has nothing to act on, and says so.
        assert!(session.editor.history.set_in_front(false));
        let editor = &session.editor;
        for action in [
            Action::Undo,
            Action::Remove,
            Action::ToolMove,
            Action::CreateBox,
        ] {
            assert!(!action.has_work(editor), "{action:?}");
        }
        assert!(Action::Quit.has_work(editor) && Action::Settings(true).has_work(editor));
        for name in ["editor.edit.undo", "editor.edit.redo"] {
            let refused = code_of((&mut host, &mut session), name, "{}");
            assert_eq!(refused, Some(codes::NO_HISTORY), "{name}");
        }
        assert_eq!(
            session.editor.history.depths(),
            (1, 0),
            "nothing undone out of sight"
        );
        // The scene in front again: undone; nothing more to undo, a step to redo.
        session.editor.history.set_in_front(true);
        assert_eq!(
            code_of((&mut host, &mut session), "editor.edit.undo", "{}"),
            None
        );
        let editor = &session.editor;
        assert!(!Action::Undo.has_work(editor) && Action::Redo.has_work(editor));
        assert!(!Action::ChooseNone.has_work(editor), "nothing chosen");
        assert!(!Action::HideChosen.has_work(editor));
        // A world being made: redo is refused, and its row says it by the same rule.
        session.editor.making = Some(1);
        assert!(
            !Action::Redo.has_work(&session.editor),
            "greyed while making"
        );
        let refused = code_of((&mut host, &mut session), "editor.edit.redo", "{}");
        assert_eq!(refused, Some(codes::MAKING));
    }

    /// While a world is being made, every row whose command edits the world is greyed, by the
    /// rule its command refuses with, and its key waits by the same rule: none is live and then
    /// refused.
    #[test]
    fn what_edits_the_world_is_greyed_while_one_is_being_made() {
        let (mut host, mut session) = opened();
        let entity = box_made(&mut host, &mut session);
        session.editor.making = Some(1);
        let edits = [
            Action::MoreBoxes,
            Action::FewerBoxes,
            Action::CreateBox,
            Action::Remove,
            Action::HideChosen,
            Action::Colour(entity, [1, 2, 3]),
            Action::ColourShown(entity, [1, 2, 3]),
            Action::Place(entity, PoseWay::Move, Vec3::ZERO),
            Action::Move(entity, PoseWay::Move, Vec3::ONE),
            Action::Show(entity, false),
            Action::HistoryGo(0),
        ];
        for action in BOUND.into_iter().chain(edits) {
            let live = action.has_work(&session.editor);
            let (_, refused) = host.play(action, false);
            let code = match refused {
                Some(envelope) => envelope.error_code(),
                None => {
                    host.boundary(&mut session);
                    host.answer().and_then(|envelope| envelope.error_code())
                }
            };
            if code == Some(codes::MAKING) {
                assert!(!live, "{action:?} live, then refused");
                // Its key, its button of the view and the palette read the same rule.
                assert!(
                    action.waits(&session.editor),
                    "{action:?} played, then refused"
                );
            }
            session.editor.making = Some(1);
            session.editor.close = None;
        }
    }

    /// Hiding an entity hidden already makes no step, and chooses it no more all the same.
    #[test]
    fn hiding_an_entity_hidden_already_chooses_it_no_more() {
        let (mut host, mut session) = opened();
        let entity = box_made(&mut host, &mut session);
        assert!(session.swarm.show(entity, false), "hidden from outside");
        let steps = session.editor.history.depths();
        played(&mut host, &mut session, Action::HideChosen);
        assert_eq!(
            session.editor.kept().selection.lead(),
            None,
            "chosen no more"
        );
        assert_eq!(session.editor.history.depths(), steps, "no step");
    }

    /// A cube with its middle at `x` along the axis x, made and chosen.
    fn cube_at(
        host: &mut crate::session::Host,
        session: &mut crate::session::Session,
        x: f32,
    ) -> EntityHandle {
        let cube = box_made(host, session);
        assert!(session.swarm.place(cube, Vec3::X * x));
        cube
    }

    /// The commands of the selection: one too, one no more, all shown, none, the rows between two;
    /// more than its setting holds, refused with nothing changed.
    #[test]
    fn a_selection_is_made_by_its_commands_and_holds_no_more_than_its_setting() {
        let (_turn, mut host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        let [a, b, c] = [1.0, 2.0, 3.0].map(|x| cube_at(&mut host, &mut session, x));
        let mut play = |session: &mut crate::session::Session, action: Action| {
            played(&mut host, session, action);
            session.editor.kept().selection.all().to_vec()
        };
        play(&mut session, Action::Choose(a));
        assert_eq!(play(&mut session, Action::ChooseToo(b)), [a, b]);
        assert_eq!(play(&mut session, Action::ChooseNoMore(a)), [b]);
        assert_eq!(play(&mut session, Action::ChooseNone), []);
        play(&mut session, Action::Choose(c));
        assert_eq!(play(&mut session, Action::ChooseTo(a)), [a, b, c]);
        assert_eq!(
            play(&mut session, Action::ChooseTo(b)),
            [b, c],
            "the lead stays"
        );
        play(&mut session, Action::Show(b, false));
        play(&mut session, Action::Choose(a));
        assert_eq!(
            play(&mut session, Action::ChooseTo(c)),
            [c, a],
            "hidden between"
        );
        play(&mut session, Action::Choose(c));
        assert_eq!(
            play(&mut session, Action::ChooseTo(b)),
            [b, c],
            "the row pressed, hidden or not"
        );
        let mut shown = 0;
        let read = session
            .swarm
            .visit(|_, seen| shown += usize::from(seen.shown));
        assert_eq!(read, Ok(()));
        let all = play(&mut session, Action::ChooseAll);
        assert_eq!(all.len(), shown);
        assert!(!all.contains(&b), "hidden, it is not chosen");
        play(&mut session, Action::Choose(a));
        let most = crate::settings::EditorSettings::CHOSEN_MOST_NAME;
        let written = crate::test_kit::write_setting(&mut session, &mut link, most, Some("1"));
        assert_eq!(written, Ok(()));
        for action in [Action::ChooseAll, Action::ChooseToo(c)] {
            let (_, answer) = crate::test_kit::answered(&mut host, &mut session, action);
            let code = answer.and_then(|envelope| envelope.error_code());
            assert_eq!(code, Some(codes::TOO_MANY_CHOSEN), "{action:?}");
            assert_eq!(session.editor.kept().selection.all(), [a]);
        }
    }

    /// The tool that moves carries every entity chosen as far, but along an axis held for one, in
    /// one step of undo; a drag back where it began makes none; the entity alone moves by the
    /// commands that do not say together.
    #[test]
    fn a_drag_carries_every_entity_chosen_in_one_step() {
        let (mut host, mut session) = opened();
        let [a, b, c] = [1.0, 2.0, 3.0].map(|x| cube_at(&mut host, &mut session, x));
        let steps = session.editor.history.depths().0;
        let at = |session: &crate::session::Session| {
            [a, b, c].map(|cube| session.swarm.look(cube).map(|values| values.position.at))
        };
        let on = |x: f32, y: f32| Some(Vec3::new(x, y, 0.0));
        let mut play = |session: &mut crate::session::Session, action: Action| {
            assert_eq!(played(&mut host, session, action), Some(Status::Done));
        };
        play(&mut session, Action::Choose(a));
        play(&mut session, Action::ChooseToo(b));
        for x in [2.0, 7.0] {
            play(
                &mut session,
                Action::Carry(b, PoseWay::Move, Vec3::new(x, 1.0, 0.0), true),
            );
        }
        play(
            &mut session,
            Action::Carry(b, PoseWay::Move, Vec3::new(4.0, 1.0, 0.0), false),
        );
        assert_eq!(at(&session), [on(3.0, 1.0), on(4.0, 1.0), on(3.0, 0.0)]);
        assert_eq!(session.editor.history.depths().0, steps + 1);
        play(&mut session, Action::Undo);
        assert_eq!(at(&session), [on(1.0, 0.0), on(2.0, 0.0), on(3.0, 0.0)]);
        assert_eq!(
            session.editor.kept().selection.all(),
            [a, b],
            "chosen again"
        );
        play(&mut session, Action::Redo);
        play(&mut session, Action::Undo);
        play(
            &mut session,
            Action::Carry(b, PoseWay::Move, Vec3::new(9.0, 0.0, 0.0), true),
        );
        play(
            &mut session,
            Action::Carry(b, PoseWay::Move, Vec3::new(2.0, 0.0, 0.0), true),
        );
        assert_eq!(at(&session), [on(1.0, 0.0), on(2.0, 0.0), on(3.0, 0.0)]);
        assert_eq!(session.editor.history.depths().0, steps, "back: no step");
        let kept = session.editor.kept_mut(super::Writ::for_tests());
        crate::panels::hold_axis(&mut kept.fields.held_axes, (a, 0), true);
        play(
            &mut session,
            Action::Carry(b, PoseWay::Move, Vec3::new(5.0, 1.0, 0.0), false),
        );
        assert_eq!(at(&session)[0], on(1.0, 1.0), "held along x");
        play(&mut session, Action::Move(b, PoseWay::Move, Vec3::ZERO));
        assert_eq!(at(&session)[0], on(1.0, 1.0), "alone");
    }

    /// Delete and H act on every entity chosen, in one step that undoing gives back, all chosen
    /// again; the camera frames the box that holds them all.
    #[test]
    fn what_acts_on_the_chosen_acts_on_them_all_in_one_step() {
        let (mut host, mut session) = opened();
        let [a, b] = [-4.0, 4.0].map(|x| cube_at(&mut host, &mut session, x));
        let (count, steps) = (session.swarm.entities(), session.editor.history.depths().0);
        let mut play = |session: &mut crate::session::Session, action: Action| {
            assert_eq!(played(&mut host, session, action), Some(Status::Done));
        };
        play(&mut session, Action::Choose(a));
        play(&mut session, Action::ChooseToo(b));
        play(&mut session, Action::FrameChosen);
        assert_eq!(session.editor.camera.target(), Vec3::ZERO);
        play(&mut session, Action::HideChosen);
        assert!(session.editor.kept().selection.all().is_empty());
        play(&mut session, Action::Undo);
        assert_eq!(session.editor.kept().selection.all(), [a, b]);
        play(&mut session, Action::Remove);
        assert_eq!(session.swarm.entities(), count - 2);
        assert_eq!(session.editor.history.depths(), (steps + 1, 0));
        play(&mut session, Action::Undo);
        assert_eq!(session.swarm.entities(), count);
        assert_eq!(session.editor.kept().selection.all().len(), 2);
        play(&mut session, Action::Redo);
        assert_eq!(
            session.swarm.entities(),
            count - 2,
            "under their new handles"
        );
    }

    /// The rectangle chooses what it touches, or what it holds whole as its setting says; it adds
    /// to what is chosen when it says so.
    #[test]
    fn the_rectangle_chooses_what_it_touches() {
        let (_turn, mut host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        let cube = box_made(&mut host, &mut session);
        played(&mut host, &mut session, Action::FrameChosen);
        played(&mut host, &mut session, Action::ChooseNone);
        // From the corner of the view to its middle: the cube framed is cut by it.
        let mut within = |session: &mut crate::session::Session, sides, add| {
            played(&mut host, session, Action::ChooseWithin(sides, add));
            session.editor.kept().selection.holds(cube)
        };
        let (corner, half) = ([0.0, 0.0, 0.01, 0.01], [0.0, 0.0, 0.5, 0.5]);
        assert!(!within(&mut session, corner, false));
        assert!(within(&mut session, half, false));
        assert!(within(&mut session, corner, true), "it stays chosen");
        assert!(!within(&mut session, corner, false));
        let whole = NavigationSettings::RECTANGLE_WHOLE_NAME;
        let written = crate::test_kit::write_setting(&mut session, &mut link, whole, Some("true"));
        assert_eq!(written, Ok(()));
        assert!(!within(&mut session, half, false), "not whole");
        assert!(within(&mut session, [0.0, 0.0, 1.0, 1.0], false));
    }

    /// H hides what is chosen and chooses nothing, in one step: F, Delete and H then have nothing
    /// to act on; undoing shows it and chooses it again.
    #[test]
    fn hiding_what_is_chosen_chooses_nothing_and_undoing_gives_both_back() {
        let (mut host, mut session) = opened();
        let entity = box_made(&mut host, &mut session);
        let mut play = |action: Action, session: &mut crate::session::Session| {
            played(&mut host, session, action);
        };
        let shown = |session: &mut crate::session::Session| {
            session
                .swarm
                .read(entity)
                .map(|values| values.visibility.shown)
        };
        let steps = session.editor.history.depths().0;
        play(Action::HideChosen, &mut session);
        assert_eq!(shown(&mut session), Some(false));
        assert_eq!(
            session.editor.kept().selection.lead(),
            None,
            "chosen no more"
        );
        assert_eq!(session.editor.history.depths().0, steps + 1, "one step");
        for action in [Action::HideChosen, Action::FrameChosen, Action::Remove] {
            assert!(!action.has_work(&session.editor), "{action:?}");
        }
        play(Action::Undo, &mut session);
        assert_eq!(shown(&mut session), Some(true));
        assert_eq!(
            session.editor.kept().selection.lead(),
            Some(entity),
            "chosen again"
        );
        play(Action::Redo, &mut session);
        assert_eq!(shown(&mut session), Some(false));
        assert_eq!(session.editor.kept().selection.lead(), None);
    }

    /// Backspace removes what is chosen as Delete does, from a panel of the scene (the properties)
    /// as from the view, never from the file browser, and Cmd+Z gives the entity back.
    #[test]
    fn backspace_removes_what_is_chosen_from_the_properties_and_undo_gives_it_back() {
        use crate::hand::{Hand, Pressed};
        let (mut host, mut session) = opened();
        let mut play = |action: Action, session: &mut crate::session::Session| {
            played(&mut host, session, action);
        };
        play(Action::CreateBox, &mut session);
        let made = session.swarm.entities();
        let backspace = (
            LogicalKey::Named(NamedKey::Backspace),
            Some(KeyPlace::Backspace),
        );
        let pressed = session.key_action(&backspace.0, backspace.1, KeyModifiers::NONE);
        assert_eq!(pressed, Some(Action::Remove));
        let browser = Hand::after_press(Pressed::Panel(Some(PanelId::Files)));
        assert!(!browser.hears(Action::Remove), "kept by the browser");
        let properties = Hand::after_press(Pressed::Panel(Some(PanelId::Properties)));
        assert!(properties.hears(Action::Remove), "from the properties");
        let editor = &session.editor;
        assert!(Action::Remove.key_heard(
            editor.history.in_front(),
            editor.kept().selection.lead().is_some()
        ));
        play(Action::Remove, &mut session);
        assert_eq!(session.swarm.entities(), made - 1, "removed");
        play(Action::Undo, &mut session);
        assert_eq!(session.swarm.entities(), made, "given back");
    }

    /// The walk is begun and ended by its command, its key flips it, and the state says it.
    #[test]
    fn the_walk_is_begun_and_ended_by_its_command() {
        let (mut host, mut session) = opened();
        assert_eq!(Action::ToggleWalk.now(&session.editor), Action::Walk(true));
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.camera_walk.set",
                r#"{"on": true}"#
            ),
            None
        );
        assert!(session.editor.walking);
        assert_eq!(Action::ToggleWalk.now(&session.editor), Action::Walk(false));
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.camera_walk.set",
                r#"{"on": false}"#
            ),
            None
        );
        assert!(!session.editor.walking);
    }

    /// Each command of the camera does what it says with what it is given: its head turned and
    /// walked, flown, slid, its speed set within its bounds, each as the camera's own move with
    /// those values; a flight given no way is refused and moves nothing; the entity chosen hidden
    /// by its command, refused with none chosen.
    #[test]
    fn the_camera_walks_flies_and_slides_and_the_entity_chosen_hides_by_their_commands() {
        let (mut host, mut session) = opened();
        let mut expected = session.editor.camera;
        /// A call of a command of the camera: its name, its arguments, and the camera's own move.
        type Call = (&'static str, &'static str, fn(&mut crate::space::Camera));
        let calls: [Call; 6] = [
            (
                "editor.camera.move_around",
                r#"{"across": 0.1, "up": 0.0, "around": {"x": 1.0, "y": 0.5, "z": 0.0}}"#,
                |camera| camera.turn_around(Vec3::new(1.0, 0.5, 0.0), 0.1, 0.0),
            ),
            ("editor.camera_view.set", r#"{"side": "right"}"#, |camera| {
                camera.face(crate::space::ViewSide::Right)
            }),
            (
                "editor.camera.move_head",
                r#"{"across": 0.1, "up": 0.0, "forward": 1.0}"#,
                |camera| camera.look(0.1, 0.0, 1.0),
            ),
            (
                "editor.camera.step",
                r#"{"forward": 1.0, "right": 0.0, "rise": 0.0, "metres": 2.0}"#,
                |camera| camera.fly((1.0, 0.0, 0.0), 2.0),
            ),
            (
                "editor.camera.move_across",
                r#"{"right": 1.0, "up": 0.0}"#,
                |camera| camera.slide(1.0, 0.0),
            ),
            ("editor.camera_speed.set", r#"{"speed": 8.0}"#, |camera| {
                camera.set_speed(8.0)
            }),
        ];
        for (name, json, moved) in calls {
            let before = session.editor.camera;
            assert_eq!(
                code_of((&mut host, &mut session), name, json),
                None,
                "{name}"
            );
            moved(&mut expected);
            assert_ne!(session.editor.camera, before, "{name} changed it");
            assert_eq!(session.editor.camera, expected, "{name} as asked");
        }
        let nowhere = r#"{"forward": 0.0, "right": 0.0, "rise": 0.0, "metres": 2.0}"#;
        assert_eq!(
            code_of((&mut host, &mut session), "editor.camera.step", nowhere),
            Some(codes::NO_WAY)
        );
        assert_eq!(session.editor.camera, expected, "nothing moved");
        assert_eq!(
            code_of(
                (&mut host, &mut session),
                "editor.visibility.set_chosen",
                r#"{"on": false}"#
            ),
            Some(codes::NONE_CHOSEN)
        );
        assert_eq!(session.editor.camera.speed(), 8.0);
        assert!(
            host.call_json("editor.camera_speed.set", r#"{"speed": 0.1}"#)
                .is_some()
        );
        assert!(
            host.call_json("editor.camera.step", r#"{"forward": 2.0, "metres": 1.0}"#)
                .is_some()
        );
    }

    #[test]
    fn a_step_of_the_history_chosen_brings_the_scene_back_or_forward_to_just_after_it() {
        let (mut host, mut session) = opened();
        let mut play = |action: Action| {
            let (name, refused) = host.play(action, false);
            if let Some(refused) = refused {
                panic!("{name}, refused at once: {:?}", refused.status);
            }
            assert_eq!(host.boundary(&mut session), 1, "{name} is applied");
            let status = host.answer().map(|envelope| envelope.status);
            let made = session.swarm.entities();
            (status, session.editor.history.depths(), made)
        };
        let (_, _, before) = play(Action::CreateBox);
        let opening = before - 1;
        play(Action::CreateBox);
        play(Action::CreateBox);
        // Back to just after the first: two undone.
        let (status, depths, made) = play(Action::HistoryGo(1));
        assert_eq!((status, depths), (Some(Status::Done), (1, 2)));
        assert_eq!(made, opening + 1, "the two last boxes undone");
        // Forward to the last: both redone.
        let (_, depths, made) = play(Action::HistoryGo(3));
        assert_eq!((depths, made), ((3, 0), opening + 3));
        // The row it stands on: nothing changes.
        assert_eq!(play(Action::HistoryGo(3)).1, (3, 0));
        // The first row: the scene as it opened, every edit undone.
        let (_, depths, made) = play(Action::HistoryGo(0));
        assert_eq!((depths, made), ((0, 3), opening));
        let (status, depths, _) = play(Action::HistoryGo(4));
        assert_ne!(status, Some(Status::Done), "no such row: refused");
        assert_eq!(depths, (0, 3));
    }

    #[test]
    fn the_history_is_cleared_by_its_command_which_refuses_when_there_is_nothing_to_clear() {
        let (mut host, mut session) = opened();
        let mut play = |action: Action| {
            let (name, refused) = host.play(action, false);
            if let Some(refused) = refused {
                panic!("{name}, refused at once: {:?}", refused.status);
            }
            assert_eq!(host.boundary(&mut session), 1, "{name} is applied");
            let status = host.answer().map(|envelope| envelope.status);
            (status, session.editor.history.depths())
        };
        let (status, depths) = play(Action::CreateBox);
        assert_eq!((status, depths), (Some(Status::Done), (1, 0)));
        assert_eq!(play(Action::CreateBox).1, (2, 0));
        assert_eq!(play(Action::Undo).1, (1, 1), "a step to undo, one to redo");
        let (status, depths) = play(Action::ClearHistory);
        assert_eq!(status, Some(Status::Done));
        assert_eq!(depths, (0, 0), "nothing to undo nor to redo");
        let (status, _) = play(Action::ClearHistory);
        assert_ne!(status, Some(Status::Done), "nothing to clear: refused");
    }

    /// The switch of a module or of a part of the scene the engine has not yet says so and
    /// leaves what the editor shows as it was: never « done » for nothing. Fault
    /// posed: the switch turned, then `Ok` → the window shows a module off that nothing turned off.
    #[test]
    fn the_switch_of_what_the_engine_has_not_yet_is_refused_and_turns_nothing() {
        let (mut host, mut session) = opened();
        let shown = |session: &crate::session::Session| {
            let kept = session.editor.kept();
            (kept.modules.clone(), kept.parts)
        };
        let before = shown(&session);
        for (name, json, code) in [
            (
                "editor.module.set",
                r#"{"module": 0, "on": false}"#,
                codes::MODULE_ABSENT,
            ),
            (
                "editor.module.set",
                r#"{"module": 4, "on": true}"#,
                codes::MODULE_ABSENT,
            ),
            (
                "editor.scene_part.set",
                r#"{"part": 3, "on": true}"#,
                codes::PART_ABSENT,
            ),
            (
                "editor.scene_part.set",
                r#"{"part": 4, "on": false}"#,
                codes::PART_ABSENT,
            ),
        ] {
            let answered = code_of((&mut host, &mut session), name, json);
            assert_eq!(answered, Some(code), "{name} {json}");
            assert_eq!(shown(&session), before, "{name} {json} turns nothing");
        }
    }

    #[test]
    fn the_filters_of_the_log_its_clearing_and_every_search_are_commands_of_the_registry() {
        let (mut host, mut session) = opened();
        let mut play = |name: &str, args: &dyn Reflect| {
            if let Some(refused) = host.lend(name, args) {
                panic!("{name}, refused at once: {:?}", refused.status);
            }
            assert_eq!(host.boundary(&mut session), 1, "{name} is applied");
            let status = host.answer().map(|envelope| envelope.status);
            assert_eq!(status, Some(Status::Done), "{name} is done");
            session.editor.log_cleared
        };
        Action::LogFilter(0b100, 0b10).with_args(false, &mut play);
        assert!(
            Action::ClearLog.with_args(false, &mut play),
            "the window is asked to clear the log"
        );
        for place in 0..crate::session::SEARCH_COUNT {
            let args = FilterArgs {
                panel: t3dd_base::saturated_u32(place),
                words: "light".to_owned(),
            };
            play("editor.filter.set", &args);
        }
        assert_eq!(
            (
                session.editor.kept().log_levels,
                session.editor.kept().log_topics
            ),
            (0b100, 0b10)
        );
        assert!(
            session
                .editor
                .kept()
                .filters
                .iter()
                .all(|words| words == "light")
        );
    }

    #[test]
    fn a_panel_opened_takes_the_focus_for_its_part_and_the_last_closed_lets_it_go() {
        // web editor's note 07 (panels): the button of a panel open whose part has the focus is in the accent.
        let (mut host, mut session) = opened();
        let mut play = |action: Action, session: &mut crate::session::Session| {
            let _ = host.play(action, false);
            host.boundary(session);
        };
        assert_eq!(
            session.editor.focused, None,
            "nothing has it at the opening"
        );
        play(Action::Panel(PanelId::Quality, true), &mut session);
        assert!(session.editor.focused_open(PanelId::Quality));
        assert!(
            session.editor.focused_open(PanelId::SceneTree),
            "the column takes it as one"
        );
        assert!(!session.editor.focused_open(PanelId::Palette));
        play(Action::Panel(PanelId::SceneTree, false), &mut session);
        assert!(session.editor.focused_open(PanelId::Quality), "one is left");
        play(Action::Panel(PanelId::Quality, false), &mut session);
        assert_eq!(session.editor.focused, None, "the last closed lets it go");
    }

    #[test]
    fn a_panel_moved_lands_in_its_zone_open_if_it_was_and_the_layout_of_the_opening_comes_back() {
        let (mut host, mut session) = opened();
        let mut play = |action: Action, session: &mut crate::session::Session| {
            let (name, refused) = host.play(action, false);
            assert!(refused.is_none(), "{name} taken");
            assert_eq!(host.boundary(session), 1, "{name} applied");
        };
        let editor = |session: &crate::session::Session| {
            let editor = &session.editor;
            (
                editor.kept().layout.zone(PanelId::Palette),
                editor.open(PanelId::Palette),
            )
        };
        // Open, it opens in its new zone and closes the panel that stood there.
        play(
            Action::PanelMove(PanelId::Palette, PanelZone::RightBottom, 0),
            &mut session,
        );
        assert_eq!(editor(&session), (PanelZone::RightBottom, true));
        assert!(
            !session.editor.open(PanelId::Properties),
            "the zone taken in turn"
        );
        assert_eq!(
            session.editor.open_in(PanelZone::Left),
            None,
            "its old zone empty"
        );
        // Closed, it moves on paper alone.
        play(Action::Panel(PanelId::Palette, false), &mut session);
        play(
            Action::PanelMove(PanelId::Palette, PanelZone::LowEnd, 0),
            &mut session,
        );
        assert_eq!(editor(&session), (PanelZone::LowEnd, false));
        // Taken off its rail, it closes; shown again by its row of the menu, it is back and open.
        play(
            Action::PanelMove(PanelId::Log, PanelZone::LeftBottom, 0),
            &mut session,
        );
        play(Action::Panel(PanelId::Log, true), &mut session);
        play(Action::PanelRail(PanelId::Log, false), &mut session);
        assert!(!session.editor.kept().layout.railed(PanelId::Log));
        assert!(!session.editor.open(PanelId::Log));
        play(Action::PanelShow(PanelId::Log), &mut session);
        assert!(
            session.editor.kept().layout.railed(PanelId::Log) && session.editor.open(PanelId::Log)
        );
        assert_eq!(
            session.editor.kept().layout.zone(PanelId::Log),
            PanelZone::LeftBottom
        );
        // The layout of the opening: places, sizes, the panels open.
        session
            .editor
            .kept_mut(super::Writ::for_tests())
            .layout
            .sizes
            .left = 500.0;
        play(Action::ResetLayout, &mut session);
        assert_eq!(
            session.editor.kept().layout,
            crate::layout::Layout::opening()
        );
        assert_eq!(session.editor.kept().panels, crate::session::OPENING_PANELS);
        // Moved to a window of its own: open there, out of its zone (the panel next in turn may
        // open there), its icon where it stood; moved again, its window follows.
        let frame = t3dd_math::Rect {
            left: 120.0,
            top: 90.0,
            width: 320.0,
            height: 480.0,
        };
        play(
            Action::PanelDetach(PanelId::Properties, frame),
            &mut session,
        );
        let editor = &session.editor;
        assert_eq!(
            editor.kept().layout.window(PanelId::Properties),
            Some(frame)
        );
        assert!(editor.open(PanelId::Properties));
        assert_eq!(editor.open_in(PanelZone::RightBottom), None);
        assert_eq!(
            crate::shell::rail_origin(&editor.kept().layout, PanelId::Properties),
            (PanelZone::RightBottom, 0)
        );
        play(Action::Panel(PanelId::Quality, true), &mut session);
        assert!(session.editor.open(PanelId::Properties), "its window stays");
        let moved = t3dd_math::Rect {
            left: 400.0,
            ..frame
        };
        play(
            Action::PanelDetach(PanelId::Properties, moved),
            &mut session,
        );
        assert_eq!(
            session.editor.kept().layout.window(PanelId::Properties),
            Some(moved)
        );
        // Its window closed: back on its rail, closed; detached again, then moved to a zone:
        // back in that zone, open there.
        play(Action::Panel(PanelId::Properties, false), &mut session);
        assert_eq!(
            session.editor.kept().layout.window(PanelId::Properties),
            None
        );
        assert!(!session.editor.open(PanelId::Properties));
        assert!(
            session.editor.open(PanelId::Quality),
            "the zone kept its own"
        );
        play(
            Action::PanelDetach(PanelId::Properties, frame),
            &mut session,
        );
        play(
            Action::PanelMove(PanelId::Properties, PanelZone::RightBottom, 0),
            &mut session,
        );
        let editor = &session.editor;
        assert_eq!(editor.kept().layout.window(PanelId::Properties), None);
        assert_eq!(
            editor.open_in(PanelZone::RightBottom),
            Some(PanelId::Properties)
        );
        // The layout of the opening puts every window back.
        play(Action::PanelDetach(PanelId::Log, frame), &mut session);
        play(Action::ResetLayout, &mut session);
        assert_eq!(
            session.editor.kept().layout,
            crate::layout::Layout::opening()
        );
    }

    #[test]
    fn every_panel_of_the_main_window_hides_for_the_view_and_comes_back_as_it_was() {
        let (mut host, mut session) = opened();
        // As the window plays it: a switch flips what the editor shows.
        let mut play = |action: Action, session: &mut crate::session::Session| {
            let (name, refused) = host.play(action.now(&session.editor), false);
            assert!(refused.is_none(), "{name} taken");
            assert_eq!(host.boundary(session), 1, "{name} applied");
        };
        let frame = t3dd_math::Rect {
            left: 40.0,
            top: 60.0,
            width: 300.0,
            height: 400.0,
        };
        // The log in a window of its own stays open there; every panel in a zone hides.
        play(Action::PanelDetach(PanelId::Log, frame), &mut session);
        let before = session.editor.kept().panels;
        play(Action::ToggleMaximize, &mut session);
        let editor = &session.editor;
        assert!(editor.maximized());
        assert!(
            PanelZone::ALL
                .into_iter()
                .all(|zone| editor.open_in(zone).is_none())
        );
        assert!(editor.open(PanelId::Log), "its window stays");
        assert_eq!(
            editor.panels_kept(),
            before,
            "the file keeps what comes back"
        );
        // A panel opened meanwhile closes when the others come back, as they were.
        play(Action::Panel(PanelId::History, true), &mut session);
        assert!(session.editor.maximized(), "still for the view");
        play(Action::ToggleMaximize, &mut session);
        assert!(!session.editor.maximized());
        assert_eq!(session.editor.kept().panels, before);
        // By its key, Shift and Space; Space alone is no shortcut of it.
        let space = (LogicalKey::Named(NamedKey::Space), Some(KeyPlace::Space));
        assert_eq!(
            key_action(&space.0, space.1, KeyModifiers::SHIFT),
            Some(Action::ToggleMaximize)
        );
        assert_eq!(key_action(&space.0, space.1, KeyModifiers::NONE), None);
        // The layout of the opening ends it.
        play(Action::ToggleMaximize, &mut session);
        play(Action::ResetLayout, &mut session);
        assert!(!session.editor.maximized());
        assert_eq!(session.editor.kept().panels, crate::session::OPENING_PANELS);
    }

    #[test]
    fn the_camera_frames_an_entity_by_its_command_and_refuses_one_gone() {
        let (mut host, mut session) = opened();
        // An entity away from where the camera looks at the start.
        let (entity, Seen { at, .. }) = entity_away_from_target(&mut session);
        for (target, refused) in [(entity, false), (EntityHandle::DANGLING, true)] {
            let _ = host.play(Action::Frame(target), false);
            host.boundary(&mut session);
            let status = host.answer().map(|envelope| envelope.status);
            assert_eq!(status == Some(Status::Done), !refused, "{status:?}");
        }
        assert_eq!(session.editor.camera.target(), at);
        assert_eq!(
            LogTopic::of_command("editor.camera_target.set"),
            LogTopic::Document
        );
    }

    /// The camera put back where it started keeps the field of view of the bar and the shape of
    /// the view: a frame asked in the same batch frames as one asked alone, never on the square
    /// view of the start.
    #[test]
    fn the_camera_put_back_keeps_its_lens_for_a_frame_asked_after() {
        let (mut host, mut session) = opened();
        crate::test_kit::without_time_limit(&mut host);
        let (entity, _) = first_entity(&mut session, "an entity with a shape", |seen| {
            seen.kind.has_shape()
        });
        // A view twice as high as wide, a field of view of 70 degrees.
        let lensed = || {
            let mut camera = crate::space::Camera::start();
            camera.set_lens(70_f32.to_radians(), 0.5);
            camera
        };
        let mut play = |session: &mut crate::session::Session, actions: &[Action]| {
            for action in actions {
                let _ = host.play(*action, false);
            }
            let applied = host.boundary(session);
            assert_eq!(
                applied,
                t3dd_base::saturated_u32(actions.len()),
                "one batch"
            );
        };
        session.editor.camera = lensed();
        session.editor.camera.frame(Vec3::ZERO, Vec3::ONE);
        play(&mut session, &[Action::CameraBack, Action::Frame(entity)]);
        let after_back = session.editor.camera;
        session.editor.camera = lensed();
        play(&mut session, &[Action::Frame(entity)]);
        assert_eq!(after_back, session.editor.camera);
    }

    #[test]
    fn the_camera_frames_the_entity_chosen_by_its_command_and_refuses_with_none_chosen() {
        let (mut host, mut session) = opened();
        let (entity, Seen { at, .. }) = entity_away_from_target(&mut session);
        let mut frame = |session: &mut crate::session::Session| {
            let _ = host.play(Action::FrameChosen, false);
            host.boundary(session);
            host.answer().map(|envelope| envelope.status)
        };
        session
            .editor
            .kept_mut(super::Writ::for_tests())
            .selection
            .clear();
        assert_ne!(frame(&mut session), Some(Status::Done), "none chosen");
        assert_eq!(
            session.editor.camera.target(),
            crate::space::Camera::start().target()
        );
        session
            .editor
            .kept_mut(super::Writ::for_tests())
            .selection
            .choose(entity);
        assert_eq!(frame(&mut session), Some(Status::Done));
        assert_eq!(session.editor.camera.target(), at);
    }

    #[test]
    fn an_entity_named_again_by_its_command_is_one_step_of_undo_and_an_empty_name_is_refused() {
        let (mut host, mut session) = opened();
        let (entity, Seen { naming: before, .. }) =
            first_entity(&mut session, "an entity in the world", |_| true);
        use crate::session::Session;
        let mut play = |session: &mut Session, name: &str| {
            let args = NameArgs {
                entity: entity_args(entity),
                name: name.to_owned(),
            };
            host.lend("editor.entity_name.set", &args);
            host.boundary(session);
            host.answer().map(|envelope| envelope.status)
        };
        let name_of = |session: &mut Session| {
            let mut name = String::new();
            if let Some(values) = session.swarm.read(entity) {
                crate::panels::write_name(&mut name, values.naming, session.names.all());
            }
            name
        };
        assert_eq!(play(&mut session, "  Table "), Some(Status::Done));
        assert_eq!(
            name_of(&mut session),
            "Table",
            "its spaces at the ends left out"
        );
        assert_eq!(
            session.editor.history.steps().count(),
            1,
            "one step of undo"
        );
        // The same name again: nothing more to undo.
        play(&mut session, "Table");
        assert_eq!(session.editor.history.steps().count(), 1);
        // Spaces alone are no name.
        assert_ne!(play(&mut session, "   "), Some(Status::Done));
        assert_eq!(name_of(&mut session), "Table");
        // Past the longest name, cut on a letter.
        let long = "é".repeat(crate::swarm::NAME_BYTES);
        play(&mut session, &long);
        assert_eq!(name_of(&mut session).len(), crate::swarm::NAME_BYTES);
        // A name of the scene is one of the scene's: no name kept for it.
        let kept = session.names.all().len();
        play(&mut session, "Floor");
        assert_eq!(session.names.all().len(), kept);
        // Undone three times: the name it had.
        for _ in 0..3 {
            let _ = host.play(Action::Undo, false);
            host.boundary(&mut session);
        }
        let after = session.swarm.read(entity).map(|values| values.naming);
        assert_eq!(after, Some(before));
    }

    #[test]
    fn a_log_cleared_is_empty_and_writes_again_from_its_start() {
        let mut log = Log::new(LOG_ROOM);
        let about = (LogLevel::Error, LogTopic::Import);
        log.noted(["a", "1", "b"], about);
        log.noted(["c", "2", "d"], about);
        let version = log.version;
        log.clear();
        assert_eq!(log.lines().count(), 0);
        assert!(log.last().is_none());
        assert!(log.version > version, "the panel paints again");
        log.noted(["e", "3", "f"], about);
        assert_eq!(
            log.lines()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            ["e · 3 · f"]
        );
        assert_eq!(log.last().map(|line| (line.level, line.topic)), Some(about));
    }
}

#[cfg(test)]
mod capture_tests {
    use super::{
        Action, BOUND, BOUND_COUNT, Held, KEYS, SLOTS, Shortcuts, bound_rank, combination_words,
        control_key, defaults, mods_of, read_combination,
    };
    use crate::labels::Label;
    use t3dd_controls::widgets::{Key, Mods};
    use t3dd_platform::{KeyModifiers, KeyPlace, LogicalKey as Logical, NamedKey};

    #[test]
    fn a_shortcut_is_read_as_the_capture_shows_it() {
        let command = Mods::NONE.with_command(true);
        assert_eq!(
            defaults(Action::Quit),
            [Some((Key::Letter('q'), command)), None]
        );
        assert_eq!(
            defaults(Action::Redo),
            [Some((Key::Letter('z'), command.with_shift(true))), None]
        );
        assert_eq!(
            defaults(Action::ChooseNone),
            [Some((Key::Escape, Mods::NONE)), None]
        );
    }

    #[test]
    fn a_command_of_two_keys_has_both_places_filled_each_once() {
        // Backspace and Delete both remove, Backspace first, the key every keyboard has; their
        // places on the keyboard are not read twice.
        assert_eq!(
            defaults(Action::Remove),
            [
                Some((Key::Backspace, Mods::NONE)),
                Some((Key::Delete, Mods::NONE))
            ]
        );
    }

    /// Every action a key plays by default is listed once on the page of the shortcuts, and has a
    /// combination it captures; the steps of the camera, its numbered views and its walk are listed
    /// with none (the letters of the left hand fly the camera while a button holds it, and only a
    /// profile gives keys to the views and to the walk).
    #[test]
    fn every_action_a_key_plays_is_listed_once_with_a_combination() {
        for (index, action) in BOUND.iter().enumerate() {
            assert_eq!(bound_rank(*action), Some(index), "{action:?} listed once");
            let keyed = KEYS.iter().any(|(_, known, _)| known == action);
            let step = matches!(
                action,
                Action::Camera(..) | Action::View(_) | Action::ToggleWalk
            );
            assert_eq!(keyed, !step, "{action:?}");
            assert_eq!(defaults(*action) != [None, None], !step, "{action:?}");
        }
        for (_, action, _) in KEYS {
            assert!(bound_rank(*action).is_some(), "{action:?}");
        }
    }

    /// The signs of the keys and of the labels are those the text lays out before the images. Fault
    /// to see failing: a sign added here alone, its font read during an image.
    #[test]
    fn the_signs_of_the_interface_are_those_the_text_prepares() {
        let keys = super::KEY_WORDS.keys.iter().map(|(_, words)| *words);
        // The comments apart: nothing draws them.
        let labels = include_str!("labels.rs").lines();
        let labels = labels.filter(|line| !line.trim_start().starts_with("//"));
        let mods = super::KEY_WORDS.mods.into_iter();
        for sign in mods.chain(keys).chain(labels).flat_map(str::chars) {
            // From the arrows to the last of the signs, the letters and their punctuation apart.
            let is_sign = ('\u{2190}'..='\u{2BFF}').contains(&sign);
            assert!(
                !is_sign || t3dd_controls::text::WARM_SHAPES.contains(sign),
                "{sign}"
            );
        }
    }

    /// Every combination the page captures is written in its words and read back the same: the
    /// arguments of `editor.shortcut.set`.
    #[test]
    fn a_combination_written_in_its_words_reads_back_the_same() {
        for action in BOUND {
            for combination in defaults(action).into_iter().flatten() {
                let words = combination_words(combination);
                assert_eq!(read_combination(&words), Some(combination), "{words}");
            }
        }
        let held = Mods::NONE.with_command(true).with_alt(true);
        assert_eq!(read_combination("⌥⌘U"), Some((Key::Letter('u'), held)));
        assert_eq!(read_combination("Esc"), Some((Key::Escape, Mods::NONE)));
        assert_eq!(read_combination("⌘"), None, "keys held alone");
        assert_eq!(read_combination("two"), None);
        // A letter whose capitals are not one letter that gives it back (German, Turkish, Greek)
        // is written as it is, and reads back the same.
        for typed in ["ß", "ı", "ς", "é", "U", "!"] {
            let Some(captured) = t3dd_controls::widgets::single_key(typed) else {
                panic!("{typed} is one key");
            };
            for combination in [captured, (captured.0, Mods::NONE.with_command(true))] {
                let words = combination_words(combination);
                assert_eq!(
                    read_combination(&words),
                    Some(combination),
                    "{typed}: {words}"
                );
            }
        }
    }

    /// A letter held with Command and Shift comes in capitals: its shortcut captured as the page
    /// writes it plays, and the capture reads it in its small case, the case the words read back.
    #[test]
    fn a_letter_held_with_command_and_shift_plays_the_shortcut_given_it() {
        let mut shortcuts = Shortcuts::new();
        let Some(undo) = read_combination("⇧⌘U") else {
            panic!("⇧⌘U writes a combination");
        };
        assert!(shortcuts.set(Action::Undo, 0, Held::Given(Some(undo))));
        let capital = Logical::Sign("U");
        let held = KeyModifiers::SUPER.with(KeyModifiers::SHIFT, true);
        assert_eq!(
            shortcuts.action_of(&capital, Some(KeyPlace::KeyU), held),
            Some(Action::Undo)
        );
        assert_eq!(control_key(&capital, mods_of(held)), Some(undo.0));
        // Redo, held by default with Command and Shift, is the one a capture of ⇧⌘Z meets.
        let redo = control_key(&Logical::Sign("Z"), mods_of(held));
        assert_eq!(
            redo.map(|key| (key, mods_of(held))),
            defaults(Action::Redo)[0]
        );
    }

    /// A combination given plays its action, and the keys it replaces no longer do; given back
    /// its default, the keys by default play again (Delete in each of its forms). The words of
    /// the menus follow, written once from the signs of the page.
    #[test]
    fn a_shortcut_given_plays_from_the_next_press_and_its_old_keys_no_longer() {
        let mut shortcuts = Shortcuts::new();
        let u = Logical::Sign("u");
        let z = Logical::Sign("z");
        let (u_place, z_place) = (Some(KeyPlace::KeyU), Some(KeyPlace::KeyZ));
        let command = KeyModifiers::SUPER;
        assert_eq!(
            shortcuts.action_of(&z, z_place, command),
            Some(Action::Undo)
        );
        assert_eq!(shortcuts.words(Action::Undo), Some("⌘Z"));
        let version = shortcuts.version();
        let undo_u = (Key::Letter('u'), Mods::NONE.with_command(true));
        assert!(shortcuts.set(Action::Undo, 0, Held::Given(Some(undo_u))));
        assert!(
            shortcuts.version() > version,
            "what shows them reads them again"
        );
        assert_eq!(
            shortcuts.action_of(&u, u_place, command),
            Some(Action::Undo)
        );
        assert_eq!(shortcuts.action_of(&z, z_place, command), None);
        assert_eq!(shortcuts.words(Action::Undo), Some("⌘U"));
        // Backspace, the key a menu writes beside removing: emptied, neither its name nor its
        // place removes any more, and the menu writes Delete, its other place.
        let backspace = Logical::Named(NamedKey::Backspace);
        let backspace_place = Some(KeyPlace::Backspace);
        let none = KeyModifiers::NONE;
        assert_eq!(shortcuts.words(Action::Remove), Some("⌫"));
        assert!(shortcuts.set(Action::Remove, 0, Held::Given(None)));
        assert_eq!(shortcuts.action_of(&backspace, backspace_place, none), None);
        assert_eq!(
            shortcuts.words(Action::Remove),
            Some("⌦"),
            "its other place"
        );
        // Its default again: every form of the key plays.
        assert!(shortcuts.set(Action::Remove, 0, Held::Default));
        assert_eq!(
            shortcuts.action_of(&backspace, backspace_place, none),
            Some(Action::Remove)
        );
        assert!(
            !shortcuts.set(Action::Remove, 0, Held::Default),
            "as it stands: no change"
        );
        // The escape key is written by the signs of the page, in every language.
        assert_eq!(shortcuts.words(Action::ChooseNone), Some("Esc"));
        assert!(bound_rank(Action::ClearLog).is_none());
        assert_eq!(shortcuts.words(Action::ClearLog), None);
    }

    /// The shortcuts written in their file read back the same, place by place: given, emptied,
    /// a combination taken from another action; their keys by default write nothing. A file of
    /// another version, an action or a place unknown, keys no press makes: nothing is read.
    #[test]
    fn the_shortcuts_written_in_their_file_read_back_the_same() {
        let mut shortcuts = Shortcuts::new();
        assert_eq!(shortcuts.written().lines().count(), 1, "the head alone");
        let command = Mods::NONE.with_command(true);
        let ss = (Key::Letter('ß'), command.with_shift(true));
        assert!(shortcuts.set(Action::Undo, 0, Held::Given(Some(ss))));
        assert!(shortcuts.set(
            Action::Undo,
            1,
            Held::Given(Some((Key::Backspace, Mods::NONE)))
        ));
        assert!(shortcuts.set(Action::TogglePause, 0, Held::Given(None)));
        let words = shortcuts.written();
        let (read, _, _) = match Shortcuts::read(&words, crate::settings::BoostKey::Shift) {
            Ok(read) => read,
            Err(why) => panic!("{why}: {words}"),
        };
        for action in BOUND {
            assert_eq!(read.places(action), shortcuts.places(action), "{action:?}");
            assert_eq!(read.words(action), shortcuts.words(action), "{action:?}");
        }
        for wrong in [
            words.replacen("shortcuts 3", "shortcuts 9", 1),
            format!("{words}place {BOUND_COUNT} 0 P\n"),
            format!(
                "{words}place {} {SLOTS} P\n",
                super::binding_name(0).unwrap_or_default()
            ),
            format!(
                "{words}place {} 0 ⌥P\n",
                super::binding_name(0).unwrap_or_default()
            ),
            format!("{words}nothing\n"),
        ] {
            assert!(
                Shortcuts::read(&wrong, crate::settings::BoostKey::Shift).is_err(),
                "{wrong}"
            );
        }
    }

    /// A file written before the keys of the tools gave R (free then, now kept by the row that
    /// pivots) to the pause, and G to the undo: R is left out, the pause keeps P; G is taken from
    /// the tool that moves, which no key plays then; both are told, with the action that loses
    /// them. The menu and the keyboard say the same.
    #[test]
    fn a_file_of_earlier_keys_reads_as_a_capture_gives_them() {
        let pause = bound_rank(Action::TogglePause).unwrap_or(usize::MAX);
        let undo = bound_rank(Action::Undo).unwrap_or(usize::MAX);
        // Written by the version before, which named an action by its number.
        let head = super::SHORTCUTS_HEAD_NUMBERED;
        let words = format!("{head}\nplace {pause} 0 L\nplace {undo} 1 G\n");
        let (read, left_out, signs_read) =
            match Shortcuts::read(&words, crate::settings::BoostKey::Shift) {
                Ok(read) => read,
                Err(why) => panic!("{why}: {words}"),
            };
        assert!(
            !signs_read,
            "no way of the flight read: nothing to say of it"
        );
        // A way of the flight given a letter by that version: said, its key read by its place.
        let back = bound_rank(super::FLY_WAYS[1].1).unwrap_or(usize::MAX);
        let flight = format!("{words}place {back} 1 J\n");
        let signs = Shortcuts::read(&flight, crate::settings::BoostKey::Shift)
            .map(|(_, _, signs_read)| signs_read);
        assert_eq!(signs, Ok(true), "{flight}");
        let letter = |sign| (Key::Letter(sign), Mods::NONE);
        assert_eq!(read.places(Action::TogglePause), [Held::Default; SLOTS]);
        assert_eq!(read.combinations(Action::Undo)[1], Some(letter('g')));
        assert_eq!(read.combinations(Action::ToolMove), [None, None]);
        assert_eq!(
            left_out,
            [
                (letter('l'), Action::TogglePause, Label::ShortcutLeftOut),
                (letter('g'), Action::ToolMove, Label::ShortcutLeftOut)
            ]
        );
        let g = (Logical::Sign("g"), Some(KeyPlace::KeyG));
        assert_eq!(
            read.action_of(&g.0, g.1, KeyModifiers::NONE),
            Some(Action::Undo)
        );
    }

    /// A combination moved from an action to another, the first one emptied, reads back without
    /// a word for the log, whatever the order of their lines: only a combination still held twice
    /// is told.
    #[test]
    fn a_combination_moved_to_another_action_reads_back_untold() {
        let first = BOUND[0];
        let Some((moved, keys)) = BOUND.into_iter().skip(1).find_map(|action| {
            let keys = defaults(action)[0]?;
            (action.context().meets(first.context()) && crate::sysmenu::kept_by_bar(keys).is_none())
                .then_some((action, keys))
        }) else {
            panic!("an action after the first with keys of its own");
        };
        let mut shortcuts = Shortcuts::new();
        assert!(shortcuts.set(first, 0, Held::Given(Some(keys))));
        assert_eq!(
            shortcuts.places(moved)[0],
            Held::Taken(keys),
            "taken from it"
        );
        assert_eq!(shortcuts.combinations(moved)[0], None, "shown empty");
        let words = shortcuts.written();
        let (read, left_out, _) = match Shortcuts::read(&words, crate::settings::BoostKey::Shift) {
            Ok(read) => read,
            Err(why) => panic!("{why}: {words}"),
        };
        assert_eq!(left_out, [], "nothing to tell: {words}");
        for action in BOUND {
            assert_eq!(read.places(action), shortcuts.places(action), "{action:?}");
        }
    }

    /// A file that gives a way of the flight keys held with the key of the boost (Shift and ↑)
    /// leaves them out, the place keeping its keys by default, and says so; Option and ↑ it
    /// takes.
    #[test]
    fn a_file_giving_the_flight_keys_held_with_the_boost_leaves_them_out() {
        let (back, left) = (super::FLY_WAYS[1].1, super::FLY_WAYS[2].1);
        let (Some(rank), Some(left_rank)) = (bound_rank(back), bound_rank(left)) else {
            panic!("keys fly back and left");
        };
        let name = |rank| super::binding_name(rank).unwrap_or_default();
        let words = format!(
            "{}\nplace {} 0 ⇧↑\nplace {} 0 ⌥↑\n",
            super::SHORTCUTS_HEAD,
            name(rank),
            name(left_rank)
        );
        let (read, left_out, _) = match Shortcuts::read(&words, crate::settings::BoostKey::Shift) {
            Ok(read) => read,
            Err(why) => panic!("{why}: {words}"),
        };
        let shift_up = (Key::Up, Mods::NONE.with_shift(true));
        assert_eq!(left_out, [(shift_up, back, Label::ShortcutKeyAlone)]);
        assert_eq!(read.places(back), [Held::Default; SLOTS]);
        let option_up = (Key::Up, Mods::NONE.with_alt(true));
        assert_eq!(read.places(left)[0], Held::Given(Some(option_up)));
    }

    /// A way given Option and ↑ while Shift is the key of the boost holds nothing once Option
    /// becomes it: its keys by default fly in its place (S back), and Option and ↑ is the boost
    /// and ↑, which flies forward.
    #[test]
    fn a_way_given_the_key_that_becomes_the_boost_gives_back_its_keys_by_default() {
        use crate::navigation::Way;
        use crate::settings::BoostKey;
        let mut shortcuts = Shortcuts::new();
        let back = super::FLY_WAYS[1].1;
        let option_up = (Key::Up, Mods::NONE.with_alt(true));
        assert!(shortcuts.set(back, 0, Held::Given(Some(option_up))));
        let s_key = Logical::Sign("s");
        let s_place = Some(KeyPlace::KeyS);
        let none = KeyModifiers::NONE;
        assert_eq!(
            shortcuts.way_of((s_place, &s_key), none, BoostKey::Shift),
            None
        );
        assert_eq!(
            shortcuts.way_of((s_place, &s_key), none, BoostKey::Alt),
            Some(Way::Back),
            "its keys by default in its place"
        );
        let up = Logical::Named(NamedKey::ArrowUp);
        let up_place = Some(KeyPlace::ArrowUp);
        assert_eq!(
            shortcuts.way_of((up_place, &up), KeyModifiers::ALT, BoostKey::Alt),
            Some(Way::Forward)
        );
    }

    /// A way of the flight is read by the place of its key on the keyboard, whatever the layout
    /// types there: on a layout where the key at the place of Z types W,
    /// that key flies the way given Z, and the key at the place of W flies forward by default;
    /// with Option the key of the boost, a way given a key alone flies with Option held.
    #[test]
    fn a_way_of_the_flight_is_read_by_the_place_of_its_key() {
        use crate::navigation::Way;
        use crate::settings::BoostKey;
        let mut shortcuts = Shortcuts::new();
        let back = super::FLY_WAYS[1].1;
        let z = (Key::Letter('z'), Mods::NONE);
        assert!(shortcuts.set(back, 0, Held::Given(Some(z))));
        let none = KeyModifiers::NONE;
        let typed_w = Logical::Sign("w");
        let typed_z = Logical::Sign("z");
        let z_place = Some(KeyPlace::KeyZ);
        let w_place = Some(KeyPlace::KeyW);
        let shift = BoostKey::Shift;
        assert_eq!(
            shortcuts.way_of((z_place, &typed_w), none, shift),
            Some(Way::Back)
        );
        assert_eq!(
            shortcuts.way_of((w_place, &typed_z), none, shift),
            Some(Way::Forward)
        );
        let typed_omega = Logical::Sign("Ω");
        let alt = KeyModifiers::ALT;
        assert_eq!(
            shortcuts.way_of((z_place, &typed_omega), alt, shift),
            None,
            "⌥Z: another"
        );
        assert_eq!(
            shortcuts.way_of((z_place, &typed_omega), alt, BoostKey::Alt),
            Some(Way::Back),
            "Option the boost"
        );
        assert_eq!(super::placed_key(z_place, &typed_w), Some(Key::Letter('z')));
    }

    /// What the keys of a French keyboard type, as the system says it.
    fn french() -> t3dd_platform::KeySigns {
        let mut signs = t3dd_platform::KeySigns::UNKNOWN;
        for (place, typed) in [
            (KeyPlace::KeyQ, "a"),
            (KeyPlace::KeyW, "z"),
            (KeyPlace::KeyE, "e"),
            (KeyPlace::KeyA, "q"),
            (KeyPlace::KeyS, "s"),
            (KeyPlace::KeyD, "d"),
            (KeyPlace::KeyZ, "w"),
            (KeyPlace::KeyM, ","),
            (KeyPlace::Comma, ";"),
        ] {
            assert!(signs.learn(place, typed), "{place:?}");
        }
        signs
    }

    /// The keys of the flight, read by their place, are written by the signs the keys of the person
    /// type, written again as another layout is chosen; the shortcuts themselves do not move.
    #[test]
    fn the_keys_of_the_flight_are_written_as_the_keyboard_types_them() {
        let mut shortcuts = Shortcuts::new();
        let written = |shortcuts: &Shortcuts| {
            super::FLY_WAYS.map(|(_, way)| shortcuts.words(way).unwrap_or_default().to_owned())
        };
        assert_eq!(written(&shortcuts), ["W", "S", "A", "D", "E", "Q"]);
        let version = shortcuts.version();
        shortcuts.follow_signs(&french());
        assert_ne!(shortcuts.version(), version, "what shows them reads again");
        assert_eq!(written(&shortcuts), ["Z", "S", "Q", "D", "E", "A"]);
        let version = shortcuts.version();
        shortcuts.follow_signs(&french());
        assert_eq!(shortcuts.version(), version, "nothing new");
        let forward = shortcuts
            .listed()
            .shortcuts
            .into_iter()
            .find(|row| row.action.ends_with(":forward"));
        let Some(forward) = forward else {
            panic!("the way forward is listed");
        };
        assert_eq!((&*forward.keys[0], &*forward.shown[0]), ("W", "Z"));
        // Another alphabet: the letter the key carries too.
        let mut russian = t3dd_platform::KeySigns::UNKNOWN;
        assert!(russian.learn(KeyPlace::KeyW, "ц"));
        shortcuts.follow_signs(&russian);
        assert_eq!(written(&shortcuts)[0], "W");
    }

    /// The letter a menu writes is the one of the key that plays, on every layout: ⌘Z and ⌘Q of a
    /// French keyboard, never the keys at their places on an American one, which type W and A; the
    /// place where the layout types no Latin letter.
    #[test]
    fn a_letter_written_in_a_menu_is_that_of_the_key_that_plays() {
        let shortcuts = Shortcuts::new();
        let (none, command) = (KeyModifiers::NONE, KeyModifiers::SUPER);
        let undo = Some(Action::Undo);
        for (typed, place, held, plays) in [
            ("z", KeyPlace::KeyW, command, undo),
            ("w", KeyPlace::KeyZ, command, None),
            ("q", KeyPlace::KeyA, command, Some(Action::Quit)),
            ("a", KeyPlace::KeyQ, command, Some(Action::ChooseAll)),
            (",", KeyPlace::KeyM, command, Some(Action::Settings(true))),
            (";", KeyPlace::Comma, command, None),
            ("я", KeyPlace::KeyZ, command, undo),
            ("Z", KeyPlace::KeyW, command, undo),
            ("F", KeyPlace::KeyF, none, Some(Action::FrameChosen)),
            ("а", KeyPlace::KeyF, none, Some(Action::FrameChosen)),
        ] {
            assert_eq!(
                shortcuts.action_of(&Logical::Sign(typed), Some(place), held),
                plays,
                "{typed} at {place:?}"
            );
        }
        assert_eq!(shortcuts.words(Action::Undo), Some("⌘Z"));
    }

    /// A key that types a sign of punctuation at the place of a letter plays that letter on a keyboard
    /// of another alphabet (Greek and Hebrew at Q), never on a Latin one (Dvorak at Q), which has the
    /// letter elsewhere.
    #[test]
    fn a_letter_plays_at_its_place_under_punctuation_of_another_alphabet_alone() {
        let quits = |typed, letter: (KeyPlace, &str)| {
            let mut signs = t3dd_platform::KeySigns::UNKNOWN;
            assert!(signs.learn(KeyPlace::KeyQ, typed) && signs.learn(letter.0, letter.1));
            let mut shortcuts = Shortcuts::new();
            shortcuts.follow_signs(&signs);
            let key = Logical::Sign(typed);
            shortcuts.action_of(&key, Some(KeyPlace::KeyQ), KeyModifiers::SUPER)
                == Some(Action::Quit)
        };
        assert!(quits(";", (KeyPlace::KeyA, "α")), "Greek");
        assert!(quits("/", (KeyPlace::KeyA, "ש")), "Hebrew");
        assert!(!quits("'", (KeyPlace::KeyX, "q")), "Dvorak");
    }

    /// A key that types an accented letter plays no command by its place: its keyboard is a Latin one,
    /// which has the letter elsewhere (`à` at Z on a Bépo keyboard, `å` at Q on a Swedish Dvorak one).
    #[test]
    fn an_accented_letter_plays_no_command_at_its_place() {
        let shortcuts = Shortcuts::new();
        for (typed, place) in [("à", KeyPlace::KeyZ), ("å", KeyPlace::KeyQ)] {
            assert_eq!(
                shortcuts.action_of(&Logical::Sign(typed), Some(place), KeyModifiers::SUPER),
                None,
                "{typed} at {place:?}"
            );
        }
    }

    /// F typed at the place of E, as on a Colemak keyboard, and S at its own place leave the key to
    /// a way of the flight; not once a person gave it to a command.
    #[test]
    fn a_letter_a_command_has_by_default_is_left_to_the_flight() {
        let mut shortcuts = Shortcuts::new();
        let none = KeyModifiers::NONE;
        let f = Logical::Sign("f");
        let up = Some(KeyPlace::KeyE);
        assert_eq!(shortcuts.action_of(&f, up, none), Some(Action::FrameChosen));
        assert!(shortcuts.yields_to_flight(&f, up, none));
        let s_key = Logical::Sign("s");
        assert!(shortcuts.yields_to_flight(&s_key, Some(KeyPlace::KeyS), none));
        let Some(given) = t3dd_controls::widgets::single_key("f") else {
            panic!("f is one key");
        };
        assert!(shortcuts.set(Action::CreateBox, 0, Held::Given(Some(given))));
        assert!(!shortcuts.yields_to_flight(&f, up, none));
    }

    /// The keys of the flight are shortcuts of their own, on the page with the others: W or ↑
    /// forward by default, Shift and Option held or not, never with Command or Control; out of a
    /// flight W plays no command; a key given to a way flies it, Shift held, and W no more; a
    /// letter of the flight given to a command of the view takes nothing from the flight.
    #[test]
    fn the_keys_of_the_flight_are_shortcuts_heard_without_command_nor_control() {
        use crate::navigation::Way;
        use crate::settings::BoostKey;
        let mut shortcuts = Shortcuts::new();
        let w_key = Logical::Sign("w");
        let up_key = Logical::Named(NamedKey::ArrowUp);
        let w = ((&w_key, &w_key), Some(KeyPlace::KeyW));
        let up = ((&up_key, &up_key), Some(KeyPlace::ArrowUp));
        let none = KeyModifiers::NONE;
        let forward = super::FLY_WAYS[0].1;
        assert!(BOUND.contains(&forward), "on the page of the shortcuts");
        assert_eq!(
            defaults(forward),
            [
                Some((Key::Letter('w'), Mods::NONE)),
                Some((Key::Up, Mods::NONE))
            ]
        );
        for held in [none, KeyModifiers::SHIFT, KeyModifiers::ALT] {
            assert_eq!(
                shortcuts.way_of((w.1, w.0.0), held, BoostKey::Shift),
                Some(Way::Forward)
            );
            assert_eq!(
                shortcuts.way_of((up.1, up.0.0), held, BoostKey::Shift),
                Some(Way::Forward)
            );
        }
        for held in [KeyModifiers::SUPER, KeyModifiers::CONTROL] {
            assert_eq!(
                shortcuts.way_of((w.1, w.0.0), held, BoostKey::Shift),
                None,
                "{held:?}"
            );
            assert_eq!(
                shortcuts.way_of((up.1, up.0.0), held, BoostKey::Shift),
                None,
                "{held:?}"
            );
        }
        assert_eq!(shortcuts.action_of(&w_key, w.1, none), None, "no command");
        // I given to the flight forward: I flies, Shift held too; W no more.
        let Some(i) = t3dd_controls::widgets::single_key("i") else {
            panic!("i is one key");
        };
        assert!(shortcuts.set(forward, 0, Held::Given(Some(i))));
        let capital = Logical::Sign("I");
        let i_place = Some(KeyPlace::KeyI);
        assert_eq!(
            shortcuts.way_of((i_place, &capital), KeyModifiers::SHIFT, BoostKey::Shift),
            Some(Way::Forward)
        );
        assert_eq!(shortcuts.way_of((w.1, w.0.0), none, BoostKey::Shift), None);
        // S given to the tool that moves: the flight keeps it.
        let Some(s) = t3dd_controls::widgets::single_key("s") else {
            panic!("s is one key");
        };
        assert!(shortcuts.set(Action::ToolMove, 0, Held::Given(Some(s))));
        let s_key = (Logical::Sign("s"), Some(KeyPlace::KeyS));
        assert_eq!(
            shortcuts.way_of((s_key.1, &s_key.0), none, BoostKey::Shift),
            Some(Way::Back)
        );
        assert_eq!(
            shortcuts.action_of(&s_key.0, s_key.1, none),
            Some(Action::ToolMove)
        );
    }

    /// A combination given by the command is taken from the place that held it, as the page
    /// replaces it: two actions never show one key; the other place of that action stays, and its
    /// keys by default given back take nothing.
    #[test]
    fn a_combination_given_is_taken_from_the_place_that_held_it() {
        let mut shortcuts = Shortcuts::new();
        let Some(p) = t3dd_controls::widgets::single_key("p") else {
            panic!("p is one key");
        };
        assert_eq!(shortcuts.combinations(Action::TogglePause)[0], Some(p));
        assert!(shortcuts.set(Action::CreateBox, 0, Held::Given(Some(p))));
        assert_eq!(shortcuts.combinations(Action::TogglePause), [None, None]);
        assert_eq!(shortcuts.words(Action::TogglePause), None);
        let press = (Logical::Sign("p"), Some(KeyPlace::KeyP));
        let none = KeyModifiers::NONE;
        assert_eq!(
            shortcuts.action_of(&press.0, press.1, none),
            Some(Action::CreateBox)
        );
        // Backspace, the first place of removing, taken by the undo: Delete stays.
        let backspace = (Key::Backspace, Mods::NONE);
        assert!(shortcuts.set(Action::Undo, 1, Held::Given(Some(backspace))));
        assert_eq!(
            shortcuts.combinations(Action::Remove),
            [None, defaults(Action::Remove)[1]]
        );
        // Removing given its defaults back: the undo keeps Backspace too.
        assert!(shortcuts.set(Action::Remove, 0, Held::Default));
        assert_eq!(shortcuts.combinations(Action::Undo)[1], Some(backspace));
    }

    /// A letter captured is the sign its key types, never taken for the key by default at a
    /// place that writes the same: on a French keyboard, quitting captured on the key marked Q
    /// (the place of A) plays on that key, and no longer on the place of Q, marked A.
    #[test]
    fn a_letter_captured_like_its_default_plays_on_the_key_that_types_it() {
        let mut shortcuts = Shortcuts::new();
        let typed = (Key::Letter('q'), Mods::NONE.with_command(true));
        assert_eq!(Some(typed), defaults(Action::Quit)[0], "the same words");
        assert!(shortcuts.set(Action::Quit, 0, Held::Given(Some(typed))));
        assert_eq!(shortcuts.places(Action::Quit)[0], Held::Given(Some(typed)));
        let command = KeyModifiers::SUPER;
        // The key marked Q, at the place of A, types q.
        let marked_q = (Logical::Sign("q"), Some(KeyPlace::KeyA));
        assert_eq!(
            shortcuts.action_of(&marked_q.0, marked_q.1, command),
            Some(Action::Quit)
        );
        // The key marked A, at the place of Q, quits no more: it plays what A plays.
        let marked_a = (Logical::Sign("a"), Some(KeyPlace::KeyQ));
        assert_eq!(
            shortcuts.action_of(&marked_a.0, marked_a.1, command),
            Some(Action::ChooseAll)
        );
    }

    /// The moves of the pointer folded into one image go as far as played one by one, the farthest
    /// the camera goes at once set low: none lost, none refused, never more calls than moves. The
    /// fault: the moves of a slow image were cut to one step.
    #[test]
    fn the_moves_of_an_image_go_as_far_as_one_by_one() {
        let slide = Action::Slide(-9.0, 3.0);
        assert_eq!(slide.in_steps(10.0, 5), (slide, 1), "within it: one call");
        assert_eq!(slide.in_steps(3.0, 5), (Action::Slide(-3.0, 1.0), 3));
        assert_eq!(slide.in_steps(1.0, 5), (Action::Slide(-1.0, 0.6), 5));
        let walk = Action::Look(0.4, 0.2, 4.0);
        assert_eq!(walk.in_steps(2.0, 9), (Action::Look(0.2, 0.1, 2.0), 2));
        let turn = Action::Camera(1.0, 2.0, 3.0);
        assert_eq!(turn.in_steps(0.1, 5), (turn, 1), "no distance: whole");
    }

    /// A step of a gesture longer than the farthest the camera goes at once is cut there, so that
    /// a slow image never leaves the camera stuck on refusals (finding 15).
    #[test]
    fn a_step_of_a_gesture_past_the_travel_of_the_camera_is_cut_not_refused() {
        let most = 10.0;
        assert_eq!(
            Action::Fly(1.0, 0.0, 0.0, 25.0).within_travel(most),
            Action::Fly(1.0, 0.0, 0.0, 10.0)
        );
        assert_eq!(
            Action::Slide(-40.0, 3.0).within_travel(most),
            Action::Slide(-10.0, 3.0)
        );
        assert_eq!(
            Action::Look(0.1, 0.0, 12.0).within_travel(most),
            Action::Look(0.1, 0.0, 10.0)
        );
        // A bound no single precision number holds: the cut stays under it, as the command
        // compares it, never a hair past (finding B1).
        let most = 1.1_f64;
        let Action::Fly(.., cut) = Action::Fly(1.0, 0.0, 0.0, 5.0).within_travel(most) else {
            panic!("a flight");
        };
        assert!(f64::from(cut) <= most, "{cut} past {most}");
        let Action::Slide(back, _) = Action::Slide(-5.0, 0.0).within_travel(most) else {
            panic!("a slide");
        };
        assert!(f64::from(back.abs()) <= most, "{back} past {most}");
    }
}

// The commands of the document of the scene, called as a terminal calls them.
#[cfg(test)]
mod scene_tests;
#[cfg(test)]
mod way_back_tests;

// The objects of the scene, edited as a terminal or an agent does.
#[cfg(test)]
mod object_tests;
