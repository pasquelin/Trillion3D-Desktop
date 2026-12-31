//! The self-test (`--self-test`): the editor changes its own window, through the window
//! library, as a person would by hand, and checks what it shows. Several rounds of sizes (smaller,
//! larger, odd in points, very small, back to the start), then minimized and restored, hidden and
//! shown. Then, through the very functions the events of the mouse and of the keys call, with
//! positions and clicks given: the swarm made by its key, paused, played (it moves), paused,
//! undone, refused at the fewest; a button of a rail pointed at (seen lighter), held (seen lit),
//! released (its panel opens), closed again, held and released off it (nothing); the tree closed
//! and opened by its rail; a box made by its key once the view has the hand (not while a press in
//! the folders of the browser has it), undone, redone, removed (likewise); an entity chosen by the tree and
//! by the view; the camera put back and the view noted, S moving nothing out of a flight, walked,
//! orbited, slid, brought closer and turned by the gestures of each button, flown on W while the
//! right button is held (Option the key of the boost, a press of the left during the flight
//! starting nothing), brought closer by the wheel, put back (the view as noted); the
//! box chosen moved along an axis and coloured, each undone (the view as noted); the tools taken in
//! turn; the window of settings opened by Cmd+, and by the gear, closed by Escape, every window
//! hidden and shown again at once while it is open, as the screen put to sleep and woken; at last
//! Cmd+Q. Every action goes through the engine's registry of commands: the log says
//! each command and its answer, and the step checks it.
//!
//! It fails, and the editor ends with a code other than 0, when: an image is composed or presented
//! at another size than the window's; a size asked is not reached in time, or the surface stays
//! behind the images composed more than a few images; the surface gives no image more than a few
//! times in a row; an image is presented while the window is hidden; the loop
//! spins while there is nothing to show; the images do not come back once the window shows again;
//! a zone spills over the image or two overlap, at any size; a click does not do what its button
//! says, or does something when released off it; or the bridge refuses anything.
//!
//! It checks the images the editor composes, not what the screen shows: while another window
//! covers this one, the system asks it no drawing and gives it no image to present, so the loop
//! composes each image itself and does not present it; the test checks it all the same. Only a
//! window minimized or hidden composes nothing.
//!
//! This module decides, from values; the loop of events applies its orders and reports to it
//! (`app/self_test_loop.rs`). Both live only in a build that turns on the feature `self-test`
//! (`cargo run --release -p t3dd_editor --features self-test -- --self-test`): the editor shipped
//! holds none of the self-test, neither its script, nor its orders, nor what it reads.

use std::time::{Duration, Instant};

use t3dd_platform::{KeyModifiers, KeyPlace};

use crate::app::OpenGesture;
use crate::command::Action;
use crate::config::CaptureSeen;
use crate::desk::PixelSize;
use crate::editor_windows::Part;
use crate::labels::Language;
use crate::navigation::ViewButton;
use crate::panels::{
    BAR_FILES, BAR_SCENE, LIST_GAME_VIEW as GAME_VIEW, LIST_GEN_FAMILY as GEN_FAMILY,
    LIST_GEN_OPERATION as GEN_OPERATION, LIST_SCENE_ORDER as SCENE_ORDER,
};
use crate::picker::PickerSeen;
use crate::sample_data::PageId;
use crate::session::{PanelId, WindowKind};
use crate::settings::{EditorSettings, NavigationSettings};
use crate::shell::Row;
use crate::surfaces::Owner;
use crate::ui::{Edge, Hit, Look};
use crate::view_tools::{self, Bar};
use t3dd_controls::widgets::{Cursor, Key, Mods};

/// Fixed (structure): the script of the self-test: the rows of the tree a search for « Light »
/// finds (the two lights of the scene).
const LIGHT_ROWS: usize = 2;

/// Fixed (structure): the script of the self-test: a module of example off at the opening (its
/// place in the window of the modules).
const MODULE_OFF: usize = 4;

/// Fixed (structure): the script of the self-test: the third line of a list, a kind, a model or a
/// tile it chooses.
const THIRD: usize = 2;
/// Fixed (structure): the script of the self-test: the fifth line of a list it chooses.
const FIFTH: usize = 4;
/// Fixed (structure): the script of the self-test: the sixth line of a list it chooses.
const SIXTH: usize = 5;

/// Fixed (structure): the rounds of sizes.
const ROUNDS: usize = 3;

/// Fixed (structure): the sizes tried, in points: smaller, larger, odd, very small.
const SMALLER_POINTS: (f64, f64) = (640.0, 400.0);
/// Fixed (structure): the larger size tried, in points.
const LARGER_POINTS: (f64, f64) = (1440.0, 900.0);
/// Fixed (structure): the odd size tried, in points.
const ODD_POINTS: (f64, f64) = (777.0, 555.0);
/// Fixed (structure): the very small size tried, in points.
const TINY_POINTS: (f64, f64) = (160.0, 100.0);

/// Fixed (structure): images to hold at a state before the step is done.
const HOLD_IMAGES: u32 = 30;

/// Fixed (structure): how long a state may take to be shown. Not a setting: the self-test, built with its
/// feature alone, judges the editor by it; a machine that chose it would choose its verdict.
const SETTLE_TIMEOUT: Duration = Duration::from_secs(3);

/// Fixed (structure): how long a world may take to be made. Not a setting, as [`SETTLE_TIMEOUT`].
const WORLD_TIMEOUT: Duration = Duration::from_secs(10);

/// Fixed (structure): how long the window stays hidden. Not a setting, as [`SETTLE_TIMEOUT`].
const HIDDEN_HOLD: Duration = Duration::from_millis(1500);

/// Fixed (structure): the step of the clock the bubbles of help read, in whole milliseconds: one
/// that rested its delay by that clock may have rested up to a step less. Not a setting: it follows the
/// unit of that clock.
const BUBBLE_CLOCK: Duration = Duration::from_millis(1);

/// Fixed (structure): the updates of the screen in a row that may give no image to present into.
const MAX_NO_IMAGES_IN_A_ROW: u64 = 3;

/// Fixed (structure): the images that may be composed in a row at a size the layer of the surface has
/// not taken yet: the surface is lent for it at the next turn of its thread and comes back at the
/// next turn of the loop, an image or two later. Counted on the images the screen paces: those of a
/// window covered follow each other faster than the surface is lent, and the step that waits for the
/// size says whether it is taken.
const MAX_IMAGES_BEFORE_THE_SIZE_IS_TAKEN: u32 = 3;

/// Fixed (structure): the most turns a second the loop may make while nothing shows.
const MAX_IDLE_TURNS_PER_SECOND: f64 = 30.0;

/// Fixed (structure): a drag in the view, in pixels across and down; turns of the wheel, in lines.
const DRAG_PIXELS: (f64, f64) = (120.0, 40.0);
/// Fixed (structure): the turns of the wheel the test plays, in lines.
const WHEEL_LINES: f32 = 2.0;

/// Fixed (structure): how far the test drags the handle of an edge, in pixels.
const EDGE_DRAG: f64 = 40.0;

/// Fixed (structure): the row of the tree the test clicks: the box of the scene, under the floor.
const TREE_ROW: usize = 1;

/// The shortcut of the undo, the one of the pause of the world, the two of removing, as their
/// captures show them.
const UNDO_KEYS: (Key, Mods) = (Key::Letter('z'), Mods::NONE.with_command(true));
const PAUSE_KEYS: (Key, Mods) = (Key::Letter('p'), Mods::NONE);
const DELETE_KEYS: (Key, Mods) = (Key::Delete, Mods::NONE);
const BACKSPACE_KEYS: (Key, Mods) = (Key::Backspace, Mods::NONE);

/// The boxes of the swarm the key + makes.
const SWARM: u64 = crate::swarm::BASE_ENTITIES;

/// Fixed (format): its choice Option, by its rank among the choices, as the window writes it
/// (Shift first, then Option).
const BOOST_KEY_OPTION: &str = "1";

/// What the loop of events does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Order {
    /// Asks this of the window, through the window library.
    Window(WindowOrder),
    /// Plays this with the mouse or the keys, through the functions their events call.
    Gesture(Gesture),
}

/// What the loop of events asks of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum WindowOrder {
    Resize(PixelSize),
    Minimize(bool),
    Show(bool),
    /// Hides or shows every window of the editor that presents, all at once: as the screen put
    /// to sleep then woken (which the test cannot ask of the system), every window then sends its
    /// images at the same update of the screen, through the one queue.
    ShowAll(bool),
}

/// What the loop of events plays as a person would with the mouse and the keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Gesture {
    /// Moves the mouse to this place.
    Point(Target),
    /// Presses the left button of the mouse where it is; releases it.
    Press,
    Release,
    /// Moves the mouse to the middle of the button of this action, presses and releases there.
    Click(Action),
    /// Presses the key at this place of the keyboard, with Command held or not.
    Key(KeyPlace, bool),
    /// Moves the mouse to the middle of the view, away from any button, presses the button of
    /// this gesture of the camera with its keys held, moves by this many pixels, releases.
    Drag(CameraDrag, f64, f64),
    /// Presses the middle button in the middle of the view, away from any button, and releases
    /// it there: the view takes the hand, nothing moves, nothing is chosen.
    HandToView,
    /// Presses the right button in the middle of the view, away from any button, then this key
    /// of the flight (on), which it holds; or lets the key and the button go (off).
    Fly(KeyPlace, bool),
    /// During a flight, holds Option, then presses and releases the left button where the
    /// pointer is: a press during a flight starts no gesture, and Option, the key of the boost,
    /// held on until the flight ends, makes it faster.
    PressInFlight,
    /// Moves the mouse to the middle of the view, turns the wheel by this many lines.
    Wheel(f32),
    /// Clicks the row of this rank among those the tree shows: its entity is to be chosen.
    ChooseRow(usize),
    /// Presses on the axis x of the entity chosen, drags along it, releases.
    DragAxis,
    /// Clicks the field of the position on this axis, types these words, presses Enter.
    Field(u8, &'static str),
    /// Clicks this part of the line of the position of the entity chosen.
    PositionLine(LinePart),
    /// Clicks the field of the name of the entity chosen, chooses all its words, types these
    /// instead, presses Enter.
    EntityName(&'static str),
    /// Clicks the search of the bar of a collection of this place, chooses all its words, types
    /// these instead.
    BarSearch(u8, &'static str),
    /// Clicks the value of the field of the colour of the entity chosen, types this colour
    /// instead, presses Enter.
    Colour(&'static str),
    /// Clicks this row of the menus of the system: the event the system gives for it.
    SystemMenu(Row),
    /// The button of the system that closes the window of settings, as the system reports it.
    CloseSettingsBySystem,
    /// Clicks the search of the panel of things to place, types these words, walks down to the
    /// first line found and takes it with Enter.
    Place(&'static str),
    /// Presses this part of this window of the editor, as the mouse would.
    InWindow(WindowKind, Part),
    /// The button of the system that closes this window of the editor.
    CloseWindowBySystem(WindowKind),
    /// Changes the line of this name of the window of settings to these words, waiting for Apply,
    /// as typed in its control.
    Stage(&'static str, &'static str),
    /// Presses the button of this place of the question open (0 its default, 1 the one that
    /// cancels).
    DialogButton(usize),
    /// Answers the question of a close with changes not saved, as its buttons would.
    AnswerClose(crate::asks::Keep),
    /// Applies this value to the setting of this name (none: its default), as OK in the window
    /// of settings does.
    Setting(&'static str, Option<&'static str>),
    /// Clicks the control of the first field of the form of this place, types these words,
    /// leaves it by Tab.
    Form(u8, &'static str),
    /// Clicks the kind of this place in the library, then its first template.
    LibraryTile(usize),
    /// Presses the control of the line of this name of the window of settings: its list opens.
    OpenList(&'static str),
    /// Presses the window of settings away from its controls, on the title of its page.
    PressAway,
    /// Clicks the line of this rank of the list open in its surface (in the menu of the project,
    /// its rules counted; in the list of the models, among those found).
    ChooseInSurface(usize),
    /// Presses the line of this rank of the list open in its surface, without releasing.
    PressInSurface(usize),
    /// Releases the press over the line of this rank of the list open in its surface.
    ReleaseInSurface(usize),
    /// Clicks the row of the panel of the history just above the one the scene stands on.
    HistoryBack,
    /// Presses the « + » of the line of the collections of the file browser.
    NewCollection,
    /// The application passes to the background (another comes in front), as the system says
    /// it: no window of the editor has the focus.
    Leave,
    /// Presses the capture of this place of the shortcut of this action in the window of
    /// settings, then this combination, if one is given.
    Shortcut(Action, usize, Option<(Key, Mods)>),
    /// Presses the button that replaces of the warning of a combination held.
    ReplaceShortcut,
    /// Presses the button of the line of the shortcut of this action that puts its defaults back.
    ResetShortcut(Action),
    /// Drags across the square of the picker of a colour open in its window.
    DragPicker,
    /// Presses this key in the window of the picker of a colour open.
    PickerKey(Key),
    /// The button of the system that closes the window of the picker of a colour.
    ClosePickerBySystem,
    /// Drags the handle of this edge between the zones by this many pixels across and down.
    DragEdge(Edge, f64, f64),
    /// Plays this gesture `--open` plays too (the same gesture, written once).
    Open(OpenGesture),
}

/// A gesture of the camera a drag in the view plays (`navigation.rs`, profile `studio`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CameraDrag {
    /// The left button alone.
    Walk,
    /// Option and the left button.
    Orbit,
    /// The middle button.
    Pan,
    /// Option and the right button.
    Dolly,
    /// The right button alone.
    Look,
}

impl CameraDrag {
    /// The button it presses and the keys it holds.
    pub(crate) fn press(self) -> (ViewButton, KeyModifiers) {
        match self {
            Self::Walk => (ViewButton::Left, KeyModifiers::NONE),
            Self::Orbit => (ViewButton::Left, KeyModifiers::ALT),
            Self::Pan => (ViewButton::Middle, KeyModifiers::NONE),
            Self::Dolly => (ViewButton::Right, KeyModifiers::ALT),
            Self::Look => (ViewButton::Right, KeyModifiers::NONE),
        }
    }
}

/// A part of the line of a vector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LinePart {
    /// Its name, which unfolds it into a line per axis, or folds it back.
    Name,
    /// The button at its end that puts back its defaults.
    Reset,
    /// The padlock of the line of this axis, once unfolded.
    Hold(usize),
}

/// A place the mouse is moved to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Target {
    /// The middle of the button of this action.
    Button(Action),
    /// The middle of the view, away from any button.
    Away,
    /// The middle of the view.
    View,
    /// The middle of this piece.
    Over(Hit),
    /// The middle of the first control the engine has not yet.
    Inert,
    /// The middle of this part of the line of the position of the entity chosen.
    PositionLine(LinePart),
}

/// What the loop of events saw as it presented an image.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Seen {
    /// What the essay of the calls log reads at this image ([`kept_without_command`]).
    pub(crate) kept: KeptSeen,
    pub(crate) composed: PixelSize,
    /// The size the layer of the surface took, behind the one composed while it is lent for it.
    pub(crate) surface: PixelSize,
    /// The most updates of the screen in a row that gave no image, as the thread of presentation
    /// measured them.
    pub(crate) no_image_run: u64,
    pub(crate) window: PixelSize,
    pub(crate) showing: bool,
    /// Whether the image went to the screen, which paces them; not over a window covered.
    pub(crate) on_screen: bool,
    pub(crate) entities: u64,
    pub(crate) making: bool,
    pub(crate) paused: bool,
    /// Whether the world moves at its steps, and the steps it played.
    pub(crate) moving: bool,
    pub(crate) steps: u64,
    pub(crate) layout: Result<(), &'static str>,
    /// How the button [`SelfTest::watched`] names looks in the image, read from its pixels.
    pub(crate) look: Option<Look>,
    /// The last line of the log of the commands, and whether it was refused.
    pub(crate) last: Option<(String, bool)>,
    /// How many times the log changed.
    pub(crate) logged: u64,
    /// A fingerprint of what the view shows.
    pub(crate) view: Option<u64>,
    /// The panels shown, by their places.
    pub(crate) panels: [bool; crate::session::PANEL_COUNT],
    /// Whether the tool of the mouse moves the entity chosen.
    pub(crate) tool_moves: bool,
    pub(crate) chosen: Option<u32>,
    /// The rows the tree of the scene shows.
    pub(crate) rows: usize,
    /// Whether a question is open in its window.
    pub(crate) dialog: bool,
    /// Whether the question of a close with changes not saved is asked.
    pub(crate) close_asked: bool,
    /// Whether the window of settings is open.
    pub(crate) settings: bool,
    /// Whether the window of the system of the settings is shown (not hidden).
    pub(crate) settings_shown: bool,
    /// What the busy queue cost the windows that present, since the opening.
    pub(crate) busy: crate::handoff::BusyCounts,
    /// Whether each window of the editor is open, by its place.
    pub(crate) windows: [bool; crate::session::WINDOW_KINDS],
    /// Whether each module of the engine is on.
    pub(crate) modules: [bool; crate::sample_data::MODULE_COUNT],
    /// The kind of document the window of a new document has chosen, if it is open.
    pub(crate) kind: Option<usize>,
    /// The folder of the first column the window of a new document has chosen, if it has one.
    pub(crate) folder: Option<usize>,
    /// The language of the window, and the one it opened in.
    pub(crate) language: Language,
    pub(crate) opening_language: Language,
    /// Whether the key of the boost the session holds is Option (`editor.navigation.boost_key`, as
    /// the host of the engine gave it back).
    pub(crate) boost_option: bool,
    /// The words of the first line of each form of the panels, by its place (empty when that
    /// line holds no words).
    pub(crate) typed: Vec<String>,
    /// The piece of the main window that has the focus of the keys, if one has.
    pub(crate) focus: Option<Hit>,
    /// The kind chosen in the library, and its template chosen, if any.
    pub(crate) library: (usize, Option<usize>),
    /// Whose control has a surface open, if one has; whether it passes an edge of the window
    /// that opened it; whether what is under the pointer has the words of a tooltip.
    pub(crate) opened: Option<Owner>,
    pub(crate) opened_passes: bool,
    pub(crate) tip: bool,
    /// The bubble of help shown, if one is: whether its words say first that its control cannot
    /// play yet. The delay of the bubbles, in milliseconds.
    pub(crate) bubble: Option<bool>,
    pub(crate) tip_delay: u64,
    /// The line chosen in each list of the panels, by its place.
    pub(crate) lists: [usize; crate::panels::LISTS],
    /// The line chosen in the list of the speed of the camera of the bar of the view.
    pub(crate) speed: Option<usize>,
    /// The model chosen for a generation, among all.
    pub(crate) model: usize,
    /// The category the panel of things to place shows (none: all of them).
    pub(crate) category: Option<usize>,
    /// The collections the file browser holds.
    pub(crate) collections: usize,
    /// Whether the system's box to choose files is open.
    pub(crate) picking: bool,
    /// The document shown in the centre (none: the welcome), and how many are open.
    pub(crate) document: (Option<usize>, usize),
    /// What the capture of the shortcut [`SelfTest::watched_capture`] names shows.
    pub(crate) capture: Option<CaptureSeen>,
    /// The sizes of the zones the edges bound, by the rank of their edge.
    pub(crate) zone_sizes: [f64; Edge::ALL.len()],
    /// The page the window of settings shows, while it is open.
    pub(crate) page: Option<PageId>,
    /// Whose picker of a colour is open in its window, if one is.
    pub(crate) picker: Option<PickerSeen>,
    /// The steps that can be undone, that of a gesture under way among them.
    pub(crate) undo_steps: usize,
    /// The shape of the pointer the window was last given.
    pub(crate) pointer: t3dd_controls::widgets::Cursor,
}

/// What a step waits for once its order is given.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Expect {
    Size(PixelSize),
    Hidden,
    Shown,
    /// Images once every window shows again together, the window of settings among them, open
    /// and shown.
    Woken,
    /// Images with this many entities.
    Entities(u64),
    /// Images where this piece looks so.
    Look(Hit, Look),
    /// Images where the world is paused and does not move, or plays and moves.
    Paused(bool),
    /// Images where the panel is shown, or not.
    Panel(PanelId, bool),
    /// Images where the tool of the mouse moves, or chooses.
    Tool(bool),
    /// Images where the entity clicked is chosen.
    Chosen,
    /// Images where nothing changed since the last step.
    Calm,
    /// Images where the log says the last command refused.
    Refused,
    /// Images where the tree shows this many rows.
    Rows(usize),
    /// Images where the window of settings is open, or not.
    Settings(bool),
    /// Images where a question is open in its window, or not.
    Dialog(bool),
    /// Images where the question of a close with changes not saved is asked, or not.
    CloseAsked(bool),
    /// Images where this window of the editor is open, or not.
    Window(WindowKind, bool),
    /// Images where the module of this place is on, or off.
    Module(usize, bool),
    /// Images where the window of a new document has chosen this kind.
    Kind(usize),
    /// Images where the window of a new document has chosen this folder of the first column of
    /// its place.
    Folder(usize),
    /// Images in this language; in the language of the opening.
    Language(Language),
    /// The key of the boost the session holds is Option, or is not: a setting of the engine
    /// written by the host and given back to the editor.
    Boost(bool),
    OpeningLanguage,
    /// Images of the view, the world still, all the same: the view is noted.
    ViewNoted,
    /// Images of the view other than the last before the order.
    ViewChanged,
    /// Images of the view the same as the view noted.
    ViewBack,
    /// Images after the log noted a new line of this command, played and not refused.
    Played(&'static str),
    /// Images where the first line of the form of this place holds these words.
    Typed(u8, &'static str),
    /// Images where this piece of the main window has the focus of the keys.
    Focus(Hit),
    /// Images where the library has chosen this kind and this template.
    Library(usize, Option<usize>),
    /// Images where this control has a surface open (none: no surface open).
    Surface(Option<Owner>),
    /// Images where a surface is open that passes an edge of the window that opened it.
    SurfacePasses,
    /// Images where what is under the pointer has the words of a tooltip for the system, or not.
    Tip(bool),
    /// Images where the bubble of help shows over the pointer at rest, its words saying first
    /// that the engine cannot play its control yet; failed if it shows before its delay.
    BubbleWhy,
    /// Images where the list of the panels of this place has chosen this line.
    List(u8, usize),
    /// Images where the list of the speed of the camera of the bar of the view has chosen this
    /// line.
    Speed(usize),
    /// Images where the model chosen for a generation is this one, and its list is open or not.
    Model(usize, bool),
    /// Images where the system's box to choose files is open, or not.
    Picking(bool),
    /// Images where the centre shows this document (none: the welcome), this many open.
    Document(Option<usize>, usize),
    /// Images where the file browser holds this many collections.
    Collections(usize),
    /// Images where the panel of things to place shows this category (none: all of them).
    Category(Option<usize>),
    /// Images where the capture of the shortcut of this action shows this.
    Capture(Action, CaptureSeen),
    /// Images where the size of the zone this edge bounds is other than before the order.
    EdgeMoved(Edge),
    /// Images where the window of settings shows this page.
    Page(PageId),
    /// Images where this picker of a colour is open in its window (none: no picker open).
    Picker(Option<PickerSeen>),
    /// Images where no picker of a colour is open, and the steps that can be undone are this many
    /// more than when it opened: the colour it shows as it is dragged is already a step.
    PickerClosed(usize),
    /// Images after the window was given this shape of the pointer.
    Pointer(t3dd_controls::widgets::Cursor),
    /// The editor asked to quit.
    Quit,
}

/// What the essay of the calls log reads at an image (`014-editeur-gestes-commandes-et-menus.md`, «
/// Le pas 2 », point 2): whether what the editor keeps, or the edits of the world, changed since
/// the image before; how many calls the boundaries applied meanwhile, which the calls log of the
/// session holds; whether a gesture given up at the start of the making of a world was put back;
/// and whether a world asked by a command came from its thread (the end of that command: its
/// entities carried over, the entity chosen following its new handle; or the scene opened, or read
/// again once its changes are forgotten).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct KeptSeen {
    pub(crate) moved: bool,
    pub(crate) calls: u32,
    pub(crate) given_back: bool,
    pub(crate) world_made: bool,
}

/// What is wrong at an image the essay reads, if anything: what the editor keeps (or the world)
/// changed with no call applied since the image before. **The one exception**: a gesture given
/// up at the start of the making of a world, put back on the world without a command
/// (lifted at the step 6).
pub(crate) fn kept_without_command(seen: KeptSeen) -> Option<&'static str> {
    (seen.moved && seen.calls == 0 && !seen.given_back && !seen.world_made)
        .then_some("what the editor keeps changed with no command in the calls log")
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    order: Order,
    expect: Expect,
}

/// What the loop of events is to do now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Next {
    Apply(Order),
    WaitUntil(Instant),
    Passed,
    Failed(String),
}

/// The state of the self-test.
#[derive(Debug)]
pub(crate) struct SelfTest {
    steps: Vec<Step>,
    step: usize,
    applied: bool,
    since: Instant,
    /// The images of the step under way that showed its fact, and all its images.
    held: u32,
    images: u32,
    idle_turns: u32,
    /// When the window of a step that hides it stopped showing.
    hidden_since: Option<Instant>,
    /// The images composed in a row at a size the layer has not taken yet.
    untaken: u32,
    woken: bool,
    sizes_reached: u32,
    start: PixelSize,
    failure: Option<String>,
    held_steps: Option<u64>,
    /// What the images showed before the order of the step under way: a calm image shows it.
    before: Option<Seen>,
    latest: Option<Seen>,
    noted_view: Option<u64>,
    /// The steps that could be undone as the last picker of a colour opened.
    steps_at_picker: Option<usize>,
    to_choose: Option<u32>,
}

impl SelfTest {
    /// The test of a window of `start` pixels at `scale` pixels to the point, its world of
    /// `entities` entities. Off the image: it allocates its list of steps once.
    pub(crate) fn new(start: PixelSize, scale: f64, entities: u64, now: Instant) -> Self {
        let resize = |size: PixelSize| Step {
            order: Order::Window(WindowOrder::Resize(size)),
            expect: Expect::Size(size),
        };
        let resize_points = |points: (f64, f64)| resize(PixelSize::of_points(points, scale));
        let back = resize(start);
        let mut steps = Vec::new();
        for _ in 0..ROUNDS {
            steps.extend([
                resize_points(SMALLER_POINTS),
                resize_points(LARGER_POINTS),
                resize_points(ODD_POINTS),
                resize_points(TINY_POINTS),
                back,
            ]);
        }
        for (hide, show) in [
            (WindowOrder::Minimize(true), WindowOrder::Minimize(false)),
            (WindowOrder::Show(false), WindowOrder::Show(true)),
        ] {
            steps.push(Step {
                order: Order::Window(hide),
                expect: Expect::Hidden,
            });
            steps.push(Step {
                order: Order::Window(show),
                expect: Expect::Shown,
            });
        }
        steps.push(back);
        let step = |gesture, expect| Step {
            order: Order::Gesture(gesture),
            expect,
        };
        let key = |code| Gesture::Key(code, false);
        let command = |code| Gesture::Key(code, true);
        // The button of the log on its rail, drawn on a ground that shows its look (the button
        // of the log of the status bar shows it by its ink alone: no probe reads it).
        let log_open = Hit::Rail(PanelId::Log);
        let properties_search = crate::ui::search_of(PanelId::Properties).unwrap_or(u8::MAX);
        let pointed = Gesture::Point(Target::Over(log_open));
        steps.extend([
            // The swarm, by its keys: made, paused, played, paused, undone, refused at none.
            step(key(KeyPlace::NumpadAdd), Expect::Entities(entities + SWARM)),
            step(key(KeyPlace::KeyP), Expect::Paused(true)),
            step(key(KeyPlace::KeyP), Expect::Paused(false)),
            step(key(KeyPlace::KeyP), Expect::Paused(true)),
            step(key(KeyPlace::NumpadSubtract), Expect::Entities(entities)),
            step(key(KeyPlace::NumpadSubtract), Expect::Refused),
            step(key(KeyPlace::KeyP), Expect::Paused(false)),
            // A button of a rail: pointed at, held, released; its panel opens, then closes.
            step(pointed, Expect::Look(log_open, Look::Hovered)),
            // What its tooltip says is ready for the system (the tooltips are the system's here:
            // the editor draws none).
            step(pointed, Expect::Tip(true)),
            step(Gesture::Press, Expect::Look(log_open, Look::Pressed)),
            step(Gesture::Release, Expect::Panel(PanelId::Log, true)),
            step(
                Gesture::Click(Action::Panel(PanelId::Log, false)),
                Expect::Panel(PanelId::Log, false),
            ),
            // Held, then dragged off before the release: the icon is carried (its place left as
            // its ghost), and let go over the view, off the rails, it goes back: no click, its
            // panel stays closed, the button at rest.
            step(pointed, Expect::Look(log_open, Look::Hovered)),
            step(Gesture::Press, Expect::Look(log_open, Look::Pressed)),
            step(Gesture::Point(Target::Away), Expect::Calm),
            step(Gesture::Release, Expect::Look(log_open, Look::Resting)),
            step(
                Gesture::Click(Action::Panel(PanelId::SceneTree, false)),
                Expect::Panel(PanelId::SceneTree, false),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::SceneTree, true)),
                Expect::Panel(PanelId::SceneTree, true),
            ),
            // The pointer the window shows, kind by kind, as the control under it says: the hand
            // over a button, the bar of text over a search, the arrows over the handles between
            // zones, not allowed over a control the engine has not yet, the arrow over the view.
            step(
                Gesture::Point(Target::Button(Action::Window(
                    WindowKind::NewDocument,
                    true,
                ))),
                Expect::Pointer(Cursor::Pointer),
            ),
            step(
                Gesture::Point(Target::Over(Hit::Bar(BAR_SCENE))),
                Expect::Pointer(Cursor::Text),
            ),
            step(
                Gesture::Point(Target::Over(Hit::Edge(Edge::Left))),
                Expect::Pointer(Cursor::ColumnResize),
            ),
            step(
                Gesture::Point(Target::Over(Hit::Edge(Edge::Low))),
                Expect::Pointer(Cursor::RowResize),
            ),
            step(
                Gesture::Point(Target::Inert),
                Expect::Pointer(Cursor::NotAllowed),
            ),
            step(
                Gesture::Point(Target::View),
                Expect::Pointer(Cursor::Default),
            ),
            // The empty band of the tabs, past the tab of the scene: the open hand.
            step(
                Gesture::Point(Target::Over(Hit::Tabs)),
                Expect::Pointer(Cursor::Grab),
            ),
            // The « + » of the rail opens the window of a new document, as File › New… does;
            // Escape closes it.
            step(
                Gesture::Click(Action::Window(WindowKind::NewDocument, true)),
                Expect::Window(WindowKind::NewDocument, true),
            ),
            step(
                Gesture::CloseWindowBySystem(WindowKind::NewDocument),
                Expect::Window(WindowKind::NewDocument, false),
            ),
            // A box made by its key, undone, redone, removed. The buttons pressed above took the
            // hand from the view, and so does a press in the body of a panel (the folders of the
            // browser): the keys of the view play nothing until the view has it back.
            step(Gesture::Point(Target::Over(Hit::Folders)), Expect::Calm),
            step(Gesture::Press, Expect::Calm),
            step(Gesture::Release, Expect::Calm),
            step(key(KeyPlace::KeyN), Expect::Calm),
            step(Gesture::HandToView, Expect::Calm),
            step(key(KeyPlace::KeyN), Expect::Entities(entities + 1)),
            step(command(KeyPlace::KeyZ), Expect::Entities(entities)),
            step(command(KeyPlace::KeyZ), Expect::Refused),
            step(key(KeyPlace::KeyN), Expect::Entities(entities + 1)),
            // The same for Delete: nothing from the folders, removed once the view has the hand.
            step(Gesture::Point(Target::Over(Hit::Folders)), Expect::Calm),
            step(Gesture::Press, Expect::Calm),
            step(Gesture::Release, Expect::Calm),
            step(key(KeyPlace::Delete), Expect::Calm),
            step(Gesture::HandToView, Expect::Calm),
            step(key(KeyPlace::Delete), Expect::Entities(entities)),
            // Chosen by the tree, by the view; nothing chosen by Escape.
            step(Gesture::ChooseRow(TREE_ROW), Expect::Chosen),
            step(Gesture::Open(OpenGesture::ChooseNearest), Expect::Chosen),
            // The camera, by the gestures of the profile `studio`: S out of a flight moves
            // nothing (the tool of a size is not in the engine); the left button walks, Option and
            // the left button orbit, the middle slides, Option and the right bring closer, the
            // right looks around; held, the right button flies on W; the wheel brings closer.
            step(Gesture::Point(Target::Over(Hit::Folders)), Expect::Calm),
            step(key(KeyPlace::KeyC), Expect::ViewNoted),
            step(key(KeyPlace::KeyS), Expect::ViewBack),
            step(
                Gesture::Drag(CameraDrag::Walk, 0.0, -DRAG_PIXELS.1),
                Expect::ViewChanged,
            ),
            step(
                Gesture::Drag(CameraDrag::Orbit, DRAG_PIXELS.0, DRAG_PIXELS.1),
                Expect::ViewChanged,
            ),
            step(
                Gesture::Drag(CameraDrag::Pan, DRAG_PIXELS.0, DRAG_PIXELS.1),
                Expect::ViewChanged,
            ),
            step(
                Gesture::Drag(CameraDrag::Dolly, DRAG_PIXELS.0, 0.0),
                Expect::ViewChanged,
            ),
            step(
                Gesture::Drag(CameraDrag::Look, DRAG_PIXELS.0, DRAG_PIXELS.1),
                Expect::ViewChanged,
            ),
            step(Gesture::Fly(KeyPlace::KeyW, true), Expect::ViewChanged),
            step(Gesture::Fly(KeyPlace::KeyW, false), Expect::Calm),
            // Option the key of the boost: a press of the left button during a flight starts no
            // orbit (which would take the flight and end it at its release): the flight goes on.
            step(
                Gesture::Setting(NavigationSettings::BOOST_KEY_NAME, Some(BOOST_KEY_OPTION)),
                Expect::Boost(true),
            ),
            step(Gesture::Fly(KeyPlace::KeyW, true), Expect::ViewChanged),
            step(Gesture::PressInFlight, Expect::ViewChanged),
            // A setting of the navigation changed during the flight does not end it: the press after
            // it asks a flight under way.
            step(
                Gesture::Setting(NavigationSettings::BOOST_KEY_NAME, None),
                Expect::Boost(false),
            ),
            step(Gesture::PressInFlight, Expect::ViewChanged),
            step(Gesture::Fly(KeyPlace::KeyW, false), Expect::Calm),
            step(Gesture::Wheel(WHEEL_LINES), Expect::ViewChanged),
            // The pointer off the view, as when the view was noted: a handle of the box chosen
            // under it would be lit (charte: a handle lights under the pointer), not a change of
            // the camera.
            step(Gesture::Point(Target::Over(Hit::Folders)), Expect::Calm),
            step(key(KeyPlace::KeyC), Expect::ViewBack),
            // The tools; the box moved along an axis and coloured, each undone.
            step(
                Gesture::Open(OpenGesture::ClickTool(Bar::Column, view_tools::CHOOSE)),
                Expect::Tool(false),
            ),
            step(
                Gesture::Open(OpenGesture::ClickTool(Bar::Column, view_tools::MOVE)),
                Expect::Tool(true),
            ),
            // The bars over the view changed with the tool: the view noted again.
            step(key(KeyPlace::KeyC), Expect::ViewNoted),
            step(Gesture::DragAxis, Expect::ViewChanged),
            step(command(KeyPlace::KeyZ), Expect::ViewBack),
            // The bars of tools: a list of the bar opens in a window of its own, a line chosen in
            // it is kept, Escape closes it; the modes of the tool that adds: the box added, undone.
            step(
                Gesture::Open(OpenGesture::ClickTool(Bar::Row, view_tools::SPEED)),
                Expect::Surface(Some(Owner::Tools(Bar::Row))),
            ),
            step(Gesture::ChooseInSurface(0), Expect::Speed(0)),
            step(
                Gesture::Open(OpenGesture::ClickTool(Bar::Row, view_tools::SPEED)),
                Expect::Surface(Some(Owner::Tools(Bar::Row))),
            ),
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            step(
                Gesture::Open(OpenGesture::ClickTool(Bar::Column, view_tools::ADD_SHAPE)),
                Expect::Surface(Some(Owner::Tools(Bar::Column))),
            ),
            step(Gesture::ChooseInSurface(0), Expect::Entities(entities + 1)),
            step(command(KeyPlace::KeyZ), Expect::Entities(entities)),
            step(Gesture::Open(OpenGesture::ChooseNearest), Expect::Chosen),
            // The colour typed in its field: the tree closed, for the properties to show it.
            step(
                Gesture::Click(Action::Panel(PanelId::SceneTree, false)),
                Expect::Panel(PanelId::SceneTree, false),
            ),
            // The button pressed took the hand from the view: C waits for a press in it.
            step(key(KeyPlace::KeyC), Expect::Calm),
            step(Gesture::HandToView, Expect::Calm),
            step(key(KeyPlace::KeyC), Expect::ViewNoted),
            step(Gesture::Colour("#E05A3C"), Expect::ViewChanged),
            step(command(KeyPlace::KeyZ), Expect::ViewBack),
            // Its picker opens in a window of the editor of its own, which a click elsewhere in
            // the editor leaves open; the box follows the colour as it is dragged; validated, the
            // colour is one step of undo, which Undo of the menu Edit takes back.
            step(
                Gesture::Open(OpenGesture::Swatch),
                Expect::Picker(Some(PickerSeen::Properties(0))),
            ),
            step(Gesture::DragPicker, Expect::ViewChanged),
            step(
                Gesture::Click(Action::Panel(PanelId::Log, true)),
                Expect::Panel(PanelId::Log, true),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::Log, false)),
                Expect::Panel(PanelId::Log, false),
            ),
            // The problems take the end of the low band, which then runs the whole width under
            // the right column; closed, the band goes back under the left column and the centre.
            step(
                Gesture::Click(Action::Panel(PanelId::Problems, true)),
                Expect::Panel(PanelId::Problems, true),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::Problems, false)),
                Expect::Panel(PanelId::Problems, false),
            ),
            step(
                Gesture::Point(Target::Away),
                Expect::Picker(Some(PickerSeen::Properties(0))),
            ),
            step(Gesture::PickerKey(Key::Enter), Expect::PickerClosed(1)),
            step(
                Gesture::SystemMenu(Row::Act(Action::Undo)),
                Expect::ViewBack,
            ),
            // Opened again, Escape gives it up: the colour before, no step.
            step(
                Gesture::Open(OpenGesture::Swatch),
                Expect::Picker(Some(PickerSeen::Properties(0))),
            ),
            step(Gesture::DragPicker, Expect::ViewChanged),
            step(Gesture::PickerKey(Key::Escape), Expect::PickerClosed(0)),
            step(Gesture::Point(Target::Away), Expect::ViewBack),
            // The button of the system of its window keeps the colour, as validating does.
            step(
                Gesture::Open(OpenGesture::Swatch),
                Expect::Picker(Some(PickerSeen::Properties(0))),
            ),
            step(Gesture::DragPicker, Expect::ViewChanged),
            step(Gesture::ClosePickerBySystem, Expect::PickerClosed(1)),
            step(command(KeyPlace::KeyZ), Expect::ViewBack),
            // What it sets goes away (nothing chosen): it closes, the colour kept in one step.
            step(
                Gesture::Open(OpenGesture::Swatch),
                Expect::Picker(Some(PickerSeen::Properties(0))),
            ),
            step(Gesture::DragPicker, Expect::ViewChanged),
            step(
                Gesture::SystemMenu(Row::Act(Action::ChooseNone)),
                Expect::PickerClosed(1),
            ),
            step(Gesture::Open(OpenGesture::ChooseNearest), Expect::Chosen),
            // The pointer off the view, as when it was noted: the handle under it would be lit.
            step(Gesture::Point(Target::Over(Hit::Folders)), Expect::Calm),
            step(command(KeyPlace::KeyZ), Expect::ViewBack),
            // One picker at a time: the one of the accent of the settings opened closes the one
            // of the box, its colour kept; given up, the settings close with nothing waiting.
            step(
                Gesture::Open(OpenGesture::Swatch),
                Expect::Picker(Some(PickerSeen::Properties(0))),
            ),
            step(Gesture::DragPicker, Expect::ViewChanged),
            step(command(KeyPlace::Comma), Expect::Settings(true)),
            step(
                Gesture::OpenList("appearance.accent"),
                Expect::Picker(Some(PickerSeen::Settings)),
            ),
            step(
                Gesture::DragPicker,
                Expect::Picker(Some(PickerSeen::Settings)),
            ),
            step(Gesture::PickerKey(Key::Escape), Expect::PickerClosed(0)),
            step(key(KeyPlace::Escape), Expect::Settings(false)),
            step(command(KeyPlace::KeyZ), Expect::ViewBack),
            step(
                Gesture::Click(Action::Panel(PanelId::SceneTree, true)),
                Expect::Panel(PanelId::SceneTree, true),
            ),
            // A field of the position typed in, the move undone; the tree searched.
            step(Gesture::ChooseRow(TREE_ROW), Expect::Chosen),
            step(Gesture::HandToView, Expect::Calm),
            step(key(KeyPlace::KeyC), Expect::ViewNoted),
            step(Gesture::Field(0, "2"), Expect::ViewChanged),
            step(command(KeyPlace::KeyZ), Expect::ViewBack),
            // The name of the entity typed in the properties, by its command; undone.
            step(
                Gesture::EntityName("Lampe"),
                Expect::Played("editor.entity_name.set"),
            ),
            step(command(KeyPlace::KeyZ), Expect::ViewBack),
            // The line of the position: moved, its reset puts it back to the origin in one step
            // of undo; unfolded, the padlock of X holds X (typed in, it does not move), and lets
            // it go.
            step(Gesture::Field(0, "2"), Expect::ViewChanged),
            step(
                Gesture::PositionLine(LinePart::Reset),
                Expect::Played("editor.entity.move"),
            ),
            step(command(KeyPlace::KeyZ), Expect::ViewChanged),
            step(command(KeyPlace::KeyZ), Expect::ViewBack),
            step(Gesture::PositionLine(LinePart::Name), Expect::Calm),
            step(
                Gesture::Point(Target::PositionLine(LinePart::Hold(0))),
                Expect::Pointer(Cursor::Pointer),
            ),
            step(Gesture::PositionLine(LinePart::Hold(0)), Expect::Calm),
            step(Gesture::Field(0, "3"), Expect::ViewBack),
            step(Gesture::PositionLine(LinePart::Hold(0)), Expect::Calm),
            step(Gesture::PositionLine(LinePart::Name), Expect::Calm),
            step(
                Gesture::BarSearch(BAR_SCENE, "Light"),
                Expect::Rows(LIGHT_ROWS),
            ),
            // Its words cut through the clipboard of the system, then pasted back; Tab passes to
            // the next field typed in: the name of the entity chosen, then its position.
            // Enter validated the search and left it (as a field of the main window ends its
            // edit): a click on it takes the keys again.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Bar(BAR_SCENE))),
                Expect::Focus(Hit::Bar(BAR_SCENE)),
            ),
            step(command(KeyPlace::KeyA), Expect::Rows(LIGHT_ROWS)),
            step(command(KeyPlace::KeyX), Expect::Rows(entities as usize)),
            step(command(KeyPlace::KeyV), Expect::Rows(LIGHT_ROWS)),
            // Tab passes to the next field typed in of the same panel: from the search of the
            // properties, to the name of the entity chosen, then to its position.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Search(properties_search))),
                Expect::Focus(Hit::Search(properties_search)),
            ),
            step(key(KeyPlace::Tab), Expect::Focus(Hit::EntityName)),
            step(
                key(KeyPlace::Tab),
                Expect::Focus(Hit::Vector(crate::panels::VECTOR_POSITION)),
            ),
            step(key(KeyPlace::Escape), Expect::Rows(LIGHT_ROWS)),
            step(
                Gesture::BarSearch(BAR_SCENE, ""),
                Expect::Rows(entities as usize),
            ),
            // The window of settings: opened by Cmd+, and by the gear of the header, closed by
            // Escape. While it is open, the screen put to sleep and woken: every window hidden,
            // then shown again at once; they all send at the same update of the screen, and the
            // test goes on (`009-editeur`).
            step(command(KeyPlace::Comma), Expect::Settings(true)),
            Step {
                order: Order::Window(WindowOrder::ShowAll(false)),
                expect: Expect::Hidden,
            },
            Step {
                order: Order::Window(WindowOrder::ShowAll(true)),
                expect: Expect::Woken,
            },
            step(key(KeyPlace::Escape), Expect::Settings(false)),
            // A list of the window opens in a window of its own, which may pass the edge of the
            // window of settings; Escape closes it and leaves the window open, a press away
            // closes it, a line clicked in it is chosen (a value waiting: closing asks first).
            step(command(KeyPlace::Comma), Expect::Settings(true)),
            step(
                Gesture::OpenList("general.language"),
                Expect::Surface(Some(Owner::Settings)),
            ),
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            step(Gesture::OpenList("audio.sfx.count"), Expect::SurfacePasses),
            step(Gesture::PressAway, Expect::Surface(None)),
            step(
                Gesture::OpenList("general.language"),
                Expect::Surface(Some(Owner::Settings)),
            ),
            step(Gesture::ChooseInSurface(1), Expect::Surface(None)),
            step(key(KeyPlace::Escape), Expect::Dialog(true)),
            step(Gesture::DialogButton(0), Expect::Settings(false)),
            // A window of the system: asked twice, the one window comes to the front; its
            // button of the system closes it as Escape does, nothing waiting.
            step(command(KeyPlace::Comma), Expect::Settings(true)),
            step(
                Gesture::Click(Action::Settings(true)),
                Expect::Played("editor.settings.open"),
            ),
            step(Gesture::CloseSettingsBySystem, Expect::Settings(false)),
            // A value waiting for Apply: closing asks first, by an alert of the system; Enter
            // (its first button) and its button that keeps keep the window and the value, its
            // button that acts drops them. The test answers it: it cannot press the system's.
            step(command(KeyPlace::Comma), Expect::Settings(true)),
            step(
                Gesture::Stage("general.autosave", "true"),
                Expect::Dialog(false),
            ),
            step(key(KeyPlace::Escape), Expect::Dialog(true)),
            step(key(KeyPlace::Enter), Expect::Dialog(false)),
            step(key(KeyPlace::Escape), Expect::Dialog(true)),
            step(Gesture::DialogButton(1), Expect::Dialog(false)),
            step(key(KeyPlace::Escape), Expect::Dialog(true)),
            step(Gesture::DialogButton(0), Expect::Settings(false)),
            step(
                Gesture::Click(Action::Settings(true)),
                Expect::Settings(true),
            ),
            step(key(KeyPlace::Escape), Expect::Settings(false)),
            // The menus of the system: their rows play their commands.
            step(
                Gesture::SystemMenu(Row::Act(Action::Settings(true))),
                Expect::Settings(true),
            ),
            // The capture of a shortcut, two places by command: Escape is taken as a key; a
            // combination another command holds (Escape, P) shows its warning and is kept only by
            // its button that replaces, the other command losing it in that place alone; Escape
            // closes the warning keeping nothing; a press away leaves a capture as it was.
            step(
                Gesture::Shortcut(Action::Undo, 0, None),
                Expect::Capture(Action::Undo, CaptureSeen::Waiting),
            ),
            step(
                key(KeyPlace::Escape),
                Expect::Capture(Action::Undo, CaptureSeen::Conflict),
            ),
            step(
                key(KeyPlace::Escape),
                Expect::Capture(Action::Undo, CaptureSeen::Shows([Some(UNDO_KEYS), None])),
            ),
            step(
                Gesture::Shortcut(Action::Undo, 0, Some(PAUSE_KEYS)),
                Expect::Capture(Action::Undo, CaptureSeen::Conflict),
            ),
            step(
                Gesture::ReplaceShortcut,
                Expect::Capture(Action::Undo, CaptureSeen::Shows([Some(PAUSE_KEYS), None])),
            ),
            step(
                Gesture::Shortcut(Action::TogglePause, 0, None),
                Expect::Capture(Action::TogglePause, CaptureSeen::Waiting),
            ),
            step(
                Gesture::PressAway,
                Expect::Capture(Action::TogglePause, CaptureSeen::Shows([None, None])),
            ),
            // The button of its line puts the pause back to P, which the undo holds: the
            // conflict is said under the line; Escape closes it; the undo put back too.
            step(
                Gesture::ResetShortcut(Action::TogglePause),
                Expect::Capture(Action::TogglePause, CaptureSeen::Conflict),
            ),
            step(
                key(KeyPlace::Escape),
                Expect::Capture(
                    Action::TogglePause,
                    CaptureSeen::Shows([Some(PAUSE_KEYS), None]),
                ),
            ),
            step(
                Gesture::ResetShortcut(Action::Undo),
                Expect::Capture(Action::Undo, CaptureSeen::Shows([Some(UNDO_KEYS), None])),
            ),
            // The second place of the undo given Backspace, the first of removing: replaced,
            // removing keeps Delete, its first place empty.
            step(
                Gesture::Shortcut(Action::Undo, 1, Some(BACKSPACE_KEYS)),
                Expect::Capture(Action::Undo, CaptureSeen::Conflict),
            ),
            step(
                Gesture::ReplaceShortcut,
                Expect::Capture(
                    Action::Remove,
                    CaptureSeen::Shows([None, Some(DELETE_KEYS)]),
                ),
            ),
            step(
                Gesture::ResetShortcut(Action::Undo),
                Expect::Capture(Action::Undo, CaptureSeen::Shows([Some(UNDO_KEYS), None])),
            ),
            step(
                Gesture::ResetShortcut(Action::Remove),
                Expect::Capture(
                    Action::Remove,
                    CaptureSeen::Shows([Some(BACKSPACE_KEYS), Some(DELETE_KEYS)]),
                ),
            ),
            step(key(KeyPlace::Escape), Expect::Settings(false)),
            // « Raccourcis clavier » of the menu Help opens the window on the page of shortcuts.
            step(
                Gesture::SystemMenu(Row::Shortcuts),
                Expect::Page(PageId::Shortcuts),
            ),
            step(key(KeyPlace::Escape), Expect::Settings(false)),
            // The windows of the editor: each a window of the system, opened by its row of the
            // menus; what is pressed in it plays its command; its button of the system, Escape
            // and its button that cancels close it.
            step(
                Gesture::SystemMenu(Row::Act(Action::Window(WindowKind::Modules, true))),
                Expect::Window(WindowKind::Modules, true),
            ),
            // The engine has not these modules yet: their switches are greyed and turn nothing.
            step(
                Gesture::InWindow(WindowKind::Modules, Part::Switch(0)),
                Expect::Module(0, true),
            ),
            step(
                Gesture::InWindow(WindowKind::Modules, Part::Switch(MODULE_OFF)),
                Expect::Module(MODULE_OFF, false),
            ),
            step(
                Gesture::CloseWindowBySystem(WindowKind::Modules),
                Expect::Window(WindowKind::Modules, false),
            ),
            step(
                Gesture::SystemMenu(Row::Act(Action::Window(WindowKind::NewDocument, true))),
                Expect::Window(WindowKind::NewDocument, true),
            ),
            step(
                Gesture::InWindow(WindowKind::NewDocument, Part::Kind(THIRD)),
                Expect::Kind(THIRD),
            ),
            // The place: the first folder of the project chosen in its first column.
            step(
                Gesture::InWindow(WindowKind::NewDocument, Part::Folder(0, 0)),
                Expect::Folder(0),
            ),
            // The button over the kinds shows the page of a new project, past the kinds.
            step(
                Gesture::InWindow(WindowKind::NewDocument, Part::Project),
                Expect::Kind(crate::sample_data::NEW_KIND_COUNT),
            ),
            step(
                Gesture::InWindow(WindowKind::NewDocument, Part::Cancel),
                Expect::Window(WindowKind::NewDocument, false),
            ),
            step(
                Gesture::SystemMenu(Row::Act(Action::Window(WindowKind::Licences, true))),
                Expect::Window(WindowKind::Licences, true),
            ),
            step(
                Gesture::CloseWindowBySystem(WindowKind::Licences),
                Expect::Window(WindowKind::Licences, false),
            ),
            // Window › a panel closed at the opening: the row opens it; played again it leaves
            // it open (a row of the menu shows its panel, it never hides it); the close of its
            // head closes it.
            step(
                Gesture::SystemMenu(Row::Panel(PanelId::History)),
                Expect::Panel(PanelId::History, true),
            ),
            step(
                Gesture::SystemMenu(Row::Panel(PanelId::History)),
                Expect::Panel(PanelId::History, true),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::History, false)),
                Expect::Panel(PanelId::History, false),
            ),
            // The language applied changes the window, and « System » gives the first back: the
            // setting written by its own name and its code, as OK in the window sends it.
            step(
                Gesture::Setting(
                    EditorSettings::LANGUAGE_NAME,
                    Some(Language::English.code()),
                ),
                Expect::Language(Language::English),
            ),
            step(
                Gesture::Setting(EditorSettings::LANGUAGE_NAME, Some(Language::German.code())),
                Expect::Language(Language::German),
            ),
            step(
                Gesture::Setting(EditorSettings::LANGUAGE_NAME, None),
                Expect::OpeningLanguage,
            ),
            // The panels that take a zone in turn: each opened by its rail closes the one before;
            // the panels of the opening given back.
            step(
                Gesture::Click(Action::Panel(PanelId::Quality, true)),
                Expect::Panel(PanelId::Quality, true),
            ),
            // A list of a panel opens in a window of its own; a line chosen in it is written by
            // the command of the settings.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(1))),
                Expect::Surface(Some(Owner::List(1))),
            ),
            step(
                Gesture::ChooseInSurface(THIRD),
                Expect::Played("editor.sample.set"),
            ),
            // The list gives the keys back at Escape; then nothing chosen.
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            step(
                key(KeyPlace::Escape),
                Expect::Played("editor.selection.clear"),
            ),
            // The quality took the place of the properties: they are given back.
            step(
                Gesture::Click(Action::Panel(PanelId::Properties, true)),
                Expect::Panel(PanelId::Quality, false),
            ),
            // The game setup applies nothing yet: its lines are greyed, played by nothing.
            step(
                Gesture::Click(Action::Panel(PanelId::GameSetup, true)),
                Expect::Panel(PanelId::GameSetup, true),
            ),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GAME_VIEW))),
                Expect::Surface(None),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::Properties, true)),
                Expect::Panel(PanelId::GameSetup, false),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::Generation, true)),
                Expect::Panel(PanelId::Generation, true),
            ),
            // The family of the generation: its list opens, a line chosen in it is kept.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_FAMILY))),
                Expect::Surface(Some(Owner::List(GEN_FAMILY))),
            ),
            step(Gesture::ChooseInSurface(1), Expect::List(GEN_FAMILY, 1)),
            // Closed with the focus, Down and Up change its value without opening it.
            step(key(KeyPlace::ArrowDown), Expect::List(GEN_FAMILY, THIRD)),
            step(key(KeyPlace::ArrowUp), Expect::List(GEN_FAMILY, 1)),
            // A list open is closed by a press away in the view, and when the application passes
            // to the background.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_FAMILY))),
                Expect::Surface(Some(Owner::List(GEN_FAMILY))),
            ),
            step(
                Gesture::Point(Target::Away),
                Expect::Surface(Some(Owner::List(GEN_FAMILY))),
            ),
            step(Gesture::Press, Expect::Surface(None)),
            step(Gesture::Release, Expect::Surface(None)),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_FAMILY))),
                Expect::Surface(Some(Owner::List(GEN_FAMILY))),
            ),
            step(Gesture::Leave, Expect::Surface(None)),
            // The order of the tree, in the menu of the bar of the tree: one chosen is kept;
            // Escape closes the menu.
            step(
                Gesture::Open(OpenGesture::BarMenu(BAR_SCENE)),
                Expect::Surface(Some(Owner::Bar(BAR_SCENE))),
            ),
            step(
                Gesture::ChooseInSurface(THIRD),
                Expect::List(SCENE_ORDER, THIRD),
            ),
            step(
                Gesture::Open(OpenGesture::BarMenu(BAR_SCENE)),
                Expect::Surface(Some(Owner::Bar(BAR_SCENE))),
            ),
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            // The prompt of the form of the panel of generation takes what is typed.
            step(
                Gesture::Form(crate::panels::FORM_GENERATION, "rocher"),
                Expect::Typed(crate::panels::FORM_GENERATION, "rocher"),
            ),
            // The list of the models opens, with its search, in a window of its own.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Model)),
                Expect::Surface(Some(Owner::Model)),
            ),
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            // A model is taken at the release of the press on its line, as in any list: pressed,
            // the list stays open on the model before.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Model)),
                Expect::Surface(Some(Owner::Model)),
            ),
            step(Gesture::PressInSurface(THIRD), Expect::Model(0, true)),
            step(
                Gesture::ReleaseInSurface(THIRD),
                Expect::Model(THIRD, false),
            ),
            // The family of the generation, then what it makes: another family, its first
            // operation.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_FAMILY))),
                Expect::Surface(Some(Owner::List(GEN_FAMILY))),
            ),
            step(Gesture::ChooseInSurface(1), Expect::List(GEN_FAMILY, 1)),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_OPERATION))),
                Expect::Surface(Some(Owner::List(GEN_OPERATION))),
            ),
            step(
                Gesture::ChooseInSurface(THIRD),
                Expect::List(GEN_OPERATION, THIRD),
            ),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_FAMILY))),
                Expect::Surface(Some(Owner::List(GEN_FAMILY))),
            ),
            step(Gesture::ChooseInSurface(0), Expect::List(GEN_OPERATION, 0)),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_OPERATION))),
                Expect::Surface(Some(Owner::List(GEN_OPERATION))),
            ),
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            step(
                Gesture::Click(Action::Panel(PanelId::Palette, true)),
                Expect::Panel(PanelId::Palette, true),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::Library, true)),
                Expect::Panel(PanelId::Library, true),
            ),
            // The library: a kind chosen in its column, then its first template.
            step(Gesture::LibraryTile(THIRD), Expect::Library(THIRD, Some(0))),
            step(
                Gesture::Click(Action::Panel(PanelId::Problems, true)),
                Expect::Panel(PanelId::Problems, true),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::History, true)),
                Expect::Panel(PanelId::History, true),
            ),
            // A click on a row of the history: the box hidden is shown again, as it stood. The
            // choice let go first: a handle of the box chosen before lies over the nearest one,
            // and a press on a handle takes it.
            step(
                Gesture::SystemMenu(Row::Act(Action::ChooseNone)),
                Expect::Played("editor.selection.clear"),
            ),
            step(Gesture::Open(OpenGesture::ChooseNearest), Expect::Chosen),
            step(Gesture::HandToView, Expect::Calm),
            step(key(KeyPlace::KeyC), Expect::ViewNoted),
            step(
                Gesture::SystemMenu(Row::Act(Action::HideChosen)),
                Expect::ViewChanged,
            ),
            step(Gesture::HistoryBack, Expect::ViewBack),
            // Forgetting the history asks first, in an alert of the system: refused, nothing is
            // forgotten; agreed, the history is cleared.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Act(Action::ClearHistory))),
                Expect::Dialog(true),
            ),
            step(Gesture::DialogButton(1), Expect::Dialog(false)),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Act(Action::ClearHistory))),
                Expect::Dialog(true),
            ),
            step(
                Gesture::DialogButton(0),
                Expect::Played("editor.history.clear"),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::History, false)),
                Expect::Panel(PanelId::History, false),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::Files, true)),
                Expect::Panel(PanelId::Files, true),
            ),
            // The chooser of the project: its menu, a new project asked by it (the window of a
            // new document), closed by its button of the system; the menu closed by Escape.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Project)),
                Expect::Surface(Some(Owner::Project)),
            ),
            // A line of the menu of the project by its place among its lines and rules: the
            // project open, a rule, closing, a rule, then making one.
            step(
                Gesture::ChooseInSurface(FIFTH),
                Expect::Window(WindowKind::NewDocument, true),
            ),
            step(
                Gesture::CloseWindowBySystem(WindowKind::NewDocument),
                Expect::Window(WindowKind::NewDocument, false),
            ),
            // « Ouvrir un projet » is greyed (the engine opens no other project yet): a click on
            // it opens no box and leaves the menu open, which Escape closes.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Project)),
                Expect::Surface(Some(Owner::Project)),
            ),
            step(Gesture::ChooseInSurface(SIXTH), Expect::Picking(false)),
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            // The field of the sky is among the properties of the scene, which the properties panel
            // shows while nothing is chosen: the box of the history let go.
            step(
                Gesture::SystemMenu(Row::Act(Action::ChooseNone)),
                Expect::Played("editor.selection.clear"),
            ),
            // The line of the sky is greyed whole: the editor cannot apply it yet. Pointed at, its
            // bubble shows once the pointer has rested its delay, and says why first; a click on
            // it opens nothing.
            step(
                Gesture::Point(Target::Over(Hit::Asset(0))),
                Expect::BubbleWhy,
            ),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Asset(0))),
                Expect::Surface(None),
            ),
            // The « + » of the collections makes one.
            step(Gesture::NewCollection, Expect::Collections(1)),
            // The order of the file browser, in its menu: from Z, then from A again.
            step(
                Gesture::Open(OpenGesture::BarMenu(BAR_FILES)),
                Expect::Surface(Some(Owner::Bar(BAR_FILES))),
            ),
            step(
                Gesture::ChooseInSurface(1),
                Expect::Played("editor.sort.set"),
            ),
            step(
                Gesture::Open(OpenGesture::BarMenu(BAR_FILES)),
                Expect::Surface(Some(Owner::Bar(BAR_FILES))),
            ),
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            // The list of the categories of the panel of things to place: one chosen, then all.
            step(
                Gesture::Open(OpenGesture::Categories),
                Expect::Surface(Some(Owner::Shelves)),
            ),
            step(Gesture::ChooseInSurface(THIRD), Expect::Category(Some(1))),
            step(
                Gesture::Open(OpenGesture::Categories),
                Expect::Surface(Some(Owner::Shelves)),
            ),
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            step(
                Gesture::Open(OpenGesture::Categories),
                Expect::Surface(Some(Owner::Shelves)),
            ),
            step(Gesture::ChooseInSurface(0), Expect::Category(None)),
            // The panel of things to place: searched, its line found taken with Enter places it;
            // undone.
            step(
                Gesture::Place("Cube"),
                Expect::Played("editor.entity.create"),
            ),
            step(command(KeyPlace::KeyZ), Expect::Played("editor.edit.undo")),
            // A list open closes at a press on its own field, and does not open again; a press
            // elsewhere closes it and acts there (the drawer of the file browser). The list of
            // the family of the generation, its panel shown for it, then the things to place again.
            // The menu of the chooser of the project opens at the pointer and a click keeps it:
            // the press on the list of the family closes it and opens that list.
            step(
                Gesture::Click(Action::Panel(PanelId::Generation, true)),
                Expect::Panel(PanelId::Generation, true),
            ),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_FAMILY))),
                Expect::Surface(Some(Owner::List(GEN_FAMILY))),
            ),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_FAMILY))),
                Expect::Surface(None),
            ),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Project)),
                Expect::Surface(Some(Owner::Project)),
            ),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::List(GEN_FAMILY))),
                Expect::Surface(Some(Owner::List(GEN_FAMILY))),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::Files, false)),
                Expect::Panel(PanelId::Files, false),
            ),
            step(Gesture::Point(Target::Away), Expect::Surface(None)),
            step(
                Gesture::Click(Action::Panel(PanelId::Files, true)),
                Expect::Panel(PanelId::Files, true),
            ),
            step(
                Gesture::Click(Action::Panel(PanelId::Palette, true)),
                Expect::Panel(PanelId::Palette, true),
            ),
            // The faces of the status bar: the generations and the activity open their flyout
            // over the bar, in a window of its own; Escape closes it; a press on the face again
            // too.
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Status(crate::ui::STATUS_JOBS))),
                Expect::Surface(Some(Owner::Status(crate::ui::STATUS_JOBS))),
            ),
            step(key(KeyPlace::Escape), Expect::Surface(None)),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Status(
                    crate::ui::STATUS_ACTIVITY,
                ))),
                Expect::Surface(Some(Owner::Status(crate::ui::STATUS_ACTIVITY))),
            ),
            step(
                Gesture::Open(OpenGesture::ClickPiece(Hit::Status(
                    crate::ui::STATUS_ACTIVITY,
                ))),
                Expect::Surface(None),
            ),
            // The handles between the zones: the right column and the low band dragged wider.
            step(
                Gesture::DragEdge(Edge::Right, -EDGE_DRAG, 0.0),
                Expect::EdgeMoved(Edge::Right),
            ),
            step(
                Gesture::DragEdge(Edge::Low, 0.0, -EDGE_DRAG),
                Expect::EdgeMoved(Edge::Low),
            ),
            // The documents: the tab of the scene, changed and not saved, asks before it closes:
            // cancelled, the scene stays; its changes not saved, it closes and shows the welcome;
            // a recent material opened from the family of the recent documents of its library shows
            // its editor, closed shows the welcome again, whose scene opened the same way shows the
            // view.
            step(
                Gesture::Open(OpenGesture::CloseTab),
                Expect::CloseAsked(true),
            ),
            step(
                Gesture::AnswerClose(crate::asks::Keep::Stay),
                Expect::CloseAsked(false),
            ),
            step(
                Gesture::Open(OpenGesture::CloseTab),
                Expect::CloseAsked(true),
            ),
            step(
                Gesture::AnswerClose(crate::asks::Keep::Discard),
                Expect::Document(None, 0),
            ),
            step(
                Gesture::Open(OpenGesture::OpenRecent(1)),
                Expect::Document(Some(1), 1),
            ),
            step(
                Gesture::Open(OpenGesture::CloseTab),
                Expect::Document(None, 0),
            ),
            step(
                Gesture::Open(OpenGesture::OpenRecent(0)),
                Expect::Document(Some(0), 1),
            ),
            step(command(KeyPlace::KeyQ), Expect::Quit),
        ]);
        Self {
            steps,
            step: 0,
            applied: false,
            since: now,
            held: 0,
            images: 0,
            idle_turns: 0,
            hidden_since: None,
            untaken: 0,
            woken: false,
            sizes_reached: 0,
            start,
            failure: None,
            held_steps: None,
            before: None,
            latest: None,
            noted_view: None,
            steps_at_picker: None,
            to_choose: None,
        }
    }

    /// The loop of events clicked the entity of number `number`: it is to be chosen.
    pub(crate) fn clicked_entity(&mut self, number: u32) {
        self.to_choose = Some(number);
    }

    fn current(&self) -> Option<Step> {
        self.steps.get(self.step).copied().filter(|_| self.applied)
    }

    /// The piece whose look the step under way watches, if it watches one.
    pub(crate) fn watched(&self) -> Option<Hit> {
        match self.current()?.expect {
            Expect::Look(hit, _) => Some(hit),
            _ => None,
        }
    }

    /// The action whose capture of a shortcut the step under way watches, if it watches one.
    pub(crate) fn watched_capture(&self) -> Option<Action> {
        match self.current()?.expect {
            Expect::Capture(action, _) => Some(action),
            _ => None,
        }
    }

    /// The editor is closing: the step that waits for it is done; any other fails.
    pub(crate) fn done(&self) -> bool {
        self.step >= self.steps.len()
            || matches!(
                self.current(),
                Some(Step {
                    expect: Expect::Quit,
                    ..
                })
            )
    }

    pub(crate) fn woken_by_the_machine(&mut self) {
        self.woken = true;
    }

    pub(crate) fn report(&mut self, reason: String) {
        self.fail(reason);
    }

    pub(crate) fn start_size(&self) -> PixelSize {
        self.start
    }

    /// What the busy queue cost the windows that present, as the last image saw it.
    pub(crate) fn busy(&self) -> crate::handoff::BusyCounts {
        self.latest
            .as_ref()
            .map(|seen| seen.busy)
            .unwrap_or_default()
    }

    pub(crate) fn sizes_reached(&self) -> u32 {
        self.sizes_reached
    }

    pub(crate) fn progress(&self) -> (usize, usize) {
        (self.step, self.steps.len())
    }

    /// What to do now, at a turn of the loop of events; `showing` says whether the window is open
    /// (not minimized, not hidden), covered or not.
    pub(crate) fn next(&mut self, now: Instant, showing: bool) -> Next {
        if let Some(reason) = self.failure.take() {
            return Next::Failed(reason);
        }
        let woken = std::mem::take(&mut self.woken);
        let Some(step) = self.steps.get(self.step).copied() else {
            return Next::Passed;
        };
        if !self.applied {
            self.applied = true;
            self.since = now;
            self.held = 0;
            self.images = 0;
            self.held_steps = None;
            self.idle_turns = 0;
            self.hidden_since = None;
            self.before = self.latest.clone();
            self.to_choose = None;
            if step.expect == Expect::ViewNoted {
                self.noted_view = None;
            }
            return Next::Apply(step.order);
        }
        let elapsed = now - self.since;
        let timeout = match step.expect {
            Expect::Entities(_) => WORLD_TIMEOUT,
            _ => SETTLE_TIMEOUT,
        };
        match step.expect {
            // The system hides the window at the end of its animation, later on a machine loaded: the
            // hold starts there.
            Expect::Hidden if showing => {
                self.hidden_since = None;
                if elapsed >= timeout {
                    return Next::Failed("the window still shows after it was hidden".to_owned());
                }
                Next::WaitUntil(self.since + timeout)
            }
            Expect::Hidden => {
                let from = *self.hidden_since.get_or_insert(now);
                if !woken {
                    self.idle_turns += 1;
                }
                let hidden = now - from;
                if hidden >= HIDDEN_HOLD {
                    let rate = f64::from(self.idle_turns) / hidden.as_secs_f64();
                    if rate > MAX_IDLE_TURNS_PER_SECOND {
                        return Next::Failed(format!(
                            "the loop turned {rate:.0} times a second with nothing to show"
                        ));
                    }
                    self.advance();
                    return self.next(now, showing);
                }
                Next::WaitUntil(from + HIDDEN_HOLD)
            }
            // The end, or the images back once shown, waited for the same way: the time past and
            // as many turns of the loop without them as a step holds for images.
            Expect::Quit | Expect::Shown if !self.turned(showing, elapsed) => {
                Next::WaitUntil(self.since + SETTLE_TIMEOUT)
            }
            Expect::Quit => Next::Failed("Cmd+Q did not close the editor".to_owned()),
            Expect::Shown if self.held == 0 => {
                Next::Failed("the images did not come back once the window showed".to_owned())
            }
            // A step waits for its fact, never for a time: it fails only once the time is past and
            // as many images as it holds for were composed without the fact (or none can be, the
            // window minimized or hidden). A machine slow to compose (an image of seconds) slows
            // the test, it does not fail it.
            expect
                if elapsed >= timeout
                    && (self.images - self.held >= HOLD_IMAGES || !showing)
                    && expect != Expect::Shown =>
            {
                Next::Failed(format!(
                    "the window did not show {expect:?} in time ({} of {} images showed it){}",
                    self.held,
                    self.images,
                    if showing {
                        ""
                    } else {
                        "; the window is minimized or hidden: nothing is composed meanwhile"
                    }
                ))
            }
            _ => Next::WaitUntil(self.since + timeout),
        }
    }

    /// An image composed (presented, or not presented because the window is covered), and what
    /// the loop of events saw as it was made.
    pub(crate) fn composed(&mut self, seen: &Seen) {
        // Every gesture of the script is a command: what is kept changes in the calls log alone.
        if let Some(why) = kept_without_command(seen.kept) {
            self.fail(format!("{why}, at the step {:?}", self.progress()));
            return;
        }
        let (composed, surface, window) = (seen.composed, seen.surface, seen.window);
        if composed != window {
            self.fail(format!(
                "an image of {}x{} for a surface of {}x{} in a window of {}x{}",
                composed.width,
                composed.height,
                surface.width,
                surface.height,
                window.width,
                window.height
            ));
            return;
        }
        if surface == composed {
            self.untaken = 0;
        } else if seen.on_screen {
            self.untaken += 1;
        }
        if self.untaken > MAX_IMAGES_BEFORE_THE_SIZE_IS_TAKEN {
            self.fail(format!(
                "{} images in a row composed at {}x{} while the surface stays at {}x{}",
                self.untaken, composed.width, composed.height, surface.width, surface.height
            ));
            return;
        }
        if seen.no_image_run > MAX_NO_IMAGES_IN_A_ROW {
            self.fail(format!(
                "the surface gave no image {} times in a row",
                seen.no_image_run
            ));
            return;
        }
        if !seen.showing {
            self.fail("an image was presented while the window was hidden".to_owned());
            return;
        }
        if let Err(reason) = seen.layout {
            self.fail(format!("at {}x{}: {reason}", surface.width, surface.height));
            return;
        }
        if seen.picker.is_some()
            && self.latest.as_ref().and_then(|latest| latest.picker) != seen.picker
        {
            self.steps_at_picker = Some(seen.undo_steps);
        }
        self.latest = Some(seen.clone());
        let Some(step) = self.current() else {
            return;
        };
        self.images += 1;
        let refused_last = seen.last.as_ref().is_some_and(|(_, refused)| *refused);
        let held = match step.expect {
            Expect::Size(size) => size == surface,
            Expect::Shown => true,
            Expect::Woken => seen.settings && seen.settings_shown,
            Expect::Entities(count) => count == seen.entities && !seen.making,
            Expect::Look(_, look) => seen.look == Some(look),
            Expect::Paused(paused) => {
                let first = *self.held_steps.get_or_insert(seen.steps);
                if paused && seen.paused && seen.steps != first {
                    self.fail("the world moved while paused".to_owned());
                    return;
                }
                if !paused && seen.moving && self.held + 1 >= HOLD_IMAGES && seen.steps <= first {
                    self.fail("the world did not move once played again".to_owned());
                    return;
                }
                seen.paused == paused
            }
            Expect::Panel(panel, shown) => seen.panels[panel.rank()] == shown,
            Expect::Tool(moving) => seen.tool_moves == moving,
            Expect::Chosen => self.to_choose.is_some() && seen.chosen == self.to_choose,
            Expect::Calm => {
                let calm = self.before.as_ref().is_none_or(|before| {
                    before.entities == seen.entities
                        && before.panels == seen.panels
                        && before.paused == seen.paused
                });
                if !calm {
                    self.fail(format!("a button released off it did something: {seen:?}"));
                    return;
                }
                true
            }
            Expect::Refused => refused_last && !seen.making,
            Expect::Rows(rows) => seen.rows == rows,
            Expect::Settings(open) => seen.settings == open,
            Expect::Dialog(open) => seen.dialog == open,
            Expect::CloseAsked(asked) => seen.close_asked == asked,
            Expect::Window(kind, open) => seen.windows[kind.rank()] == open,
            Expect::Module(place, on) => seen.modules.get(place) == Some(&on),
            Expect::Kind(kind) => seen.kind == Some(kind),
            Expect::Folder(folder) => seen.folder == Some(folder),
            Expect::Library(kind, template) => seen.library == (kind, template),
            Expect::Surface(owner) => seen.opened == owner,
            Expect::SurfacePasses => seen.opened.is_some() && seen.opened_passes,
            Expect::Tip(shown) => seen.tip == shown,
            Expect::BubbleWhy => {
                let rested = self.since.elapsed();
                if seen.bubble.is_some()
                    && rested + BUBBLE_CLOCK < Duration::from_millis(seen.tip_delay)
                {
                    self.fail(format!(
                        "the bubble of help showed before its delay: after {rested:?}"
                    ));
                    return;
                }
                seen.bubble == Some(true)
            }
            Expect::List(place, line) => seen.lists.get(usize::from(place)) == Some(&line),
            Expect::Speed(line) => seen.speed == Some(line),
            Expect::Model(model, open) => {
                seen.model == model && (seen.opened == Some(Owner::Model)) == open
            }
            Expect::Category(shown) => seen.category == shown,
            Expect::Collections(count) => seen.collections == count,
            Expect::Picking(open) => seen.picking == open,
            Expect::Document(shown, count) => seen.document == (shown, count),
            Expect::Capture(_, shows) => seen.capture == Some(shows),
            Expect::Page(page) => seen.settings && seen.page == Some(page),
            Expect::Picker(picker) => seen.picker == picker,
            Expect::Pointer(shape) => seen.pointer == shape,
            Expect::PickerClosed(steps) => {
                seen.picker.is_none()
                    && self
                        .steps_at_picker
                        .is_some_and(|opened| seen.undo_steps == opened + steps)
            }
            Expect::EdgeMoved(edge) => self.before.as_ref().is_some_and(|before| {
                before.zone_sizes[edge.rank()] != seen.zone_sizes[edge.rank()]
            }),
            Expect::Focus(hit) => seen.focus == Some(hit),
            Expect::Typed(place, words) => seen
                .typed
                .get(usize::from(place))
                .is_some_and(|typed| typed == words),
            Expect::Played(name) => {
                let new = self
                    .before
                    .as_ref()
                    .is_some_and(|before| seen.logged > before.logged);
                new && seen
                    .last
                    .as_ref()
                    .is_some_and(|(text, refused)| !refused && text.starts_with(name))
            }
            Expect::Language(language) => seen.language == language,
            Expect::Boost(option) => seen.boost_option == option,
            Expect::OpeningLanguage => seen.language == seen.opening_language,
            Expect::ViewNoted => {
                let Some(view) = seen.view.filter(|_| !seen.moving) else {
                    return;
                };
                if *self.noted_view.get_or_insert(view) != view {
                    self.fail("the view changed with the world and the camera still".to_owned());
                    return;
                }
                true
            }
            Expect::ViewChanged => {
                !seen.moving
                    && seen.view.is_some()
                    && seen.view != self.before.as_ref().and_then(|before| before.view)
            }
            Expect::ViewBack => !seen.moving && seen.view.is_some() && seen.view == self.noted_view,
            Expect::Hidden | Expect::Quit => false,
        };
        if held {
            self.held += 1;
            if self.held >= HOLD_IMAGES {
                if matches!(step.expect, Expect::Size(_)) {
                    self.sizes_reached += 1;
                }
                self.advance();
            }
        }
    }

    /// The image composed at the end, `size` pixels: the starting size.
    pub(crate) fn check_end(&self, size: PixelSize) -> Result<(), String> {
        if size == self.start {
            Ok(())
        } else {
            Err(format!(
                "the last image is {}x{}, not the starting {}x{}",
                size.width, size.height, self.start.width, self.start.height
            ))
        }
    }

    /// Counts a turn of the loop with the window open; whether the time to settle is past and the
    /// loop turned as many times as a step holds for images.
    fn turned(&mut self, showing: bool, elapsed: Duration) -> bool {
        if showing {
            self.idle_turns += 1;
        }
        elapsed >= SETTLE_TIMEOUT && self.idle_turns >= HOLD_IMAGES
    }

    fn advance(&mut self) {
        self.step += 1;
        self.applied = false;
    }

    fn fail(&mut self, reason: String) {
        self.failure.get_or_insert(reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: PixelSize = PixelSize::new(2560, 1600);

    /// The self-test of the tests, from the window at `START`, started `now`.
    fn self_test(now: Instant) -> SelfTest {
        SelfTest::new(START, 2.0, 5, now)
    }

    /// The self-test of the tests, its first step applied; and the moment it started.
    fn applied() -> (SelfTest, Instant) {
        let now = Instant::now();
        let mut test = self_test(now);
        assert!(matches!(test.next(now, true), Next::Apply(_)));
        (test, now)
    }

    /// Every gesture of the self-test is a command (`014-editeur-gestes-commandes-et-menus.md`, «
    /// Le pas 2 », point 2): at each image the self-test composes, what the editor keeps, or the
    /// edits of the world, changed with no call applied since the image before fails it, naming the
    /// step; a change that came with a call, a world made by its command coming from its thread,
    /// and the one exception (a gesture given up at the start of the making of a world, put back
    /// without a command) pass. The self-test in its window reads it at each image of its script.
    #[test]
    fn every_gesture_of_the_self_test_is_a_command_in_the_calls_log() {
        let still = KeptSeen::default();
        let moved = KeptSeen {
            moved: true,
            ..still
        };
        assert_eq!(kept_without_command(still), None, "nothing changed");
        assert!(
            kept_without_command(moved).is_some(),
            "changed without a call"
        );
        let by_a_call = KeptSeen { calls: 1, ..moved };
        assert_eq!(kept_without_command(by_a_call), None);
        let made = KeptSeen {
            world_made: true,
            ..moved
        };
        assert_eq!(
            kept_without_command(made),
            None,
            "the end of the command of a world"
        );
        let given_back = KeptSeen {
            given_back: true,
            ..moved
        };
        assert_eq!(kept_without_command(given_back), None, "the one exception");
        // The self-test fails at an image that shows it, naming the step.
        let now = Instant::now();
        let mut test = SelfTest::new(START, 1.0, 0, now);
        let mut seen = seen_at(START);
        seen.kept = moved;
        test.composed(&seen);
        assert!(
            matches!(test.next(now, true), Next::Failed(why) if why.contains("calls log")),
            "failed, saying why"
        );
    }

    fn seen_at(window: PixelSize) -> Seen {
        Seen {
            kept: KeptSeen::default(),
            composed: START,
            surface: START,
            no_image_run: 0,
            window,
            showing: true,
            on_screen: true,
            entities: 5,
            making: false,
            paused: false,
            moving: false,
            steps: 0,
            layout: Ok(()),
            look: None,
            last: None,
            logged: 0,
            view: None,
            panels: [
                true, true, true, true, false, false, false, false, false, false, false, false,
            ],
            tool_moves: true,
            chosen: None,
            rows: 5,
            settings: false,
            settings_shown: false,
            busy: crate::handoff::BusyCounts::default(),
            dialog: false,
            close_asked: false,
            windows: [false; crate::session::WINDOW_KINDS],
            modules: [true; crate::sample_data::MODULE_COUNT],
            kind: None,
            folder: None,
            language: Language::French,
            opening_language: Language::French,
            boost_option: false,
            typed: Vec::new(),
            focus: None,
            library: (0, None),
            opened: None,
            opened_passes: false,
            tip: false,
            bubble: None,
            tip_delay: 0,
            lists: [0; crate::panels::LISTS],
            speed: None,
            model: 0,
            category: None,
            collections: 0,
            picking: false,
            document: (Some(crate::documents::SCENE), 1),
            capture: None,
            zone_sizes: [0.0; Edge::ALL.len()],
            page: None,
            picker: None,
            undo_steps: 0,
            pointer: Cursor::Default,
        }
    }

    /// A picker of a colour, its colour dragged, then closed: kept, it leaves one step more than as
    /// it opened, given up none, as the history itself counts them. Fault caught: the steps counted
    /// from the order that closes it, when the colour dragged is a step already.
    #[test]
    fn a_picker_closed_is_judged_from_the_steps_at_its_opening() {
        use crate::history::{Edit, History};
        const ME: t3dd_command::SourceId = t3dd_command::SourceId::live(1);
        let cube = t3dd_ecs::EntityHandle::DANGLING;
        let tint = |red| crate::swarm::Tint {
            red,
            ..Default::default()
        };
        let shown = |from, to| Edit::Recoloured(cube, tint(from), tint(to));
        for (order, last, steps) in [(Key::Enter, 2, 1), (Key::Escape, 0, 0)] {
            for doubled in [false, true] {
                let now = Instant::now();
                let mut test = self_test(now);
                let closing = test
                    .steps
                    .iter()
                    .position(|step| step.order == Order::Gesture(Gesture::PickerKey(order)))
                    .unwrap_or_default();
                assert_eq!(test.steps[closing].expect, Expect::PickerClosed(steps));
                test.step = closing - 1;
                assert!(matches!(test.next(now, true), Next::Apply(_)));
                let mut history = History::new(8);
                history.record(Edit::Shown(cube, false));
                let image = |test: &mut SelfTest, picker, history: &History| {
                    test.composed(&Seen {
                        picker,
                        undo_steps: history.depths().0,
                        ..seen_at(START)
                    });
                };
                let open = Some(PickerSeen::Properties(0));
                image(&mut test, open, &history);
                history.drag(ME, shown(0, 1));
                image(&mut test, open, &history);
                test.step = closing;
                test.applied = false;
                assert!(matches!(test.next(now, true), Next::Apply(_)));
                history.end(ME, shown(1, last));
                if doubled {
                    history.record(Edit::Shown(cube, true));
                }
                for _ in 0..HOLD_IMAGES {
                    image(&mut test, None, &history);
                }
                assert_eq!(
                    test.step > closing,
                    !doubled,
                    "{order:?}, doubled: {doubled}"
                );
            }
        }
    }

    /// Each setting the self-test applies is one the session takes, by the name and the words
    /// it gives: a line of the window that shows a setting is refused by its name (the setting
    /// is written by its own), so a step that names one would fail the window's test.
    #[test]
    fn each_setting_the_steps_apply_is_taken_by_the_session() {
        let test = self_test(Instant::now());
        let mut turn = crate::test_kit::host_turn();
        let (settings, mut link) = turn.settings();
        let (_host, mut session) = crate::test_kit::opened_on(settings, 0);
        let mut applied = 0_usize;
        for step in &test.steps {
            let Order::Gesture(Gesture::Setting(name, value)) = step.order else {
                continue;
            };
            let taken = match value {
                Some(words) => session.set_setting(name, words),
                None => session.reset_setting(name),
            };
            assert_eq!(taken, Ok(()), "{name} {value:?}");
            if name == NavigationSettings::BOOST_KEY_NAME && value.is_some() {
                let chosen = crate::test_kit::until(|| {
                    session.serve_settings(&mut link);
                    session.settings.followed().navigation.now().boost_key
                        == crate::settings::BoostKey::Alt
                });
                assert!(chosen, "Option chosen");
            }
            applied += 1;
        }
        assert!(applied > 0, "the steps apply settings");
    }

    #[test]
    fn the_steps_end_by_closing_and_the_sizes_come_first() {
        let test = self_test(Instant::now());
        assert!(matches!(test.steps[0].expect, Expect::Size(_)));
        assert_eq!(
            test.steps.last().map(|step| step.expect),
            Some(Expect::Quit)
        );
    }

    #[test]
    fn an_image_of_the_wrong_size_fails() {
        let (mut test, now) = applied();
        test.composed(&seen_at(PixelSize::new(2560, 1598)));
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    /// The fault: the size of the surface the self-test read was the one asked, never the one the
    /// layer took, so that a layer that never took its size passed.
    #[test]
    fn images_composed_at_a_size_the_surface_never_takes_fail() {
        let (mut test, now) = applied();
        let behind = Seen {
            surface: PixelSize::new(1280, 800),
            ..seen_at(START)
        };
        for _ in 0..MAX_IMAGES_BEFORE_THE_SIZE_IS_TAKEN {
            test.composed(&behind);
        }
        assert!(
            !matches!(test.next(now, true), Next::Failed(_)),
            "a surface lent for its size is behind for a few images"
        );
        test.composed(&behind);
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    /// A window covered: its images, which no screen paces, may be many before the surface is lent
    /// for its size; a size never taken fails all the same, by its step. Fault caught: the images of
    /// a window covered counted as those the screen paces.
    #[test]
    fn a_window_covered_waits_for_its_size_by_the_step_and_not_by_its_images() {
        let (mut test, now) = applied();
        let Expect::Size(asked) = test.steps[0].expect else {
            panic!("the first step waits for a size");
        };
        let behind = Seen {
            composed: asked,
            surface: PixelSize::new(asked.width + 1, asked.height),
            on_screen: false,
            ..seen_at(asked)
        };
        for _ in 0..=MAX_IMAGES_BEFORE_THE_SIZE_IS_TAKEN.max(HOLD_IMAGES) {
            test.composed(&behind);
        }
        assert!(matches!(test.next(now, true), Next::WaitUntil(_)));
        assert!(
            matches!(test.next(now + SETTLE_TIMEOUT, true), Next::Failed(why) if why.contains("Size")),
            "a size never taken"
        );
    }

    #[test]
    fn updates_without_an_image_in_a_row_fail() {
        let (mut test, now) = applied();
        test.composed(&Seen {
            no_image_run: MAX_NO_IMAGES_IN_A_ROW,
            ..seen_at(START)
        });
        assert!(!matches!(test.next(now, true), Next::Failed(_)));
        test.composed(&Seen {
            no_image_run: MAX_NO_IMAGES_IN_A_ROW + 1,
            ..seen_at(START)
        });
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    #[test]
    fn a_zone_that_spills_over_fails() {
        let seen = Seen {
            layout: Err("a zone spills over the image"),
            ..seen_at(START)
        };
        let (mut test, now) = applied();
        test.composed(&seen);
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    #[test]
    fn a_loop_that_spins_hidden_fails_unless_the_mouse_of_the_machine_woke_it() {
        for woken in [false, true] {
            let mut now = Instant::now();
            let mut test = self_test(now);
            test.step = test
                .steps
                .iter()
                .position(|step| step.expect == Expect::Hidden)
                .unwrap_or_default();
            assert!(matches!(test.next(now, true), Next::Apply(_)));
            let mut last = Next::Passed;
            for _ in 0..160 {
                now += Duration::from_millis(10);
                if woken {
                    test.woken_by_the_machine();
                }
                last = test.next(now, false);
                if !matches!(last, Next::WaitUntil(_)) {
                    break;
                }
            }
            assert_eq!(matches!(last, Next::Failed(_)), !woken, "woken: {woken}");
        }
    }

    /// A window the system hides late (its animation, on a machine loaded) is waited for, then held
    /// hidden for its whole time; one never hidden fails. Fault posed: the hold counted from the
    /// order, and a late one fails.
    #[test]
    fn a_window_hidden_late_is_held_from_then_and_one_never_hidden_fails() {
        let mut now = Instant::now();
        let mut test = self_test(now);
        test.step = test
            .steps
            .iter()
            .position(|step| step.expect == Expect::Hidden)
            .unwrap_or_default();
        let hide = test.step;
        assert!(matches!(test.next(now, true), Next::Apply(_)));
        now += HIDDEN_HOLD + Duration::from_millis(200);
        assert!(matches!(test.next(now, true), Next::WaitUntil(_)));
        assert!(matches!(test.next(now, false), Next::WaitUntil(_)));
        assert_eq!(test.step, hide, "hidden, not held yet");
        now += HIDDEN_HOLD;
        assert!(matches!(test.next(now, false), Next::Apply(_)));
        assert_eq!(test.step, hide + 1);
        test.step = hide;
        test.applied = false;
        assert!(matches!(test.next(now, true), Next::Apply(_)));
        now += SETTLE_TIMEOUT;
        assert!(matches!(test.next(now, true), Next::Failed(_)));
    }

    /// Every window shown again together, as the screen woken: the step holds only once the
    /// window of settings shows again, open; the counts of the busy queue are read from the images.
    #[test]
    fn the_screen_woken_holds_the_window_of_settings_shown_and_reads_the_busy_queue() {
        for shown in [false, true] {
            let now = Instant::now();
            let mut test = self_test(now);
            let woken = test
                .steps
                .iter()
                .position(|step| step.expect == Expect::Woken)
                .unwrap_or_default();
            test.step = woken;
            assert_eq!(
                test.next(now, true),
                Next::Apply(Order::Window(WindowOrder::ShowAll(true)))
            );
            let mut seen = seen_at(START);
            seen.settings = true;
            seen.settings_shown = shown;
            seen.busy.retries = 3;
            for _ in 0..HOLD_IMAGES {
                test.composed(&seen);
            }
            let next = test.next(now + SETTLE_TIMEOUT, true);
            assert_eq!(test.busy().retries, 3, "shown: {shown}");
            if shown {
                assert!(test.step > woken, "shown: {next:?}");
            } else {
                assert!(matches!(next, Next::Failed(_)), "hidden: {next:?}");
            }
        }
    }

    #[test]
    fn a_size_never_reached_fails() {
        let (mut test, now) = applied();
        let later = now + SETTLE_TIMEOUT;
        // Fewer images than it holds for: it waits, however long they took.
        test.composed(&seen_at(START));
        assert!(matches!(test.next(later, true), Next::WaitUntil(_)));
        for _ in 1..HOLD_IMAGES {
            test.composed(&seen_at(START));
        }
        assert!(matches!(test.next(later, true), Next::Failed(_)));
    }

    #[test]
    fn a_fact_shown_by_images_slow_to_come_is_waited_for_past_the_time() {
        let now = Instant::now();
        let mut test = self_test(now);
        let Next::Apply(Order::Window(WindowOrder::Resize(_))) = test.next(now, true) else {
            panic!("the first step resizes");
        };
        let Expect::Size(asked) = test.steps[0].expect else {
            panic!("the first step waits for a size");
        };
        // An image of seconds each: the size is shown, the time passes, the step waits for its
        // images, then goes on.
        let mut at = now;
        for _ in 0..HOLD_IMAGES {
            at += SETTLE_TIMEOUT;
            assert!(!matches!(test.next(at, true), Next::Failed(_)));
            test.composed(&Seen {
                composed: asked,
                surface: asked,
                ..seen_at(asked)
            });
        }
        assert_eq!(test.step, 1);
    }

    #[test]
    fn the_end_must_be_the_starting_size() {
        let test = self_test(Instant::now());
        assert!(test.check_end(START).is_ok());
        assert!(test.check_end(PixelSize::new(1, 1)).is_err());
    }
}
