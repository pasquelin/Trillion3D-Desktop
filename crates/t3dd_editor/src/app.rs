//! The window and its loop of events (`t3dd_platform`, on the main thread, as macOS asks): it opens the
//! window, laid out as the editor (`editor.rs`), turns the mouse, the keys and the rows of the
//! menus into calls of the engine's registry of commands (`session.rs`), applies them at the
//! boundary of the next image, composes that image on the processor and gives it to the presenter.
//!
//! At rest it draws nothing (EX-2, EX-3): an image is asked by an event (an input, a command, a
//! world made, a change of the window); the view is drawn image after image only while the world
//! moves (its swarm plays) or a world is being made — a demand that has its reason and ends with
//! it ([`Running::live_reason`]).

use std::fmt::Write as _;
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use t3dd_metal_bridge::{ApiPath, LayerExtent, MainThreadMarker, main_thread};
use t3dd_platform::{
    KeyModifiers, KeyPlace, LogicalKey, NativeWindowId, NativeWindows, PlatformEvent, WheelUnit,
    WindowBackend, WindowHeader, WindowId, WindowMode, WindowPlacement, WindowSpec,
    winit_backend::WinitBackend,
};

use t3dd_ecs::EntityHandle;
use t3dd_math::Vec3;
use t3dd_system_ui::BandFill;

use crate::args::{self, Options, Parsed};
use crate::asks::{self, Pending, Question};
use crate::closing::{self, CallAnswer, CloseNext, CloseStep, Leaves, Leaving, Sent, of_saving};
use crate::command::{self, Action, Log, LogLevel, LogTopic, Source, control_key, mods_of};
use crate::config::{Config, ConfigIntent};
use crate::debug::view::DebugHit;
use crate::densities::Densities;
use crate::desk::{self, LoopTurn, Pace, PixelPoint, PixelSize, SystemWindow, WakeSender};
use crate::display::MainPresenter;
use crate::editor::{self, Zones};
use crate::editor_windows::{self, Asked, EditorWindow, ProjectAsk, ProjectsShown};
use crate::engine_host::NotStarted;
use crate::events_log::EventsLog;
use crate::hand::{Hand, Pressed};
use crate::input::{self, lines_moved, point_of};
use crate::kept_files::{KeptEnd, KeptFiles, Locking, RecentFile};
use crate::labels::{self, Label, Language};
use crate::navigation::{Flight, Gesture as CameraGesture, ViewButton};
use crate::navigation_profile::Use;
use crate::opening::{self, Opening};
use crate::own_header::{self, OwnHeader};
use crate::panels::{self, Folds, Project, PropertyTexts, TreeRows};
use crate::panes::{Pane, PaneKind, Place, newly_stale};
use crate::picker::{PickerOwner, PickerWindow};
use crate::pose::{Dragged, Pose, PoseWay, Solid, kept_scale};
use crate::presenter::{self, Changed, Gpu, Presenter, ScreenOf, screen_period_ms};
use crate::project_change::{self, ChangeStep};
use crate::readout::{self, Readout};
use crate::scene_file::RestoredEnd;
use crate::scene_thread::{ClosingFiles, NO_ANSWER, NotGiven, RescueEnd, begin_rescue};
#[cfg(feature = "self-test")]
use crate::selftest::SelfTest;
use crate::session::{FilesAsk, Host, PanelId, PanelZone, SCROLL_PLACES, Session, WindowKind};
use crate::settings::OpenSecond;
use crate::shell::{self, FrameState};
use crate::space::{self, Shot, Space};
use crate::surfaces::{Owner, SurfaceHost};
use crate::swarm::{self, EntityKind, EntityValues, Swarm};
use crate::sysmenu::{self, SystemMenu};
use crate::theme;
use crate::ui::{Edge, Hit, Inputs, Paint, Rect, Ui};
use crate::view_tools::{self, ToolAsk, ViewTools};
use t3dd_controls::canvas::{Canvas, pixel_count};
use t3dd_controls::settings::LookValues;
use t3dd_controls::snapshot;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{self, Intent};

/// The title of the window: the mark alone; the figures are in the header.
const TITLE: Label = Label::Brand;

/// The layer of the main window: opaque, it fills its window.
const MAIN_LAYER: t3dd_metal_bridge::LayerDesc = crate::presenter::layer(true);

/// The command a key plays, of `action`, the one that has it, if one does: none when the key flies
/// (`flies` asked). A key no command has flies, and one whose command `yields` it to a way of the
/// flight ([`crate::command::Shortcuts::yields_to_flight`]).
fn key_command(
    action: Option<Action>,
    yields: bool,
    flies: impl FnOnce() -> bool,
) -> Option<Action> {
    let flown = (action.is_none() || yields) && flies();
    action.filter(|_| !flown)
}

/// Whether the mouse, pressed at `from`, is at `to` still within the reach of a click: `slop`
/// pixels at most (`editor.click.slop_px`).
fn within_click(from: (f64, f64), to: (f64, f64), slop: f64) -> bool {
    (to.0 - from.0).hypot(to.1 - from.1) <= slop
}

/// What the window does of the walk ([`walk_step`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WalkStep {
    /// Nothing changes.
    Stay,
    /// The pointer is held.
    Hold,
    /// The pointer is let go.
    LetGo,
    /// The walk is ended by its command, the pointer held no more once it is.
    Refuse,
}

/// What the window does of the walk, `walking` as the session says it, `held` whether the window
/// holds the pointer for it. A person walks only where they `can`: the window has the keys, the
/// scene in front. Else the pointer of another application would be held, where no Escape ends it.
fn walk_step(walking: bool, held: bool, can: bool) -> WalkStep {
    match (walking, held) {
        (true, _) if !can => WalkStep::Refuse,
        (true, false) => WalkStep::Hold,
        (false, true) => WalkStep::LetGo,
        (true, true) | (false, false) => WalkStep::Stay,
    }
}

/// How `drag` is given up, for one on the scene: the command that puts back what it carried, or
/// none (the rectangle chooses nothing). None for any other drag.
fn given_up_drag(drag: Drag) -> Option<Option<Action>> {
    match drag {
        Drag::Axis(Handle {
            entity, way, from, ..
        }) => Some(Some(Action::Carry(entity, way, from.value(way), false))),
        Drag::Rectangle { .. } => Some(None),
        Drag::Camera(..) | Drag::Edge(_) | Drag::Rail(..) | Drag::Pill { .. } => None,
    }
}

/// Whether a press with the keys `held` adds to what is chosen: Shift, or the key of the commands.
fn adds_to_chosen(held: KeyModifiers) -> bool {
    held.holds(KeyModifiers::SHIFT) || held.holds(KeyModifiers::SUPER)
}

/// A control of the main window `--open` presses at the opening, as the mouse would.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum OpenGesture {
    /// Clicks in the view where the box nearest the eye is seen: it is chosen.
    ChooseNearest,
    /// Clicks the swatch of the field of the colour of the entity chosen: its picker opens.
    Swatch,
    /// Clicks the item of this place of this bar of tools over the view.
    ClickTool(view_tools::Bar, usize),
    /// Clicks the list of the categories at the end of the bar of the panel of things to place.
    Categories,
    /// Presses the order of the bar of a collection of this place: its menu opens.
    BarMenu(u8),
    /// Clicks the middle of this piece of the main window.
    ClickPiece(Hit),
    /// Clicks the button that closes the tab shown.
    CloseTab,
    /// Clicks the family of the recent documents, first in the column of the library of the
    /// welcome, then presses twice the tile of the recent document of this place: it opens.
    OpenRecent(usize),
}

/// Fixed (structure): the fields typed in that edit the world: the name, the position, the
/// rotation, the scale and the colour of the entity chosen. Their typing is validated as a world is
/// called ([`Running::leave_typed_edits`]), given up as it starts to be made ([`give_up_edits`]),
/// their focus let go then. The one list.
const WORLD_FIELDS: [Hit; 5] = [
    Hit::EntityName,
    Hit::Vector(panels::VECTOR_POSITION),
    Hit::Vector(panels::VECTOR_ROTATION),
    Hit::Vector(panels::VECTOR_SCALE),
    Hit::Colour(panels::ENTITY_COLOUR),
];

/// Fixed (structure): the first room of a text of the frame, in bytes: it grows past it.
const TEXT_BYTES: usize = 128;

/// Fixed (format): the most decimal digits of a count of 64 bits.
const COUNT_DIGITS: usize = 20;

/// Fixed (math): the base of the decimal digits.
const DECIMAL_BASE: u64 = 10;

/// Fixed (format): the start of the value of `--open` that opens views in the calibrator.
const CALIBRATOR_OPEN: &str = "calibrator.";

/// Fixed (structure): the clicks of a double click.
const DOUBLE_CLICK: usize = 2;

/// Fixed (structure): the decimals of the place of the camera in the bar of the view.
const CAMERA_DECIMALS: usize = 2;

/// Fixed (math): a pointer that is nowhere, outside every window.
const NOWHERE: (f32, f32) = (-1.0, -1.0);

/// Writes `count` in decimal digits into `room`, on the stack; the digits written.
fn write_count(room: &mut [u8; COUNT_DIGITS], mut count: u64) -> &str {
    let mut at = COUNT_DIGITS;
    loop {
        at -= 1;
        room[at] = b'0' + (count % DECIMAL_BASE) as u8;
        count /= DECIMAL_BASE;
        if count == 0 {
            break;
        }
    }
    std::str::from_utf8(&room[at..]).unwrap_or_default()
}

/// Fixed (structure): the first room of each of the words of the readout, in bytes: its bubble, the
/// longest, says a sentence a figure and four parts in any of the languages.
const READOUT_BYTES: usize = 16 * TEXT_BYTES;

/// Fixed (math): degrees in a radian.
const DEGREES: f32 = 180.0 / std::f32::consts::PI;

/// What wakes the loop besides the window: a row of the bar of menus of the system, a world made
/// on its thread, the folders of a folder read on theirs, a thread of presentation (a surface
/// lent, an image taken, a region free again, a failure).
#[derive(Debug)]
pub(crate) enum Wake {
    Menu(muda::MenuEvent),
    WorldMade,
    FoldersRead,
    /// The folder of a project asked by `editor.project.open` was read.
    ProjectRead,
    /// What a person dropped on a window was read.
    DropRead,
    Presentation,
    /// The host of the engine answered, or a value of a set the editor follows moved.
    EngineHost,
    /// The program of a test image of the calibrator ended: its image, or why there is none.
    TestImage,
    /// The thread of the files of the scenes opened or saved a scene.
    SceneFile,
    /// The system asks the program to stop.
    SystemStop,
}

/// The answer of the box of the system held in `slot`, with what it holds besides, once it gave
/// one: the slot then emptied.
fn answered<T, U>(slot: &mut Option<(Pending<T>, U)>) -> Option<(T, U)> {
    let answer = slot.as_mut()?.0.answer()?;
    slot.take().map(|(_, held)| (answer, held))
}

/// Why `came` failed, when it is not what `failing` already holds: what is tried at every image is
/// said once, until it succeeds.
fn newly_failed(failing: &mut Option<String>, came: Result<(), String>) -> Option<String> {
    let why = came.err();
    if *failing == why {
        return None;
    }
    failing.clone_from(&why);
    why
}

/// `after`, what closes the scene once saved, given to the saving that held `held` for it
/// ([`Leaving::over`]).
fn closes_after(held: &mut Option<Leaving>, after: Option<Leaving>) {
    if let Some(after) = after {
        *held = Some(after.over(held.take()));
    }
}

/// Where the thread that reads the folder of a project asked answers, that folder, and whether it is
/// the project of the launch.
type ProjectReading = (Receiver<ProjectRead>, (String, bool));

/// What the thread that reads the folder of a project answers: the project read, or
/// why not.
type ProjectRead = Result<panels::Project, t3dd_engine::EngineError>;

/// Whether a line of the window of settings named by `editor.settings.open`, not `found` among its
/// lines, is gone to later: while the schema of the host has not come, or has come and the window
/// has not made its lines of it yet (`lines`: pending, made again later). Once the lines are made
/// and it is not there, it is no line.
fn goes_to_later(found: bool, (pending, stale): (bool, bool)) -> bool {
    !found && (pending || stale)
}

/// What the window of settings asks `editor.settings.open` to keep after an event that moved its
/// page (`pages`: before, after) or its search (`searched`: the words before, after): the page
/// chosen while nothing is searched, else the words searched; nothing when neither moved. The
/// words are compared, not their length: « fog » then « fox » is another search.
fn settings_asked(
    (before, page): (
        Option<crate::sample_data::PageId>,
        Option<crate::sample_data::PageId>,
    ),
    (searched_before, searched): (&str, &str),
) -> Option<command::SettingsOpenArgs> {
    match (page != before, searched != searched_before) {
        (true, _) if searched.is_empty() => page.map(|page| command::SettingsOpenArgs {
            page: Some(crate::config::page_name(page).to_owned()),
            in_place: true,
            ..command::SettingsOpenArgs::default()
        }),
        (_, true) | (true, _) => Some(command::SettingsOpenArgs {
            search: Some(searched.to_owned()),
            in_place: true,
            ..command::SettingsOpenArgs::default()
        }),
        _ => None,
    }
}

/// What showed what is kept was last made from ([`Running::boundary`]): the count of the writes of
/// what is kept ([`crate::session::Editor::kept_version`]) and the density of the interface; a
/// side of a tile, a place scrolled, are laid in pixels from both.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FollowedFrom {
    version: u64,
    scale: f64,
}

/// Whether what shows what is kept is made again from `now`: none when nothing moved; else
/// whether it is laid again too (the density moved, or `followed` was forgotten: the look or the
/// text laid again), not only written. `followed` notes what it is made from.
fn follow_due(followed: &mut Option<FollowedFrom>, now: FollowedFrom) -> Option<bool> {
    let before = followed.replace(now);
    (before != Some(now)).then(|| before.is_none_or(|from| from.scale != now.scale))
}

/// The places that scroll ([`SCROLL_PLACES`]) shown again: each at what is kept of
/// it within its end as last drawn ([`crate::session::scroll_shown`]), from what is kept and never
/// from what it showed, so that a content that shrinks a moment (a library folded then opened
/// again, a search cleared) lowers nothing for good; when that moves what it shows (`seen`,
/// written), or `again` (laid again); never one whose gesture waits (`held`, a bit each: not sent
/// yet, or its call not answered yet). The places to show again, a bit each.
fn places_to_show(
    (kept, ends): (&[f32; SCROLL_PLACES], &[f32; SCROLL_PLACES]),
    (seen, held): (&mut [f32; SCROLL_PLACES], u32),
    again: bool,
) -> u32 {
    let mut places = 0;
    for place in 0..SCROLL_PLACES {
        let shown = crate::session::scroll_shown(kept[place], ends[place]);
        if (again || shown != seen[place]) && held & (1 << place) == 0 {
            seen[place] = shown;
            places |= 1 << place;
        }
    }
    places
}

/// Fixed (structure): the places that scroll are told a bit each in a word.
const _: () = assert!(SCROLL_PLACES <= u32::BITS as usize);

/// The values of the fields of the forms sent to be kept while their calls wait: one sent, its
/// call not answered yet, is not sent again at the next event; once every call of a field the
/// window sent is answered (a boundary may leave some for the next), kept or refused, what the form
/// shows is compared with what is kept again, nothing remembered ([`Self::forget`]).
#[derive(Debug, Default)]
struct SentSince {
    sent: Vec<(String, String)>,
    /// The calls of `editor.field.set` the window sent and that are not answered yet.
    waiting: u32,
}

impl SentSince {
    /// Forgets what was sent once every call of a field is answered: whether anything was.
    fn forget(&mut self) -> bool {
        if self.waiting > 0 || self.sent.is_empty() {
            return false;
        }
        self.sent.clear();
        true
    }

    /// Whether `value`, shown for the field `key`, is to be sent: not when it was sent already
    /// since the last boundary.
    fn first(&mut self, (key, value): (&String, &String)) -> bool {
        match self.sent.iter_mut().find(|(known, _)| known == key) {
            Some((_, sent)) if sent == value => false,
            Some((_, sent)) => {
                sent.clone_from(value);
                true
            }
            None => {
                self.sent.push((key.clone(), value.clone()));
                true
            }
        }
    }
}

/// The side in points of the tiles of the file browser its slider gives at `side` pixels, at
/// `scale` pixels to the point: within the bounds `editor.files.view` keeps
/// (`controls.look.tile_least`, `tile_most`), which the slider's pixels, rounded, may pass by a
/// fraction of a point.
fn tile_points(side: i64, scale: f64, look: &LookValues) -> f64 {
    (side as f64 / scale).clamp(look.tile_least, look.tile_most.max(look.tile_least))
}

/// Fixed (structure): the name of the thread that reads the folder of a project asked.
const PROJECT_READER: &str = "project-reader";

/// Fixed (structure): the name of the thread that makes a world.
const WORLD_MAKER: &str = "world-maker";

/// Fixed (format): the name of the work that lets a world go.
const WORLD_ENDER: &str = "world-ender";

/// Fixed (structure): the setting of the folder of the project the host of the engine starts on.
const PROJECT_SETTING: &str = "editor.project.path";

/// Runs the editor: reads the arguments of its command line, opens the window, runs its loop until
/// it closes.
pub(crate) fn run(arguments: Vec<std::ffi::OsString>) -> ExitCode {
    let options = match args::parse(arguments) {
        Ok(Parsed::Run(options)) => *options,
        Ok(Parsed::Help) => {
            t3dd_base::say!("{}", args::usage());
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Bundle(folder)) => {
            let made = std::env::current_exe()
                .map_err(|error| format!("the program: {error}"))
                .and_then(|program| crate::bundle::make(&folder, &program));
            return match made {
                Ok(bundle) => {
                    t3dd_base::say!("t3dd-editor: the application is {}", bundle.display());
                    ExitCode::SUCCESS
                }
                Err(message) => {
                    t3dd_base::say_error!("t3dd-editor: {message}");
                    ExitCode::FAILURE
                }
            };
        }
        Err(message) => {
            t3dd_base::say_error!("t3dd-editor: {message}");
            return ExitCode::FAILURE;
        }
    };
    // Before the first thread and the first event: none of them pays for the start.
    t3dd_profiling::start_client();
    // Before the host, whose scheduler puts its own hook of the panics: the two never at once.
    let mut lines_out = crate::lines_out::LinesOut::start();
    // The host of the engine, started first, on its thread: it reads the machine and the files of
    // the project while the loop, the journal and the window open; joined before the first image
    // (`009-editeur`). The command line is one of the
    // sources of its settings (`--set`).
    let wake = crate::engine_host::HostWake::new();
    // The self-test never reads nor writes the files of the person: the folders of the person given
    // to its host are its own, made for it and removed at its end.
    #[cfg(feature = "self-test")]
    let person = options.self_test.then(self_test_loop::SelfTestFolders::new);
    #[cfg(feature = "self-test")]
    let more = person
        .as_ref()
        .map(self_test_loop::SelfTestFolders::facts)
        .unwrap_or_default();
    #[cfg(not(feature = "self-test"))]
    let more: Vec<String> = Vec::new();
    let host = begin_host(
        &options,
        &options.launch_project(),
        &more,
        (
            std::sync::Arc::clone(&wake),
            crate::engine_host::EDITOR_BESIDE,
        ),
    );
    // A run that closes by itself (the self-test, a snapshot, a run of seconds) never takes the
    // hand from the application the person works in: the application is not made active, and
    // its windows open without the focus.
    let backend = if options.unattended() {
        WinitBackend::behind()
    } else {
        WinitBackend::new()
    };
    let backend = match backend {
        Ok(backend) => backend,
        Err(error) => {
            t3dd_base::say_error!("t3dd-editor: the loop of events: {error}");
            lines_out.close(declared_end());
            return ExitCode::FAILURE;
        }
    };
    let events = match EventsLog::open(options.events_log.as_deref(), Instant::now()) {
        Ok(events) => events,
        Err(message) => {
            t3dd_base::say_error!("t3dd-editor: {message}");
            lines_out.close(declared_end());
            return ExitCode::FAILURE;
        }
    };
    let (proxy, wakes) = WakeSender::new(backend.waker());
    let host_proxy = proxy.clone();
    wake.aim(Box::new(move || {
        host_proxy.send(Wake::EngineHost);
    }));
    let menu_proxy = proxy.clone();
    let tap = events.tap();
    muda::MenuEvent::set_event_handler(Some(move |event: muda::MenuEvent| {
        tap.row_given(&event.id.0);
        menu_proxy.send(Wake::Menu(event));
    }));
    let mut app = App::new(options, host, proxy, (events, lines_out));
    #[cfg(feature = "self-test")]
    {
        app.person = person;
    }
    let engine = app.open_host();
    let (mut app, ran) = hosted::run((backend, wakes), app, engine);
    if let Err(why) = &ran {
        t3dd_base::say_error!("t3dd-editor: {why}");
    }
    if ran.is_ok() {
        return app.exit_code();
    }
    // Nothing when the end was written before.
    app.lines_out.close(declared_end());
    ExitCode::FAILURE
}

/// Until when the last lines are waited for without a session, whose settings say it: the declared
/// default of the last part of a close.
fn declared_end() -> Instant {
    let most = crate::settings::SceneFileSettings::default().rescue_wait_most_ms;
    Instant::now() + Duration::from_millis(most.into())
}

/// Starts the host of the engine on the project of the launch (`--project`, else the sample)
/// with the values the command line of `options` gives (`--set`) and the
/// facade's own arguments `more`, the program `program` in its registry
/// ([`crate::engine_host::EDITOR_BESIDE`] for the editor); returns at once.
pub(crate) fn begin_host(
    options: &Options,
    project: &std::path::Path,
    more: &[String],
    hands: (
        std::sync::Arc<crate::engine_host::HostWake>,
        t3dd_engine::ProgramCommands,
    ),
) -> crate::engine_host::HostStart {
    let given = crate::engine_settings::host_words(&options.given);
    // The stop of a host not joined yet, or joined late, is waited for within the same bound as
    // the one of a host that serves: the budget of the host before it answers (its declared
    // default) and the margin the command line gives, else its declared default.
    let stop = crate::engine_host::stop_bound((None, Some(options.host_stop_margin_ms())));
    crate::engine_host::HostStart::begin(
        crate::engine_host::arguments(project, &given, more),
        (options.host_wait(), stop),
        &crate::engine_settings::FOLLOWED,
        hands,
    )
}

/// What a wake of the host does to `window`, in its order: what came read first (`serve`, which
/// lowers the permit of the wake, whether anything moved), then whether the entry point serves read
/// (`follow_link`). A change of the link told before the lowering is read after it; one told after
/// it raises the permit again and wakes the loop: never lost. When something moved, `follows` (what
/// the next boundary reads, [`follows_now`]) is raised: a setting is followed with no command to
/// wait for.
fn host_woken<W>(
    window: &mut W,
    serve: fn(&mut W) -> bool,
    follow_link: fn(&mut W),
    follows: fn(&mut W) -> &mut bool,
) -> bool {
    let moved = serve(window);
    follow_link(window);
    *follows(window) |= moved;
    moved
}

/// Whether a boundary that applied `applied` calls follows what they changed: some were applied, or
/// something moved outside them since the last one.
fn follows_now(applied: u32, moved_outside: bool) -> bool {
    applied > 0 || moved_outside
}

/// Whether `event` is what a person does in the main window, the pointer over `hovered`: it makes a
/// movement of the image it asks. Not the pointer over the panel of the debugging: a person who reads
/// the measures would replace them by those of the panel.
fn makes_a_movement(event: &PlatformEvent<'_>, hovered: Option<Hit>) -> bool {
    match event {
        PlatformEvent::PointerMoved { .. }
        | PlatformEvent::MouseButton { .. }
        | PlatformEvent::Motion { .. }
        | PlatformEvent::Wheel { .. } => {
            !matches!(hovered, Some(Hit::Debug(piece)) if piece.in_panel())
        }
        PlatformEvent::Touch { .. } | PlatformEvent::Key { .. } | PlatformEvent::Text { .. } => {
            true
        }
        _ => false,
    }
}

/// The host of the engine once joined, or what the editor opens with in its place.
struct JoinedHost {
    settings: crate::engine_settings::EngineSettings,
    link: Option<crate::engine_host::EngineHostLink>,
    /// The end of a host still starting when the wait for it ran out.
    end: Option<crate::engine_host::HostEnd>,
    /// What opens the track of the commands of the editor.
    track: Option<crate::engine_host::TrackOpener>,
    /// The engine that runs the loop of the editor, stopped after it: none when a host serves the
    /// settings alone.
    engine: Option<t3dd_engine::MainThreadEngine>,
    /// What its entry point opens with ([`crate::engine_host::Served`]).
    entry: Option<crate::link::EntryValues>,
    /// Why there is no host, when there is none.
    absent: Option<crate::engine_host::NotStarted>,
    /// What its start refused of the files of settings.
    files_refused: Vec<t3dd_engine::FileRefused>,
}

impl JoinedHost {
    /// No host, for `why`, said in the terminal: the declared defaults, but what the command line of
    /// `options` gives, which holds all the same.
    fn without_host(why: crate::engine_host::NotStarted, options: &Options) -> Self {
        t3dd_base::say_error!(
            "t3dd-editor: the editor opens without the host of the engine: {why}"
        );
        Self {
            settings: crate::engine_settings::EngineSettings::without_host_given(
                why.text.clone(),
                &options.given,
            ),
            link: None,
            end: None,
            track: None,
            engine: None,
            entry: None,
            absent: Some(why),
            files_refused: Vec::new(),
        }
    }
}

/// The engine's settings once the host `start` serves, waited for at most as long as
/// `editor.engine_host.start_wait_ms` says on the command line of `options`, and what opens its
/// main track, which the session of the window takes (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 3); without a
/// host, the declared defaults and why, said once (D11): the editor opens all the same.
fn join_host(start: crate::engine_host::HostStart, options: &Options) -> JoinedHost {
    match start.join(options.host_wait()) {
        Ok((link, mut served)) => {
            let track = served.track.take();
            let engine = served.engine.take();
            // What came before the loop is read once the session holds the main track
            // ([`App::start`]): its first page asked then crosses the track.
            let mut settings = crate::engine_settings::EngineSettings::of_host(served.follows);
            settings.system_ui_on = served.system_ui_on;
            JoinedHost {
                settings,
                link: Some(link),
                end: None,
                track,
                engine,
                entry: served.entry,
                absent: None,
                files_refused: served.files_refused,
            }
        }
        Err(absent) => JoinedHost {
            end: absent.end,
            ..JoinedHost::without_host(absent.why, options)
        },
    }
}

/// How long the end of the first host `joined` is waited for before another starts: the bound of
/// its stop, `editor.engine_host.restart_wait_factor` times. A host that serves the settings alone
/// is asked for it within `wait`, its main track played on no world meanwhile, then closed: every
/// call it holds is answered before it is told to stop. An engine not run yet answers no call, and
/// no file of the person waits in it: it is asked nothing.
fn first_host_bound(joined: &mut JoinedHost, wait: Duration, events: &mut EventsLog) -> Duration {
    let settings = &mut joined.settings;
    let track = joined.track.take();
    let Some(link) = joined.link.as_mut().filter(|_| joined.engine.is_none()) else {
        let bound = settings.stop_wait(None, Duration::ZERO, &mut || ());
        return bound * settings.followed().engine_host.now().restart_wait_factor;
    };
    // A track that does not open is said with its cause: the settings then wait for none.
    let mut held = track.and_then(|opener| {
        let opened = crate::session::track_limits_of_any_rate().and_then(|limits| {
            let (_, held) = opener.open(&limits, link.wake())?;
            Ok((held, limits))
        });
        opened
            .map_err(|why| {
                t3dd_base::say_error!(
                    "t3dd-editor: the window does not hold the main track of the first host \
                     while it waits for its end: {why}"
                );
                events.fact(format_args!(
                    "the main track of the first host of the engine did not open: {why}"
                ));
            })
            .ok()
    });
    // Its steps numbered at the rate assumed: no screen is read yet.
    let budget = crate::session::step_budget(settings.followed().present.now().assumed_rate_hz);
    let mut tick = 0_u64;
    let bound = settings.stop_wait(Some(link), wait, &mut || {
        if let Some((held, limits)) = held.as_mut() {
            held.play_alone(*limits, budget, tick);
            tick += 1;
        }
    });
    if let Some((held, _)) = held {
        held.close();
    }
    bound * settings.followed().engine_host.now().restart_wait_factor
}

/// The engine's settings of a launch with `options`, and the link of its host: the host started
/// and joined.
#[cfg(test)]
pub(crate) fn open_settings(
    options: &Options,
    more: &[String],
) -> (
    crate::engine_settings::EngineSettings,
    Option<crate::engine_host::EngineHostLink>,
) {
    let start = begin_host(
        options,
        &options.launch_project(),
        more,
        (
            crate::engine_host::HostWake::new(),
            crate::engine_host::EDITOR_PROGRAM,
        ),
    );
    let JoinedHost {
        mut settings,
        mut link,
        end: _end,
        track: _track,
        engine: _,
        entry: _,
        absent: _,
        files_refused: _,
    } = join_host(start, options);
    // The schema the thread of the host reads, taken before the test looks at the lines.
    if let Some(link) = link.as_mut() {
        let came = crate::test_kit::until(|| {
            settings.serve(link);
            settings.len() > 0 || settings.unreadable().is_some()
        });
        assert!(came, "the schema of the host comes");
    }
    (settings, link)
}

/// The counts of the images handed over to the thread of presentation of the main window, for the
/// line written at the end.
#[derive(Debug, Default)]
struct Stats {
    handed: u64,
    first: Option<Instant>,
    latest: Option<Instant>,
    intervals: u64,
    total: Duration,
    worst: Duration,
    /// The longest any image took on the main thread, from its work begun to its hand-over, or
    /// its refusal: a turn of the loop that waits is never hidden.
    longest: Duration,
}

impl Stats {
    /// An image composed and handed over at `now`. The time since the image handed over before is
    /// counted whatever asked them (a command that moves the camera, something that plays), as
    /// the readout of the header counts it. A time longer than `period` (the readout's, as its
    /// setting says now) is a pause: the editor draws nothing at rest, it is not counted.
    fn count(&mut self, now: Instant, period: Duration) {
        self.handed += 1;
        if let Some(interval) = self
            .latest
            .map(|last| now.saturating_duration_since(last))
            .filter(|interval| *interval <= period)
        {
            self.intervals += 1;
            self.total += interval;
            self.worst = self.worst.max(interval);
        }
        self.first.get_or_insert(now);
        self.latest = Some(now);
    }

    /// An image composed took `time` on the main thread.
    fn took(&mut self, time: Duration) {
        self.longest = self.longest.max(time);
    }

    /// The worst: the longest time between two images handed over that follow one another, or the
    /// longest any image took, every image counted.
    fn worst_of_all(&self) -> Duration {
        self.worst.max(self.longest)
    }

    fn mean(&self) -> Duration {
        match u32::try_from(self.intervals) {
            Ok(intervals) if intervals > 0 => self.total / intervals,
            _ => Duration::ZERO,
        }
    }

    fn per_second(&self) -> f64 {
        let seconds = self.total.as_secs_f64();
        if seconds > 0.0 {
            self.intervals as f64 / seconds
        } else {
            0.0
        }
    }

    fn span(&self) -> Duration {
        match (self.first, self.latest) {
            (Some(first), Some(latest)) => latest - first,
            _ => Duration::ZERO,
        }
    }
}

/// What a measured run (`--spin`, `--sweep`, and the self-test in its build) checks at its end of
/// the images it asked: that those composed on the screen were presented, that `--spin` had them
/// presented near the rate of the screen, and that the loop never turned by its time again and
/// again without an image.
#[derive(Debug, Default)]
struct Cadence {
    /// The images composed while the window was on the screen.
    on_screen: u64,
    /// When `--spin` began asking an image at every turn, and the images presented before.
    spin_since: Option<(Instant, u64)>,
    /// The turns of the loop woken by its time since the last image composed, and the most of
    /// them in a row.
    idle: usize,
    most_idle: usize,
}

impl Cadence {
    /// An image was composed, on the screen or not.
    fn composed(&mut self, on_screen: bool) {
        self.on_screen += u64::from(on_screen);
        self.idle = 0;
    }

    /// The loop was woken by its time.
    fn woken_by_time(&mut self) {
        self.idle += 1;
        self.most_idle = self.most_idle.max(self.idle);
    }

    /// `--spin` asks an image at `now`, `presented` presented so far: the first time, its start.
    fn spinning(&mut self, now: Instant, presented: u64) {
        self.spin_since.get_or_insert((now, presented));
    }

    /// What failed, if anything, at `end`: `presented` images presented in all, the screen
    /// presenting one every `period_ms`, held to `rules`.
    fn failure(
        &self,
        presented: u64,
        period_ms: f32,
        end: Instant,
        rules: &args::CadenceRules,
    ) -> Option<String> {
        let least = rules.least_presented;
        if (presented as f64) < least * self.on_screen as f64 {
            return Some(format!(
                "images: {} composed on the screen, {presented} presented: fewer than {least} of \
                 them (--least-presented)",
                self.on_screen
            ));
        }
        if let Some((since, before)) = self.spin_since
            && period_ms > 0.0
        {
            let seconds = end.saturating_duration_since(since).as_secs_f64();
            let expected = seconds * crate::readout::MILLI / f64::from(period_ms);
            let spun = presented.saturating_sub(before);
            if (spun as f64) < least * expected {
                return Some(format!(
                    "images: --spin asked {expected:.0} in {seconds:.2} s at the rate of the \
                     screen, {spun} presented: fewer than {least} of them (--least-presented)"
                ));
            }
        }
        (self.most_idle > rules.most_idle_wakes).then(|| {
            format!(
                "the loop turned {} times in a row by its time without an image \
                 (--most-idle-wakes {})",
                self.most_idle, rules.most_idle_wakes
            )
        })
    }
}

/// Who asked a question, and hears its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asker {
    /// The person who quits.
    Quit,
    /// The window of settings, closing on values not applied.
    Settings,
    /// The window of the modules, switching off the module of this place.
    Module(usize),
    /// The history of the scene, to forget.
    History,
}

/// A question open.
#[derive(Debug)]
enum Open {
    /// An alert of the system, whose answer comes later.
    Alert(Pending<bool>),
    /// While the self-test runs, which answers it itself (it cannot press the system's alert).
    #[cfg(feature = "self-test")]
    Test,
}

/// A box of files of the system open, for the file of a field of a file (its « Parcourir… »).
#[derive(Debug)]
enum Picking {
    /// The system's box, whose answer comes later.
    Box(Pending<Option<Vec<std::path::PathBuf>>>),
    /// While the self-test runs, which answers it itself.
    #[cfg(feature = "self-test")]
    Test,
}

/// A drag under way.
#[derive(Debug, Clone, Copy)]
enum Drag {
    /// The camera moves (`navigation.rs`): the button that holds it, what it does, where the mouse
    /// was last.
    Camera(ViewButton, CameraGesture, (f64, f64)),
    /// A handle of the entity chosen is held.
    Axis(Handle),
    /// The rectangle that chooses, drawn from where it was pressed; what was chosen stays so.
    Rectangle { from: (f64, f64), add: bool },
    /// The handle of the edge of a zone moves: which.
    Edge(Edge),
    /// The icon of a panel on its rail is held.
    Rail(PanelId, crate::carry::Held),
    /// The pill of the debugging is held: where in its card, and where it was pressed.
    Pill { grab: (i64, i64), from: (f64, f64) },
}

/// A handle of the view held by the mouse: the entity, what it changes of it, its axis, how the
/// entity stood when it was taken, and where the mouse took it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Handle {
    entity: EntityHandle,
    way: PoseWay,
    axis: usize,
    from: Pose,
    grip: space::Grip,
}

/// What the properties show of the entity chosen: how it stands, its colour, whether it shows.
type ChosenShown = (Pose, swarm::Tint, bool);

/// What the panels show of the session, compared before and after a boundary.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PanelsShown {
    chosen: (Option<EntityHandle>, Option<ChosenShown>),
    /// What is chosen, as its changes count it ([`crate::selection::Selection::changes`]).
    selection: u64,
    panels: [bool; crate::session::PANEL_COUNT],
    tool: (Option<PoseWay>, bool),
    tree: usize,
    files: (Option<u32>, bool),
    /// The words of each search set so far, by its place (`Editor::filters_set`).
    filters: [u64; crate::session::SEARCH_COUNT],
    /// The levels and the subjects the log keeps.
    log_filter: (u32, u32),
    world: (u64, bool),
    /// The edits of the world and its renames so far (`Swarm::changes`, `Swarm::renames`): what
    /// the tree and the properties show of every entity, chosen or not.
    edits: (u64, u64),
    /// Whether a world is being made: a task the status bar shows.
    making: bool,
    /// The steps to undo and to redo, and whether an older one was forgotten (the first row of
    /// the history and the mark of the scene not saved read it).
    history: ((usize, usize), bool),
    fullscreen: bool,
    /// The parts of the scene on, which the properties show.
    parts: u32,
}

/// What changed between two [`PanelsShown`] asks painted again: the whole layer (the panels
/// open, the full screen), or only the panels and the parts of the frame that show what
/// changed, and the bars over the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct ShownChange {
    whole: bool,
    panels: [bool; crate::session::PANEL_COUNT],
    frame: StaleParts,
    overlays: bool,
}

impl ShownChange {
    /// What changed from `before` to `after`, field by field: each panel and each part of the
    /// frame marked by what it shows (the choice: the properties, the tree and the count of the
    /// status bar; the history: its panel, the mark of a scene not saved on the tab and in the
    /// header; a search: its panel; a world being made: what it greys).
    fn of(before: &PanelsShown, after: &PanelsShown) -> Self {
        // Every field named, none left out: a field added to what the panels show does not build
        // until it says what it paints again.
        let PanelsShown {
            chosen,
            selection,
            panels,
            tool,
            tree,
            files,
            filters,
            log_filter,
            world,
            edits,
            making,
            history,
            fullscreen,
            parts,
        } = after;
        let mut change = Self::default();
        if before.panels != *panels || before.fullscreen != *fullscreen {
            change.whole = true;
            return change;
        }
        let mut mark = |panel: PanelId| change.panels[panel.rank()] = true;
        if before.chosen != *chosen || before.selection != *selection {
            mark(PanelId::Properties);
            mark(PanelId::SceneTree);
            change.frame.mark(Part::Status);
            change.overlays = true;
        }
        if before.tree != *tree {
            mark(PanelId::SceneTree);
        }
        if before.files != *files {
            mark(PanelId::Files);
        }
        for ((was, is), panel) in before.filters.iter().zip(filters).zip(crate::ui::SEARCHES) {
            if was != is {
                mark(panel);
            }
        }
        if before.log_filter != *log_filter {
            mark(PanelId::Log);
        }
        if before.parts != *parts {
            mark(PanelId::Properties);
        }
        if before.history != *history {
            mark(PanelId::History);
            change.frame.mark(Part::Document);
            change.frame.mark(Part::Header);
        }
        if before.world != *world {
            // The properties show the counts of the world while nothing is chosen.
            mark(PanelId::SceneTree);
            mark(PanelId::Properties);
            change.frame.mark(Part::Status);
            change.overlays = true;
        }
        if before.edits != *edits {
            // A name, an eye, a colour of any entity: the rows of the tree and the properties.
            mark(PanelId::SceneTree);
            mark(PanelId::Properties);
        }
        if before.making != *making {
            for panel in [
                PanelId::History,
                PanelId::Palette,
                PanelId::SceneTree,
                PanelId::Properties,
            ] {
                mark(panel);
            }
            change.frame.mark(Part::Status);
            change.overlays = true;
        }
        if before.tool != *tool {
            change.overlays = true;
        }
        change
    }
}

/// What the panels of `session` show, compared before and after a boundary.
///
/// Cost: one read of the entity chosen and a few copies. No allocation.
fn shown_of(session: &mut Session) -> PanelsShown {
    let editor = &session.editor;
    let chosen = editor
        .kept()
        .selection
        .lead()
        .and_then(|entity| session.swarm.read(entity))
        .map(|values| (values.pose(), values.tint, values.visibility.shown));
    PanelsShown {
        chosen: (editor.kept().selection.lead(), chosen),
        selection: editor.kept().selection.changes(),
        panels: editor.kept().panels,
        tool: (editor.kept().tool, editor.kept().snapping),
        tree: editor.kept().tree_first,
        files: (editor.kept().folder, editor.kept().descending),
        filters: editor.kept().filters_set,
        log_filter: (editor.kept().log_levels, editor.kept().log_topics),
        world: (session.swarm.entities(), session.swarm.paused()),
        edits: (session.swarm.changes(), session.swarm.renames()),
        making: editor.making.is_some(),
        history: (editor.history.depths(), editor.history.trimmed()),
        fullscreen: editor.kept().fullscreen,
        parts: editor.kept().parts,
    }
}

/// A world being made off the loop: where it comes, and the handles of the entities it
/// carries over.
type Making = (Receiver<crate::world_swap::WorldMade>, Vec<EntityHandle>);

/// The texts of the frame, written in their rooms when what they say changes.
struct Texts {
    /// The readout of the engine: in the header, its bubble, in the status bar.
    readout: readout::Words,
    counts: String,
    camera: String,
    items: String,
    /// What the bubble of the scene of the header says: the file of the scene open.
    scene_tip: String,
}

/// The windows over the content, as the journal of the events last told them: the list or menu
/// and its submenu (whose, where), the bubble of help (where), the picker of a colour, the window
/// of settings, the other windows of the editor.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Floating {
    menu: Option<(Owner, Rect)>,
    submenu: Option<(Owner, Rect)>,
    bubble: Option<Rect>,
    picker: bool,
    settings: bool,
    windows: [bool; WindowKind::ALL.len()],
}

/// What the view in space shows: the camera, the step of the grid chosen in its bar, the rectangle
/// of the view and its density, the box of the entity chosen, the light, and the
/// edits made to the world. An image for the interface alone changes none of them.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ViewKey {
    camera: space::Camera,
    grid_step: f64,
    view: Rect,
    scale: f64,
    chosen: Option<Solid>,
    /// The entities chosen, as their changes count them.
    selection: u64,
    /// The corners of the rectangle that chooses, while it is drawn.
    rectangle: Option<[Vec3; space::SIDES]>,
    towards_light: Option<Vec3>,
    changes: u64,
    /// The handles shown, if any, and the axis of the one lit.
    handles: (Option<PoseWay>, Option<usize>),
}

/// What the last image of the view in space shows (the view keeps the image): an image for the
/// interface alone lays it again rather than drawing the view, and counts no rate.
struct ViewKept {
    /// What the image kept shows; none before the first, or once the world was made again.
    key: Option<ViewKey>,
    /// The times the view was drawn.
    drawn: u64,
}

impl ViewKept {
    /// Nothing kept yet.
    fn new() -> Self {
        Self {
            key: None,
            drawn: 0,
        }
    }

    /// Whether an image that shows `key`, the scene `shown` in its document and the world `moving`
    /// (stepped at each image), draws the view again: under the scene, when the world moves or
    /// what the view shows changed; then counted, and `key` kept as what it shows. Only such an
    /// image has a rate in the readout.
    fn draws(&mut self, key: ViewKey, (shown, moving): (bool, bool)) -> bool {
        let draws = self.changes(key, (shown, moving));
        if draws {
            self.key = Some(key);
            self.drawn += 1;
        }
        draws
    }

    /// Whether an image that shows `key` draws the view again, as [`Self::draws`] says it, nothing
    /// counted nor kept.
    fn changes(&self, key: ViewKey, (shown, moving): (bool, bool)) -> bool {
        shown && (moving || self.key != Some(key))
    }

    /// The world was made again: what was kept shows another.
    fn forget(&mut self) {
        self.key = None;
    }
}

/// A part of the layer painted again alone, when only what it shows changed: the header (with
/// the band kept free over it), the two rails, the status bar, the document (its band of tabs and
/// the room of the view), or the zone of a panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Header,
    Rails,
    Status,
    Document,
    Zone(PanelZone),
}

impl Part {
    /// Fixed (structure): the parts of the layer: four, and the zones of the panels.
    const COUNT: usize = Self::FRAME.len() + crate::session::ZONE_COUNT;

    /// Fixed (structure): the parts of the frame, before the zones of the panels, in their order.
    const FRAME: [Self; 4] = [Self::Header, Self::Rails, Self::Status, Self::Document];

    /// Its place among [`Self::COUNT`]: the parts of the frame first, then the zones.
    fn rank(self) -> usize {
        match self {
            Self::Zone(zone) => Self::FRAME.len() + zone.rank(),
            frame => Self::FRAME
                .iter()
                .position(|one| *one == frame)
                .unwrap_or_default(),
        }
    }

    /// The part of rank `rank`.
    fn of_rank(rank: usize) -> Option<Self> {
        Self::FRAME
            .get(rank)
            .copied()
            .or_else(|| PanelZone::from_rank(rank.checked_sub(Self::FRAME.len())?).map(Self::Zone))
    }

    /// Where it lies in the layer of `zones`, `width` pixels wide, the scene shown or not
    /// (`scene`): one rectangle, or two for the rails; the document, its band of tabs, and the
    /// room of the view only while the scene is not shown in it (the view lies over it then, never
    /// painted nor sent with the band); none for a zone no panel is shown in.
    fn rects(self, zones: &Zones, width: u32, scene: bool) -> [Option<Rect>; PART_ROOMS] {
        match self {
            // The band kept free over the header, painted with it.
            Self::Header => [
                Some(Rect::new(
                    0,
                    0,
                    i64::from(width),
                    zones.header.y + zones.header.h,
                )),
                None,
            ],
            Self::Rails => [Some(zones.left_rail), Some(zones.right_rail)],
            Self::Status => [Some(zones.status), None],
            // The band of tabs alone: the room of the view is the document's only while the scene
            // is not shown in it.
            Self::Document => [
                Some(crate::documents::tabs_band(zones.document, zones.view)),
                (!scene).then_some(zones.view),
            ],
            Self::Zone(zone) => [zones.of(zone), None],
        }
    }
}

/// Fixed (structure): the rectangles a part of the layer lies in, at most: two, the rails (and the
/// band of tabs with the room of the view, the scene not shown).
const PART_ROOMS: usize = 2;

/// The parts of the layer to paint again alone, one bit each by their rank.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct StaleParts(u32);

impl StaleParts {
    /// `part` is to be painted again.
    fn mark(&mut self, part: Part) {
        self.0 |= 1 << part.rank();
    }

    /// Whether no part is.
    fn none(self) -> bool {
        self.0 == 0
    }

    /// Whether `part` is.
    fn has(self, part: Part) -> bool {
        self.0 & (1 << part.rank()) != 0
    }

    /// The parts to paint again, in their order.
    fn parts(self) -> impl Iterator<Item = Part> {
        (0..Part::COUNT)
            .filter(move |rank| self.0 & (1 << rank) != 0)
            .filter_map(Part::of_rank)
    }
}

/// What the bars of tools and the mark of the axes over the view hang on, besides what draws the
/// view again: what the editor holds, the language, the density. The same, and nothing told them
/// to change, they are left as the image holds them.
type OverlayKey = (view_tools::Held, Language, f64);

/// What each bar of tools over the view shows of itself ([`widgets::Toolbar::face`]: its item
/// open, lit, pressed). A move of the pointer that changes none of it draws the bars, and the view
/// under them, not again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BarsLit([widgets::ToolbarFace; view_tools::Bar::ALL.len()]);

impl BarsLit {
    /// What the bars of `running` show of the pointer now, read from the bars themselves.
    fn of(running: &Running) -> Self {
        Self(view_tools::Bar::ALL.map(|bar| running.tools.face(bar)))
    }
}

/// The moves of the pointer of a continuous gesture (the camera turned, an entity moved along an
/// axis) since the last image: only the last point is kept, played as one call when the image is
/// composed, at the release and when the application is left, never one call per move
/// (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md §6, pas 1).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct GestureMoves {
    to: Option<(f64, f64)>,
    /// How many moves came since the last point played.
    moves: u32,
}

impl GestureMoves {
    /// The pointer of the gesture moved to `at`; `played`, the point played last, if known:
    /// whether an image is asked for it (a pointer back where it was played last asks none, the
    /// move waiting undone).
    fn moved(&mut self, at: (f64, f64), played: Option<(f64, f64)>) -> bool {
        self.to = Some(at);
        self.moves = self.moves.saturating_add(1);
        played != Some(at)
    }

    /// The point to play now, if the pointer moved since the last one played, and how many moves
    /// it folds.
    fn take(&mut self) -> Option<((f64, f64), u32)> {
        let moves = std::mem::take(&mut self.moves);
        Some((self.to.take()?, moves))
    }

    /// A gesture of its own begins: no move of one before is played for it.
    fn start(&mut self) {
        *self = Self::default();
    }
}

/// The rectangles an image sent, as the journal writes them: the whole image, or their count.
struct SentAreas(Option<usize>);

impl core::fmt::Display for SentAreas {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            None => write!(f, "the whole image"),
            Some(count) => write!(f, "{count} rectangles"),
        }
    }
}

/// The open window and what draws into it. The presenter is first, so that the surface ends
/// before the window it is attached to; the host of the engine last, once the window and its
/// surface are gone, so that nothing of the window waits on it while it stops.
struct Running {
    presenter: MainPresenter,
    /// Shared with the module `window` of the host, which lends it to those that present on it.
    window: SystemWindow,
    /// This window in the module `window`: none without an engine that runs its loop.
    engine_window: Option<EngineWindow>,
    /// This window still to ask of it.
    window_ask: Option<WindowAsk>,
    /// What the 3D view says when the engine does not draw it.
    view_notice: ViewNotice,
    /// Why the module `window` refused another window of the editor, told last.
    not_lent: Option<String>,
    /// The header of the window, the three buttons of the system on its line.
    own_header: OwnHeader,
    /// Until when the main window waits, hidden, for the buttons of the system to be on the line of
    /// its header; none once it shows.
    shown_by: Option<Instant>,
    adapter_name: String,
    /// The layer the images are copied from: the frame and the panels, painted again when what
    /// they show changed.
    layer: Canvas,
    /// Whether the layer is to be painted again whole; else the parts of it to paint again alone.
    layer_stale: bool,
    stale_parts: StaleParts,
    /// Whether the status bar says the entry point of the host serves, as last painted
    /// ([`Self::follow_link`]).
    link_open: bool,
    /// Whether the bars of tools and the mark of the axes over the view are to be drawn again
    /// (something told the bars), and what they were drawn for last.
    overlays_stale: bool,
    overlays_key: Option<OverlayKey>,
    /// The last point the pointer of the gesture under way (the camera turned, an entity moved
    /// along an axis) moved to since the last image: played as one call when the image is
    /// composed, never one call per move (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md §6, pas 1).
    gesture_to: GestureMoves,
    /// The point the orbit under way turns around, when it is not what the camera looks at.
    orbit_around: Option<Vec3>,
    /// The boxes of the entities chosen beside the one that leads, for the image.
    others_seen: crate::selection::OthersSeen,
    /// How far the mouse moved during the walk since the last image, in points ([`Self::follow_walk`]),
    /// and whether the window holds the pointer for it.
    walk_by: (f64, f64),
    walk_shown: bool,
    /// The lines the wheel turned over the view since the last image, where the pointer was at the
    /// last, and how many turns they add up: played once an image, from the camera as the image finds it.
    wheel_to: Option<((f64, f64), f32, u32)>,
    /// The size the handle between two zones being dragged gives them, shown before its command
    /// applies it, and the one not sent yet (one call an image, the last, as the camera's).
    sash_echo: Option<(Edge, f64)>,
    sash_to: Option<(Edge, f64)>,
    /// The side of the tiles of the file browser its slider was dragged to, in points, not sent
    /// yet (one call an image, the last); and whether one was sent this image: the tiles then show
    /// what is kept after the boundary, kept or refused.
    files_tile_to: Option<f64>,
    files_tile_sent: bool,
    /// The last ask of `editor.project.open` taken, and the thread that reads its folder off the
    /// images, with where it answers, while it reads.
    project_seen: u64,
    project_reading: Option<ProjectReading>,
    /// The thread that reads and writes the files of the scenes, started at the first file asked
    /// (`009-editeur`), and what is followed of one gone.
    scenes: crate::scene_thread::SceneThread,
    /// What is held for a close: the calls sent for it, the saving it waits for, the questions
    /// asked first.
    leaves: Leaves,
    /// The question of a close shown.
    scene_ask: Option<Pending<asks::Keep>>,
    /// The question of a rescue copy shown, and the file of that copy.
    rescue_ask: Option<(Pending<asks::Keep>, std::path::PathBuf)>,
    /// What an AI asks the person, once the host is there ([`Self::follow_consent`]); none when
    /// the host gave no source for it.
    consent: std::cell::OnceCell<Option<consent::Consent>>,
    /// The alert open of what an AI asked an engine let go of since.
    left_alert: consent::LeftAlert,
    /// What wakes the loop from the threads of every host it serves with, and from the registry the
    /// editor makes itself.
    wake: std::sync::Arc<crate::engine_host::HostWake>,
    /// The entry point of the editor while no engine serves it.
    own_link: engine_change::OwnLink,
    /// The project read whose engine is to take the place of the one that serves.
    change_asked: Option<engine_change::Next>,
    /// Whether the editor opened on no project, its first engine not stopped yet.
    opens_on_none: bool,
    /// Whether no project is open: the main window stays hidden, that of the projects shows.
    alone: bool,
    /// Whether the windows of the editor were shown.
    shown: bool,
    /// Whether the project of example is hidden, its setting written once a host serves it.
    hide_example_due: bool,
    /// Whose turn it is to run among the editors open.
    turns: turns::Turns,
    /// Whether the person is to be asked what follows a project that did not open, and that
    /// question, while it shows.
    change_ask_due: bool,
    /// (with the number of the call whose project did not open).
    change_ask: Option<(Pending<asks::Keep>, u64)>,
    /// The project to open while another is, and who asked it, until no box of the system is open;
    /// then the question of where it opens, while it shows.
    second_due: Option<(String, Source)>,
    second_ask: Option<(Pending<asks::PlaceChosen>, (String, Source))>,
    /// What the tabs of the projects wait for and ask.
    tab_asks: project_tabs::TabAsks,
    /// What the page of a new project waits for, and the project it makes.
    new_project: new_project::NewProjectAsks,
    /// What the person dropped on a window.
    dropped: dropped::Dropped,
    /// What says to the person that a folder could not be read, the project before still open,
    /// while it shows.
    change_notice: Option<Pending<()>>,
    /// Whether the first scene of the project is still to be asked.
    first_scene_due: bool,
    /// The box of the system that names the file a scene is saved to asked, until it is shown
    /// (with what closes the scene once written, if anything); then the box shown.
    save_box_due: Option<Option<Leaving>>,
    save_box: Option<(Pending<Option<std::path::PathBuf>>, Option<Leaving>)>,
    /// The folder of the project of the launch, read off the images at the first boundary.
    launch_project: Option<String>,
    /// Whether the window last told the system its document has changes not saved.
    edited_said: bool,
    /// What the window last showed what is kept from ([`follow_due`]): none to show it again.
    kept_followed: Option<FollowedFrom>,
    /// What the palette showed (the category shown, the categories folded) when its commands were
    /// last sent, with the count of the writes of what is kept then; and the values of the forms
    /// sent since what is kept last moved.
    palette_sent: Option<(u64, (Option<usize>, u32))>,
    forms_sent: SentSince,
    /// What the essay of the calls log compares at each image of the self-test: what was kept and
    /// the count of the edits of the world at the image before; the calls applied since; whether
    /// a gesture given up was put back since (the one exception). The copy is made only while the
    /// self-test runs. Only in a build of the self-test (the feature `self-test`).
    #[cfg(feature = "self-test")]
    kept_before: Option<(crate::session::Kept, u64)>,
    #[cfg(feature = "self-test")]
    calls_since: u32,
    #[cfg(feature = "self-test")]
    given_back: bool,
    #[cfg(feature = "self-test")]
    world_made: bool,
    /// The lines each place that scrolls ([`SCROLL_PLACES`]) was scrolled by a
    /// gesture since the last image, sent as one call an image; and how far each is scrolled as
    /// the panels show it, which what is kept is compared to after a boundary.
    scroll_to: [f32; SCROLL_PLACES],
    scroll_seen: [f32; SCROLL_PLACES],
    /// The places of the calls of `editor.scroll.move` the window sent and that are not answered
    /// yet, oldest first (none for the tree of the scene): answered in their order, a place stays
    /// as its gesture showed it until then. Reserved once, never grown on the way of an image.
    scrolls_waiting: std::collections::VecDeque<Option<u32>>,
    /// Whether a call of `editor.scroll.move` the window sent was answered at the boundary.
    scroll_answered: bool,
    /// What the image composed changes of the one before, with what the images composed and not
    /// handed over changed (sent with the next one); emptied once an image is handed over. Kept
    /// from one image to the next, written in place: its room is never copied.
    changed: Changed,
    /// The parts of the layer the image composed painted again, written in place as `changed`.
    painted: Changed,
    /// The image composed: the layer, then the view and its bars drawn over it.
    frame: Canvas,
    /// What the image composed holds from one image to the next: the layer everywhere but under
    /// the readout and the rectangle the view lays its own pixels on, if any; none when it must
    /// take the whole layer again.
    frame_holds: Option<Option<Rect>>,
    text: Text,
    /// The registry of commands and the session its commands play on.
    host: Host,
    session: Session,
    /// The view in space; it keeps the last image of it drawn, laid again while it does not change.
    space: Space,
    /// What the last image of the view in space shows.
    view_kept: ViewKept,
    /// Whether the engine showed the view in the last image, under the interface.
    view_by_engine: bool,
    /// Whether the mark of the axes or its readout met a bar in the last image that drew them: a
    /// readout that shortens leaves its end in the bar, drawn again then.
    marks_met_bars: bool,
    /// What the engine draws over the entities of the view: the grid, the outline, the handles.
    view_aids: space::ViewAids,
    zones: Zones,
    /// The handles between the zones, by the rank of their edge.
    sashes: [widgets::Sash; Edge::ALL.len()],
    ui: Ui,
    /// The controls that take the keys, the one that has the focus, and the gesture of a field of
    /// the position under way: the entity, where it was, where it is now.
    inputs: Inputs,
    focus: Option<Hit>,
    /// The bar of a collection the pointer was over, if one; whether it was over the panel of
    /// things to place, over the bar of the log, over the tree of the scene, over the tree of the
    /// folders of the browser, over the trail of folders.
    over_bar: Option<u8>,
    over_shelves: bool,
    over_tree: bool,
    over_folders: bool,
    over_crumbs: bool,
    over_log_bar: bool,
    /// Whether the pointer was over the chooser of the project.
    over_project: bool,
    /// The piece the pointer was over that lights what is under it: the band of the tabs of the
    /// documents, or the tiles of a library.
    over_tabs_or_tiles: Option<Hit>,
    /// The line of a vector the pointer was over, by its place.
    over_vector: Option<u8>,
    /// The origin of the clock the controls read (a bar of scrolling hides a moment after a
    /// scroll), and when the bars shown by a scroll are due to hide, if any are.
    started: Instant,
    bars_due: Option<Instant>,
    /// When a menu of a button waits for the clock, if one waits: the submenu the pointer rests
    /// on to open, or the menu the pointer left to close.
    menu_due: Option<Instant>,
    /// The gesture of a field of how the entity stands: which, what it changes, how it stood.
    gesture: Option<(EntityHandle, PoseWay, Pose)>,
    /// Whether the main button of the mouse is down.
    button_down: bool,
    /// The last press of the main button that may start a double click: its window, its time and
    /// its point.
    last_press: Option<Press>,
    /// The version of the log the layer shows.
    log_painted: u64,
    /// The time of each part of an image while images follow one another (the boundary and the
    /// layer, the copy of the layer, the view, the bars and the presentation), and their count.
    parts: crate::readout::Parts,
    parts_count: u32,
    /// Whether the window was last asked to fill the screen by the command.
    fullscreen_asked: bool,
    /// Whether the windows the commands asked are followed at the end of the turn
    /// ([`Self::follow_own_windows`]).
    windows_due: bool,
    /// The window of settings, while it is open, and the page it opens on.
    config: Option<Config>,
    /// The window of the system the settings are drawn in, while they are open (DEC-275).
    settings_pane: Option<Pane>,
    /// The last ask of `editor.settings.open` the window showed (`SettingsView::asked`), and the
    /// line it goes to once the schema of the host came, when it was named before.
    settings_seen: u64,
    config_goto: Option<String>,
    /// The window of settings opened again: the page and the search of the last ask shown again.
    settings_replay: bool,
    /// The words of the search of the window of settings before an event, in a room kept.
    settings_searched: String,
    /// The line of the window of settings whose control is pressed at its opening (`--open`).
    config_press: Option<String>,
    /// What a control opens over the content (a list, a picker), in a window of the system of
    /// its own.
    surface: SurfaceHost,
    /// The submenu open from a line of the list `surface` shows, in a window of the system of
    /// its own, at the right of the list.
    sub_surface: SurfaceHost,
    /// The bubble of help of the control under the pointer, and the window of the system it
    /// shows in, the pointer going through it.
    tooltip: widgets::Tooltip,
    tip_surface: SurfaceHost,
    /// What is asked of the bubbles of the system, which draws them in its place.
    system_tips: SystemTips,
    /// Whether a window of the editor lost the focus since the last turn of the loop: whether
    /// the application is still the active one is read again.
    focus_lost: bool,
    /// Whether the controls of the main window were told the pointer left them when the window
    /// lost the focus: a window not in front plays no pass of the pointer.
    hover_let_go: bool,
    /// The window of the editor that last said it took the focus, while it holds it.
    focused: Option<NativeWindowId>,
    /// The bars of tools over the view, and the bar the pointer was over, if one.
    tools: ViewTools,
    over_tools: Option<view_tools::Bar>,
    /// The item of a bar of tools under the pointer, and where it lies: its tooltip.
    tool_tip: Option<(view_tools::Bar, usize, Rect)>,
    /// The axis of the handle of the entity chosen under the pointer, lit in the view.
    axis_lit: Option<usize>,
    tree_rows: TreeRows,
    /// The folders the list of the file browser shows, in its order.
    file_rows: panels::FileRows,
    properties: PropertyTexts,
    /// How far the panel of the game setup is scrolled down.
    game_scroll: widgets::Scroller,
    /// How far the panel of the generation is scrolled down.
    generation_scroll: widgets::Scroller,
    /// How far the panel of the quality of the rendering is scrolled, and the room of its words.
    quality: panels::QualityTexts,
    /// The reading of the engine by its debugging, and its pill.
    debugging: debugging::Debugging,
    texts: Texts,
    project: Project,
    log: Log,
    language: Language,
    /// The language the editor opened in: the one « System » gives back.
    opening_language: Language,
    zoom: f64,
    /// What the editor read of the system at the opening for the look of the controls (whether
    /// the system puts the buttons of a window in its head, the height of its bar of title over
    /// the other windows): kept, and given to the look each time it is made again.
    system: widgets::SystemLook,
    /// The version of the settings of the look of the controls (`controls.look.*`, its variants,
    /// `editor.look.*`) the look was made with last, the values it made of them, and whether they
    /// cut the motions.
    look_version: u64,
    look_values: LookValues,
    reduce_motion: bool,
    /// Whether the system is dark now, as the main window last heard it (its theme changed), and
    /// as the look was made with last: the theme « System » follows it.
    system_dark: (bool, bool),
    /// The version of the settings of the text of the controls the text took last.
    text_version: u64,
    /// The versions of the settings of the readout and of the full screen taken last.
    readout_version: u64,
    /// The versions of the settings of the history and of the presentation taken last.
    kept_versions: (u64, u64, u64),
    /// What was said of the last part of the close ([`Running::follow_last_files`]).
    last_files: closing::LastFiles,
    /// The least size of the window it holds, as the chart gave it last
    /// (`editor.chart.window_least_*`); none for the self-test, which holds none.
    least_size: Option<(f64, f64)>,
    /// The version of the settings of the navigation the list of the speeds was made with.
    navigation_version: u64,
    system_menu: SystemMenu,
    /// Whether an image is asked: an event came, a command plays, the window changed.
    woken: bool,
    /// Images composed since the opening.
    composed: u64,
    drag: Option<Drag>,
    /// The zone of the window where the panel of the icon carried would open, veiled while it
    /// is aimed there.
    arrival: Option<Rect>,
    pressed_at: Option<(f64, f64)>,
    /// Whether the camera moved since the left button went down in the view: the release then
    /// chooses nothing (charte §5.1).
    camera_moved: bool,
    /// The zone that has the hand, where the keys that are no field's go (`hand.rs`).
    hand: Hand,
    /// The flight of the camera on the keys while a button holds it (`navigation.rs`).
    flight: Flight,
    /// Another document came in front, a world was made, or a setting of the host moved, since the
    /// last boundary: the rows of the menus, the hand, the choice and what follows a setting do.
    moved_outside: bool,
    /// The entity whose name the field of the properties is typed for: the one chosen when its edit
    /// began, which the name kept names again.
    naming: Option<EntityHandle>,
    /// The world being made off the loop, if one is: its boxes, the handles of the
    /// entities it carries over, and where it comes.
    making: Option<Making>,
    period_ms: f32,
    /// The screen the main window was on last.
    screen: ScreenOf,
    /// The readout of the header: its period, when the last image counted was composed (an image
    /// asked only to write it again is not one), whether it shows a rate, the memory last read,
    /// where it is written over each image, and the machine whose memory it reads.
    readout: Readout,
    /// Whether its images follow one another.
    movement: crate::movement::Movement,
    /// Why the last image drew no view or played no step, none when it did: said once.
    view_failed: Option<String>,
    /// Where the pointer is over the window, and what a press let go out of it reads.
    pointer: crate::pointer::Pointer,
    /// Whether the run closes by itself: a window asked to the front then never takes the hand
    /// from the application the person works in.
    quiet: bool,
    /// The shape of the pointer the window was last given: given again only when it changes.
    pointer_shape: widgets::Cursor,
    modifiers: KeyModifiers,
    proxy: WakeSender,
    /// The programs of the test images of the calibrator, made at the first one launched: closed,
    /// the calibrator runs nothing.
    children: Option<crate::child::Children>,
    /// What the calibrator was last shown as: drawn again when what is kept of it moves.
    calibrator_seen: crate::calibrator::CalibratorKept,
    /// The question asked, waiting to be shown; then the question open, an alert of the system
    /// attached to the window that asked (its answer read at each turn), which alone takes the
    /// input while it is open; and who asked it.
    asked: Option<(Question, Asker)>,
    question: Option<Open>,
    asker: Asker,
    /// Whether the box of files of the system is asked, and the box open.
    file_asked: bool,
    picking: Option<Picking>,
    /// Whether the system's box of the folder of a project is asked, and the box open: one at a
    /// time.
    project_asked: bool,
    project_box: Option<Pending<Option<std::path::PathBuf>>>,
    /// The file of the projects opened, written as they change; none where no preferences are
    /// kept (the self-test, a snapshot).
    recent_file: Option<RecentFile>,
    /// The files of the preferences given to be written, off the images.
    kept_files: KeptFiles,
    /// The entity whose colour a field of the properties changes as it goes, and its colour before,
    /// while it does.
    colour_before: Option<(EntityHandle, crate::command::Rgb)>,
    /// The window of the picker of a colour, while one is open (one at a time); and whether its
    /// field was clicked again, which brings it to the front.
    picker: Option<PickerWindow>,
    picker_front: bool,
    /// The other windows of the editor open (the modules, a new document, the licences).
    windows: Vec<EditorWindow>,
    /// The panels shown in a window of their own, and the one whose window an event is being
    /// given to, if one: its places of the pointer and its pointer stand in the main window's
    /// for that event, and the view is out of its reach.
    detached: Vec<Detached>,
    /// The windows the self-test hid all at once ([`crate::selftest::WindowOrder::ShowAll`]),
    /// shown again together.
    #[cfg(feature = "self-test")]
    hidden_together: Vec<NativeWindowId>,
    apart: Option<PanelId>,
    /// The panel whose window of its own had the last press or key, if one did: a list or a
    /// menu its controls open hangs from that window.
    surface_from: Option<PanelId>,
    /// The texts at the densities of the windows of their own on a screen of another density
    /// than the main window's; the pixels to the point of the screen of the window of its own
    /// whose places, pointer and density stand in the main window's, while they do.
    densities: Densities,
    screen_apart: Option<f64>,
    /// The journal of the events, and the windows over the content it last told.
    events: EventsLog,
    floating: Floating,
    /// The one device every window presents through: last, so that it ends after every
    /// presenter.
    gpu: Gpu,
    /// The window's link to the host of the engine, when one serves the editor: kept here, beside
    /// the session, which threads read (a source of calls belongs to one thread). `App::finish`
    /// stops the host first, before the window and its surface go, waiting within the budget of
    /// its stop; last among the fields, for a close that skips `finish`.
    host_link: Option<crate::engine_host::EngineHostLink>,
    /// The hosts still starting, or stopping, when the editor stopped waiting for them: joined at the
    /// close, or before another project opens.
    host_ends: Vec<crate::engine_host::HostEnd>,
}

/// Lends to [`PanelSources`] what the panels of the running editor `$running` read and keep, beside
/// the `folds` kept, the words of the `items` and the size of the `view`: the one writing of the
/// loan, in a zone of the main window or in a window of its own. A macro, not a method: the loan
/// is field by field, while a [`Paint`] holds other fields of the same editor.
macro_rules! panel_sources {
    ($running:ident, $folds:expr, $items:expr, $view:expr) => {
        PanelSources {
            session: &mut $running.session,
            project: (&$running.project, &mut $running.file_rows),
            folds: $folds,
            log: &$running.log,
            tree_rows: &mut $running.tree_rows,
            properties: &mut $running.properties,
            scrolls: (
                &mut $running.quality,
                &$running.game_scroll,
                &$running.generation_scroll,
            ),
            items: $items,
            view: $view,
        }
    };
}

impl Running {
    /// Trades the places drawn, the pointer and the density (the look, the screen and the text)
    /// of the main window with those of the window of its own at `index`; twice, each has its own
    /// again.
    fn trade_places(&mut self, index: usize) {
        if let Some(detached) = self.detached.get_mut(index) {
            std::mem::swap(&mut self.ui, &mut detached.ui);
            self.pointer
                .trade(&mut detached.pane.cursor, &mut detached.cursor_last);
            let main = (
                &mut self.text,
                &mut self.inputs.look,
                &mut self.screen_apart,
            );
            self.densities
                .trade(main, (&mut detached.look, &mut detached.screen));
        }
    }

    /// Plays `act` with the places, the pointer and the density of the window of its own at
    /// `index`, if one, standing in the main window's; as it is when those of one stand there
    /// already.
    fn standing_in<R>(&mut self, index: Option<usize>, act: impl FnOnce(&mut Self) -> R) -> R {
        let index = index.filter(|_| !self.densities.traded());
        if let Some(index) = index {
            self.trade_places(index);
        }
        let result = act(self);
        if let Some(index) = index {
            self.trade_places(index);
        }
        result
    }

    /// The rank of the window of its own of a panel that is the window `opener`, if it is one.
    fn apart_rank(&self, opener: Option<NativeWindowId>) -> Option<usize> {
        let opener = opener?;
        self.detached.iter().position(|one| one.pane.id() == opener)
    }

    /// The window the event being given came from: a panel's own, or the main one.
    fn events_window(&self) -> NativeWindowId {
        window_apart(&self.detached, self.apart).map_or_else(|| self.window.id(), SystemWindow::id)
    }

    /// The keys held for a press of the main button at `point` of the window `window`, the press
    /// told the second of a double click when it follows the last one there within the interval
    /// of the system and the slack of a click; the press after a double click starts again.
    fn press_mods(&mut self, window: NativeWindowId, point: (f32, f32)) -> widgets::Mods {
        let look = &self.inputs.look;
        let press = Press {
            window,
            at: Instant::now(),
            point,
        };
        let interval = Duration::from_millis(look.double_click);
        let double = second_of_double(self.last_press, press, (interval, look.drag_threshold));
        self.last_press = (!double).then_some(press);
        mods_of(self.modifiers).with_double(double)
    }

    /// The window of the settings lost the keys (a click in another window, another application
    /// in front): a capture of a shortcut that waits ends, its place as it was, and shows it; a
    /// field edited keeps its edit, given back with the focus ([`Config::keys_gone`]).
    fn settings_keys_gone(&mut self) {
        let Some(config) = self.config.as_mut() else {
            return;
        };
        let ended = config.keys_gone((&self.text, &self.inputs.look), &self.session);
        // What the gesture ended asked of the host (a dry run, a provenance) goes now, not with
        // the next event of the window, which may come late.
        let asked = config.take_asked();
        if ended && let Some(pane) = self.settings_pane.as_mut() {
            pane.stale = true;
        }
        if let Some(asked) = asked {
            self.ask_settings(asked);
        }
    }

    /// Which window of the editor the window `id` is, if it is one shown.
    fn route(&self, id: NativeWindowId) -> Route {
        if let Some(detached) = self.detached.iter().find(|one| one.pane.id() == id) {
            return Route::Panel(detached.panel);
        }
        let known = KnownWindows {
            main: self.window.id(),
            menu: self.surface.id(),
            submenu: self.sub_surface.id(),
            bubble: self.tip_surface.id(),
            settings: self.settings_pane.as_ref().map(Pane::id),
            picker: self.picker.as_ref().map(|picker| picker.pane.id()),
        };
        route_of(
            id,
            &known,
            self.windows.iter().map(|window| window.pane.id()),
        )
    }

    /// The name the journal of the events gives the window `id`.
    fn window_name(&self, id: NativeWindowId) -> &'static str {
        match self.route(id) {
            Route::Main => "main",
            Route::Surface(widgets::Level::List) => "menu",
            Route::Surface(widgets::Level::Sub) => "submenu",
            Route::Bubble => "bubble",
            Route::Settings => "settings",
            Route::Picker => "picker",
            Route::Window(index) => editor_windows::snapshot_name(self.windows[index].kind()),
            Route::Panel(_) => "panel window",
            Route::Unknown => "hidden window",
        }
    }

    /// Tells the journal of the events each window over the content opened, moved or closed
    /// since it last told them. Nothing when the journal is off.
    fn tell_floating(&mut self) {
        if !self.events.on() {
            return;
        }
        let now = Floating {
            menu: self.surface.owner().zip(self.surface.placed()),
            submenu: self.sub_surface.owner().zip(self.sub_surface.placed()),
            bubble: self.tip_surface.placed(),
            picker: self.picker.is_some(),
            settings: self.settings_pane.is_some(),
            windows: WindowKind::ALL.map(|kind| self.windows.iter().any(|one| one.kind() == kind)),
        };
        let before = std::mem::replace(&mut self.floating, now);
        let events = &mut self.events;
        if before.menu != now.menu {
            events.fact(format_args!("menu window: {:?}", now.menu));
        }
        if before.submenu != now.submenu {
            events.fact(format_args!("submenu window: {:?}", now.submenu));
        }
        if before.bubble != now.bubble {
            events.fact(format_args!("bubble window: {:?}", now.bubble));
        }
        if before.picker != now.picker {
            events.fact(format_args!("picker window open: {}", now.picker));
        }
        if before.settings != now.settings {
            events.fact(format_args!("settings window open: {}", now.settings));
        }
        for (kind, (was, is)) in WindowKind::ALL
            .into_iter()
            .zip(before.windows.into_iter().zip(now.windows))
        {
            if was != is {
                let name = editor_windows::snapshot_name(kind);
                events.fact(format_args!("{name} window open: {is}"));
            }
        }
    }

    /// The windows of the system besides the main one that present while they show, the
    /// floating ones (lists, menus, bubbles) left out: the settings, the windows of the editor,
    /// the panels in windows of their own and the picker of a colour.
    fn presenting_panes(&self) -> impl Iterator<Item = &Pane> {
        self.settings_pane
            .iter()
            .chain(self.windows.iter().map(|window| &window.pane))
            .chain(self.detached.iter().map(|detached| &detached.pane))
            .chain(self.picker.iter().map(|picker| &picker.pane))
    }

    /// What a busy queue cost every window that presents, the floating ones included.
    ///
    /// Cost: three atomic reads per window. No allocation.
    fn busy_counts(&self) -> crate::handoff::BusyCounts {
        let floating = [&self.surface, &self.sub_surface, &self.tip_surface];
        self.presenting_panes()
            .chain(floating.into_iter().filter_map(SurfaceHost::pane))
            .fold(self.presenter.times().busy, |counts, pane| {
                counts.with(pane.times().busy)
            })
    }

    /// Whether the window shows anything: open, and not covered by another window.
    fn showing(&self) -> bool {
        !self.window.is_occluded() && self.open()
    }

    /// Whether the window is open on the screen, covered or not: not minimized, not hidden, not
    /// of size zero.
    fn open(&self) -> bool {
        let size = self.window.inner_size();
        size.width > 0 && size.height > 0 && !self.window.is_minimized() && self.window.is_visible()
    }

    /// Whether an image is composed now: when the window shows it; and, while the self-test runs
    /// (`checking`), when the window is open but covered, since the test checks the image
    /// composed, not what the screen shows.
    fn composes(&self, checking: bool) -> bool {
        self.showing() || (checking && self.open())
    }

    /// Why the view is drawn image after image now, if it is (EX-3): the world moves, or a world
    /// is being made. `None`: images only on an event.
    fn live_reason(&self) -> Option<&'static str> {
        if self.session.swarm.moving() {
            Some("the swarm moves")
        } else if self.making.is_some() {
            Some("a world is being made")
        } else if self.flight.flies() {
            Some("the camera flies")
        } else {
            None
        }
    }

    /// The density of the interface: the screen's, times the zoom.
    fn scale(&self) -> f64 {
        self.screen() * self.zoom
    }

    /// The pixels to the point of the screen: the main window's, or that of the window of its own
    /// whose places stand in its.
    fn screen(&self) -> f64 {
        self.screen_apart
            .unwrap_or_else(|| self.window.scale_factor())
    }

    /// The look of the controls at the density of the window, numbers written with the decimal
    /// sign of the regional formats of the system.
    fn chart(&self) -> widgets::Look {
        let mut look = look_of(&self.look_values, &self.system, (self.screen(), self.zoom));
        look.reduce_motion = self.reduce_motion;
        look.decimal = labels::decimal_sign();
        look.right_to_left = self.language.runs_right_to_left();
        look.scroll_shown = input::scroll_bars_shown();
        look.double_click = input::double_click_ms(look.double_click);
        look.track_pages = input::track_pages(look.track_pages);
        look
    }

    /// Calls the command of `action`, played by `source`: applied at the next boundary; an image
    /// is asked for it. A call refused at once is written in the log at once.
    fn call(&mut self, action: Action, source: Source) {
        self.play(action, source, false);
    }

    /// [`Self::call`], for a step of a gesture, whose answer writes no line of the log unless it
    /// is refused ([`command::Log::sent`]).
    fn call_step(&mut self, action: Action, source: Source) {
        self.play(action, source, true);
    }

    /// Calls the command of `action`, played by `source`, a step of a gesture or not (`step`).
    fn play(&mut self, action: Action, source: Source, step: bool) {
        let action = action.now(&self.session.editor);
        if self.leaves_scene(action, source) {
            return;
        }
        if action.asks_world(&self.session) {
            self.leave_typed_edits();
        }
        let scrolled = match action {
            Action::ScrollPanel(place, _) => Some(Some(place)),
            Action::Scroll(_) => Some(None),
            _ => None,
        };
        let paused = self.session.swarm.paused();
        let (name, waits) = send_action(
            (&mut self.host, &mut self.log, &mut self.events),
            (action, paused),
            (source, step),
            self.language,
        );
        if waits {
            self.note_waiting(name, scrolled);
        }
        self.woken = true;
        if action == Action::ConnectAi {
            self.say_mcp_copied();
        }
    }

    /// Calls the command of `action`, played by a key, if its key is heard now: one of the view
    /// does nothing while the scene is not in front, one that acts on what is chosen nothing either
    /// while nothing is chosen ([`Action::key_heard`], the rule its row and its button read too),
    /// one that edits the world nothing while one is being made ([`Action::waits`]), and none
    /// plays while the zone that has the hand is not theirs ([`Hand::hears`]).
    fn call_key(&mut self, action: Action) {
        let editor = &self.session.editor;
        if action.key_heard(
            editor.history.in_front(),
            editor.kept().selection.lead().is_some(),
        ) && !action.waits(editor)
            && self.hand.hears(action)
        {
            self.play_wheel();
            self.call(action, Source::Key);
        }
    }

    /// Gives the hand to the zone a press at `at` lands in (`hand.rs`): the document, a panel, or
    /// for a button of a rail, of the header or of the status bar the editor of the scene.
    fn take_hand(&mut self, at: (f64, f64)) {
        if let Some(pressed) = pressed_for_hand(&self.zones, &self.session.editor, self.apart, at) {
            self.hand = Hand::after_press(pressed);
        }
    }

    /// Plays the step of the flight of the camera since the last image, if it flies: the camera
    /// moved, a release chooses nothing.
    fn fly(&mut self) {
        // Not even the clock read while nothing flies: this runs at every boundary.
        if !self.flight.flies() {
            return;
        }
        let speed = self.session.editor.camera.speed();
        let rules = self.session.settings.followed().navigation.now();
        // The key of the boost, as the keyboard says it at this image.
        let faster = crate::navigation::boost_held(rules.boost_key, self.modifiers);
        let most = self.travel_most();
        if let Some(step) = self.flight.step(Instant::now(), (speed, faster), rules) {
            let step = step.within_travel(most);
            // With no button held, a click made while the keys fly still chooses.
            self.camera_moved |= self.flight.held();
            self.call_step(step, Source::Key);
        }
    }

    /// What the mouse and the keys of movement do in the view (`editor.navigation.profile`).
    fn scheme(&self) -> crate::navigation_profile::Scheme {
        crate::navigation_profile::Scheme::of(self.session.settings.followed().navigation.now())
    }

    /// `button` let go of the flight ([`crate::navigation::Flight::let_go`]).
    fn end_flight(&mut self, button: ViewButton) {
        let always = self.scheme().fly == crate::navigation_profile::FlyMode::Always;
        self.flight.let_go(button, always);
    }

    /// The key at `physical` (`logical` as it types) flies the camera with no button held, where
    /// the profile says so, while the view has the keys and no control has them: whether it does.
    /// After the commands, which have it first, but for a letter one has by default
    /// ([`crate::command::Shortcuts::yields_to_flight`]). The arrows fly under a button alone.
    fn fly_free(&mut self, logical: &LogicalKey<'_>, physical: Option<KeyPlace>) -> bool {
        use t3dd_platform::NamedKey;
        let forward = Action::Fly(1.0, 0.0, 0.0, 0.0);
        let editor = &self.session.editor;
        let arrow = matches!(
            logical,
            LogicalKey::Named(
                NamedKey::ArrowUp
                    | NamedKey::ArrowDown
                    | NamedKey::ArrowLeft
                    | NamedKey::ArrowRight
            )
        );
        if self.scheme().fly != crate::navigation_profile::FlyMode::Always
            || arrow
            || self.focus.is_some()
            || !self.hand.hears(forward)
            || !forward.key_heard(editor.history.in_front(), false)
        {
            return false;
        }
        let boost = self.session.settings.followed().navigation.now().boost_key;
        if let Some(code) = physical
            && let Some(way) =
                (self.session.shortcuts).way_of((physical, logical), self.modifiers, boost)
        {
            self.flight.free();
            self.woken |= self.flight.key_down(way, code, Instant::now());
            return true;
        }
        false
    }

    /// Plays the turns of the wheel over the view since the last image: the camera comes closer to
    /// what is under the pointer; while the right button holds a flight, its speed changes. At
    /// each image, and before a gesture or a key that comes after them.
    fn play_wheel(&mut self) {
        let Some((at, lines, turns)) = self.wheel_to.take() else {
            return;
        };
        use crate::navigation::{wheel_speed, wheel_steps};
        let rules = self.session.settings.followed().navigation.now();
        let camera = &self.session.editor.camera;
        if self.flight.wheel_is_speed() {
            let speed = wheel_speed(camera.speed(), lines, rules);
            self.call_step(Action::CameraSpeed(speed), Source::Mouse);
            return;
        }
        let view = self.zones.view;
        let half = |size: i64| size as f64 / crate::numbers::TWICE_F64;
        let from_middle = (
            at.0 - view.x as f64 - half(view.w),
            at.1 - view.y as f64 - half(view.h),
        );
        let (closer, aside) = wheel_steps(lines, (from_middle, view.h as f64), camera, rules);
        let most = self.travel_most();
        self.call_step(closer, Source::Mouse);
        if let Some(aside) = aside {
            let (step, times) = aside.in_steps(most, turns);
            for _ in 0..times {
                self.call_step(step, Source::Mouse);
            }
        }
    }

    /// A button of the mouse went down in the view at `at`: the gesture of the camera, or the
    /// rectangle that chooses, it starts with the keys held (`navigation.rs`), and the flight on the keys it holds.
    fn start_camera(&mut self, button: ViewButton, at: (f64, f64)) {
        self.play_wheel();
        let scheme = self.scheme();
        let gesture = match scheme.use_of(button, self.modifiers) {
            Some(Use::Camera(gesture)) => gesture,
            Some(Use::Rectangle) => {
                let add = adds_to_chosen(self.modifiers);
                self.drag = Some(Drag::Rectangle { from: at, add });
                return;
            }
            None => return,
        };
        if scheme.flies(gesture, button) {
            self.flight.hold(button);
        }
        // A gesture of its own: no move of one before is played for it.
        self.gesture_to.start();
        self.orbit_around = (gesture == CameraGesture::Orbit)
            .then(|| self.orbit_pivot(at))
            .flatten();
        self.drag = Some(Drag::Camera(button, gesture, at));
    }

    /// The rectangle drawn from `from` to `to`, cut to the view: none within the reach of a click.
    fn rectangle(&self, from: (f64, f64), to: (f64, f64)) -> Option<Rect> {
        if within_click(from, to, self.click_slop()) {
            return None;
        }
        let view = self.zones.view;
        let x = |at: f64| (at.round() as i64).clamp(view.x, view.right());
        let y = |at: f64| (at.round() as i64).clamp(view.y, view.bottom());
        let (left, top) = (x(from.0.min(to.0)), y(from.1.min(to.1)));
        let (right, bottom) = (x(from.0.max(to.0)), y(from.1.max(to.1)));
        Some(Rect::new(left, top, right - left, bottom - top))
    }

    /// The rectangle drawn from `from` is let go at `to`: it chooses what it touches (`add`: too).
    /// Whether it was one, and not a click.
    fn end_rectangle(&mut self, (from, to): ((f64, f64), (f64, f64)), add: bool) -> bool {
        self.woken = true;
        let Some(drawn) = self.rectangle(from, to) else {
            return false;
        };
        let view = self.zones.view;
        let across = |x: i64| (x - view.x) as f32 / view.w.max(1) as f32;
        let down = |y: i64| (y - view.y) as f32 / view.h.max(1) as f32;
        let sides = [
            across(drawn.x),
            down(drawn.y),
            across(drawn.right()),
            down(drawn.bottom()),
        ];
        self.call(Action::ChooseWithin(sides, add), Source::Mouse);
        true
    }

    /// `entity` chosen alone; or, to `add`, chosen too, or no more if it was.
    fn choose(&mut self, entity: EntityHandle, add: bool, source: Source) {
        let held = self.session.editor.kept().selection.holds(entity);
        let action = match (add, held) {
            (false, _) => Action::Choose(entity),
            (true, false) => Action::ChooseToo(entity),
            (true, true) => Action::ChooseNoMore(entity),
        };
        self.call(action, source);
    }

    /// The point an orbit started at `at` turns around, as the settings say it, when it is not what
    /// the camera looks at ([`space::orbit_pivot`]).
    fn orbit_pivot(&mut self, at: (f64, f64)) -> Option<Vec3> {
        let camera = self.session.editor.camera;
        let view = self.zones.view;
        let swarm = &self.session.swarm;
        let chosen = self.session.editor.kept().selection.all().iter();
        let stand = chosen.filter_map(|entity| Some(swarm.look(*entity)?.position.at));
        let (sum, count) = stand.fold((Vec3::ZERO, 0.0), |(sum, count), at| {
            (sum + at, count + 1.0)
        });
        let middle = (count > 0.0).then(|| sum / count);
        let rules = (self.session.settings.followed().navigation.now()).clone();
        space::orbit_pivot((&camera, view), &rules, middle, || self.under(at))
    }

    /// The point of the world under `at`: of the entity there, or of the floor.
    fn under(&mut self, at: (f64, f64)) -> Option<Vec3> {
        let ray = space::ray_through(&self.session.editor.camera, self.zones.view, at);
        self.met(at)
            .map(|(_, point)| point)
            .or_else(|| space::met_floor(&ray))
    }

    /// Holds the pointer as the walk begins, whatever gesture went on, and lets it go as it ends
    /// ([`walk_step`]).
    fn follow_walk(&mut self) {
        let can = self.window.has_focus() && self.inputs.documents.scene_shown();
        let walking = match walk_step(self.session.editor.walking, self.walk_shown, can) {
            WalkStep::Stay => return,
            WalkStep::Refuse => {
                self.ends_walk();
                return;
            }
            WalkStep::Hold => true,
            WalkStep::LetGo => false,
        };
        self.walk_shown = walking;
        self.walk_by = (0.0, 0.0);
        if walking {
            self.end_edit_off(None);
            if let Some(Drag::Camera(button, ..)) = self.drag {
                self.end_camera(button);
            }
            self.flight.walk();
        } else {
            self.flight.end();
        }
        self.window.hold_pointer(walking);
    }

    /// Whether the walk is on, and ended by what the person just did.
    fn ends_walk(&mut self) -> bool {
        let walking = self.session.editor.walking;
        if walking {
            self.call(Action::Walk(false), Source::Mouse);
        }
        walking
    }

    /// Plays the moves of the pointer of the gesture under way since the last image, if it moved:
    /// one call, to its last point (the camera turned by the whole way, or the entity placed
    /// there), never one call per move (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md §6). At each image, before its
    /// boundary, and before the gesture ends.
    fn play_gesture_moves(&mut self) {
        // The size a handle between the zones was dragged to: one call an image, the last.
        if let Some((edge, size)) = self.sash_to.take() {
            self.call_step(Action::LayoutSize(edge, size), Source::Mouse);
        }
        // The side the slider of the tiles of the file browser was dragged to, the same way.
        if let Some(tile) = self.files_tile_to.take() {
            let grid = self.session.editor.kept().files_grid;
            self.call_step(Action::FilesView(grid, tile), Source::Mouse);
            self.files_tile_sent = true;
        }
        // The lines each place was scrolled by since: one call an image, the place shown
        // following what the command will keep.
        let unknown_most = self.session.settings.editor().scroll_unknown_most;
        for place in 0..SCROLL_PLACES {
            let lines = std::mem::take(&mut self.scroll_to[place]);
            if lines != 0.0 {
                // How far the place scrolls, as last drawn; the boundary hands it to the commands.
                let end = self.inputs.scroll_ends[place];
                self.scroll_seen[place] =
                    crate::session::scrolled(self.scroll_seen[place], lines, (end, unknown_most));
                self.show_scroll(place, self.scroll_seen[place]);
                let number = t3dd_base::saturated_u32(place);
                self.call_step(Action::ScrollPanel(number, lines), Source::Mouse);
            }
        }
        self.play_wheel();
        let (across, down) = std::mem::take(&mut self.walk_by);
        if self.walk_shown && (across, down) != (0.0, 0.0) {
            // The mouse says points, not pixels of the image.
            let sizes = (1.0, self.zones.view.h as f64);
            let rules = self.session.settings.followed().navigation.now();
            let camera = &self.session.editor.camera;
            let look = CameraGesture::Look.action((across, down), sizes, camera, rules);
            self.call_step(look, Source::Mouse);
        }
        let Some((at, moves)) = self.gesture_to.take() else {
            return;
        };
        match self.drag {
            Some(Drag::Camera(button, gesture, from)) => {
                if at == from {
                    return;
                }
                self.drag = Some(Drag::Camera(button, gesture, at));
                let sizes = (self.scale(), self.zones.view.h as f64);
                let (step, times) = camera_step(gesture, (from, at, moves), sizes, &self.session);
                self.camera_moved = true;
                let step = step.around(self.orbit_around);
                for _ in 0..times {
                    self.call_step(step, Source::Mouse);
                }
            }
            Some(Drag::Axis(handle)) => {
                if let Some(value) = self.handle_value(handle, at) {
                    let carry = Action::Carry(handle.entity, handle.way, value, true);
                    self.call_step(carry, Source::Mouse);
                }
            }
            _ => {}
        }
    }

    /// `button` went up: the gesture of the camera it held ends, the flight it held too; the last
    /// moves of the pointer played first.
    fn end_camera(&mut self, button: ViewButton) {
        self.play_gesture_moves();
        self.end_flight(button);
        if matches!(self.drag, Some(Drag::Camera(held, ..)) if held == button) {
            self.drag = None;
        }
    }

    /// Where the handle of `edge` lies, what it moves, and its boundary (the start of the handle),
    /// in pixels: none when its panels are not shown.
    fn sash_place(&self, edge: Edge) -> Option<(Rect, widgets::SashSpec, f64)> {
        use widgets::{SashAxis, SashSpec};
        let zones = &self.zones;
        let scale = self.scale();
        let chart = theme::chart();
        let gutter = theme::px(chart.gutter, scale);
        let column = theme::px(chart.column_least, scale);
        let document = theme::px(chart.min_document_points, scale);
        let place = |rect: Rect, axis, span, least, boundary: i64| {
            Some((rect, SashSpec { axis, span, least }, boundary as f64))
        };
        match edge {
            Edge::Left => {
                let side = zones.left.or(zones.left_bottom)?;
                let bottom = zones.left_bottom.unwrap_or(side).bottom();
                let span = (side.x, zones.document.right());
                place(
                    Rect::new(side.right(), side.y, gutter, bottom - side.y),
                    SashAxis::Columns,
                    span,
                    (column, gutter + document),
                    side.right(),
                )
            }
            Edge::LeftSplit => {
                let (first, second) = (zones.left?, zones.left_bottom?);
                let whole = (second.bottom() - first.y - gutter) as f64;
                let least = (whole * chart.split_range.0) as i64;
                place(
                    Rect::new(first.x, first.bottom(), first.w, gutter),
                    SashAxis::Rows,
                    (first.y, second.bottom()),
                    (least, gutter + least),
                    first.bottom(),
                )
            }
            Edge::Right => {
                let side = zones.right_top.or(zones.right_bottom)?;
                let start = zones.document.x;
                // As high as the right column: down to the bottom, or to the low band when it
                // takes the whole width.
                let bottom = zones.right_bottom.unwrap_or(side).bottom();
                place(
                    Rect::new(side.x - gutter, side.y, gutter, bottom - side.y),
                    SashAxis::Columns,
                    (start, side.right()),
                    (document, gutter + column),
                    side.x - gutter,
                )
            }
            Edge::Split => {
                let (tree, properties) = (zones.right_top?, zones.right_bottom?);
                let whole = (properties.bottom() - tree.y - gutter) as f64;
                let least = (whole * chart.split_range.0) as i64;
                place(
                    Rect::new(tree.x, tree.bottom(), tree.w, gutter),
                    SashAxis::Rows,
                    (tree.y, properties.bottom()),
                    (least, gutter + least),
                    tree.bottom(),
                )
            }
            Edge::Low => {
                let band = match (zones.low_start_whole(), zones.low_end_whole()) {
                    (Some(low), Some(log)) => Rect::new(low.x, low.y, log.right() - low.x, low.h),
                    (low, log) => low.or(log)?,
                };
                let (top, bottom) = (zones.header.bottom(), zones.status.y);
                let half = (bottom - top) / crate::numbers::HALVES;
                place(
                    Rect::new(band.x, band.y - gutter, band.w, gutter),
                    SashAxis::Rows,
                    (top, bottom),
                    (bottom - top - half - gutter, gutter + column),
                    band.y - gutter,
                )
            }
            // The gutter between the files and the log, the problems or the history.
            Edge::LowSplit => {
                let (low, log) = (zones.low_start_whole()?, zones.low_end_whole()?);
                place(
                    Rect::new(low.right(), low.y, gutter, low.h),
                    SashAxis::Columns,
                    (low.x, log.right()),
                    (column, gutter + column),
                    low.right(),
                )
            }
            // The gutter between the two halves of an end of the low band.
            Edge::LowStartSplit | Edge::LowEndSplit => {
                let (first, second) = if edge == Edge::LowStartSplit {
                    (zones.low_start?, zones.low_start_second?)
                } else {
                    (zones.low_end?, zones.low_end_second?)
                };
                let whole = (second.right() - first.x - gutter) as f64;
                let least = (whole * chart.split_range.0) as i64;
                place(
                    Rect::new(first.right(), first.y, gutter, first.h),
                    SashAxis::Columns,
                    (first.x, second.right()),
                    (least, gutter + least),
                    first.right(),
                )
            }
        }
    }

    /// The pointer moved to `at` with the icon of a rail held: past a few points from the press,
    /// the icon follows it (the press is no click any more) and aims at the place of the rails
    /// nearest it, or at its own place off the rails. Only the layer is drawn again.
    fn carry_rail(&mut self, at: (f64, f64)) {
        let Some(Drag::Rail(panel, mut held)) = self.drag else {
            return;
        };
        let start = theme::px(theme::chart().rail_drag_start, self.scale()) as f64;
        let editor = &self.session.editor;
        let rails = (self.zones.left_rail, self.zones.right_rail);
        let aimed = shell::rail_aim(&editor.kept().layout, (rails, self.scale()), panel, at);
        match held.moved(at, start, aimed) {
            crate::carry::Step::Still => return,
            // Aimed anew: the zone it would open in, worked out once for that place.
            crate::carry::Step::Aims => {
                let top = self.top_band();
                let size = (self.frame.width(), self.frame.height().saturating_sub(top));
                self.arrival = held.aim.and_then(|(zone, _)| {
                    editor::arrival((size, self.scale()), editor, panel, zone)
                        .map(|rect| Rect::new(rect.x, rect.y + i64::from(top), rect.w, rect.h))
                });
            }
            _ => {}
        }
        // Carried, the release lands it: it plays no click.
        self.ui.pressed = None;
        self.drag = Some(Drag::Rail(panel, held));
        self.layer_stale = true;
        self.woken = true;
    }

    /// The icon of `panel` held is let go: carried, its panel moves where it is aimed by its
    /// command, unless that is where it stands; short of the start, the click plays.
    fn drop_rail(&mut self, panel: PanelId, held: crate::carry::Held) {
        self.arrival = None;
        let origin = shell::rail_origin(&self.session.editor.kept().layout, panel);
        // Let go out of the main window: the panel moves to a window of its own, there.
        let bounds = self.bounds();
        if held.carried
            && held.aim.is_none()
            && !self
                .pointer
                .at()
                .is_some_and(|at| bounds.contains_exact(at))
        {
            let mut frame = self.detach_frame(panel);
            if let (Some(at), Some(inner)) = (self.pointer.at(), self.window.inner_position()) {
                let scale = self.window.scale_factor();
                let (left, top) = inner.points(scale);
                (frame.left, frame.top) = (left + at.0 / scale, top + at.1 / scale);
            }
            self.call(Action::PanelDetach(panel, frame), Source::Mouse);
            self.layer_stale = true;
            self.woken = true;
            return;
        }
        match held.released(origin) {
            crate::carry::Step::Land((zone, rank)) => {
                let rank = t3dd_base::saturated_u32(rank);
                self.call(Action::PanelMove(panel, zone, rank), Source::Mouse);
            }
            crate::carry::Step::Click => {
                if let Some(hit) = self.ui.release() {
                    play(self, hit);
                }
            }
            crate::carry::Step::Back
            | crate::carry::Step::Still
            | crate::carry::Step::Follows
            | crate::carry::Step::Aims => {}
        }
        self.layer_stale = true;
        self.woken = true;
    }

    /// Gives `event` to the handle of `edge`; the sizes of the zones follow the boundary it moves.
    fn give_sash(&mut self, edge: Edge, event: widgets::Event<'_>) {
        let Some((rect, spec, boundary)) = self.sash_place(edge) else {
            return;
        };
        let look = self.inputs.look;
        let intent = self.sashes[edge.rank()].event(event, &look, (rect, &spec), boundary);
        self.layer_stale = true;
        self.woken = true;
        let (Intent::Changed(now) | Intent::Committed(now)) = intent else {
            return;
        };
        let scale = self.scale();
        let points = |pixels: f64| pixels / scale;
        let chart = theme::chart();
        let gutter = theme::px(chart.gutter, scale) as f64;
        let zones = self.zones;
        let range = chart.split_range;
        // The share of two halves `first` and `second` the boundary at `now` gives the first.
        let share = |first: Rect, second: Rect, across: bool| {
            let (start, end) = if across {
                (first.x, second.right())
            } else {
                (first.y, second.bottom())
            };
            ((now - start as f64) / ((end - start) as f64 - gutter).max(1.0))
                .clamp(range.0, range.1)
        };
        let column = theme::chart().column_least;
        let size = match edge {
            Edge::Left => zones
                .left
                .or(zones.left_bottom)
                .map(|side| points(now - side.x as f64).max(column)),
            Edge::Right => zones
                .right_top
                .or(zones.right_bottom)
                .map(|side| points(side.right() as f64 - now - gutter).max(column)),
            Edge::Split => zones
                .right_top
                .zip(zones.right_bottom)
                .map(|(first, second)| share(first, second, false)),
            Edge::LeftSplit => zones
                .left
                .zip(zones.left_bottom)
                .map(|(first, second)| share(first, second, false)),
            Edge::Low => Some(points(zones.status.y as f64 - now - gutter).max(column)),
            Edge::LowSplit => zones
                .low_start_whole()
                .zip(zones.low_end_whole())
                .map(|(first, second)| share(first, second, true)),
            Edge::LowStartSplit => zones
                .low_start
                .zip(zones.low_start_second)
                .map(|(first, second)| share(first, second, true)),
            Edge::LowEndSplit => zones
                .low_end
                .zip(zones.low_end_second)
                .map(|(first, second)| share(first, second, true)),
        };
        let Some(size) = size else {
            return;
        };
        // The zones follow the pointer on the screen at once (the next event of the handle reads
        // its boundary from them), as a field shows what is typed before it is validated; what
        // the layout keeps is the command's, one call an image, the last size
        // (`editor.layout.size.set`, [`Self::play_gesture_moves`]).
        self.sash_echo = Some((edge, size));
        self.sash_to = Some((edge, size));
        self.place(self.frame.width(), self.frame.height());
    }

    /// Plays what a field of a colour of the properties meant for `entity`, the entity it colours.
    /// While the colour changes (its picker, or its value typed), the entity shows it, no step of
    /// undo; the colour final is one step, from `opened_with` (the colour its picker opened with)
    /// or else from the colour before the typing; given up, the colour before comes back, no step.
    fn follow_colour(
        &mut self,
        entity: Option<EntityHandle>,
        intent: widgets::ColorIntent,
        opened_with: Option<t3dd_controls::canvas::Pixel>,
    ) {
        use widgets::ColorIntent;
        let Some(entity) = entity else {
            return;
        };
        match intent {
            ColorIntent::Changed(colour) => {
                if self.colour_before.is_none() {
                    self.colour_before = self.session.swarm.read(entity).map(|values| {
                        (
                            entity,
                            [values.tint.red, values.tint.green, values.tint.blue],
                        )
                    });
                }
                self.call_step(Action::ColourShown(entity, rgb_of(colour)), Source::Mouse);
            }
            ColorIntent::Committed(colour) => {
                // The colour before shown again first, a step of the gesture: the step of undo
                // goes from it, and the line of the log is the colour's.
                let typed = self.colour_before.take().map(|(_, before)| before);
                if let Some(before) = opened_with.map(rgb_of).or(typed) {
                    self.call_step(Action::ColourShown(entity, before), Source::Mouse);
                }
                self.call(Action::Colour(entity, rgb_of(colour)), Source::Mouse);
            }
            ColorIntent::Cancelled(colour) => {
                self.colour_before = None;
                self.call(Action::ColourShown(entity, rgb_of(colour)), Source::Mouse);
            }
            ColorIntent::Closed | ColorIntent::Dismissed => self.colour_before = None,
            ColorIntent::None | ColorIntent::Opened => {}
        }
    }

    /// The words of the two buttons of a picker: the one that keeps, the one that puts back (the
    /// editor of the style's « OK » and « Annuler »).
    fn picker_words(&self) -> (&'static str, &'static str) {
        (
            Label::SetOk.text(self.language),
            Label::SetCancel.text(self.language),
        )
    }

    /// Plays what the picker of `owner` meant: the entity or the line it sets follows.
    fn follow_picked(&mut self, owner: PickerOwner, intent: widgets::ColorIntent) {
        match owner {
            PickerOwner::Properties(place, entity) => {
                let opened_with = self
                    .inputs
                    .colours
                    .get(usize::from(place))
                    .map(widgets::ColorField::before);
                self.follow_colour(entity, intent, opened_with);
                self.layer_stale = true;
            }
            PickerOwner::Settings(index) => {
                if let Some(config) = self.config.as_mut() {
                    config.picked(index, intent, &self.session);
                }
                if let Some(pane) = self.settings_pane.as_mut() {
                    pane.stale = true;
                }
            }
        }
        self.woken = true;
    }

    /// Whether what the picker of `owner` sets is still there: the same entity chosen, shown in
    /// the properties of the scene; the line in the window of settings open.
    fn picker_holds(&self, owner: PickerOwner) -> bool {
        match owner {
            PickerOwner::Properties(_, entity) => {
                self.session.editor.kept().selection.lead() == entity
                    && self.session.editor.open(PanelId::Properties)
                    && self.inputs.documents.scene_shown()
            }
            PickerOwner::Settings(index) => self
                .config
                .as_ref()
                .is_some_and(|config| config.colours_open().any(|open| open == index)),
        }
    }

    /// A field whose picker opened that is not the one of the window open, if one is.
    fn picker_asked(&self) -> Option<PickerOwner> {
        let open = self.picker.as_ref().map(|window| window.owner);
        let properties = (0..)
            .zip(self.inputs.colours.iter())
            .find(|(place, field)| {
                field.is_open()
                    && !matches!(open, Some(PickerOwner::Properties(at, _)) if at == *place)
            })
            .map(|(place, _)| {
                PickerOwner::Properties(place, self.session.editor.kept().selection.lead())
            });
        properties.or_else(|| {
            self.config
                .as_ref()?
                .colours_open()
                .find(|index| open != Some(PickerOwner::Settings(*index)))
                .map(PickerOwner::Settings)
        })
    }

    /// Closes the window of the picker open, its colour kept (as its button that keeps does): its
    /// button of the system, another picker opened, or what it sets gone.
    fn close_picker(&mut self) {
        let Some(window) = self.picker.take() else {
            return;
        };
        let field = colour_field(
            (&mut self.inputs, self.config.as_mut()),
            window.owner,
            self.language,
        );
        let intent = field.map_or(widgets::ColorIntent::None, |(field, _)| {
            field.close_window()
        });
        self.follow_picked(window.owner, intent);
        self.session.editor.windows_said.close(PICKER_WINDOW);
        if let Err(message) = window.pane.close(&mut self.gpu) {
            t3dd_base::say_error!("t3dd-editor: {message}");
        }
    }

    /// Opens the window of the picker of `owner` beside its field. Off the images.
    fn open_picker(&mut self, turn: &LoopTurn<'_>, owner: PickerOwner) -> Result<(), String> {
        let look = self.inputs.look;
        let (anchor, opener) = match owner {
            PickerOwner::Properties(place, _) => {
                (self.ui.rect_of(Hit::Colour(place)), &self.window)
            }
            PickerOwner::Settings(index) => (
                self.config
                    .as_ref()
                    .and_then(|config| config.control_of(index)),
                self.settings_pane
                    .as_ref()
                    .map_or(&self.window, |pane| &pane.window),
            ),
        };
        // Its field out of view: beside the pointer.
        let anchor = anchor.unwrap_or_else(|| {
            let (x, y) = self.pointer.at().unwrap_or_default();
            Rect::new(x as i64, y as i64, 0, 0)
        });
        let title = colour_field(
            (&mut self.inputs, self.config.as_mut()),
            owner,
            self.language,
        )
        .map_or_else(String::new, |(_, title)| title.to_owned());
        let window = PickerWindow::open(
            (turn, &mut self.gpu),
            (opener, main_marker()?),
            (owner, &title),
            (anchor, (&self.text, &look)),
        )?;
        self.picker = Some(window);
        Ok(())
    }

    /// Opens, closes or brings to the front the window of the picker of a colour as the fields
    /// ask now. It closes, its colour kept, when what it sets goes away (another entity chosen,
    /// the properties or the settings closed) or when another field opens its picker (one at a
    /// time); it closes with its field (its buttons, Enter, Escape); a click on its field again
    /// brings it to the front. Each turn of the loop, so that a change of a field is followed at
    /// once.
    fn follow_picker(&mut self, turn: &LoopTurn<'_>) -> Result<(), String> {
        if let Some(owner) = self.picker.as_ref().map(|window| window.owner)
            && !self.picker_holds(owner)
        {
            self.close_picker();
        }
        if let Some(owner) = self.picker_asked() {
            self.close_picker();
            self.open_picker(turn, owner)?;
        }
        let closed = self
            .picker
            .as_ref()
            .map(|window| window.owner)
            .is_some_and(|owner| {
                !colour_field(
                    (&mut self.inputs, self.config.as_mut()),
                    owner,
                    self.language,
                )
                .is_some_and(|(field, _)| field.is_open())
            });
        if closed && let Some(window) = self.picker.take() {
            self.session.editor.windows_said.close(PICKER_WINDOW);
            window.pane.close(&mut self.gpu)?;
        }
        let clicked = self
            .config
            .as_mut()
            .is_some_and(Config::take_colour_clicked);
        let front = std::mem::take(&mut self.picker_front) || clicked;
        if let Some(window) = self.picker.as_mut() {
            if front {
                bring_front(&window.pane.window, self.quiet);
            }
            if window.pane.wants_drawing(&self.gpu) {
                window.pane.window.request_redraw();
            }
        }
        Ok(())
    }

    /// Gives `event`, in the pixels of the window of the picker, to its field, and plays what it
    /// means; a button of its head that closes it keeps its colour.
    fn give_picker(&mut self, event: widgets::Event<'_>) {
        let look = self.inputs.look;
        let Some(window) = self.picker.as_mut() else {
            return;
        };
        let owner = window.owner;
        let under = window.places((&self.text, &look)).content;
        let size = (under.w, under.h);
        let Some(event) = window.event(event, (&self.text, &look)) else {
            self.close_picker();
            return;
        };
        let words = self.picker_words();
        let field = colour_field(
            (&mut self.inputs, self.config.as_mut()),
            owner,
            self.language,
        );
        let intent = field.map_or(widgets::ColorIntent::None, |(field, _)| {
            let (intent, changed) =
                field.event_window_seen(event, (&self.text, &look), (size, words));
            if let Some(window) = self.picker.as_mut() {
                window.content_changed(changed);
            }
            // The pointer as the part under it says: its head, or its content in its pixels.
            if let Some(window) = self.picker.as_mut()
                && let Some(at) = window.pane.cursor
            {
                let head = under.y as f64;
                let shape = if at.1 < head {
                    window.head_cursor((&self.text, &look), point_of(at))
                } else {
                    let point = (at.0 as f32, (at.1 - head) as f32);
                    field.cursor_window((&self.text, &look), (size, words), point)
                };
                window.pane.follow_pointer(shape);
            }
            intent
        });
        self.follow_picked(owner, intent);
    }

    /// The window of the picker got the focus back: the field of a channel that held the keys
    /// keeps them, all its text selected (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.15).
    fn picker_focus_back(&mut self) {
        let Some(window) = self.picker.as_mut() else {
            return;
        };
        window.pane.stale = true;
        let owner = window.owner;
        let field = colour_field(
            (&mut self.inputs, self.config.as_mut()),
            owner,
            self.language,
        );
        if let Some((field, _)) = field {
            field.focus_back();
        }
    }

    /// Writes what the window of the picker shows, if one is open: a colour of a setting marked
    /// `admin` is a person's to change.
    fn say_picker(&mut self) {
        let words = self.picker_words();
        let look = self.inputs.look;
        let Some(window) = self.picker.as_ref() else {
            return;
        };
        let guarded = match window.owner {
            PickerOwner::Settings(index) => self
                .config
                .as_ref()
                .is_some_and(|config| config.guards_line(index)),
            PickerOwner::Properties(..) => false,
        };
        let field = colour_field(
            (&mut self.inputs, self.config.as_mut()),
            window.owner,
            self.language,
        );
        if let Some((field, _)) = field {
            let said = self.session.editor.windows_said.of(PICKER_WINDOW);
            window.say(said, (field, words), (&self.text, &look), guarded);
        }
    }

    /// Draws the window of the picker, if one is open; then presents it.
    fn draw_picker(&mut self) -> Result<(), String> {
        self.say_picker();
        let words = self.picker_words();
        let look = self.inputs.look;
        let Some(window) = self.picker.as_mut() else {
            return Ok(());
        };
        let field = colour_field(
            (&mut self.inputs, self.config.as_mut()),
            window.owner,
            self.language,
        );
        let Some((field, _)) = field else {
            return Ok(());
        };
        window.draw(
            &mut self.gpu,
            (&self.text, &look),
            (field, words),
            main_marker()?,
        )
    }

    /// The boundary of the image: the calls waiting are applied on the session; their answers
    /// are written in the log; what the commands asked of the window is done, but a close, settled
    /// next by its caller ([`closing::settle`]). How many calls were applied or answered.
    fn boundary(&mut self, turn: &LoopTurn<'_>) -> u32 {
        // An end that moved since (a content shrunk or grown): the places follow it.
        let ends_moved = self.session.editor.scroll_ends != self.inputs.scroll_ends;
        self.session.editor.scroll_ends = self.inputs.scroll_ends;
        let before = self.shown_by_panels();
        self.fly();
        // Another document came in front, a world was made or a setting moved, since: what shows
        // or follows them does.
        let moved_outside = std::mem::take(&mut self.moved_outside);
        let applied = self.apply_calls();
        // A window of its own may have met a letter no font has.
        self.follow_letters();
        // What shows what is kept follows it only when a write moved it (a count, never a
        // comparison of all it holds at each image), or the density or the look it is laid with.
        let now = FollowedFrom {
            version: self.session.editor.kept_version(),
            scale: self.scale(),
        };
        // Laid again at another density or look: every place scrolled is shown again in pixels.
        let due = follow_due(&mut self.kept_followed, now);
        // Every call of a field sent is answered: what was sent is forgotten, kept or refused.
        let fields_sent = self.forms_sent.forget();
        // After the calls, only when the count of writes moved, an end moved, or a call of a
        // scroll was answered (one refused writes nothing): each place within its end as last
        // drawn, from what is kept. Before the documents, which show the welcome as it is shown.
        if due.is_some() || ends_moved || std::mem::take(&mut self.scroll_answered) {
            self.follow_scrolls(due == Some(true));
        }
        if due.is_some() {
            if let Some(file) = self.recent_file.as_mut() {
                let durable = self.session.settings.followed().preferences.now().durable;
                let projects = self.session.recent_projects_shown();
                let most = self.session.recent_projects_most();
                file.follow((projects, most), &mut self.kept_files, durable);
            }
            self.follow_project();
            self.follow_documents();
            self.follow_calibrator();
            self.follow_fields();
        } else {
            // A side or a field refused writes nothing: they show what is kept again.
            if self.files_tile_sent {
                self.follow_files_view();
            }
            if fields_sent {
                self.follow_fields();
            }
        }
        self.files_tile_sent = false;
        // The last size of a handle let go applied: what the layout keeps is shown again.
        if self.sash_to.is_none() && !matches!(self.drag, Some(Drag::Edge(_))) {
            self.sash_echo = None;
        }
        // A world asked: what was typed was validated when it was called, before it
        // ([`Self::leave_typed_edits`]); once it is started, the gestures that edit the world under
        // way are given up, what they showed put back in what it is made of; from there the rule
        // that refuses edits holds, and what it greys is painted below. A world that cannot start
        // gives up nothing.
        if let Some(asked) = self.session.editor.asked_world.take() {
            self.make_world(asked);
        }
        // A scene asked to open or to be saved: given to the thread of its files.
        self.follow_scene();
        // Cleared once the answers are written: the answer of the command that clears it too.
        if std::mem::take(&mut self.session.editor.log_cleared) {
            self.log.clear();
        }
        if !follows_now(applied, moved_outside) {
            return applied;
        }
        // Another entity chosen while a name is typed: the edit ends, the name kept for the one
        // it was typed for, and the field shows the name of the one chosen now. The one it was
        // typed for removed, the name is forgotten with it.
        if self.focus == Some(Hit::EntityName)
            && self.inputs.entity_name.is_editing()
            && self.session.editor.kept().selection.lead() != self.naming
        {
            if let Some(entity) = self.naming
                && self.session.swarm.read(entity).is_none()
            {
                self.naming = None;
            }
            self.give_focused(widgets::Event::FocusLost);
            self.focus = None;
        }
        // The commands may have moved the entity chosen or the camera under a pointer that stays:
        // the handle lit is the one under it now.
        self.light_axis(self.pointer.at());
        // A panel that had the hand closed or hidden for the view: the view has it.
        let editor = &self.session.editor;
        self.hand = self
            .hand
            .following(|panel| editor.open(panel), editor.maximized());
        // Its count of lines changed by a command: the log keeps the newest that fit.
        self.log.follow(self.session.settings.editor());
        // A turn of the camera changes the view alone. Only what shows what changed is painted
        // again: the layer whole only for the panels open or the full screen.
        let after = self.shown_by_panels();
        self.repaint_shown(&ShownChange::of(&before, &after));
        let editor = &mut self.session.editor;
        // Only what the command asked: the window may fill the screen by its own button too. The
        // module of the header sees to the exit, kept during an entry and sent again while the
        // system does not take it; what it leaves is asked of the window. An entry drops the exit
        // asked.
        if editor.kept().fullscreen != self.fullscreen_asked {
            self.fullscreen_asked = editor.kept().fullscreen;
            if editor.kept().fullscreen {
                if !self.own_header.full_screen(true, &mut self.events) {
                    self.window.set_full_screen(true);
                }
            } else if !self.own_header.full_screen(false, &mut self.events)
                && self.window.fills_screen()
            {
                self.window.set_full_screen(false);
            }
        }
        self.follow_walk();
        self.follow_own_windows(turn);
        self.system_menu.follow(
            (&self.session.editor, &self.session.shortcuts),
            (
                self.inputs.documents.recent(),
                self.session.recent_projects_shown(),
            ),
        );
        applied
    }

    /// Applies the calls waiting on the session and writes their answers in the log: how many were
    /// applied or answered (a read answered at the boundary changes nothing but writes its line,
    /// which is to be painted).
    fn apply_calls(&mut self) -> u32 {
        let applied = self.host.boundary(&mut self.session);
        // A command played may change what the debugging shows, the view still: read after it. The
        // calls of a reading ask no other: the engine plays them, never counted here.
        if applied > 0 {
            self.debugging.image(self.debug_period());
        }
        #[cfg(feature = "self-test")]
        {
            self.calls_since = self.calls_since.saturating_add(applied);
        }
        if self.host.reads_left() {
            self.woken = true;
        }
        applied.max(self.read_answers())
    }

    /// Reads the answers that came to the calls of the window and writes them in the log: how many.
    fn read_answers(&mut self) -> u32 {
        let mut answered = 0_u32;
        while let Some(envelope) = self.host.answer() {
            answered = answered.saturating_add(1);
            self.follow_window_call(&envelope);
            let name = read_answer(
                (&mut self.host, &mut self.log, &mut self.events),
                envelope,
                self.language,
            );
            self.scroll_answered |= self.answered(name);
        }
        answered
    }

    /// The engine stopped (a terminal asked it, a fault): its registry refuses every call, so the
    /// editor goes on with its own, as without a host, and says it in its log; what is not saved can
    /// be, and the window closes. A window that still waits for its buttons shows at once.
    fn go_on_alone(&mut self) -> Result<(), String> {
        self.log.noted(
            [Label::EngineStopped.text(self.language), "", ""],
            (LogLevel::Error, LogTopic::Shell),
        );
        self.session.editor.change.engine_stopped();
        self.let_go_of_engine()
    }

    /// Lets go of an engine that stopped or is about to: its registry left for the editor's own,
    /// the session as it is.
    fn let_go_of_engine(&mut self) -> Result<(), String> {
        self.shown_by = self.shown_by.map(|_| Instant::now());
        self.woken = true;
        // An engine that is gone lends no window: nothing is asked of it again.
        self.window_ask = None;
        let Some(link) = self.host_link.as_mut() else {
            return Ok(());
        };
        link.leave_engine();
        self.debug_stopped();
        if let Some(alone) = self.host.leave_engine(&self.wake)? {
            self.read_answers();
            self.host.go_on_alone(&mut self.session, alone);
        }
        // The module that saw to it is gone: asked of the window. What the window says is what the
        // editor says, until it does it.
        if let Some(on) = full_screen_owed(self.fullscreen_asked, self.window.fills_screen()) {
            self.window.set_full_screen(on);
            self.fullscreen_from_window();
        }
        Ok(())
    }

    /// Validates what is typed in the fields that edit the world, as leaving them does
    /// (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.5), as a world is asked: the name in the properties or over a
    /// row of the tree, the position, the colour in hexadecimal or in a channel of its picker, the
    /// picker then closed keeping its colour, as its button that keeps does. Each by its own
    /// command, for the entity it was typed for, called before the world's: the boundary applies
    /// them before the world is read, while no rule refuses them yet. The one writing of that
    /// moment.
    fn leave_typed_edits(&mut self) {
        let place = usize::from(panels::ENTITY_COLOUR);
        let picker = self
            .inputs
            .colours
            .get(place)
            .is_some_and(widgets::ColorField::typed_in_picker);
        for hit in WORLD_FIELDS {
            if self.inputs.typing(hit) {
                let focus = self.focus.replace(hit);
                self.give_focused(widgets::Event::FocusLost);
                self.focus = focus.filter(|focus| *focus != hit);
            }
        }
        if self.inputs.renaming.is_some() {
            let list = self.ui.rect_of(Hit::Tree).unwrap_or_default();
            self.give_rename(list, widgets::Event::FocusLost);
        }
        let owner = self.picker.as_ref().map(|window| window.owner);
        if picker && let Some(owner @ PickerOwner::Properties(panels::ENTITY_COLOUR, _)) = owner {
            let look = self.inputs.look;
            if let Some(field) = self.inputs.colours.get_mut(place) {
                let intent = field.leave_channels(&look, &self.text);
                self.follow_picked(owner, intent);
            }
            self.close_picker();
        }
    }

    /// Gives up what edits the world under way ([`give_up_edits`]), as a world starts to be made:
    /// what it showed is put back on the world ([`GivenUp::put_back`]), a field it was typed in
    /// lets the focus go, a handle let go chooses nothing at its release. What was typed is
    /// validated when the world is called ([`Self::leave_typed_edits`]): a text still typed here
    /// was begun after that call, in the same image, and the world would refuse it. The entities
    /// whose values are put back.
    fn give_up_edits(&mut self) -> Vec<EntityHandle> {
        let given_up = give_up_edits(
            &mut self.inputs,
            UnderWay {
                gesture: &mut self.gesture,
                drag: &mut self.drag,
                colour_before: &mut self.colour_before,
                chosen: self.session.editor.kept().selection.lead(),
            },
        );
        if given_up.handle.is_some() {
            self.pressed_at = None;
        }
        let put_back = given_up.put_back(&mut self.session);
        self.session.gesture_put_back(&put_back);
        #[cfg(feature = "self-test")]
        {
            self.given_back |= !put_back.is_empty();
        }
        if self.focus.is_some_and(given_up_with_edits) {
            self.focus = None;
        }
        self.naming = None;
        self.layer_stale = true;
        self.woken = true;
        put_back
    }

    /// The header of the window at a wait of the loop: its service followed, what the editor says of
    /// the full screen, and the content painted again only when it changed.
    fn serve_header(&mut self) {
        let given = self
            .engine_window
            .as_ref()
            .filter(|window| window.header_is_own())
            .and_then(EngineWindow::id)
            .and_then(|id| own_header::service().map(|ui| (ui, id)));
        let given_up = self
            .engine_window
            .as_mut()
            .and_then(EngineWindow::take_given_up);
        if let Some(sends) = given_up {
            self.events.fact(format_args!(
                "full screen exit: given up after {sends} sends"
            ));
        }
        let window = &self.window;
        if self.own_header.serve(given, window, &mut self.events) || given_up.is_some() {
            self.fullscreen_from_window();
            self.layer_stale = true;
            self.woken = true;
        }
        if self.own_header.take_redraw() {
            self.stale_parts.mark(Part::Header);
            self.woken = true;
        }
    }

    /// The editor's flag of the full screen, and the one last asked, as the window says it: the
    /// window may fill the screen by its own button, or keep it when an exit fails.
    fn fullscreen_from_window(&mut self) {
        let filled = self.window.fills_screen();
        // What the window did by its own button is the person's choice: kept by its command,
        // applied at the next boundary, where the flag asked already says it (nothing asked again).
        if self.session.editor.kept().fullscreen != filled {
            self.call(Action::FullScreen(filled), Source::Button);
        }
        self.fullscreen_asked = filled;
    }

    /// Opens, closes and follows the windows of the system the commands asked: the settings, the
    /// windows of the editor, the panels detached. At an event the system lends no window to make
    /// one: done at the end of the same turn.
    fn follow_own_windows(&mut self, turn: &LoopTurn<'_>) {
        self.windows_due = !turn.makes_windows();
        if !self.windows_due {
            self.follow_settings(turn);
            self.follow_no_project();
            self.follow_projects();
            self.follow_windows(turn);
            self.play_parts();
            self.follow_detached(turn);
        }
    }

    /// Hides the palettes (the picker of a colour, the panels detached) with the window they open
    /// from while it is put away, and shows them again with it.
    fn follow_put_away(&mut self) {
        let settings = self.settings_pane.as_ref().map(|pane| &pane.window);
        let away = [Some(&self.window), settings].map(|window| {
            window
                .filter(|window| window.is_minimized())
                .map(SystemWindow::id)
        });
        let hides = |pane: &Pane| away.iter().flatten().any(|id| pane.hangs_from(*id));
        // What changed while they were hidden is drawn before they show.
        let changed = |pane: &Pane| pane.returns_changed(hides(pane));
        if self.picker.as_ref().is_some_and(|one| changed(&one.pane)) {
            window_drawn(self.draw_picker());
        }
        for index in 0..self.detached.len() {
            let one = &self.detached[index];
            if changed(&one.pane) {
                let panel = one.panel;
                window_drawn(self.draw_detached(panel));
            }
        }
        let picker = self.picker.iter_mut().map(|picker| &mut picker.pane);
        let mut back = None;
        for pane in picker.chain(self.detached.iter_mut().map(|one| &mut one.pane)) {
            let hidden = hides(pane);
            back = pane.follow_parent(hidden).or(back);
        }
        if let Some(window) = back.and_then(|id| self.window_of(id)) {
            bring_front(window, self.quiet);
        }
    }

    /// Closes what is open over the window `opener` before it closes: the lists, the bubble, the
    /// picker of a colour.
    fn close_over(&mut self, opener: NativeWindowId) {
        if self
            .picker
            .as_ref()
            .is_some_and(|picker| picker.pane.hangs_from(opener))
        {
            self.close_picker();
        }
        for surface in [
            &mut self.sub_surface,
            &mut self.surface,
            &mut self.tip_surface,
        ] {
            if let Err(message) = surface.close_before(opener, &mut self.gpu) {
                t3dd_base::say_error!("t3dd-editor: {message}");
            }
        }
    }

    /// Opens the window of settings when a command asked it, closes it when one asked that, and
    /// shows in it the values the commands just wrote.
    fn follow_settings(&mut self, turn: &LoopTurn<'_>) {
        let open = self.session.editor.kept().settings_open;
        // What the window asks of the host as it reads the values again (the provenance of a
        // bubble open whose value moved): played once the window is followed.
        let mut followed = None;
        match (&mut self.config, open) {
            (None, true) => match self.open_settings_pane(turn) {
                Ok(pane) => {
                    let bounds = pane.bounds();
                    self.settings_pane = Some(pane);
                    self.inputs.look = self.chart();
                    // The list of the languages names each in its own letters: their fonts are read
                    // now, never by the image that opens the list.
                    self.text
                        .prepare_words(&crate::sample_data::language_names());
                    let mut config = Config::open(
                        &self.session,
                        (self.language, &self.inputs.look, &self.text),
                        bounds,
                        None,
                    );
                    // Shown afresh: the page and the search the last ask said, again (never its
                    // line, gone to once).
                    self.settings_replay = true;
                    if let Some(name) = self.config_press.take() {
                        // Kept until the schema of the host came, then pressed again.
                        self.config_press = config.press_when_ready(
                            name,
                            (&self.text, &self.inputs.look),
                            &self.session,
                        );
                    }
                    self.config = Some(config);
                }
                Err(message) => {
                    t3dd_base::say_error!("t3dd-editor: {message}");
                    // Not open: what is kept says so, by the command that closes it.
                    self.call(Action::Settings(false), Source::Button);
                }
            },
            (Some(_), false) => {
                self.config = None;
                self.session.editor.windows_said.close(SETTINGS_WINDOW);
                // The target the window chose goes with it: reopened, it starts from « auto »; and
                // what a dry run foresaw of a value never applied.
                self.session.settings.forget_target();
                self.session.settings.forget_foreseen(None);
                if let Some(link) = self.host_link.as_mut() {
                    self.session.settings.send_calls(link);
                }
                // A line `--open` named and never pressed goes with the window.
                self.config_press = None;
                self.config_goto = None;
                self.asked = None;
                self.question = None;
                if let Some(pane) = self.settings_pane.take() {
                    self.close_over(pane.id());
                    if let Err(message) = pane.close(&mut self.gpu) {
                        t3dd_base::say_error!("t3dd-editor: {message}");
                    }
                }
            }
            // Read again and drawn only when a value was written: other commands (a camera
            // driven from the terminal) leave it as it is.
            (Some(config), true) => {
                if config.follow(&self.session)
                    && let Some(pane) = self.settings_pane.as_mut()
                {
                    pane.stale = true;
                }
                followed = config.take_asked();
            }
            (None, false) => {}
        }
        if let Some(asked) = followed {
            self.ask_settings(asked);
        }
        // A name `editor.setting.copy_name` copied: on the clipboard of the system now.
        if let Some(name) = self.session.editor.copied.take() {
            crate::clipboard::put(&name);
        }
        // Asked again from elsewhere while open (never by the window itself, which asks to stay
        // in place): brought to the front.
        if std::mem::take(&mut self.session.editor.settings_front)
            && let Some(pane) = self.settings_pane.as_ref()
        {
            bring_front(&pane.window, self.quiet);
        }
        self.follow_language();
        self.follow_schema();
        // After the lines of the schema of the host are made: a line named before they came is
        // found among them.
        self.follow_settings_view();
        self.follow_text_values();
        self.follow_navigation();
        self.follow_calibrator_settings();
        self.follow_look_values();
        self.follow_readout();
        self.follow_history_and_rate();
        self.follow_last_files();
    }

    /// The window of settings open shows what the last ask of `editor.settings.open` asked, once:
    /// its page, its search, its line (its page scrolled to it, the focus on it); a line of the
    /// engine named before its schema came is gone to once it comes.
    fn follow_settings_view(&mut self) {
        let Some(config) = self.config.as_mut() else {
            return;
        };
        let view = &self.session.editor.kept().settings_view;
        let setup = (&self.text, &self.inputs.look);
        let mut shown = false;
        let fresh = view.asked != self.settings_seen;
        if fresh || std::mem::take(&mut self.settings_replay) {
            self.settings_seen = view.asked;
            if let Some(page) = view.page {
                config.show_page(page, setup);
            }
            if let Some(words) = &view.search {
                config.search_for(words, setup);
            }
            if fresh {
                self.config_goto = view.name.clone();
            }
            shown = true;
        }
        if let Some(name) = self.config_goto.take() {
            // Kept for the schema of the host and until the window made its lines of it again,
            // tried again at each image without painting nor waking the loop: it is painted once
            // the line is found, or once the lines of the schema are made and it is not there.
            let found = config.go_to(&name, setup);
            let lines = (
                self.session.settings.schema_pending(),
                config.schema_moved(&self.session),
            );
            if goes_to_later(found, lines) {
                self.config_goto = Some(name);
            } else {
                shown = true;
            }
        }
        if shown && let Some(pane) = self.settings_pane.as_mut() {
            pane.stale = true;
            self.woken = true;
        }
    }

    /// The period of the readout (`editor.readout.period_ms`) follows its setting when it changed, at
    /// once.
    fn follow_readout(&mut self) {
        let followed = self.session.settings.followed();
        let version = followed.readout.version();
        if version == self.readout_version {
            return;
        }
        self.readout_version = version;
        self.readout.period =
            Duration::from_secs_f64(followed.readout.now().period_ms / crate::readout::MILLI);
        self.woken = true;
    }

    /// The depth of the history (`editor.history.depth`) and the rate assumed of a screen that
    /// gives none (`editor.present.assumed_rate_hz`) follow their settings when one changed, at
    /// once: the oldest steps forgotten past a smaller depth, the panel of the history and the mark
    /// of a scene not saved painted again; every window's link asking the rate of its screen again,
    /// each window even past one that failed; on a screen that gives none, the steps of the world
    /// and the budget of the boundary from the next image on ([`Host::follow_rate`]). Off the
    /// images; nothing when no version moved.
    fn follow_history_and_rate(&mut self) {
        let followed = self.session.settings.followed();
        let versions = kept_versions(followed);
        if versions == self.kept_versions {
            return;
        }
        self.kept_versions = versions;
        let depth = usize::try_from(followed.history.now().depth).unwrap_or(usize::MAX);
        let assumed = crate::presenter::period_at(followed.present.now().assumed_rate_hz);
        let changed_most = followed.present.now().changed_rects_most;
        if self.session.editor.history.set_depth(depth) {
            self.layer_stale = true;
            self.woken = true;
        }
        if let Err(message) = self.host.follow_rate(&mut self.session) {
            self.events
                .fact(format_args!("the rate of the steps: {message}"));
        }
        // The presenters made from now on take the rectangles they send at most as written now.
        self.gpu.set_changed_most(changed_most);
        let followed = self.session.settings.followed();
        self.gpu.set_link(followed.present.now());
        self.events.follow(followed.measure.now());
        if assumed.to_bits() == self.gpu.assumed_period_ms.to_bits() {
            return;
        }
        self.gpu.assumed_period_ms = assumed;
        self.presenter.set_assumed_period_ms(assumed);
        self.screen.set_assumed(assumed);
        self.period_ms = screen_period_ms(&self.window, assumed);
        let asked = main_marker().map(|main| {
            self.presenter.follow_screen(self.period_ms, main);
            self.for_each_pane(|pane, _| pane.follow_assumed(assumed, main));
        });
        if let Err(message) = asked {
            self.events
                .fact(format_args!("the rate assumed of the screens: {message}"));
        }
        self.woken = true;
    }

    /// The last part of the close (`editor.scene_file.rescue_wait_most_ms`) too short for the stop
    /// of the engine it holds: said in the log, once for each values. Off the images; nothing when
    /// no version moved.
    fn follow_last_files(&mut self) {
        let settings = &self.session.settings;
        let followed = settings.followed();
        let versions = (
            followed.scene_file.version(),
            followed.engine_host.version(),
            settings.version(),
        );
        let short =
            || closing::last_too_short(followed.scene_file.now(), settings.stop_bound_now());
        let Some((given, needed)) = self.last_files.told(versions, short) else {
            return;
        };
        let said = format!("{given} ms < {needed} ms");
        self.events.fact(format_args!(
            "the last part of the close is too short for the stop of the engine: {said}"
        ));
        self.log.noted(
            [
                Label::LastFilesShortLog.text(self.language),
                &said,
                LAST_FILES_SETTINGS,
            ],
            (LogLevel::Warning, LogTopic::Shell),
        );
        self.woken = true;
    }

    /// The look of the controls follows its settings (`controls.look.*`) when one changed, with
    /// no restart: made again at the next painting with what the editor read of the system, every
    /// window drawn again, what was laid out with the look laid out again.
    fn follow_look_values(&mut self) {
        let followed = self.session.settings.followed();
        let (dark, made_with) = self.system_dark;
        if followed.look_version() == self.look_version && dark == made_with {
            return;
        }
        self.system_dark.1 = dark;
        (self.look_version, self.look_values, self.reduce_motion) = read_look(followed, dark);
        self.inputs.look = self.chart();
        // The least size of the window follows its settings.
        let least = theme::chart().window_least;
        if self.least_size.is_some_and(|held| held != least) {
            self.least_size = Some(least);
            self.window.set_least_size(least);
        }
        // What was kept of the look before: the image of the view, the places of its bars, their
        // lists (the chart's), the window of the picker of a colour.
        self.view_kept.forget();
        self.take_speeds();
        self.tools.relay();
        self.overlays_stale = true;
        if let Some(picker) = self.picker.as_mut() {
            picker.pane.stale = true;
        }
        self.text_laid_again();
    }

    /// The calibrator follows its settings (`editor.calibrator.*`) when one changed: drawn again at
    /// once if it is in front.
    fn follow_calibrator_settings(&mut self) {
        let followed = &self.session.settings.followed().calibrator;
        if self
            .inputs
            .calibrator
            .follow_settings(followed.now(), followed.version())
        {
            self.stale_calibrator(false);
        }
    }

    /// The list « Speed » of the bar of the view follows its settings
    /// (`editor.navigation.speed_choices`, `editor.navigation.fly_speed`) when one changed.
    fn follow_navigation(&mut self) {
        let followed = &self.session.settings.followed().navigation;
        if followed.version() == self.navigation_version {
            return;
        }
        self.navigation_version = followed.version();
        // The keys of the profile at once. A flight under way goes on: the button or the keys that
        // hold it end it when they come up, whatever the profile says now.
        let keys = self.scheme().keys();
        self.session.shortcuts.follow_profile(keys);
        self.take_speeds();
        self.layer_stale = true;
        self.woken = true;
    }

    /// The lists of numbers of the bar of the view taken again from the settings of the navigation
    /// and from the chart: a speed of the camera set to start at goes to the camera at once.
    fn take_speeds(&mut self) {
        let speeds =
            crate::view_tools::Speeds::of(self.session.settings.followed().navigation.now());
        self.overlays_stale = true;
        if let Some(start) = self.tools.follow_speeds(speeds) {
            self.session.editor.camera.set_speed(start as f32);
        }
    }

    /// The farthest the camera goes at once, in metres (`editor.camera.travel_most_m`): a step of
    /// a gesture of the window is cut there ([`Action::within_travel`]).
    fn travel_most(&self) -> f64 {
        travel_most(&self.session)
    }

    /// The text of the whole interface follows the settings of the text of the controls
    /// (`controls.text.*`, its scale among them, which the line « Text size » writes) when one
    /// changed, with no restart: the texts at the other densities with it, and every place that
    /// lays text out does it again; the controls keep their sizes.
    fn follow_text_values(&mut self) {
        let settings = &self.session.settings;
        let (text, densities) = (&mut self.text, &mut self.densities);
        if take_text_settings(settings, &mut self.text_version, text, densities) {
            self.text_laid_again();
        }
    }

    /// What was laid out with the text is laid out again, and drawn: the panels, the window of
    /// settings, the windows of the editor.
    fn text_laid_again(&mut self) {
        // What shows what is kept in pixels of the look (a place scrolled) is laid again too.
        self.kept_followed = None;
        self.layer_stale = true;
        self.woken = true;
        if let Some(pane) = self.settings_pane.as_mut() {
            pane.stale = true;
        }
        for window in &mut self.windows {
            window.pane.stale = true;
        }
        if let Some(config) = self.config.as_mut() {
            config.text_resized(&self.text, &self.inputs.look);
        }
        self.follow_least_sizes();
    }

    /// The least size of the window of settings, in points: its chart's, or what its frame needs in
    /// the language, the text and the zoom of now.
    fn settings_least(&self) -> (f64, f64) {
        let look = &self.inputs.look;
        let needed = Config::least_size(self.language, (&self.text, look));
        let least = crate::theme::chart().settings_window_least;
        editor_windows::no_smaller(least, needed, (self.zoom, look))
    }

    /// The least size of every window open follows what its frame needs, its words or its text
    /// changed: the system makes one that is smaller grow.
    fn follow_least_sizes(&self) {
        if let Some(pane) = &self.settings_pane {
            pane.window.set_least_size(self.settings_least());
        }
        for window in &self.windows {
            window.follow_least_size(self.zoom, (&self.text, &self.inputs.look));
        }
        for detached in &self.detached {
            let least = self.panel_least(detached.panel);
            detached.pane.window.set_least_size(least);
        }
    }

    /// The least size of the window of `panel` taken out, in points ([`panel_window::least`]).
    fn panel_least(&self, panel: PanelId) -> (f64, f64) {
        let setup = (&self.text, &self.inputs.look);
        panel_window::least(setup, self.zoom, (panel, self.language))
    }

    /// The window of the system of the settings: its frame and its title the system's, its
    /// content the size of the style's window, centred over the editor.
    fn open_settings_pane(&mut self, turn: &LoopTurn<'_>) -> Result<Pane, String> {
        let chart = crate::theme::chart();
        let least = self.settings_least();
        let kind = PaneKind::Window {
            title: Label::SetTitle.text(self.language),
            least: Some(least),
            under: self.system.buttons,
            over: false,
        };
        let size = chart.settings_window;
        let zoom = self.zoom;
        Pane::open(
            (turn, &mut self.gpu),
            kind,
            Place::Centred(&self.window),
            (size.0 * zoom, size.1 * zoom),
            main_marker()?,
        )
    }

    /// The system's button closed the window of the editor at `index`.
    fn close_window_by_system(&mut self, index: usize) {
        if let Some(kind) = self.windows.get(index).map(|window| window.kind()) {
            self.call(ways_out::closing_of(kind, self.alone), Source::Button);
        }
    }

    /// The button of the window of settings, the system's or the one the editor draws, asks it to
    /// close: as Escape does, at once when
    /// nothing waits for Apply, else after the question whether to drop it.
    fn close_settings_by_system(&mut self) {
        let intent = match self.config.as_mut() {
            Some(config) => config.close((&self.text, &self.inputs.look)),
            None => ConfigIntent::Close,
        };
        if let Some(pane) = self.settings_pane.as_mut() {
            pane.stale = true;
        }
        self.woken = true;
        self.play_settings(intent, Source::Button);
    }

    /// The content of the window of settings, in its own pixels.
    fn settings_bounds(&self) -> Rect {
        self.settings_pane
            .as_ref()
            .map_or_else(|| self.bounds(), Pane::bounds)
    }

    /// Follows the thread of presentation of every window, never waiting: a failure of the main
    /// window is given back, any other window that fails is closed alone ([`Self::close_failed`]);
    /// a surface lent is set to its size and sent back.
    fn follow_presentation(&mut self) -> Result<(), String> {
        let main = main_marker()?;
        let size = self.window.inner_size();
        self.follow_main(size, main)?;
        // The display of the engine just came, or left: it holds no image yet, or not the last one.
        if self.presenter.asks_image() {
            self.woken = true;
        }
        self.for_each_pane(|pane, gpu| pane.follow(gpu, main));
        self.close_failed();
        Ok(())
    }

    /// Closes each window but the main one whose display failed, alone, and says which and why: by
    /// its command when it has one, so that what is kept says it closed. Opened again, it is a new
    /// window.
    fn close_failed(&mut self) {
        let mut failed = Vec::new();
        self.for_each_pane(|pane, _| {
            failed.extend(pane.health.take_failure().map(|why| (pane.id(), why)));
            Ok(())
        });
        for (id, why) in failed {
            let (route, name) = (self.route(id), self.window_name(id));
            t3dd_base::say_error!(
                "t3dd-editor: the {name} window is closed, its display failed: {why}"
            );
            self.events
                .fact(format_args!("{name}: closed, its display failed: {why}"));
            self.log.noted(
                [Label::WindowFailedLog.text(self.language), &why, name],
                (LogLevel::Error, LogTopic::Shell),
            );
            self.woken = true;
            if let Some(action) =
                closing_action(route, |index| self.windows.get(index).map(|one| one.kind()))
            {
                let action = match action {
                    Action::Window(kind, false) => ways_out::closing_of(kind, self.alone),
                    action => action,
                };
                self.call(action, Source::Window);
                continue;
            }
            let closed = match route {
                Route::Picker => {
                    self.close_picker();
                    Ok(())
                }
                // What opened it lets it go, else it would be opened again at once.
                Route::Surface(level) => {
                    self.leave();
                    host_of(level, &mut self.surface, &mut self.sub_surface).close(&mut self.gpu)
                }
                Route::Bubble => {
                    self.tooltip.put_away();
                    self.tip_surface.close(&mut self.gpu)
                }
                _ => Ok(()),
            };
            if let Err(message) = closed {
                t3dd_base::say_error!("t3dd-editor: {message}");
            }
        }
    }

    /// Follows the thread of presentation of the main window at its size of `size` pixels: the
    /// size asked first, then the surface lent followed, as for every window, so that a surface
    /// lent for a size asked before is made at once at the newest, never at one already passed (an
    /// output image made for nothing at each step of a window resized by hand). Never waits; off
    /// the image when the size changed.
    fn follow_main(&mut self, size: PixelSize, main: MainThreadMarker) -> Result<(), String> {
        if let Some(extent) = extent_of(size)
            && extent != self.presenter.extent()
        {
            let screen = presenter::screen_pixels(&self.window);
            self.presenter.resize(&mut self.gpu, (extent, screen))?;
            self.layer_stale = true;
        }
        self.presenter.follow(&mut self.gpu, &self.window, main)
    }

    /// Runs `act` on every window but the main one, with the device: on each, even past one that
    /// failed (a window that fails holds no other back, and keeps why: [`Self::close_failed`]).
    fn for_each_pane(&mut self, mut act: impl FnMut(&mut Pane, &mut Gpu) -> Result<(), String>) {
        let gpu = &mut self.gpu;
        let panes = self
            .settings_pane
            .iter_mut()
            .chain(self.windows.iter_mut().map(|window| &mut window.pane))
            .chain(self.detached.iter_mut().map(|one| &mut one.pane))
            .chain(self.picker.iter_mut().map(|picker| &mut picker.pane))
            .chain(self.surface.pane_mut())
            .chain(self.sub_surface.pane_mut())
            .chain(self.tip_surface.pane_mut());
        for pane in panes {
            let _kept = act(pane, gpu);
        }
    }

    /// Draws the window of settings into its own window, if it is open and what it shows
    /// changed; then presents it.
    fn draw_settings(&mut self) -> Result<(), String> {
        let (Some(pane), Some(config)) = (self.settings_pane.as_mut(), self.config.as_mut()) else {
            return Ok(());
        };
        pane.begin(&mut self.gpu, main_marker()?)?;
        let bounds = pane.bounds();
        config.resize(bounds, &self.text, &self.inputs.look);
        config.draw(&mut pane.canvas, (&self.text, &self.inputs.look));
        let said = self.session.editor.windows_said.of(SETTINGS_WINDOW);
        config.say(said, (&self.text, &self.inputs.look));
        pane.present(&mut self.gpu)
    }

    /// The menu of a project open in the window of the projects: the rank of that window, the menu
    /// and its lines.
    fn project_line_menu(&self) -> Option<(usize, &widgets::Menu, editor_windows::MenuLines)> {
        let mut windows = self.windows.iter().enumerate();
        windows.find_map(|(index, window)| {
            let (menu, lines) = window.menu()?;
            Some((index, menu, lines))
        })
    }

    /// Closes that menu once another window of the editor took the focus.
    fn close_project_line_left(&mut self) {
        let Some((index, ..)) = self.project_line_menu() else {
            return;
        };
        if !self.windows[index].pane.window.has_focus() && !self.surface.has_focus() {
            self.give_window(index, widgets::Event::FocusLost);
        }
    }

    /// What a control of a window opens over the content now, if anything: whose it is, the
    /// surface it gives, and whether it opens from the window of settings (else the main
    /// window).
    fn surface_asked(&mut self) -> Option<(Owner, widgets::Surface, bool)> {
        if let Some(surface) = self
            .config
            .as_ref()
            .and_then(|config| config.surface((&self.text, &self.inputs.look)))
        {
            return Some((Owner::Settings, surface, true));
        }
        if let Some(surface) = self.project_line_menu().and_then(|(_, menu, lines)| {
            menu.surface((&self.text, &self.inputs.look), &widgets::Entries(&lines))
        }) {
            return Some((Owner::ProjectLine, surface, false));
        }
        let setup = (&self.text, &self.inputs.look);
        let state = (view_tools::Held::of(&self.session.editor), self.language);
        let list = (widgets::Level::List, Rect::default());
        for bar in view_tools::Bar::ALL {
            if let Some(surface) = self.tools.surface(bar, list, setup, state) {
                return Some((Owner::Tools(bar), surface, false));
            }
        }
        let catalog = panels::Palette::new(self.language, &self.session.editor);
        let all = Label::PlaceCategory.text(self.language);
        if let Some(surface) = self.inputs.shelves.surface(setup, (&catalog, all)) {
            return Some((Owner::Shelves, surface, false));
        }
        if let Some(surface) = self.inputs.documents.surface(setup) {
            return Some((Owner::Tabs, surface, false));
        }
        if let Some(surface) = self.inputs.project_tabs.surface(setup) {
            return Some((Owner::ProjectTabs, surface, false));
        }
        for place in [crate::ui::STATUS_JOBS, crate::ui::STATUS_ACTIVITY] {
            let flyout = self.inputs.status.get(usize::from(place))?;
            // Closed, its lines are not counted: the log is read only for a flyout open.
            if !flyout.is_open() {
                continue;
            }
            let (_, count) = self.status_lines(place);
            if let Some(surface) = flyout.surface(&self.inputs.look, count) {
                return Some((Owner::Status(place), surface, false));
            }
        }
        let lines = shell::project_lines(
            self.language,
            &self.project.name,
            self.session.projects_known(),
        );
        if let Some(surface) =
            self.inputs
                .project_menu
                .surface(list, setup, &widgets::Entries(&lines))
        {
            return Some((Owner::Project, surface, false));
        }
        if self.inputs.scene_menu.is_open() {
            let lines = self.scene_lines();
            if let Some(surface) = self
                .inputs
                .scene_menu
                .surface(setup, &widgets::Entries(&lines))
            {
                return Some((Owner::SceneMenu, surface, false));
            }
        }
        if let Some((panel, places)) = self.panel_places() {
            let lines = self.panel_lines(panel, &places);
            if let Some(surface) = self
                .inputs
                .panel_menu
                .surface(setup, &widgets::Entries(&lines))
            {
                return Some((Owner::PanelMenu, surface, false));
            }
        }
        for (place, bar) in (0..).zip(&self.inputs.bars) {
            let Some(rect) = self.ui.rect_of(Hit::Bar(place)) else {
                continue;
            };
            let kept = self.bar_setup(place);
            let lay = (rect, kept.lay);
            if let Some(surface) = bar.surface(setup, lay, (&kept.view(), &kept.words)) {
                return Some((Owner::Bar(place), surface, false));
            }
        }
        {
            let values = panels::log_values(self.language);
            let facets = panels::log_facets(self.language, &values, &self.session.editor);
            let words = panels::log_words(self.language);
            if let Some(surface) = self.inputs.log_bar.surface(setup, (&facets, &words)) {
                return Some((Owner::LogBar, surface, false));
            }
        }
        let list = || {
            (0..)
                .zip(self.inputs.lists.iter())
                .find_map(|(place, select)| {
                    if !select.is_open() {
                        return None;
                    }
                    let (words, count, chosen) = self.list_choices(place);
                    let surface = select.surface(setup, (&words[..count], chosen))?;
                    Some((Owner::List(place), surface))
                })
        };
        let model = || {
            let rect = self.ui.rect_of(Hit::Model)?;
            let surface =
                self.inputs
                    .model
                    .surface(&self.inputs.look, rect, &panels::SampleModels)?;
            Some((Owner::Model, surface))
        };
        let asset = || {
            (0..)
                .zip(self.inputs.assets.iter())
                .find_map(|(place, field)| {
                    let rect = self.ui.rect_of(Hit::Asset(place))?;
                    let files = crate::sample_data::ASSET_FILES.get(usize::from(place))?;
                    let surface = field.surface(setup, rect, files)?;
                    Some((Owner::Asset(place), surface))
                })
        };
        list()
            .or_else(model)
            .or_else(asset)
            .map(|(owner, surface)| (owner, surface, false))
    }

    /// The lines of the flyout of the face `place` of the status bar, and their count.
    fn status_lines(
        &self,
        place: u8,
    ) -> (impl Iterator<Item = widgets::StatusLine<'_>> + Clone, usize) {
        status_lines(
            place,
            (
                &self.log,
                self.language,
                (
                    self.session.editor.kept().log_levels,
                    self.session.editor.kept().log_topics,
                ),
            ),
            (&self.session.samples, &self.inputs.list_chosen),
        )
    }

    /// Gives `event` to the face `place` of the status bar at `rect`: a press opens its flyout
    /// over the bar, or closes it; the keys go to the flyout open (Escape closes it).
    fn give_status(&mut self, place: u8, event: widgets::Event<'_>, rect: Rect) {
        let look = self.inputs.look;
        let size = self.surface.size();
        // The pointer plays on its face alone: the lines are counted only for the keys.
        let keys = (!event.is_pointer()).then(|| self.status_lines(place).1);
        let Some(flyout) = self.inputs.status.get_mut(usize::from(place)) else {
            return;
        };
        match keys {
            None => {
                flyout.event_face(event, rect);
            }
            Some(count) => {
                flyout.event_surface(event, &look, count, size);
            }
        }
        if matches!(event, widgets::Event::Up(..)) && !flyout.is_open() {
            self.focus = None;
        }
        self.woken = true;
    }

    /// What the documents asked: drawn again when what they show changed; a document opened, a
    /// tab chosen or closed, by its command (what the band shows follows at the boundary,
    /// [`Self::follow_documents`]).
    fn take_documents(&mut self, ask: crate::documents::DocumentAsk) {
        use crate::documents::DocumentAsk;
        let number = t3dd_base::saturated_u32;
        let action = match ask {
            DocumentAsk::None => return,
            DocumentAsk::Changed => None,
            DocumentAsk::Open(document) => Some(Action::DocumentOpen(number(document))),
            DocumentAsk::Choose(tab) => Some(Action::DocumentChoose(number(tab))),
            DocumentAsk::Close(tab) => Some(Action::DocumentClose(number(tab))),
        };
        if let Some(action) = action {
            self.call(action, Source::Mouse);
        }
        self.layer_stale = true;
        self.woken = true;
    }

    /// The sections `sections` (a bit each) of the place `place` that folds opened, or folded
    /// (`open`): one call of `editor.fold.set` each that changes.
    fn fold_sections(&mut self, place: usize, sections: u32, open: bool) {
        let folds = self.session.editor.kept().folds;
        let panel = t3dd_base::saturated_u32(place);
        for section in 0..u32::BITS {
            if sections & (1 << section) != 0 && folds.open_at(place, section) != Some(open) {
                self.call(Action::Fold(panel, section, open), Source::Button);
            }
        }
    }

    /// The categories of the palette folded or opened by their heads, as the panel shows them
    /// at once: kept by their commands, one call each that changed.
    fn take_palette_folds(&mut self) {
        // What the palette shows, sent once: a move of the pointer before the boundary applied
        // it sends nothing again; once what is kept moved, it is compared with it again.
        let shown = (self.inputs.shelves.shown(), self.inputs.shelves.folded());
        let sent = Some((self.session.editor.kept_version(), shown));
        if self.palette_sent == sent {
            return;
        }
        self.palette_sent = sent;
        // The one category shown, kept by its command.
        if shown.0 != self.session.editor.kept().fields.palette {
            let words = panels::rank_words(shown.0, panels::ALL_WORD);
            self.set_field("palette.category".to_owned(), words, None);
        }
        let place = PanelId::Palette.rank();
        let kept = self.session.editor.kept().folds.folded_at(place);
        let changed = kept ^ shown.1;
        if changed != 0 {
            self.fold_sections(place, changed & shown.1, false);
            self.fold_sections(place, changed & !shown.1, true);
        }
    }

    /// The place `place` that scrolls ([`SCROLL_PLACES`]) scrolled by a gesture
    /// from `before` to `after` pixels down, as shown at once: kept by its command, a line a
    /// control high, sent at the next image ([`Self::play_gesture_moves`]).
    fn scrolled_by(&mut self, place: usize, (before, after): (i64, i64)) {
        if before == after {
            return;
        }
        let lines = crate::session::pixels_moved_to_lines(before - after, self.inputs.look.control);
        self.wheel_place(place, lines);
    }

    /// The places that scroll show how far they are scrolled as kept, within their end as last
    /// drawn ([`places_to_show`]), at each boundary after its calls: moved by a command (a
    /// terminal), or their content shrunk or grown again. Not after their own gesture, which they
    /// show already. `relaid`, laid again at another density or look: each is shown again in its
    /// pixels, moved or not.
    fn follow_scrolls(&mut self, relaid: bool) {
        let kept = self.session.editor.kept().scrolls;
        let held = self.scrolls_held();
        let shown = places_to_show(
            (&kept, &self.inputs.scroll_ends),
            (&mut self.scroll_seen, held),
            relaid,
        );
        for place in 0..SCROLL_PLACES {
            if shown & (1 << place) != 0 {
                self.show_scroll(place, self.scroll_seen[place]);
            }
        }
    }

    /// The place `place` that scrolls shown scrolled down by `lines` lines (a line, a control
    /// high): the one rule after a gesture and after a command. The log and the history read what
    /// is kept when they are painted.
    fn show_scroll(&mut self, place: usize, lines: f32) {
        let offset = crate::session::lines_to_pixels(lines, self.inputs.look.control);
        let panel = match place {
            crate::session::FOLDERS_SCROLL => {
                self.inputs.folders.scroll_to(offset);
                PanelId::Files
            }
            crate::session::WELCOME_SCROLL => {
                self.inputs.documents.start.offset = offset;
                self.layer_stale = true;
                self.woken = true;
                return;
            }
            _ => {
                let Some(panel) = PanelId::from_rank(place) else {
                    return;
                };
                if let Some(scroll) = self.panel_scroll(panel) {
                    scroll.offset = offset;
                } else {
                    match panel {
                        PanelId::Palette => self.inputs.shelves.scroll_to(offset),
                        PanelId::Files => {
                            self.inputs.files_list.scroll_to(offset);
                            self.inputs.files_tiles_offset = offset;
                        }
                        PanelId::Library => self.inputs.library.offset = offset,
                        PanelId::Log | PanelId::History => {}
                        _ => return,
                    }
                }
                panel
            }
        };
        // Only the panel is painted again, not the whole layer.
        self.stale_panel(panel);
    }

    /// The scroll of the panel `panel` that keeps its own offset and scrolls by the wheel no
    /// further down than its end (the properties, the game setup, the quality, the generation).
    fn panel_scroll(&mut self, panel: PanelId) -> Option<&mut widgets::Scroller> {
        match panel {
            PanelId::Properties => Some(&mut self.properties.scroll),
            PanelId::GameSetup => Some(&mut self.game_scroll),
            PanelId::Quality => Some(&mut self.quality.scroll),
            PanelId::Generation => Some(&mut self.generation_scroll),
            PanelId::Debug => Some(&mut self.session.debug.scroll),
            _ => None,
        }
    }

    /// The wheel turned `lines` lines over the view, the pointer at `cursor`: played at the next
    /// image ([`Self::play_wheel`]).
    fn wheel_view(&mut self, cursor: (f64, f64), lines: f32) {
        let (_, before, turns) = self.wheel_to.unwrap_or_default();
        self.wheel_to = Some((cursor, before + lines, turns.saturating_add(1)));
        self.woken = true;
    }

    /// The wheel turned `lines` lines (up for a positive count) over the place `place` that
    /// scrolls and is drawn from what is kept: sent at the next image ([`Self::play_gesture_moves`]),
    /// shown then.
    fn wheel_place(&mut self, place: usize, lines: f32) {
        if let Some(sum) = self.scroll_to.get_mut(place) {
            *sum += lines;
            self.woken = true;
        }
    }

    /// The folder of a project `editor.project.open` asked, read off the images on a thread of its
    /// own (one at a time; an ask meanwhile is read once it ended), which wakes the loop when it
    /// answers ([`Self::take_project_read`]).
    fn follow_project(&mut self) {
        if self.project_reading.is_some() {
            return;
        }
        // The project of the launch first, its folders and scenes read off the images.
        if let Some(folder) = self.launch_project.take() {
            self.read_project(folder, true);
            return;
        }
        let kept = self.session.editor.kept();
        if kept.project_asked == self.project_seen {
            return;
        }
        self.project_seen = kept.project_asked;
        let Some(folder) = kept.project.clone() else {
            return;
        };
        self.read_project(folder, false);
    }

    /// Reads the folder `folder` of a project, its folders and its scenes, off the loop,
    /// which wakes the loop when it answers; `launch`, the project of the launch, shown once read
    /// and nothing more.
    fn read_project(&mut self, folder: String, launch: bool) {
        let proxy = self.proxy.clone();
        let walk = scene_walk(&self.session);
        let read_in = folder.clone();
        // A project to make is made there first, whole or not at all.
        let make = if launch {
            None
        } else {
            let asked = self.session.editor.make_asked.take();
            asked.filter(|make| make.is_at(&folder))
        };
        let wake = move || {
            proxy.send(Wake::ProjectRead);
        };
        let read = crate::answering::start(PROJECT_READER, wake, move || {
            if let Some(make) = make {
                make.make()?;
            }
            let path = std::path::Path::new(&read_in);
            panels::project_found(path, walk)
        });
        match read {
            Ok(answered) => self.project_reading = Some((answered, (folder, launch))),
            Err(error) => {
                self.log_project_refused(&error.to_string());
                if !launch {
                    self.change_not_read(&folder, error.to_string().into());
                }
            }
        }
    }

    /// What a change waits for, its folder read: a box or a question about the scene or the project
    /// open, whose answer is for them, or a world being made, which would come in the next project.
    /// Never an alert nobody may be there to answer: that of an AI, of a rescue copy, of a project
    /// that did not open.
    fn holds_change(&self) -> &'static str {
        let a_box = self.project_box.is_some()
            || self.picking.is_some()
            || self.question.is_some()
            || self.save_box.is_some()
            || self.scene_ask.is_some()
            || self.second_ask.is_some()
            || self.tab_asks.holds();
        // A saving under way is of the scene shown: its answer is never read under another tab.
        let editor = &self.session.editor;
        let parks = editor.tabs.parks() || editor.tabs.closes();
        if a_box {
            project_change::A_BOX
        } else if editor.edits_refused().is_some() || (parks && editor.scene.writing()) {
            project_change::A_WORLD
        } else {
            project_change::NOTHING
        }
    }

    /// Whether a change goes on at the next turn without a wake: its engine to leave, what held it
    /// gone, or the first scene to ask.
    fn change_turns_again(&self) -> bool {
        let change = &self.session.editor.change;
        self.change_asked.is_some()
            || (self.first_scene_due && self.session.editor.edits_refused().is_none())
            || (matches!(change.step(), ChangeStep::Reading | ChangeStep::Closing)
                && change.waits_for() != project_change::NOTHING
                && self.holds_change() == project_change::NOTHING)
    }

    /// The folder `folder` could not be read, for `why`: a change to it ends there, the engine still
    /// serving the project before.
    fn change_not_read(&mut self, folder: &str, why: NotStarted) {
        let change = &mut self.session.editor.change;
        if change.reads(folder) {
            change.fail(why.clone());
            // Said to the person, who is asked what follows without an engine; of a project that was
            // not made, on its page.
            let again = self.ask_new_project_again(folder, &why);
            self.change_ask_due = !self.quiet && !again;
        }
    }

    /// What the thread that reads the folder of a project answered, if it did: the file browser
    /// shows the project, and `editor.project.path` is written for it (the host starts on it at
    /// the next opening, `009-editeur`); or the log says
    /// why it is refused; a folder no longer there stays among the projects opened, greyed in their
    /// window, until the person takes it off the list. A thread that ended without an answer (a
    /// panic) is refused in the log, and the next ask is read.
    ///
    /// The project of a change waits, read ([`Self::holds_change`]).
    fn take_project_read(&mut self) {
        if self.session.editor.change.step() == ChangeStep::Reading {
            let holds = self.holds_change();
            self.session.editor.change.wait_for(holds);
            if holds != project_change::NOTHING {
                return;
            }
        }
        let Some((answer, (folder, launch))) = crate::answering::taken(&mut self.project_reading)
        else {
            return;
        };
        let Ok(found) = answer else {
            t3dd_base::say_error!("t3dd-editor: the reader of the project stopped");
            self.log_project_refused("");
            if !launch {
                let why = Label::ProjectUnread.text(self.language).to_owned();
                self.change_not_read(&folder, why.into());
            }
            self.woken = true;
            self.follow_project();
            return;
        };
        if found.is_ok() {
            self.new_project.made(&folder);
        }
        match found {
            Ok(project) if launch => {
                // The project of the launch: the browser shows its folders and scenes, and its first
                // scene opens when the start named none and nothing opened since.
                let start = self.session.settings.followed().scene_file.now();
                let file = self.session.editor.scene.file.is_some();
                self.first_scene_due = start.open_at_start.is_empty()
                    && !file
                    && engine_change::first_scene("", &project).is_some();
                self.project = project;
                self.stale_panel(PanelId::Files);
            }
            Ok(_) if self.session.editor.change.opens_apart(&folder) => {
                self.session.editor.change.opened_apart();
                self.session.editor.apart_asked = Some(folder);
                self.show_change();
            }
            Ok(_) if !self.scene_may_leave(&folder) => {}
            Ok(project) => {
                let changes = self.session.editor.change.reads(&folder);
                let came = if changes {
                    self.change_tab(&project.root)
                } else {
                    Ok(false)
                };
                let came = match came {
                    Ok(came) => came,
                    Err(why) => {
                        self.log_project_refused(&why);
                        self.change_not_read(&folder, why.into());
                        self.woken = true;
                        return;
                    }
                };
                self.session.editor.scene.in_project(project.root.clone());
                if changes {
                    // The scene of the project before, unless its tab keeps it, closes with it; its
                    // engine is left at the end of the turn, the project said open once another
                    // serves it.
                    if !came {
                        self.session.editor.scene.open_asked = Some(None);
                        self.session.editor.scene.forgetting = true;
                    }
                    self.change_asked = Some(engine_change::Next::Project(project.root.clone()));
                }
                // One that comes back has the copy it was offered, or restored from.
                self.session.editor.rescue.search = !self.session.editor.tabs.returned();
                self.project = project;
                self.texts.scene_tip.clear();
                self.stale_panel(PanelId::Files);
                if !changes {
                    self.say_project_open(folder);
                }
            }
            Err(refused) => {
                let why = NotStarted::from(refused);
                self.log_project_refused(&project_change::said(&why, &folder, self.language));
                if !launch {
                    self.change_not_read(&folder, why);
                }
            }
        }
        self.woken = true;
        // An ask that came while it read.
        self.follow_project();
    }

    /// Whether the scene shown may close for the project of `folder`, read for a change: not when
    /// changes were made since it was asked. The change ends then, and the person is asked what
    /// becomes of them.
    fn scene_may_leave(&mut self, folder: &str) -> bool {
        let editor = &mut self.session.editor;
        let (unsaved, point) = (editor.history.unsaved(), editor.history.point());
        let kept = editor.tabs.parks() || editor.tabs.returned();
        if kept || !editor.change.reads(folder) || editor.change.admits(unsaved, point) {
            return true;
        }
        let why = Label::RefusedUnsaved.text(self.language);
        editor.change.fail(why.to_owned().into());
        if editor.tabs.closes() {
            self.close_project(Source::Window);
        } else {
            self.open_project(folder.to_owned(), Source::Window);
        }
        false
    }

    /// Says the project of `folder` open: the setting of the project of the host written, then as
    /// [`Self::note_project_open`].
    fn say_project_open(&mut self, folder: String) {
        self.call_setting(PROJECT_SETTING.to_owned(), Some(folder.clone()));
        self.note_project_open(folder);
    }

    /// The project of `folder` comes first among the projects opened, by its command, which admits
    /// only the folders the window read.
    fn note_project_open(&mut self, folder: String) {
        self.session.editor.note_project_read(folder.clone());
        let args = command::ProjectArgs {
            folder,
            opened: true,
            ..command::ProjectArgs::default()
        };
        self.send(
            command::commands::ProjectOpenCommand::REF.name,
            &args,
            Source::Window,
        );
    }

    /// Shows the system's box of the folder of a project asked, if one was and no box nor question
    /// of the system is open (it waits for them to close): never waited for.
    fn follow_project_box(&mut self) {
        if !self.project_box_due() {
            return;
        }
        self.project_asked = false;
        let title = Label::ProjectOpen.text(self.language);
        self.project_box = Some(asks::folder(self.box_window(), title));
    }

    /// Whether the box of the folder of a project is asked, and no box nor question of the system
    /// is open (it waits for them to close).
    fn project_box_due(&self) -> bool {
        self.project_asked && !self.system_box_open()
    }

    /// Whether the editor shows a box or a question of the system, or has one that waits for a box of the
    /// module `system_ui` to close ([`crate::desk::Desk::serve_boxes`]): one at a time.
    fn system_box_open(&self) -> bool {
        // The ones shown; those asked wait for them.
        self.project_box.is_some()
            || self.picking.is_some()
            || self.question.is_some()
            || self.save_box.is_some()
            || self.scene_ask.is_some()
            || self.rescue_ask.is_some()
            || self.change_ask.is_some()
            || self.second_ask.is_some()
            || self.tab_asks.open()
            || self.new_project.open()
            || self.change_notice.is_some()
            || self.consent_shown()
    }

    /// Reads the folder the system's box answered, if it did: chosen, it is opened by
    /// `editor.project.open`, read off the images; cancelled, nothing.
    fn read_project_box(&mut self) {
        let Some(answer) = self.project_box.as_mut().and_then(Pending::answer) else {
            return;
        };
        self.project_box = None;
        self.woken = true;
        let Some(folder) = answer else {
            return;
        };
        match folder.to_str() {
            Some(folder) => self.open_another(folder.to_owned(), Source::Menu),
            None => {
                let shown = folder.display().to_string();
                self.log_project_refused(&shown);
            }
        }
    }

    /// Opens the project in `folder`, asked by `source`, by its command: another project closes the
    /// scene, asked first when it has changes not saved ([`Self::ask_before_closing`]).
    fn open_project(&mut self, folder: String, source: Source) {
        if let Some(leaving) = self.ask_before_leaving(Leaving::Project(folder)) {
            self.leave_now(leaving, false, source);
        }
    }

    /// As [`Self::ask_before_closing`], for a project that opens or closes: nothing is asked when its
    /// opening loses nothing, the project shown staying as it is or in its tab.
    fn ask_before_leaving(&mut self, leaving: Leaving) -> Option<Leaving> {
        let editor = &self.session.editor;
        let loses = match &leaving {
            Leaving::Tab(_) => false,
            Leaving::Project(folder) => {
                command::commands::changes_project(editor, folder)
                    && !command::commands::keeps_place(editor, folder, false)
            }
            _ => true,
        };
        if loses {
            self.ask_before_closing(leaving)
        } else {
            Some(leaving)
        }
    }

    /// Opens the project in `folder`, asked by `source`: when another is open, where the person set
    /// it (`editor.project.open_second`), asked if so; one open in a tab is shown again.
    fn open_another(&mut self, folder: String, source: Source) {
        self.new_project.give_up();
        self.open_where_set(folder, source);
    }

    /// As [`Self::open_another`], for a project there already or to be made.
    fn open_where_set(&mut self, folder: String, source: Source) {
        let change = &self.session.editor.change;
        let second = !change.no_engine()
            && command::commands::changes_project(&self.session.editor, &folder)
            && !command::commands::keeps_place(&self.session.editor, &folder, false);
        if !second {
            self.open_project(folder, source);
            return;
        }
        let settings = self.session.settings.followed().project.now();
        match ways_out::second_opens(settings, self.quiet) {
            Some(place) => self.open_at(place, folder, source),
            None => {
                self.second_due = Some((folder, source));
                self.woken = true;
            }
        }
    }

    /// Opens the project in `folder` at `place`, another being open: in place of it when none is said.
    fn open_at(&mut self, place: OpenSecond, folder: String, source: Source) {
        match place {
            OpenSecond::Tab => self.leave_now(Leaving::Tab(folder), false, source),
            OpenSecond::Window => self.open_apart(folder, source),
            OpenSecond::Replace | OpenSecond::Ask => self.open_project(folder, source),
        }
    }

    /// Opens the project in `folder` in a window of its own, by its command; made first, by the one
    /// that makes it, when it is the new one asked.
    fn open_apart(&mut self, folder: String, source: Source) {
        if let Some(asked) = self.new_project.to_make(&folder) {
            let args = command::ProjectCreateArgs {
                window: true,
                ..asked
            };
            let name = command::commands::ProjectCreateCommand::REF.name;
            self.send(name, &args, source);
            return;
        }
        let args = command::ProjectArgs {
            folder,
            window: true,
            ..command::ProjectArgs::default()
        };
        self.send(
            command::commands::ProjectOpenCommand::REF.name,
            &args,
            source,
        );
    }

    /// Asks where another project opens, once no other box of the system is open, and opens it
    /// there: in a tab, in a window of its own, in place of the one shown, or nowhere.
    fn follow_second_ask(&mut self) {
        if let Some((answer, (folder, source))) = answered(&mut self.second_ask) {
            self.woken = true;
            match answer {
                Some(place) => self.open_at(place, folder, source),
                None => self.new_project_stays(&folder),
            }
            return;
        }
        if self.system_box_open() {
            return;
        }
        let Some((folder, source)) = self.second_due.take() else {
            return;
        };
        let language = self.language;
        let name = command::commands::project_name(&folder);
        let title = labels::filled(Label::SecondProjectTitle.text(language), &[&name]);
        let said = (title.as_str(), Label::SecondProjectMessage.text(language));
        let words = [
            Label::SecondProjectTab,
            Label::ProjectOpenWindow,
            Label::SecondProjectReplace,
            Label::SetCancel,
        ];
        let words = words.map(|label| label.text(language));
        let shown = asks::place(said, words, self.box_window());
        self.second_ask = Some((shown, (folder, source)));
    }

    /// Asks whether to quit, when the person wants to be asked even with nothing to lose
    /// (`editor.project.confirm_quit`): whether it did.
    fn asks_to_quit(&mut self) -> bool {
        let asks = self.session.settings.followed().project.now().confirm_quit;
        let Some(question) = ways_out::quit_question(asks, self.quiet, self.language) else {
            return false;
        };
        self.asked = Some((question, Asker::Quit));
        self.woken = true;
        true
    }

    /// Closes the project open, asked by `source`, by its command: its changes not saved asked about
    /// first.
    fn close_project(&mut self, source: Source) {
        self.leaves_scene(Action::ProjectClose, source);
    }

    /// Gives the window of the projects what it shows, and keeps the folders it no longer finds.
    fn follow_projects(&mut self) {
        let at = |window: &EditorWindow| window.kind() == WindowKind::Projects;
        let Some(index) = self.windows.iter().position(at) else {
            return;
        };
        let settings = self.session.settings.followed().project.now();
        let shown = ProjectsShown {
            folders: self.session.recent_projects_shown().to_vec(),
            example: ways_out::offers_example(settings, self.hide_example_due),
            alone: self.alone,
        };
        let window = &mut self.windows[index];
        window.follow_projects(&shown);
        if let Some(gone) = window.projects_gone() {
            let gone = gone.map(str::to_owned).collect();
            self.session.editor.projects_gone = gone;
        }
    }

    /// Plays what the window of the projects asks, by the commands.
    fn play_project_ask(&mut self, asked: ProjectAsk) {
        use command::commands as calls;
        let source = Source::Button;
        match asked {
            ProjectAsk::New => self.show_new_project(None),
            ProjectAsk::Create { name, folder } => self.create_project(name, folder),
            ProjectAsk::Place => self.ask_new_project_folder(),
            ProjectAsk::Open(folder) => self.open_another(folder, source),
            ProjectAsk::OpenInWindow(folder) => self.open_apart(folder, source),
            ProjectAsk::Reveal(folder) => {
                let args = command::FolderArgs { folder };
                self.send(calls::ProjectOpenFilesCommand::REF.name, &args, source);
            }
            ProjectAsk::Forget(folder) => {
                let args = command::FolderArgs { folder };
                self.send(calls::RecentProjectRemoveCommand::REF.name, &args, source);
            }
            ProjectAsk::Browse => self.project_asked = true,
            ProjectAsk::HideExample => self.hide_example_due = true,
        }
        self.woken = true;
    }

    /// Starts what the commands asked of other programs: the folder the system shows, the project
    /// another editor opens.
    fn follow_outside(&mut self) {
        let editor = &mut self.session.editor;
        if let Some(folder) = editor.files_asked.take() {
            crate::outside::show_folder(std::path::Path::new(&folder));
        }
        if let Some(folder) = editor.apart_asked.take() {
            crate::outside::open_editor(std::path::Path::new(&folder));
        }
    }

    /// The log says the folder of a project could not be opened, and why.
    fn log_project_refused(&mut self, why: &str) {
        let language = self.language;
        self.log.noted(
            [Label::ProjectOpen.text(language), why, ""],
            (LogLevel::Error, LogTopic::Project),
        );
        self.woken = true;
    }

    /// The scene of the row `index` of the file browser, if it shows one, opened by its command
    /// (asked first when the scene shown has changes not saved).
    fn open_scene_row(&mut self, index: usize, source: Source) {
        let scene = self
            .file_rows
            .place(index)
            .and_then(|place| self.project.scene_at(usize::try_from(place).ok()?))
            .map(str::to_owned);
        if let Some(scene) = scene
            && let Some(leaving) = self.ask_before_closing(Leaving::Open(scene))
        {
            self.leave_now(leaving, false, source);
        }
    }

    /// Whether `action`, played by `source`, closes the scene (the editor quits, the tab of the
    /// scene closes) and was taken here: the person asked first when it has changes not saved
    /// ([`Self::ask_before_closing`]), else closed.
    fn leaves_scene(&mut self, action: Action, source: Source) -> bool {
        let leaving = match action {
            Action::Quit => {
                self.quit_begins();
                Leaving::Quit
            }
            Action::ProjectClose => Leaving::CloseProject,
            Action::ProjectNext(back) => {
                let editor = &self.session.editor;
                let beside = editor.tabs.beside(&editor.scene.project, back);
                // None: its command says why.
                let Some(folder) = beside.map(|folder| folder.display().to_string()) else {
                    return false;
                };
                self.open_project(folder, source);
                return true;
            }
            Action::DocumentClose(tab)
                if command::commands::closes_scene(&self.session.editor, tab) =>
            {
                Leaving::CloseScene
            }
            _ => return false,
        };
        if let Some(leaving) = self.ask_before_closing(leaving)
            && !(leaving == Leaving::Quit && self.asks_to_quit())
        {
            self.leave_now(leaving, false, source);
        }
        true
    }

    /// What the window knows of the scene now, for a close.
    fn close_now(&self) -> crate::closing::Now {
        let editor = &self.session.editor;
        crate::closing::Now {
            unsaved: editor.history.unsaved(),
            ask: self
                .session
                .settings
                .followed()
                .scene_file
                .now()
                .ask_on_close,
            writing: editor.scene.writing(),
            closing: editor.close.is_some(),
            last_save: editor.scene.last_save.as_ref().map(|(id, _)| *id),
        }
    }

    /// The scene is to close for `leaving`: when it has changes not saved, the person is asked
    /// first (Save, Don't Save, Cancel), once no other box or question of the system is open, or,
    /// when `editor.scene_file.ask_on_close` is off, it is saved, then closes, as macOS does (a
    /// scene without a file asks the system's box for one first). `leaving` given back when it was
    /// not taken here (the scene has no change not saved: the caller closes it).
    fn ask_before_closing(&mut self, leaving: Leaving) -> Option<Leaving> {
        match self.leaves.leave(leaving, &self.close_now()) {
            CloseNext::Leave(leaving, _) => Some(leaving),
            next => {
                self.do_next(next);
                None
            }
        }
    }

    /// Does what was decided of a close ([`closing`]); the loop turns for it.
    fn do_next(&mut self, next: CloseNext) {
        self.woken = true;
        match next {
            CloseNext::Nothing => {}
            CloseNext::Leave(leaving, discard) => self.leave_now(leaving, discard, Source::Window),
            CloseNext::Save(after) => self.save_scene(after),
            CloseNext::GiveUp => self.send(
                command::commands::AppCancelCloseCommand::REF.name,
                &t3dd_command::NoArgs::default(),
                Source::Window,
            ),
            CloseNext::Show(waits) => self.show_scene_ask(waits),
        }
    }

    /// Shows the question of a close that waits for the disk (`waits`: to wait on, to close
    /// without waiting, or to stay open), or the one of the changes not saved. Never waited for.
    fn show_scene_ask(&mut self, waits: bool) {
        let words = if waits {
            [
                Label::SceneWaitTitle,
                Label::SceneWaitMessage,
                Label::SceneWait,
                Label::SceneCloseUnwaited,
            ]
        } else {
            [
                Label::SceneAskTitle,
                Label::SceneAskMessage,
                Label::Save,
                Label::SceneDontSave,
            ]
        };
        let [named, message, save, discard] = words.map(|label| label.text(self.language));
        let mut title = String::new();
        labels::fill(&mut title, named, &[&self.session.editor.scene.name]);
        let question = asks::SaveQuestion {
            title,
            message: message.to_owned(),
            save,
            discard: Some(discard),
            discard_loses: true,
            stay: Label::SetCancel.text(self.language),
        };
        self.scene_ask = Some(asks::save_alert(&question, self.box_window()));
    }

    /// Closes the scene for `leaving` by its command, its changes forgotten when `discard`: the
    /// tab of the scene, wherever it stands now (closed already, nothing). Refused for a change
    /// made before it is played, the person is asked ([`Leaves::call_answered`]).
    fn leave_now(&mut self, leaving: Leaving, discard: bool, source: Source) {
        use command::commands as calls;
        if self.leaving_waits(&leaving, discard, source) {
            return;
        }
        let stop_work = std::mem::take(&mut self.tab_asks.work_stops);
        let sent = match &leaving {
            Leaving::Quit | Leaving::QuitUnwaited => self.send_leave(
                calls::AppCloseCommand::REF.name,
                &command::CloseArgs {
                    discard,
                    unwaited: leaving == Leaving::QuitUnwaited,
                },
                source,
            ),
            Leaving::CloseScene => {
                let documents = &self.session.editor.kept().documents;
                let Some(tab) = (0..documents.count())
                    .find(|tab| documents.document(*tab) == Some(crate::documents::SCENE))
                else {
                    return;
                };
                let tab = t3dd_base::saturated_u32(tab);
                self.send_leave(
                    calls::DocumentCloseCommand::REF.name,
                    &command::TabCloseArgs { tab, discard },
                    source,
                )
            }
            Leaving::CloseProject => self.send_leave(
                calls::ProjectCloseCommand::REF.name,
                &command::ProjectCloseArgs {
                    discard,
                    stop_work,
                    ..command::ProjectCloseArgs::default()
                },
                source,
            ),
            Leaving::Open(path) => {
                let path = path.clone();
                self.send_leave(
                    calls::SceneOpenCommand::REF.name,
                    &command::SceneOpenArgs {
                        path,
                        discard,
                        outside: false,
                    },
                    source,
                )
            }
            Leaving::Project(folder) | Leaving::Tab(folder) => {
                let folder = folder.clone();
                let tab = matches!(leaving, Leaving::Tab(_));
                if let Some(asked) = self.new_project.to_make(&folder) {
                    let args = command::ProjectCreateArgs {
                        discard,
                        tab,
                        stop_work,
                        ..asked
                    };
                    self.send_leave(calls::ProjectCreateCommand::REF.name, &args, source)
                } else {
                    self.send_leave(
                        calls::ProjectOpenCommand::REF.name,
                        &command::ProjectArgs {
                            folder,
                            discard,
                            tab,
                            stop_work,
                            ..command::ProjectArgs::default()
                        },
                        source,
                    )
                }
            }
        };
        if let Some(invocation) = sent {
            if leaving.quits() {
                self.quit_sent(invocation);
            }
            self.leaves.sent(invocation, Sent::Close(leaving));
        }
    }

    /// Sends the command `name` with `args`, which closes the scene, called by `source`: its
    /// invocation, none when it is refused at once.
    fn send_leave(
        &mut self,
        name: &str,
        args: &dyn t3dd_reflect::Reflect,
        source: Source,
    ) -> Option<t3dd_command::InvocationId> {
        let (sent, refused) = match self.host.lend_queued(name, args) {
            Ok(invocation) => (Some(invocation), None),
            Err(envelope) => (None, Some(envelope)),
        };
        note_queued(&mut self.events, (name, source), refused.as_deref());
        note_sent(
            (&mut self.host, &mut self.log),
            (name, source, false),
            refused,
            self.language,
        );
        self.woken = true;
        sent
    }

    /// Saves the scene into its file by its command, then closes it for `after` once that saving
    /// is written; a scene without a file asks the system's box for one first.
    fn save_scene(&mut self, after: Option<Leaving>) {
        if self.session.editor.scene.save_file().is_none() {
            self.ask_save_box(after);
            return;
        }
        self.send_save(
            command::commands::SceneSaveCommand::REF.name,
            &t3dd_command::NoArgs::default(),
            after,
        );
    }

    /// Asks for the system's box that names the file the scene is saved to (shown once no other
    /// box or question of the system is open), then closes the scene for `after` once written. One
    /// box at a time: asked or shown already, it closes the scene for `after` too.
    fn ask_save_box(&mut self, after: Option<Leaving>) {
        match self.save_box_after() {
            Some(held) => closes_after(held, after),
            None => {
                self.save_box_due = Some(after);
                self.woken = true;
            }
        }
    }

    /// What closes the scene once it is saved into the file the system's box names, the box asked
    /// or shown; none without a box.
    fn save_box_after(&mut self) -> Option<&mut Option<Leaving>> {
        let shown = self.save_box.as_mut().map(|(_, after)| after);
        shown.or(self.save_box_due.as_mut())
    }

    /// Shows the system's box that names the file the scene is saved to, if one is asked and no
    /// box nor question of the system is open, open on the folder of its file (the project's,
    /// for the scene of example).
    fn follow_save_box(&mut self) {
        if self.system_box_open() {
            return;
        }
        let Some(after) = self.save_box_due.take() else {
            return;
        };
        let scene = &self.session.editor.scene;
        // In a project, the box opens on its folder: a scene is saved in it.
        let folder = if scene.project.as_os_str().is_empty() {
            scene
                .save_file()
                .and_then(std::path::Path::parent)
                .unwrap_or(&scene.project)
                .to_path_buf()
        } else {
            scene.project.clone()
        };
        let mut name = scene.name.clone();
        name.push_str(crate::scene_file::SCENE_EXTENSION);
        let title = Label::SaveSceneAs.text(self.language);
        let shown = asks::save_file(&self.window, title, (&folder, &name));
        self.save_box = Some((shown, after));
    }

    /// Reads the file the system's box answered, if it did: the scene is saved into it by its
    /// command; cancelled, nothing (and nothing closes).
    fn read_save_box(&mut self) {
        let Some((answer, after)) = answered(&mut self.save_box) else {
            return;
        };
        self.woken = true;
        let Some(path) = answer else {
            if let Some(folder) = after.as_ref().and_then(Leaving::opens) {
                self.new_project_stays(folder);
            }
            return;
        };
        let args = command::ScenePathArgs {
            path: path.display().to_string(),
        };
        self.send_save(
            command::commands::SceneSaveAsCommand::REF.name,
            &args,
            after,
        );
    }

    /// Calls the command of a saving `name` with `args`, and keeps `after`, what closes the scene
    /// once that saving is written, by the invocation of the call: tied to its saving when the
    /// call answers ([`Self::follow_window_call`]).
    fn send_save(&mut self, name: &str, args: &dyn t3dd_reflect::Reflect, after: Option<Leaving>) {
        let refused = match self.host.lend_queued(name, args) {
            Ok(invocation) => {
                if let Some(leaving) = after {
                    self.leaves.sent(invocation, Sent::Save(leaving));
                }
                None
            }
            Err(envelope) => Some(envelope),
        };
        if !note_sent(
            (&mut self.host, &mut self.log),
            (name, Source::Menu, false),
            refused,
            self.language,
        ) {
            self.woken = true;
        }
    }

    /// The answer `envelope` of a call applied: one the window sent for a close is followed
    /// ([`Leaves::call_answered`]).
    fn follow_window_call(&mut self, envelope: &t3dd_command::Envelope) {
        if !self.leaves.follows(envelope.invocation) {
            return;
        }
        let saving = || {
            let result = envelope.result.as_deref()?;
            t3dd_reflect::value_as::<command::SceneSaving>(result)
        };
        let answer = match envelope.error_code() {
            Some(code) if code == command::codes::UNSAVED => CallAnswer::Unsaved,
            Some(_) => CallAnswer::Over,
            None => saving().map_or(CallAnswer::Over, |saving| CallAnswer::Saving(saving.save)),
        };
        let now = self.close_now();
        let editor = &mut self.session.editor;
        let next = self.leaves.call_answered(
            (envelope.invocation, answer),
            &mut editor.close,
            editor.close_given_up,
            &now,
        );
        if next != CloseNext::Nothing {
            self.do_next(next);
        }
    }

    /// Gives the thread of the files of the scenes what the commands asked: the savings first,
    /// in their order, then what is asked of a rescue copy, then the opening (none: the scene of
    /// example again: [`crate::session::Editor::take_files_asked`]). While a scene opens,
    /// its edits are refused, as while a world is made. What closes the scene once saved is tied
    /// to its saving by the answer of its call ([`Self::follow_window_call`]).
    fn follow_scene(&mut self) {
        for asked in self.session.editor.take_files_asked() {
            match asked {
                FilesAsk::Save(ask) => {
                    let id = ask.id;
                    let job = self.scenes.save_job(&mut self.session, ask);
                    if self.give_scene_job(job, Label::Save) {
                        self.session.editor.scene.saving += 1;
                    } else {
                        self.session.editor.save_refused();
                        self.save_ended(id);
                    }
                }
                FilesAsk::Rescue => self.follow_rescue(),
                FilesAsk::Open { path, forgetting } => {
                    let reading = path.is_some();
                    // A forgetting that cannot read the file again comes back to the scene of
                    // example, as a reading that fails does ([`Self::scene_opened`]): no change
                    // asked to be forgotten stays.
                    if !self.open_scene(path, forgetting) && forgetting && reading {
                        self.open_scene(None, false);
                    }
                }
            }
        }
    }

    /// Does what the commands asked of the rescue copy offered, and looks for one when the project
    /// was opened: on the thread of the files, off the images.
    fn follow_rescue(&mut self) {
        let editor = &mut self.session.editor;
        let asked = editor.rescue.asked.take();
        let search = std::mem::take(&mut editor.rescue.search);
        if let Some(crate::rescue::Asked::Restore { by_person }) = asked
            && let Some((file, copy)) = editor.restoring(by_person)
        {
            self.open_scene_from(file, false, Some(copy));
        }
        let removed = if asked == Some(crate::rescue::Asked::Remove) {
            self.session.editor.rescue.offered.take()
        } else {
            None
        };
        // Removed, the copy before it is offered, if there is one.
        let search = search || removed.is_some();
        if let Some(offer) = removed {
            self.remove_rescue(offer);
        }
        if search {
            self.search_rescue();
        }
    }

    /// Looks for a rescue copy of the project open; the one offered on another project is let go,
    /// kept for that project.
    fn search_rescue(&mut self) {
        let project = self.session.editor.scene.project.clone();
        let editor = self.session.settings.editor();
        let (lock_tries, lock_pause) = (editor.lock_tries_most, editor.lock_pause_ms);
        let files = self.session.settings.followed().scene_file.now();
        let (offered, most_bytes) = (files.rescue_offered, files.most_bytes);
        let rescue = &mut self.session.editor.rescue;
        let Some(folder) = rescue.folder.clone() else {
            return;
        };
        if rescue
            .offered
            .as_ref()
            .is_some_and(|offer| offer.project == project)
        {
            return;
        }
        // Its lock is a file: let go off the images.
        if let Some(offer) = rescue.offered.take() {
            let job = crate::scene_file::Job::RescueCopy(crate::scene_file::CopyJob::Release(
                Box::new(offer),
            ));
            self.give_scene_job(job, Label::RescueRestore);
        }
        let bounds = crate::rescue::Bounds {
            most_bytes,
            lock_tries,
            lock_pause: Duration::from_millis(u64::from(lock_pause)),
        };
        if let Some(find) = crate::scene_file::CopyJob::find(offered, (folder, project), bounds) {
            self.give_scene_job(
                crate::scene_file::Job::RescueCopy(find),
                Label::RescueRestore,
            );
        }
    }

    /// Removes the rescue copy `offer`, off the images.
    fn remove_rescue(&mut self, offer: crate::rescue::Offer) {
        self.events.fact(format_args!(
            "rescue copy removed: {}",
            offer.copy.display()
        ));
        let job =
            crate::scene_file::Job::RescueCopy(crate::scene_file::CopyJob::Remove(Box::new(offer)));
        self.give_scene_job(job, Label::RescueRemove);
    }

    /// Writes the rescue copies due of the scenes with changes not saved, a part of a scene read at a
    /// turn, its file written off the images ([`crate::rescue::keeping`]): when to look again.
    fn keep_rescues(&mut self, now: Instant) -> Option<Instant> {
        let turn = crate::rescue::keeping::follow(&mut self.session, now);
        if let Some(job) = turn.job
            && !self.give_scene_job(job, Label::RescueNotKeptLog)
        {
            self.session.editor.rescues_lost();
        }
        turn.next
    }

    /// What came of a rescue copy written while the person works: the first of a scene is said in the
    /// journal of the events, a refusal in the log too, once; the copy of a scene gone is removed.
    fn rescue_kept(&mut self, mut rescued: crate::scene_file::Rescued) {
        let kept = crate::rescue::keeping::answered(&mut self.session.editor, &mut rescued);
        if let Some(offer) = kept.orphan {
            self.remove_rescue(offer);
        }
        if !kept.told {
            return;
        }
        if let Err(why) = &rescued.written {
            let lies = rescued.copy.display().to_string();
            self.log.noted(
                [Label::RescueNotKeptLog.text(self.language), why, &lies],
                (LogLevel::Warning, LogTopic::Document),
            );
            self.woken = true;
        }
        tell_rescue(&RescueEnd::Written(rescued), &mut self.events);
    }

    /// What the search of a rescue copy found: the one offered, and those damaged, said in the
    /// log; one offered without its lock, or as saved and not removed, is said there too.
    fn rescue_found(&mut self, found: crate::rescue::Found) {
        tell_search(&found, &mut self.events);
        for (copy, why) in found.damaged {
            let lies = copy.display().to_string();
            self.log.noted(
                [Label::RescueDamagedLog.text(self.language), &why, &lies],
                (LogLevel::Warning, LogTopic::Document),
            );
        }
        if let Some(offer) = found.offer
            && offer.project == self.session.editor.scene.project
        {
            let lies = offer.copy.display().to_string();
            self.events.fact(format_args!("rescue copy found: {lies}"));
            if let Some(why) = &offer.unlocked {
                self.events.fact(format_args!(
                    "rescue copy offered without a lock: the disk keeps none: {lies}: {why}"
                ));
                self.log.noted(
                    [Label::RescueUnlockedLog.text(self.language), why, &lies],
                    (LogLevel::Warning, LogTopic::Document),
                );
            }
            self.session.editor.rescue.offered = Some(offer);
        }
        self.woken = true;
    }

    /// Asks the person about the rescue copy offered, once no box nor question of the system is
    /// open and the scene shown can be replaced without a loss. Never waited for.
    fn follow_rescue_ask(&mut self) {
        let editor = &mut self.session.editor;
        if editor.rescue.offered.is_none()
            || editor.edits_refused().is_some()
            || editor.close.is_some()
            || self.system_box_open()
        {
            return;
        }
        let editor = &mut self.session.editor;
        let unsaved = editor.history.unsaved();
        let Some(offer) = editor.rescue.next_to_ask(unsaved) else {
            return;
        };
        let name = offer.file.as_deref().map_or_else(
            || panels::SCENE_NAME.to_owned(),
            crate::scene_file::scene_name,
        );
        let message = offer.asked_words(self.language);
        let copy = offer.copy.clone();
        let words = [
            Label::RescueAskTitle,
            Label::RescueRestore,
            Label::RescueRemove,
            Label::RescueLater,
        ];
        let [named, save, discard, stay] = words.map(|label| label.text(self.language));
        let mut title = String::new();
        labels::fill(&mut title, named, &[&name]);
        // Its first button, the one Enter plays, restores: it loses nothing.
        let question = asks::SaveQuestion {
            title,
            message,
            save,
            discard: Some(discard),
            discard_loses: true,
            stay,
        };
        self.rescue_ask = Some((asks::save_alert(&question, self.box_window()), copy));
    }

    /// Reads the answer about the rescue copy, if it came, and plays its command; later, the copy
    /// stays. One that a terminal restored or removed meanwhile is no longer asked about.
    fn read_rescue_ask(&mut self) {
        let Some((answer, copy)) = answered(&mut self.rescue_ask) else {
            return;
        };
        self.woken = true;
        let offered = self.session.editor.rescue.offered.as_ref();
        if offered.is_none_or(|offer| offer.copy != copy) {
            return;
        }
        match answer {
            asks::Keep::Save => {
                let name = command::commands::RescueRestoreCommand::REF.name;
                let args = command::RescueArgs::default();
                let (call, refused) = match self.host.lend_queued(name, &args) {
                    Ok(call) => (Some(call), None),
                    Err(envelope) => (None, Some(envelope)),
                };
                self.session.editor.rescue.persons_call = call;
                note_sent(
                    (&mut self.host, &mut self.log),
                    (name, Source::Window, false),
                    refused,
                    self.language,
                );
            }
            asks::Keep::Discard => self.send(
                command::commands::RescueRemoveCommand::REF.name,
                &t3dd_command::NoArgs::default(),
                Source::Window,
            ),
            asks::Keep::Stay => {}
        }
    }

    /// Gives the thread of the files the opening of `path` (none: the scene of example); the
    /// edits of the world refused until it is read.
    fn open_scene(&mut self, path: Option<std::path::PathBuf>, forgetting: bool) -> bool {
        self.open_scene_from(path, forgetting, None)
    }

    /// Opens the scene of `path` as [`Self::open_scene`] does, read from the rescue copy `rescue`
    /// when there is one.
    fn open_scene_from(
        &mut self,
        path: Option<std::path::PathBuf>,
        forgetting: bool,
        rescue: Option<std::path::PathBuf>,
    ) -> bool {
        let boxes = self.session.swarm.swarm();
        let project = self.session.editor.scene.bounds_of(path.as_deref());
        let job = crate::scene_file::Job::Open {
            path,
            key: self.session.ids.next(),
            most_bytes: self.session.settings.followed().scene_file.now().most_bytes,
            boxes,
            rate_hz: self.host.rate_hz(),
            forgetting,
            project,
            rescue,
        };
        let given = self.give_scene_job(job, Label::SceneOpenLog);
        if given {
            // The gestures under way given up: the world they edit goes.
            let _ = self.give_up_edits();
            self.session.editor.making = Some(boxes);
            self.moved_outside = true;
        }
        given
    }

    /// Gives `job` to the thread of the files of the scenes; whether it took it. A thread found
    /// gone (a panic) is forgotten with what it held ([`Self::scene_files_gone`]), its answers not
    /// read yet kept for [`Self::take_scene_answers`], and the job is given to a new one: a job is
    /// refused, under `heading` in the log, only when no thread can take it.
    fn give_scene_job(&mut self, job: crate::scene_file::Job, heading: Label) -> bool {
        let mut job = match self.give_to_scene_files(job) {
            Ok(()) => return true,
            Err(NotGiven::NoThread(why)) => {
                self.log_scene_refused(heading, &why);
                return false;
            }
            Err(NotGiven::Gone(job)) => *job,
        };
        self.scene_files_gone();
        job.reads_first(self.scenes.read_first(&self.session));
        let why = match self.give_to_scene_files(job) {
            Ok(()) => return true,
            Err(NotGiven::NoThread(why)) => why,
            Err(NotGiven::Gone(_)) => {
                self.scene_files_gone();
                String::new()
            }
        };
        self.log_scene_refused(heading, &why);
        false
    }

    /// Gives `job` to the thread of the files of the scenes, started first when there is none.
    fn give_to_scene_files(&mut self, job: crate::scene_file::Job) -> Result<(), NotGiven> {
        let proxy = &self.proxy;
        self.scenes.give(job, || {
            let proxy = proxy.clone();
            crate::scene_file::SceneFiles::start(move || {
                proxy.send(Wake::SceneFile);
            })
        })
    }

    /// The thread of the files of the scenes is gone, with what it held: nothing it held is
    /// waited for any more ([`crate::scene_thread::SceneThread::forget_lost`]); an opening it held
    /// no longer greys the edits, unless a world is being made on its own thread, which keeps them
    /// greyed until it is made.
    fn scene_files_gone(&mut self) {
        let scene = &mut self.session.editor.scene;
        let unwritten = self.scenes.forget_lost(
            &mut scene.saving,
            &mut scene.last_save,
            &mut self.leaves.after_save,
        );
        if self.making.is_none() {
            self.session.editor.making = None;
        }
        self.session.editor.rescues_lost();
        self.moved_outside = true;
        t3dd_base::say_error!("t3dd-editor: the thread of the files of the scenes stopped");
        // A saving it held is never written: the log says it, as of a saving refused.
        if unwritten {
            self.session.editor.save_refused();
            self.log_scene_refused(Label::Save, "");
        }
    }

    /// The saving `id` will not be written: what waited for it closes nothing, and the scene's
    /// next saving no longer aims at its file.
    fn save_ended(&mut self, id: u64) {
        of_saving(&mut self.leaves.after_save, id);
        of_saving(&mut self.session.editor.scene.last_save, id);
    }

    /// Takes what the thread of the files of the scenes answered, after the boundary: a scene
    /// opened takes the place of the world shown, a saving written makes the scene saved; and
    /// the system is told whether the document has changes not saved (the mark of its window).
    fn take_scene_answers(&mut self) {
        while let Some(answer) = self.scenes.take() {
            // The thread ended on a panic, every answer it gave read: what it held is forgotten,
            // and the next job starts a new one. The opening it held, if any, is read next.
            let Ok(answer) = answer else {
                self.scene_files_gone();
                continue;
            };
            match answer {
                crate::scene_file::Answer::Opened {
                    path,
                    forgetting,
                    rescued,
                    opened,
                } => {
                    self.scene_opened(path, (forgetting, rescued), opened);
                }
                crate::scene_file::Answer::Saved {
                    id,
                    path,
                    point,
                    written,
                    kept,
                } => {
                    self.session.editor.scene.copy_known(id, &path, kept);
                    self.scene_saved(id, (path, point), written);
                }
                crate::scene_file::Answer::RescueFound(found) => self.rescue_found(*found),
                crate::scene_file::Answer::RescueRemoved(Ok(())) => {}
                crate::scene_file::Answer::RescueRemoved(Err(why)) => {
                    tell_not_removed(&why, &mut self.events);
                }
                crate::scene_file::Answer::Rescued(rescued) => self.rescue_kept(rescued),
            }
        }
        let edited = self.session.editor.history.unsaved();
        // Saved, or another scene in its place: the copy it was restored from has done its work.
        if let Some(offer) = self.session.editor.rescue.done(edited) {
            self.remove_rescue(offer);
        }
        if edited != self.edited_said {
            self.edited_said = edited;
            self.window.set_document_edited(edited);
        }
    }

    /// The scene of `path` (none: the example) read: its world takes the place of the one shown,
    /// which ends off the loop; its history empty, nothing chosen, the boxes made by a
    /// command numbered past those it holds. Not read, or its world refused: the log says why, and
    /// the world shown stays; but when the opening was to forget the changes of the scene
    /// (`forgetting`), the scene of example takes its place, without a file, so that no change
    /// asked to be forgotten stays. Read from its rescue copy (`rescued`), it has changes not
    /// saved, and the copy stays until they are.
    fn scene_opened(
        &mut self,
        path: Option<std::path::PathBuf>,
        (forgetting, rescued): (bool, bool),
        opened: Result<Box<crate::scene_file::Opened>, String>,
    ) {
        self.session.editor.making = None;
        self.moved_outside = true;
        self.layer_stale = true;
        self.woken = true;
        let rate_hz = self.host.rate_hz();
        let taken = opened.and_then(|opened| {
            let remarks = opened.remarks;
            let (session, scenes) = (&mut self.session, &mut self.scenes);
            crate::world_swap::scene_opened(session, scenes, path.clone(), *opened, rate_hz)
                .map(|before| (before, remarks))
        });
        let (before, remarks) = match taken {
            Ok(taken) => taken,
            Err(why) => {
                self.log_scene_refused(Label::SceneOpenLog, &why);
                if forgetting && path.is_some() {
                    self.open_scene(None, false);
                }
                return;
            }
        };
        // The end of the command that opened it, or that forgot the changes of the one before.
        #[cfg(feature = "self-test")]
        {
            self.world_made = true;
        }
        if rescued {
            let editor = &mut self.session.editor;
            editor.history.mark_unsaved();
            // That of the scene it took the place of, its changes forgotten, has done its work.
            let before = editor.rescue.restored.take();
            editor.rescue.restored = editor.rescue.offered.take();
            let point = editor.history.point();
            editor.rescue.keeping.restored_at(point);
            if let Some(offer) = before {
                self.remove_rescue(offer);
            }
        }
        self.scene_named();
        self.view_kept.forget();
        end_world(before);
        self.texts.scene_tip.clear();
        let file = self.session.editor.scene.file_words.clone();
        let language = self.language;
        let said = if remarks == 0 {
            String::new()
        } else {
            remarks.to_string()
        };
        let heading = if rescued {
            self.events
                .fact(format_args!("rescue copy restored: {file}"));
            Label::RescueRestoredLog
        } else {
            Label::SceneOpenLog
        };
        self.log.noted(
            [heading.text(language), &file, &said],
            (LogLevel::Info, LogTopic::Document),
        );
    }

    /// The saving `id` written at `path`, as the scene stood at `point`. The last saving asked
    /// alone makes the scene saved and `path` its file (a saving under another name too), and
    /// lists it in the file browser when it lies in the project; then what waited for that
    /// saving closes the scene, the person asked again when it changed meanwhile. Not written: the
    /// log says why, the scene keeps its changes, and what waited for it closes nothing. Written, the
    /// copy of the version before not kept, or that version another program's: the log warns, and
    /// says it.
    fn scene_saved(
        &mut self,
        id: u64,
        (path, point): (std::path::PathBuf, crate::history::Point),
        written: crate::scene_file::Written,
    ) {
        let scene = &mut self.session.editor.scene;
        scene.saving = scene.saving.saturating_sub(1);
        self.layer_stale = true;
        self.woken = true;
        let note = match written {
            Ok(note) => note,
            Err(why) => {
                self.session.editor.save_refused();
                self.save_ended(id);
                self.log_scene_refused(Label::Save, &why);
                if self.session.editor.asks_to_save_outside(&path, &why) {
                    self.ask_saving_outside(path);
                }
                return;
            }
        };
        let editor = &mut self.session.editor;
        if editor.written(id, (&path, point), note.as_ref()) {
            self.texts.scene_tip.clear();
            self.scene_named();
        }
        if self
            .project
            .note_scene(&path, scene_walk(&self.session).most_listed)
        {
            self.stale_panel(PanelId::Files);
        }
        let language = self.language;
        let file = self.session.editor.scene.words_of(&path);
        let ((heading, said), level) = match &note {
            None => ((Label::SceneSavedLog, ""), LogLevel::Info),
            Some(crate::scene_file::SavedNote::PutBack) => {
                ((Label::SceneFilePutBackLog, ""), LogLevel::Info)
            }
            Some(note) => (note.said(), LogLevel::Warning),
        };
        self.log.noted(
            [heading.text(language), &file, said],
            (level, LogTopic::Document),
        );
        let next = self.leaves.saved(id, &self.close_now());
        self.do_next(next);
    }

    /// Whether the commands applied without an image left something of a close to do: a question
    /// or a box to show, a wait of the disk to follow, a call to play.
    fn close_turns_again(&self) -> bool {
        let free = !self.system_box_open();
        self.leaves.turns_again(&self.close_now(), free, self.woken)
            || free && self.save_box_due.is_some()
    }

    /// The scene is named otherwise: the windows that say its name say the new one.
    fn scene_named(&mut self) {
        let name = &self.session.editor.scene.name;
        for window in &mut self.windows {
            window.scene_named(name);
        }
    }

    /// Writes in the log that what `heading` names failed, and why.
    fn log_scene_refused(&mut self, heading: Label, why: &str) {
        let language = self.language;
        self.log.noted(
            [heading.text(language), why, ""],
            (LogLevel::Error, LogTopic::Document),
        );
        self.woken = true;
    }

    /// Writes in the log that the engine does not draw the view, why, and what to do.
    fn engine_view_undrawn(&mut self, undrawn: &crate::display::Undrawn) {
        self.log.noted(
            [
                Label::EngineViewUndrawn.text(self.language),
                &undrawn.why,
                undrawn.remedy,
            ],
            (LogLevel::Error, LogTopic::Document),
        );
        self.woken = true;
    }

    /// What came of the step of the world and of the drawing of the view: a failure is said in the
    /// log, once until an image succeeds, and the editor goes on, so that the changes not saved can
    /// be; a world whose step failed stands paused ([`Swarm::step_and_draw`]).
    fn view_refused(&mut self, shown: Result<(), String>) {
        let Some(why) = newly_failed(&mut self.view_failed, shown) else {
            return;
        };
        t3dd_base::say_error!("t3dd-editor: {why}");
        self.log_scene_refused(Label::SectionWorld, &why);
        self.view_kept.forget();
        self.moved_outside = true;
    }

    /// The band of the tabs and the welcome show the documents kept, after the commands of the
    /// boundary: the session told which document is in front, drawn again when they changed.
    /// The folds kept are shown too: the categories of the palette, the recent documents of the
    /// welcome.
    fn follow_documents(&mut self) {
        let kept = self.session.editor.kept();
        if self.tools.follow(&kept.view_tools) {
            self.overlays_stale = true;
            self.woken = true;
        }
        self.follow_files_view();
        let folds = self.session.editor.kept().folds;
        let palette = folds.folded_at(PanelId::Palette.rank());
        if self.inputs.shelves.folded() != palette {
            self.inputs.shelves.set_folded(palette);
            self.stale_panel(PanelId::Palette);
        }
        // The documents, and what is kept of the welcome across a centre emptied: its recent
        // documents folded or not, how far its tiles scroll.
        let kept = self.session.editor.kept();
        let recent_folded = folds.open_at(panels::WELCOME_FOLDS, 0) == Some(false);
        // Its scroll as shown, within the end of its tiles ([`Self::follow_scrolls`], followed
        // before): never drawn again for nothing at each write.
        let offset = crate::session::lines_to_pixels(
            self.scroll_seen[crate::session::WELCOME_SCROLL],
            self.inputs.look.control,
        );
        let calibrator = self.inputs.documents.calibrator_shown();
        if self
            .inputs
            .documents
            .follow(&kept.documents, (recent_folded, offset))
        {
            self.layer_stale = true;
            self.woken = true;
            self.sync_front();
            // The details follow the calibrator in front or not, in a window of their own too.
            if self.inputs.documents.calibrator_shown() != calibrator {
                self.stale_panel(PanelId::Properties);
            }
        }
    }

    /// The file browser shows the way its files show, the side of its tiles and its collections
    /// as kept: after a write, and after a side of its slider sent (refused, it writes nothing).
    fn follow_files_view(&mut self) {
        let kept = self.session.editor.kept();
        let tile = (kept.files_tile > 0.0).then(|| (kept.files_tile * self.scale()).round() as i64);
        if (self.inputs.files_grid, self.inputs.files_tile) != (kept.files_grid, tile)
            || self.inputs.collections != kept.collections
        {
            self.inputs.files_grid = kept.files_grid;
            self.inputs.files_tile = tile;
            self.inputs.collections.clone_from(&kept.collections);
            self.stale_panel(PanelId::Files);
        }
    }

    /// The calibrator shows the views kept, after the commands of the boundary or a language
    /// changed: a view opened gets its pane; the program of a test image is launched for each launch
    /// asked (a view opened, a restart), stopped for a view closed; the session told what each
    /// program does. Drawn again when what it shows changed. Closed, nothing runs and nothing is
    /// made.
    fn follow_calibrator(&mut self) {
        let share = self.inputs.look.panes.1;
        let kept = &self.session.editor.kept().calibrator;
        let mut changed = self.inputs.calibrator.follow(kept, self.language, share);
        // The details show the test scene of the view chosen, and that alone: drawn again when it
        // changes, not at each step of a boundary dragged.
        let mut details = false;
        if *kept != self.calibrator_seen {
            // The view chosen, the layout, a boundary: the tab shows it.
            let subject = |kept: &crate::calibrator::CalibratorKept| {
                kept.chosen()
                    .and_then(|id| kept.view(id))
                    .map(|view| view.subject)
            };
            details = subject(kept) != subject(&self.calibrator_seen);
            self.calibrator_seen.clone_from(kept);
            changed = true;
        }
        // The programs of the views gone stop; the editor does not wait for them.
        if let Some(children) = self.children.as_mut() {
            children.stop_where(|view| kept.view(view).is_none_or(|kept| !kept.plays()));
        }
        // A view that plays no more (put in a window of its own) describes itself again; its image
        // is let go.
        for view in kept.views().iter().filter(|view| !view.plays()) {
            if let Some(shown) = self.inputs.calibrator.view_mut(view.id)
                && shown.set_state(crate::calibrator::ViewState::Describing, self.language)
            {
                shown.image = t3dd_controls::widgets::ImagePane::new();
                changed = true;
            }
        }
        for view in kept.views().iter().filter(|view| view.plays()) {
            let Some(backend) = view.subject.backend() else {
                continue;
            };
            if self
                .children
                .as_ref()
                .is_some_and(|children| children.launched(view.id, view.launches))
            {
                continue;
            }
            // What a failure quotes at most: the setting as it stands at each launch.
            let said = self.session.settings.followed().calibrator.now().said_bytes;
            let said = usize::try_from(said).unwrap_or(usize::MAX);
            let lock_tries = self.session.settings.editor().lock_tries_most;
            let children = self.children.get_or_insert_with(|| {
                let proxy = self.proxy.clone();
                crate::child::Children::new(
                    crate::child::ChildSetup::beside_the_editor(),
                    std::sync::Arc::new(move || {
                        proxy.send(Wake::TestImage);
                    }),
                )
            });
            let pane = self.inputs.calibrator.laid_at(view.id);
            let launched = children.launch(
                (view.id, view.launches),
                (backend, said, lock_tries),
                (self.inputs.look, pane),
            );
            let state = match launched {
                Ok(()) => crate::calibrator::ViewState::Making,
                Err(why) => crate::calibrator::ViewState::Failed(why),
            };
            if let Some(shown) = self.inputs.calibrator.view_mut(view.id) {
                shown.image.clear();
                shown.set_state(state, self.language);
            }
            changed = true;
        }
        if changed {
            self.stale_calibrator(details);
        }
        self.note_calibrator_states();
    }

    /// The calibrator is to be drawn again, and that alone: the document it is shown in, and the
    /// details of its view chosen when `details`. Nothing while it is not in front: brought there,
    /// it is drawn whole ([`Self::follow_documents`]).
    fn stale_calibrator(&mut self, details: bool) {
        if !self.inputs.documents.calibrator_shown() {
            return;
        }
        self.stale_parts.mark(Part::Document);
        self.woken = true;
        if details {
            self.stale_panel(PanelId::Properties);
        }
    }

    /// The images and the failures of the programs of the test images that came, each shown in
    /// its view if the view plays and it is the launch the view waits for (an older launch, or
    /// one for a view gone to a window of its own, is let go). Takes no
    /// wait: what has not come comes with the next wake.
    fn take_test_images(&mut self) {
        let Some(children) = self.children.as_mut() else {
            return;
        };
        let kept = &self.session.editor.kept().calibrator;
        let shown = &mut self.inputs.calibrator;
        let language = self.language;
        let mut changed = false;
        children.take(|delivered| {
            let current = kept
                .view(delivered.view)
                .is_some_and(|view| view.takes(delivered.launch));
            let Some(view) = shown.view_mut(delivered.view).filter(|_| current) else {
                return;
            };
            let state = match delivered.image {
                Ok(image) => {
                    view.image = image;
                    crate::calibrator::ViewState::Shown
                }
                Err(why) => crate::calibrator::ViewState::Failed(why),
            };
            view.set_state(state, language);
            changed = true;
        });
        if changed {
            self.stale_calibrator(false);
            self.note_calibrator_states();
        }
    }

    /// Tells the session what the program of each view of the calibrator does
    /// (`editor.calibrator.status` reads it), only when it changed.
    fn note_calibrator_states(&mut self) {
        let states = &mut self.session.editor.calibrator_states;
        let views = &self.inputs.calibrator.views;
        let same = states.len() == views.len()
            && states
                .iter()
                .zip(views)
                .all(|((id, state), view)| *id == view.id && *state == view.state);
        if !same {
            states.clear();
            states.extend(views.iter().map(|view| (view.id, view.state.clone())));
        }
    }

    /// Gives `event` to the list of the test scenes at `rect`: a test scene chosen opens in the
    /// free pane, by its command.
    fn give_calibrator_list(&mut self, event: widgets::Event<'_>, rect: Rect) {
        let (changed, action) = crate::calibrator::list_event(
            &mut self.inputs.calibrator,
            event,
            (&self.inputs.look, self.language),
            rect,
        );
        if let Some(action) = action {
            self.call(action, Source::Mouse);
        }
        if changed {
            self.stale_calibrator(false);
        }
    }

    /// Gives `event` to the run of the layouts of the calibrator at `rect`: a layout chosen by a
    /// click, an arrow, Home or End is set by its command. Whether the run took it (a key it
    /// does not walk with goes on to the editor).
    fn give_calibrator_layouts(&mut self, event: widgets::Event<'_>, rect: Rect) -> bool {
        let (changed, action) = crate::calibrator::layouts_event(
            &mut self.inputs.calibrator,
            event,
            (&self.inputs.look, rect),
            &self.session.editor.kept().calibrator,
        );
        let walked = matches!(
            event,
            widgets::Event::Key(
                widgets::Key::Left | widgets::Key::Right | widgets::Key::Home | widgets::Key::End,
                _
            )
        );
        if let Some(action) = action {
            let source = if walked { Source::Key } else { Source::Mouse };
            self.call(action, source);
        }
        if changed {
            self.stale_calibrator(false);
        }
        walked || !matches!(event, widgets::Event::Key(..))
    }

    /// Gives `event` to the split of the calibrator: a boundary dragged is shown as it moves, and
    /// kept at its release by its command.
    fn give_calibrator_split(&mut self, event: widgets::Event<'_>) {
        let body = self.inputs.calibrator.body;
        let look = self.inputs.look;
        match self.inputs.calibrator.split.event(event, &look, body) {
            widgets::SplitIntent::None => return,
            widgets::SplitIntent::Changed(..) => {}
            widgets::SplitIntent::Committed(edge, share) => {
                self.call(Action::CalibratorShare(edge, share), Source::Mouse);
            }
        }
        self.stale_calibrator(false);
    }

    /// Tells the session whether the scene is the document in front, the moment the tabs change:
    /// the one fact the keys, the rows of the menus, the buttons of the view and the commands read
    /// (`History::in_front`); the menus follow it at the next boundary.
    fn sync_front(&mut self) {
        let scene_shown = self.inputs.documents.scene_shown();
        self.moved_outside |= self.session.editor.history.set_in_front(scene_shown);
    }

    /// The choices of the list of place `place`, their count, and the one chosen.
    fn list_choices(&self, place: u8) -> ([&'static str; panels::LIST_CHOICES_MOST], usize, usize) {
        let chosen = &self.inputs.list_chosen;
        panels::list_choices(place, self.language, (&self.session.samples, chosen))
    }

    /// The choice `now` of the list of place `place`: written by the command of the settings
    /// when it sets one, else kept by the list.
    fn choose_in_list(&mut self, place: u8, now: usize) {
        match panels::list_setting(place) {
            Some((_, name)) => self.call_setting(name.to_owned(), Some(now.to_string())),
            None => {
                let chosen = &mut self.inputs.list_chosen;
                // Another family: its operations, the first chosen.
                if place == panels::LIST_GEN_FAMILY
                    && chosen.get(usize::from(place)) != Some(&now)
                    && let Some(operation) = chosen.get_mut(usize::from(panels::LIST_GEN_OPERATION))
                {
                    *operation = 0;
                }
                if let Some(chosen) = chosen.get_mut(usize::from(place)) {
                    *chosen = now;
                }
                // Shown at once, kept by its command.
                if let Some(name) = panels::list_name(place) {
                    self.set_field(format!("list.{name}"), now.to_string(), None);
                }
            }
        }
        self.layer_stale = true;
    }

    /// Gives the field `field` of a panel that carries no setting of the engine the value `value`,
    /// by its command (`editor.field.set`), `entity` the one an axis is held for.
    fn set_field(&mut self, field: String, value: String, entity: Option<EntityHandle>) {
        let (entity_index, entity_generation) = entity.map_or((0, 0), |entity| {
            let args = command::entity_args(entity);
            (args.index, args.generation)
        });
        let args = command::FieldArgs {
            field,
            value,
            entity_index,
            entity_generation,
        };
        self.send(
            command::commands::FieldSetCommand::REF.name,
            &args,
            Source::Mouse,
        );
    }

    /// The model `index` of the generation chosen: shown at once, kept by its command.
    fn choose_model(&mut self, index: usize) {
        self.inputs.model_chosen = index;
        self.set_field("model".to_owned(), index.to_string(), None);
    }

    /// What the library at `place` looks at, changed by a gesture: shown at once, its kind and
    /// its template kept by their commands.
    fn take_library(&mut self, place: crate::ui::LibraryPlace) {
        let (rank, name) = panels::library_rank(place);
        let shown = panels::LibraryChoice::of(self.inputs.library_at(place));
        let kept = self.session.editor.kept().fields.libraries[rank];
        let kind_moved = (shown.kind, shown.recent) != (kept.kind, kept.recent);
        if kind_moved {
            let kind = if shown.recent {
                panels::RECENT_WORD.to_owned()
            } else {
                shown.kind.to_string()
            };
            self.set_field(format!("library.{name}.kind"), kind, None);
        }
        if kind_moved || shown.template != kept.template {
            let template = panels::rank_words(shown.template, panels::NONE_WORD);
            self.set_field(format!("library.{name}.template"), template, None);
        }
    }

    /// The panels show the values of their fields kept, after the commands of the boundary.
    fn follow_fields(&mut self) {
        let fields = &self.session.editor.kept().fields;
        let inputs = &mut self.inputs;
        let axes_moved = inputs.held_axes != fields.held_axes;
        let mut moved = axes_moved
            || inputs.list_chosen != fields.lists
            || inputs.asset_chosen != fields.assets
            || inputs.model_chosen != fields.model;
        inputs.list_chosen = fields.lists;
        inputs.asset_chosen = fields.assets;
        inputs.model_chosen = fields.model;
        if axes_moved {
            inputs.held_axes.clone_from(&fields.held_axes);
        }
        if inputs.shelves.shown() != fields.palette {
            inputs.shelves.show(fields.palette);
            moved = true;
        }
        // The search of the palette, which a command may write too.
        if let Some(place) = crate::ui::search_of(PanelId::Palette)
            && let Some(words) = self.session.editor.kept().filters.get(usize::from(place))
            && inputs.shelves.query() != words
        {
            inputs.shelves.set_query(words);
            moved = true;
        }
        for place in [
            crate::ui::LibraryPlace::Band,
            crate::ui::LibraryPlace::Start,
        ] {
            let kept = fields.libraries[panels::library_rank(place).0];
            moved |= kept.show_in(inputs.library_at_mut(place));
        }
        for (place, index, words) in &fields.forms {
            let (form_fields, count) = panels::form_fields(*place, self.language);
            let Some(form) = inputs.forms.get_mut(usize::from(*place)) else {
                continue;
            };
            let value = form_fields[..count]
                .get(*index)
                .and_then(|field| panels::form_value(field.kind, words));
            // The field still being given keeps what is typed in it (it is kept once final);
            // another shows what is kept, drawn again only when it took it.
            if let Some(value) = value
                && form.editing() != Some(*index)
                && form.value(*index) != Some(value)
            {
                form.set(*index, value);
                moved |= form.value(*index) == Some(value);
            }
        }
        if moved {
            self.layer_stale = true;
            self.woken = true;
        }
    }

    /// What the field of a file of place `place` meant: a file of example chosen is kept.
    fn take_asset(&mut self, place: u8, intent: widgets::AssetIntent) {
        match intent {
            widgets::AssetIntent::Chosen(index) => {
                if let Some(chosen) = self.inputs.asset_chosen.get_mut(usize::from(place)) {
                    *chosen = Some(index);
                }
                // Shown at once, kept by its command.
                self.set_field(format!("asset.{place}"), index.to_string(), None);
            }
            // « Parcourir… »: the system's box of files.
            widgets::AssetIntent::Browse => self.file_asked = true,
            _ => {}
        }
    }

    /// Opens, moves or hides the surface as the controls ask now. Each turn of the loop, so that
    /// a change of a control is followed at once.
    fn follow_surfaces(&mut self, turn: &LoopTurn<'_>) -> Result<(), String> {
        let main = main_marker()?;
        // A control of a panel in a window of its own opens its list from that window, where it
        // lies, at its density: its places and its density stand in the main window's while the
        // list is asked.
        let from = self
            .surface_from
            .and_then(|panel| self.detached.iter().position(|one| one.panel == panel));
        let (mut asked, mut floating) = self.standing_in(from, |running| {
            (running.surface_asked(), running.inputs.look.floating)
        });
        let apart = from.filter(|_| asked.as_ref().is_some_and(|(owner, ..)| owner.in_panel()));
        if apart.is_none() && from.is_some() && asked.is_some() {
            // Not a control of the panel: asked again of the main window, at its density.
            (asked, floating) = (self.surface_asked(), self.inputs.look.floating);
        }
        let from_settings = matches!(asked, Some((_, _, true)));
        let asked = asked.map(|(owner, surface, _)| (owner, surface));
        let of_project = asked.is_some_and(|(owner, _)| owner == Owner::ProjectLine);
        let of_window = self.project_line_menu().map(|(index, ..)| index);
        let opener = of_window
            .filter(|_| of_project)
            .map(|index| &self.windows[index].pane.window)
            .or_else(|| apart.map(|index| &self.detached[index].pane.window))
            .unwrap_or_else(|| opener_of(&self.window, self.settings_pane.as_ref(), from_settings));
        self.surface
            .follow((turn, &mut self.gpu, main), (opener, &floating), asked)?;
        self.surface.request(&self.gpu);
        // The submenu open from a line of the list, from the same window, at its density, at the
        // right of the list where it was placed.
        let sub = self.standing_in(apart, |running| {
            match (running.surface.owner(), running.surface.placed()) {
                (Some(owner), Some(list)) => running
                    .sub_asked(owner, list)
                    .map(|surface| (owner, surface)),
                _ => None,
            }
        });
        let opener = apart
            .map(|index| &self.detached[index].pane.window)
            .unwrap_or_else(|| opener_of(&self.window, self.settings_pane.as_ref(), from_settings));
        self.sub_surface
            .follow((turn, &mut self.gpu, main), (opener, &floating), sub)?;
        self.sub_surface.request(&self.gpu);
        // The bubble of help of the control under the pointer, once it has rested there; while a
        // list or a menu is open over the content, only that of the line of a menu under the
        // pointer that has one.
        let now = self.now_ms();
        let mut tooltip = std::mem::replace(&mut self.tooltip, widgets::Tooltip::ASIDE);
        // Who draws the bubbles (`editor.tooltip.host`): the editor, or the system.
        let host = self.session.settings.followed().tooltip.now().host;
        let served = self
            .system_tips
            .served(self.quiet, own_header::service().as_deref());
        let of_controls = tip_drawer(host, false, served);
        self.system_tips.asked = None;
        // A window of the editor under the pointer says its own, beside it.
        let window_tip = (of_controls != TipDrawer::Nobody)
            .then(|| {
                let menu = self.project_line_tip();
                menu.or_else(|| {
                    self.windows.iter().enumerate().find_map(|(index, window)| {
                        let (anchor, tip) = window.tip((&self.text, &self.inputs.look))?;
                        Some((index, anchor, widgets::Placement::Bottom, tip))
                    })
                })
            })
            .flatten();
        if let Some((index, anchor, placement, tip)) = window_tip {
            tooltip.follow(Some(anchor), now);
            let shown = if of_controls == TipDrawer::System {
                tooltip.say(&tip);
                let window = self.windows[index].pane.window.id();
                let in_menu = self.surface.id().zip(self.surface.within(anchor));
                let in_menu = in_menu.filter(|_| placement == widgets::Placement::Right);
                self.system_tips.asked = Some(in_menu.unwrap_or((window, anchor)));
                None
            } else if tooltip.shown(now, &self.inputs.look) {
                tooltip.say(&tip);
                tooltip.surface(now, (&self.text, &self.inputs.look), placement)
            } else {
                None
            };
            self.tooltip = tooltip;
            let opener = &self.windows[index].pane.window;
            let floating = self.inputs.look.floating;
            self.tip_surface.follow(
                (turn, &mut self.gpu, main),
                (opener, &floating),
                shown.map(|surface| (Owner::Tip, surface)),
            )?;
            self.tip_surface.request(&self.gpu);
            return Ok(());
        }
        // The pointer over the window of its own of a panel: the bubble of its control there,
        // beside it, at its density, its places and its density standing in the main window's for
        // that time.
        let over = self
            .detached
            .iter()
            .position(|one| one.pane.cursor.is_some());
        let (shown, floating, by_system) = self.standing_in(over, |running| {
            let from_menu = running.surface.owner() == Some(Owner::SceneMenu);
            let asked = match running.surface.owner() {
                None => tip_asked(running.tip_sources()),
                Some(Owner::SceneMenu) => running.scene_menu_tip(),
                Some(_) => None,
            };
            let over_readout = running.ui.hovered == Some(Hit::Readout)
                && running.surface.owner().is_none()
                && !running
                    .settings_pane
                    .as_ref()
                    .is_some_and(|pane| pane.cursor.is_some());
            let drawer = tip_drawer(host, over_readout, served);
            let asked = asked.filter(|_| drawer != TipDrawer::Nobody);
            tooltip.follow(asked.map(|(anchor, ..)| anchor), now);
            let look = &running.inputs.look;
            if drawer == TipDrawer::System {
                let by_system = asked.map(|(anchor, _, tip, in_settings)| {
                    tooltip.say(&tip);
                    (anchor, from_menu, in_settings)
                });
                return (None, look.floating, by_system);
            }
            let shown = asked.and_then(|(_, placement, tip, in_settings)| {
                if !tooltip.shown(now, look) {
                    return None;
                }
                tooltip.say(&tip);
                let surface = tooltip.surface(now, (&running.text, look), placement)?;
                Some(((Owner::Tip, surface), in_settings))
            });
            (shown, look.floating, None)
        });
        self.tooltip = tooltip;
        let in_settings = shown.is_some_and(|(_, in_settings)| in_settings)
            || by_system.is_some_and(|(.., in_settings)| in_settings);
        let opener = over
            .map(|index| &self.detached[index].pane.window)
            .unwrap_or_else(|| opener_of(&self.window, self.settings_pane.as_ref(), in_settings));
        self.system_tips.asked = by_system.and_then(|(anchor, from_menu, _)| {
            if from_menu {
                return Some((self.surface.id()?, self.surface.within(anchor)?));
            }
            Some((opener.id(), anchor))
        });
        self.tip_surface.follow(
            (turn, &mut self.gpu, main),
            (opener, &floating),
            shown.map(|(asked, _)| asked),
        )?;
        self.tip_surface.request(&self.gpu);
        Ok(())
    }

    /// How far the mouse may move between the press and the release of a click, in pixels
    /// (`editor.click.slop_px`).
    fn click_slop(&self) -> f64 {
        self.session.settings.followed().click.now().slop_px
    }

    /// The points of a smooth scroll that make a line of the wheel
    /// (`editor.wheel.points_per_step`).
    fn wheel_points(&self) -> f64 {
        self.session.settings.followed().wheel.now().points_per_step
    }

    /// The clock the controls read: the milliseconds since the opening.
    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// When the bubble of help waiting is due to show, if one waits: the loop wakes then.
    fn tip_due(&self) -> Option<Instant> {
        if self.system_tips.asked.is_some() {
            // The system counts its own delay.
            return None;
        }
        let due = self.tooltip.due(&self.inputs.look)?;
        (due > self.now_ms()).then(|| self.started + Duration::from_millis(due))
    }

    /// Asks the system the bubble it draws, its window named by `known` for the module; whether it could
    /// not be asked, and the editor draws it from its next turn.
    fn serve_system_tip(&mut self, known: impl FnOnce(NativeWindowId) -> Option<WindowId>) -> bool {
        self.system_tips
            .serve(own_header::service, &self.tooltip, known)
    }

    /// Draws the bubble of help shown into its window, at the density of the window it opened
    /// from.
    fn draw_tip(&mut self) -> Result<(), String> {
        let main = main_marker()?;
        let from = self.apart_rank(self.tip_surface.opener());
        self.standing_in(from, |running| {
            let (text, look, tooltip) = (&running.text, &running.inputs.look, &running.tooltip);
            running
                .tip_surface
                .draw((&mut running.gpu, main, look), |canvas, size| {
                    tooltip.draw_surface(canvas, (text, look), size);
                })
        })
    }

    /// What the list of `owner` lying at `list` (in the pixels of the window that opened it)
    /// opens from one of its lines, if a submenu is open: the lists that hold submenus are those
    /// of the bars of tools over the view, and the menu of a panel (its places).
    fn sub_asked(&mut self, owner: Owner, list: Rect) -> Option<widgets::Surface> {
        let setup = (&self.text, &self.inputs.look);
        if owner == Owner::PanelMenu {
            let (panel, places) = self.panel_places()?;
            let lines = self.panel_lines(panel, &places);
            return self
                .inputs
                .panel_menu
                .sub_surface(setup, &widgets::Entries(&lines), list);
        }
        let Owner::Tools(bar) = owner else {
            return None;
        };
        let state = (view_tools::Held::of(&self.session.editor), self.language);
        self.tools
            .surface(bar, (widgets::Level::Sub, list), setup, state)
    }

    /// The host of the surface of `level`: the list, or the submenu open from it.
    fn host(&mut self, level: widgets::Level) -> &mut SurfaceHost {
        host_of(level, &mut self.surface, &mut self.sub_surface)
    }

    /// Gives the focus back to the window that opened the surface of `level`, which a click on
    /// the surface took from it.
    fn give_focus_back(&mut self, level: widgets::Level) {
        if let Some(opener) = self.host(level).opener()
            && let Some(window) = self.window_of(opener)
        {
            window.focus_window();
        }
    }

    /// The window of the editor `id` that may open a surface: the main one, the window of
    /// settings, the picker of a colour, another window of the editor.
    fn window_of(&self, id: NativeWindowId) -> Option<&SystemWindow> {
        match self.route(id) {
            Route::Main => Some(&self.window),
            Route::Settings => self.settings_pane.as_ref().map(|pane| &pane.window),
            Route::Picker => self.picker.as_ref().map(|picker| &picker.pane.window),
            Route::Window(index) => self.windows.get(index).map(|window| &window.pane.window),
            Route::Panel(panel) => self
                .detached
                .iter()
                .find(|one| one.panel == panel)
                .map(|one| &one.pane.window),
            Route::Surface(_) | Route::Bubble | Route::Unknown => None,
        }
    }

    /// Whether a pass of the pointer over the main window plays its controls (lights them, opens
    /// the menu of a button it crosses): only while the window or a surface it opened has the
    /// focus, or a press holds the pointer, as the controls of a desktop do; a window not in front
    /// takes a click first.
    fn hover_plays(&self) -> bool {
        // An event of the window of a panel of its own: that window's focus counts.
        let focused = match self.apart {
            Some(panel) => self
                .detached
                .iter()
                .any(|one| one.panel == panel && one.pane.window.has_focus()),
            None => self.window.has_focus(),
        };
        focused
            || surfaces_hold_focus(self.surface.has_focus(), self.sub_surface.has_focus())
            || self.drag.is_some()
            || self.button_down
    }

    /// The rank of the window apart the surface of `level` opened from: the density its control
    /// is played and drawn at.
    fn opener_rank(&mut self, level: widgets::Level) -> Option<usize> {
        let opener = self.host(level).opener();
        self.apart_rank(opener)
    }

    /// Gives `event`, in the pixels of the surface of `level` open, to the control that opened
    /// it, at the density of the window it opened from, and plays what it asks.
    fn give_surface(&mut self, level: widgets::Level, event: widgets::Event<'_>) {
        let from = self.opener_rank(level);
        self.standing_in(from, |running| running.play_surface(level, event));
    }

    /// Gives `event` to the control that opened the surface of `level`, at the density standing.
    fn play_surface(&mut self, level: widgets::Level, event: widgets::Event<'_>) {
        // The clock first: a submenu the pointer asks waits from now, a menu the pointer left
        // closes from now.
        self.clock_menus();
        let host = self.host(level);
        let (size, owner, host_placed) = (host.size(), host.owner(), host.placed());
        // A menu of a button hears where the pointer is over the window of its surface, in the
        // pixels of the main window: it stays while the pointer is on it or on its way to it.
        if let (Some(owner), widgets::Event::Move(point, _), Some(placed)) =
            (owner, event, host_placed)
        {
            let at = (point.0 + placed.x as f32, point.1 + placed.y as f32);
            let grace = self.inputs.look.menu_grace;
            self.visit_menus(Some(owner), &mut |menu| {
                if menu.is_open() {
                    menu.pointer_on_surface((level, placed), Some(at), grace);
                }
            });
        }
        let setup = (&self.text, &self.inputs.look);
        match owner {
            Some(Owner::Settings) => {
                let intent = self
                    .config
                    .as_mut()
                    .map(|config| config.event_surface(event, setup.1, size));
                if let Some(pane) = self.settings_pane.as_mut() {
                    pane.stale = true;
                }
                if let Some(intent) = intent {
                    self.play_settings(intent, Source::Button);
                }
            }
            Some(Owner::List(place)) => {
                let (words, count, chosen) = self.list_choices(place);
                let look = self.inputs.look;
                let intent = match self.inputs.lists.get_mut(usize::from(place)) {
                    Some(select) => {
                        select.event_surface(event, &look, (&words[..count], chosen), size)
                    }
                    None => Intent::None,
                };
                if let Intent::Chosen(now) = intent {
                    self.choose_in_list(place, now);
                }
                self.layer_stale = true;
            }
            Some(Owner::Model) => {
                let look = self.inputs.look;
                let intent = self.inputs.model.event_surface(
                    event,
                    (&self.text, &look),
                    &panels::SampleModels,
                    size,
                );
                if let widgets::ModelIntent::Chosen(index) = intent {
                    self.choose_model(index);
                }
                self.layer_stale = true;
            }
            Some(Owner::Asset(place)) => {
                let look = self.inputs.look;
                let files = crate::sample_data::ASSET_FILES
                    .get(usize::from(place))
                    .copied()
                    .unwrap_or(&[]);
                let intent = match self.inputs.assets.get_mut(usize::from(place)) {
                    Some(field) => field.event_surface(event, (&self.text, &look), files, size),
                    None => widgets::AssetIntent::None,
                };
                self.take_asset(place, intent);
                self.layer_stale = true;
            }
            Some(Owner::Tools(bar)) => {
                let state = (view_tools::Held::of(&self.session.editor), self.language);
                let look = self.inputs.look;
                let ask = self
                    .tools
                    .event_surface(bar, (level, event), &look, (state, size));
                self.overlays_stale = true;
                self.play_tools(ask);
            }
            Some(Owner::Project) => {
                let lines = shell::project_lines(
                    self.language,
                    &self.project.name,
                    self.session.projects_known(),
                );
                let look = self.inputs.look;
                let at = (level, event);
                let intent = self.inputs.project_menu.event_surface(
                    at,
                    &look,
                    &widgets::Entries(&lines),
                    size,
                );
                self.take_project(intent);
            }
            Some(Owner::SceneMenu) => {
                let state = self.scene_state();
                let lines = crate::scene_menu::lines(self.language, state, &self.session.shortcuts);
                let look = self.inputs.look;
                let intent = self.inputs.scene_menu.event_surface(
                    (level, event),
                    &look,
                    &widgets::Entries(&lines),
                    size,
                );
                self.take_scene_menu(intent);
            }
            Some(Owner::ProjectLine) => {
                let at = self.project_line_menu().map(|(index, ..)| index);
                let window = at.and_then(|index| self.windows.get_mut(index));
                let asked =
                    window.and_then(|window| window.event_menu(event, (&self.inputs.look, size)));
                self.play_asked(asked);
            }
            Some(Owner::PanelMenu) => {
                let Some((panel, places)) = self.panel_places() else {
                    return;
                };
                let lines = self.panel_lines(panel, &places);
                let look = self.inputs.look;
                let intent = self.inputs.panel_menu.event_surface(
                    (level, event),
                    &look,
                    &widgets::Entries(&lines),
                    size,
                );
                self.take_panel_menu(intent);
            }
            Some(Owner::Bar(place)) => {
                let rect = self.ui.rect_of(Hit::Bar(place)).unwrap_or_default();
                let kept = self.bar_setup(place);
                let look = self.inputs.look;
                let intent = self.inputs.bars.get_mut(usize::from(place)).map_or(
                    widgets::BarIntent::None,
                    |bar| {
                        bar.event_surface(
                            event,
                            (&self.text, &look),
                            (rect, kept.lay),
                            (&kept.view(), &kept.words),
                            size,
                        )
                    },
                );
                self.take_bar(place, intent);
                self.layer_stale = true;
            }
            Some(Owner::LogBar) => {
                let values = panels::log_values(self.language);
                let facets = panels::log_facets(self.language, &values, &self.session.editor);
                let words = panels::log_words(self.language);
                let look = self.inputs.look;
                let intent =
                    self.inputs
                        .log_bar
                        .event_surface(event, &look, (&facets, &words), size);
                self.take_log_bar(intent);
                self.layer_stale = true;
            }
            Some(Owner::Shelves) => {
                let catalog = panels::Palette::new(self.language, &self.session.editor);
                let all = Label::PlaceCategory.text(self.language);
                let look = self.inputs.look;
                let intent = self
                    .inputs
                    .shelves
                    .event_surface(event, &look, (&catalog, all), size);
                self.take_shelf(intent);
            }
            Some(Owner::Tabs) => {
                let look = self.inputs.look;
                let ask = self.inputs.documents.event_surface(event, &look, size);
                self.take_documents(ask);
            }
            Some(Owner::ProjectTabs) => {
                let look = self.inputs.look;
                let ask = self.inputs.project_tabs.event_surface(event, &look, size);
                self.take_strip(ask);
            }
            Some(Owner::Status(place)) => {
                let look = self.inputs.look;
                let (_, count) = self.status_lines(place);
                if let Some(flyout) = self.inputs.status.get_mut(usize::from(place))
                    && let Intent::Chosen(_) = flyout.event_surface(event, &look, count, size)
                {
                    // A line taken: the engine has nothing to show of it yet; the flyout closes.
                    flyout.close();
                }
                if self
                    .inputs
                    .status
                    .get(usize::from(place))
                    .is_some_and(|flyout| !flyout.is_open())
                {
                    self.focus = None;
                }
            }
            // The bubble of help takes no input: the pointer goes through it.
            Some(Owner::Tip) | None => {}
        }
        // A list and its submenu follow each other: the line lit in the list opens the submenu.
        self.surface.touch();
        self.sub_surface.touch();
        self.woken = true;
        // The pointer as the line under it says, after what the event changed.
        if let Some(at) = self.host(level).pane_mut().and_then(|pane| pane.cursor) {
            let shape = self.surface_cursor(level, point_of(at));
            if let Some(pane) = self.host(level).pane_mut() {
                pane.follow_pointer(shape);
            }
        }
    }

    /// What the pointer looks like at `point` of the surface of `level` open, as the control
    /// that opened it says: the hand over a line of a list, not allowed over a line greyed, the
    /// bar of text over a search; the arrow over the lines of the flyout of the status bar,
    /// which are read, not chosen.
    fn surface_cursor(&mut self, level: widgets::Level, point: (f32, f32)) -> widgets::Cursor {
        let host = self.host(level);
        let (size, owner) = (host.size(), host.owner());
        let at = (size, point);
        let look = self.inputs.look;
        let setup = (&self.text, &look);
        match owner {
            Some(Owner::Settings) => self
                .config
                .as_ref()
                .map_or(widgets::Cursor::Default, |config| {
                    config.surface_cursor(&look, at)
                }),
            Some(Owner::List(place)) => {
                let (words, count, chosen) = self.list_choices(place);
                self.inputs
                    .lists
                    .get(usize::from(place))
                    .map_or(widgets::Cursor::Default, |select| {
                        select.surface_cursor(&look, (&words[..count], chosen), at)
                    })
            }
            Some(Owner::Model) => {
                self.inputs
                    .model
                    .surface_cursor(&look, &panels::SampleModels, at)
            }
            Some(Owner::Asset(place)) => {
                let files = crate::sample_data::ASSET_FILES
                    .get(usize::from(place))
                    .copied()
                    .unwrap_or(&[]);
                self.inputs
                    .assets
                    .get(usize::from(place))
                    .map_or(widgets::Cursor::Default, |field| {
                        field.surface_cursor(&look, files, at)
                    })
            }
            Some(Owner::Tools(bar)) => {
                let state = (view_tools::Held::of(&self.session.editor), self.language);
                self.tools.surface_cursor(bar, (level, &look), state, at)
            }
            Some(Owner::Project) => {
                let lines = shell::project_lines(
                    self.language,
                    &self.project.name,
                    self.session.projects_known(),
                );
                self.inputs.project_menu.surface_cursor(
                    (level, &look),
                    &widgets::Entries(&lines),
                    at,
                )
            }
            Some(Owner::SceneMenu) => {
                let lines = self.scene_lines();
                self.inputs
                    .scene_menu
                    .cursor_at((level, &look), &widgets::Entries(&lines), at)
            }
            Some(Owner::ProjectLine) => self
                .project_line_menu()
                .map_or(widgets::Cursor::Default, |(_, menu, lines)| {
                    menu.cursor_at((level, &look), &widgets::Entries(&lines), at)
                }),
            Some(Owner::PanelMenu) => match self.panel_places() {
                Some((panel, places)) => {
                    let lines = self.panel_lines(panel, &places);
                    self.inputs
                        .panel_menu
                        .cursor_at((level, &look), &widgets::Entries(&lines), at)
                }
                None => widgets::Cursor::Default,
            },
            Some(Owner::Bar(place)) => {
                let rect = self.ui.rect_of(Hit::Bar(place)).unwrap_or_default();
                let kept = self.bar_setup(place);
                self.inputs
                    .bars
                    .get(usize::from(place))
                    .map_or(widgets::Cursor::Default, |bar| {
                        bar.surface_cursor(setup, (rect, kept.lay), (&kept.view(), &kept.words), at)
                    })
            }
            Some(Owner::LogBar) => {
                let values = panels::log_values(self.language);
                let facets = panels::log_facets(self.language, &values, &self.session.editor);
                let words = panels::log_words(self.language);
                self.inputs
                    .log_bar
                    .surface_cursor(&look, (&facets, &words), at)
            }
            Some(Owner::Shelves) => {
                let catalog = panels::Palette::new(self.language, &self.session.editor);
                let all = Label::PlaceCategory.text(self.language);
                self.inputs
                    .shelves
                    .surface_cursor(&look, (&catalog, all), at)
            }
            Some(Owner::Tabs) => self.inputs.documents.surface_cursor(&look, at),
            Some(Owner::ProjectTabs) => self.inputs.project_tabs.surface_cursor(&look, at),
            Some(Owner::Status(_)) => widgets::StatusFlyout::cursor(),
            Some(Owner::Tip) | None => widgets::Cursor::Default,
        }
    }

    /// Draws the surface of `level` open, if one is, by the control that opened it, at the
    /// density of the window it opened from; then presents it.
    fn draw_surface(&mut self, level: widgets::Level) -> Result<(), String> {
        let from = self.opener_rank(level);
        self.standing_in(from, |running| running.paint_surface(level))
    }

    /// Draws the surface of `level` open at the density standing, and presents it.
    fn paint_surface(&mut self, level: widgets::Level) -> Result<(), String> {
        let main = main_marker()?;
        let look = self.inputs.look;
        let setup = (&self.text, &self.inputs.look);
        match host_of(level, &mut self.surface, &mut self.sub_surface).owner() {
            Some(Owner::Settings) => {
                let Some(config) = self.config.as_mut() else {
                    return Ok(());
                };
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        config.draw_surface(canvas, setup, size);
                    },
                )
            }
            Some(Owner::List(place)) => {
                let (words, count, chosen) = self.list_choices(place);
                let Some(select) = self.inputs.lists.get(usize::from(place)) else {
                    return Ok(());
                };
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        select.draw_surface(canvas, setup, (&words[..count], chosen), size);
                    },
                )
            }
            Some(Owner::Model) => {
                let placeholder = Label::Search.text(self.language);
                let model = &mut self.inputs.model;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        model.draw_surface(canvas, setup, &panels::SampleModels, placeholder, size);
                    },
                )
            }
            Some(Owner::Asset(place)) => {
                let files = crate::sample_data::ASSET_FILES
                    .get(usize::from(place))
                    .copied()
                    .unwrap_or(&[]);
                let Some(field) = self.inputs.assets.get_mut(usize::from(place)) else {
                    return Ok(());
                };
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        field.draw_surface(canvas, setup, files, size);
                    },
                )
            }
            Some(Owner::Tools(bar)) => {
                let state = (view_tools::Held::of(&self.session.editor), self.language);
                let tools = &mut self.tools;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        tools.draw_surface(bar, (level, canvas), setup, (state, size));
                    },
                )
            }
            Some(Owner::Project) => {
                let lines = shell::project_lines(
                    self.language,
                    &self.project.name,
                    self.session.projects_known(),
                );
                let menu = &self.inputs.project_menu;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        menu.draw_surface((level, canvas), setup, &widgets::Entries(&lines), size);
                    },
                )
            }
            Some(Owner::SceneMenu) => {
                let state = self.scene_state();
                let lines = crate::scene_menu::lines(self.language, state, &self.session.shortcuts);
                let menu = &self.inputs.scene_menu;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        menu.draw_surface((level, canvas), setup, &widgets::Entries(&lines), size);
                    },
                )
            }
            Some(Owner::ProjectLine) => {
                let Some((_, menu, lines)) = self.project_line_menu() else {
                    return Ok(());
                };
                let menu = *menu;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        menu.draw_surface((level, canvas), setup, &widgets::Entries(&lines), size);
                    },
                )
            }
            Some(Owner::PanelMenu) => {
                let Some((panel, places)) = self.panel_places() else {
                    return Ok(());
                };
                let lines = self.panel_lines(panel, &places);
                let menu = &self.inputs.panel_menu;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        menu.draw_surface((level, canvas), setup, &widgets::Entries(&lines), size);
                    },
                )
            }
            Some(Owner::Bar(place)) => {
                let rect = self.ui.rect_of(Hit::Bar(place)).unwrap_or_default();
                let kept = self.bar_setup(place);
                let Some(bar) = self.inputs.bars.get(usize::from(place)) else {
                    return Ok(());
                };
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        bar.draw_surface(
                            canvas,
                            setup,
                            (rect, kept.lay),
                            (&kept.view(), &kept.words),
                            size,
                        );
                    },
                )
            }
            Some(Owner::LogBar) => {
                let values = panels::log_values(self.language);
                let facets = panels::log_facets(self.language, &values, &self.session.editor);
                let words = panels::log_words(self.language);
                let bar = &self.inputs.log_bar;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        bar.draw_surface(canvas, setup, (&facets, &words), size);
                    },
                )
            }
            Some(Owner::Shelves) => {
                let catalog = panels::Palette::new(self.language, &self.session.editor);
                let all = Label::PlaceCategory.text(self.language);
                let shelves = &self.inputs.shelves;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        shelves.draw_surface(canvas, setup, (&catalog, all), size);
                    },
                )
            }
            Some(Owner::Tabs) => {
                let documents = &self.inputs.documents;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        documents.draw_surface(canvas, setup, size);
                    },
                )
            }
            Some(Owner::ProjectTabs) => {
                let tabs = &self.inputs.project_tabs;
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    |canvas, size| {
                        tabs.draw_surface(canvas, setup, size);
                    },
                )
            }
            Some(Owner::Status(place)) => {
                let (lines, count) = status_lines(
                    place,
                    (
                        &self.log,
                        self.language,
                        (
                            self.session.editor.kept().log_levels,
                            self.session.editor.kept().log_topics,
                        ),
                    ),
                    (&self.session.samples, &self.inputs.list_chosen),
                );
                let Some(flyout) = self.inputs.status.get(usize::from(place)) else {
                    return Ok(());
                };
                host_of(level, &mut self.surface, &mut self.sub_surface).draw(
                    (&mut self.gpu, main, &look),
                    // Drawn once: the lines read from the log are moved in, never copied.
                    move |canvas, size| {
                        let mut lines = lines;
                        flyout.draw_surface(canvas, setup, (&mut lines, count), size);
                    },
                )
            }
            // The bubble of help is drawn by its own host ([`Running::draw_tip`]).
            Some(Owner::Tip) | None => Ok(()),
        }
    }

    /// What the bar of the collection of place `place` shows and says now.
    fn bar_setup(&self, place: u8) -> panels::BarSetup {
        panels::BarSetup::of(
            place,
            &self.inputs,
            self.session.editor.kept().descending,
            self.language,
        )
    }

    /// Where `part` of the bar of the collection of place `place` lies in the window, if the bar
    /// is drawn and shows it.
    fn bar_part(&self, place: u8, part: widgets::BarPart) -> Option<Rect> {
        let rect = self.ui.rect_of(Hit::Bar(place))?;
        let kept = self.bar_setup(place);
        widgets::BrowserBar::part_rect(
            (&self.text, &self.inputs.look),
            (rect, kept.lay),
            &kept.view(),
            part,
        )
    }

    /// Presses the button of the order of the bar of the collection of place `place`, where the
    /// bar lays it: its menu opens (the self-test, `--open`).
    fn open_bar_menu(&mut self, place: u8) -> Result<(), String> {
        let order = self
            .bar_part(place, widgets::BarPart::Order)
            .ok_or_else(|| format!("no order of the bar {place} drawn"))?;
        let point = order.middle();
        let mods = widgets::Mods::default();
        self.focus = Some(Hit::Bar(place));
        self.give_bar(place, widgets::Event::Down(point, mods));
        self.give_bar(place, widgets::Event::Up(point, mods));
        Ok(())
    }

    /// Gives `event` to the chooser of the project at `rect`: its menu opens in a window of its
    /// own as the pointer comes over it, or at a click; a line chosen plays its command. The focus
    /// goes back at the release when no menu was asked, so that the keys of the editor play again
    /// (a menu the pointer opened in passing takes none).
    fn give_project(&mut self, event: widgets::Event<'_>, rect: Rect) -> bool {
        let lines = shell::project_lines(
            self.language,
            &self.project.name,
            self.session.projects_known(),
        );
        let grace = self.inputs.look.menu_grace;
        let menu = &mut self.inputs.project_menu;
        let (was_asked, before) = (menu.asked(), *menu);
        let intent = menu.event_hover(event, rect, &widgets::Entries(&lines), grace);
        let (asked, changed) = (menu.asked(), *menu != before);
        // Drawn again only when what it shows changed: a pointer moving over it at rest repaints
        // nothing.
        if changed || intent != Intent::None {
            self.take_project(intent);
        }
        if !asked && matches!(event, widgets::Event::Up(..)) {
            self.focus = None;
        }
        was_asked || asked || event.is_pointer()
    }

    /// What the menu of the chooser of the project meant: a line chosen plays its command.
    fn take_project(&mut self, intent: Intent) {
        if let Intent::Chosen(line) = intent {
            if line == shell::PROJECT_OPEN_LINE {
                self.project_asked = true;
            } else if line == shell::PROJECT_CREATE_LINE {
                self.show_new_project(None);
            } else if let Some(action) = shell::project_action(line) {
                self.call(action, Source::Menu);
            } else if let Some(folder) = shell::project_chosen(line, self.session.projects_known())
            {
                self.open_another(folder.clone(), Source::Menu);
            }
        }
        self.layer_stale = true;
        self.woken = true;
    }

    /// The lines of the menu of a right click on a row of the tree, for the entity of its row: the
    /// line that hides it or shows it, the tick of the lock of its moves, the keys of the session.
    /// Where the menu or its surface changes while they are read, they are made from
    /// [`Self::scene_state`], borrowing only the shortcuts of the session.
    fn scene_lines(&self) -> [widgets::MenuEntry<'_>; crate::scene_menu::LINE_COUNT] {
        crate::scene_menu::lines(self.language, self.scene_state(), &self.session.shortcuts)
    }

    /// What the menu of a right click on a row of the tree shows of the entity of its row.
    fn scene_state(&self) -> crate::scene_menu::SceneState {
        let entity = self.inputs.scene_menu_for;
        crate::scene_menu::SceneState {
            shown: entity
                .and_then(|entity| self.tree_rows.shown(entity))
                .unwrap_or(true),
            locked: entity.is_some_and(|entity| {
                (0..crate::numbers::AXES).all(|axis| self.axis_held(entity, axis))
            }),
            refused: self.session.editor.edits_refused(),
        }
    }

    /// The bubble of the line of the menu of a right click on the tree under the pointer, if the
    /// pointer is over the menu and the line has one.
    fn scene_menu_tip(&self) -> Option<(Rect, widgets::Placement, widgets::Tip<'_>, bool)> {
        let placed = self.surface.placed()?;
        let pointer = self.surface.pointer()?;
        let lines = self.scene_lines();
        let size = self.surface.size();
        menu_line_tip(
            &self.inputs.scene_menu,
            &self.inputs.look,
            &lines,
            (placed, size, pointer),
        )
    }

    /// The bubble of the line under the pointer of the menu of a project, if it waits, with the rank of
    /// the window the menu opened from.
    fn project_line_tip(&self) -> Option<(usize, Rect, widgets::Placement, widgets::Tip<'static>)> {
        let (index, menu, lines) = self.project_line_menu()?;
        let at = (
            self.surface.placed()?,
            self.surface.size(),
            self.surface.pointer()?,
        );
        let (anchor, placement, tip, _) = menu_line_tip(menu, &self.inputs.look, &lines, at)?;
        Some((index, anchor, placement, tip))
    }

    /// A right click on the row `index` of the tree at `point`: the row of an entity is chosen
    /// unless it already is, and its menu opens under the pointer; the root and the room under
    /// the rows open none.
    fn open_scene_menu(&mut self, index: Option<usize>, point: (i64, i64)) {
        let Some(entity) = index.and_then(|index| self.tree_rows.entity(index)) else {
            return;
        };
        if !self.session.editor.kept().selection.holds(entity) {
            self.call(Action::Choose(entity), Source::Mouse);
        }
        self.inputs.scene_menu_for = Some(entity);
        self.inputs.scene_menu.open_at(point);
        self.woken = true;
    }

    /// The panel whose menu is open, and the places its « Move To » lists.
    fn panel_places(
        &self,
    ) -> Option<(
        PanelId,
        [widgets::MenuEntry<'static>; crate::session::ZONE_COUNT],
    )> {
        let panel = self
            .inputs
            .panel_menu_for
            .filter(|_| self.inputs.panel_menu.is_open())?;
        let places = crate::panel_menu::places(self.language, &self.session.editor, panel);
        Some((panel, places))
    }

    /// The lines of the menu of `panel`, « Move To » holding `places`.
    fn panel_lines<'a>(
        &self,
        panel: PanelId,
        places: &'a [widgets::MenuEntry<'static>; crate::session::ZONE_COUNT],
    ) -> [widgets::MenuEntry<'a>; crate::panel_menu::LINE_COUNT] {
        crate::panel_menu::lines(self.language, &self.session.editor, panel, places)
    }

    /// Opens the menu of `panel` under the point `at` of a right click.
    fn open_panel_menu(&mut self, panel: PanelId, at: (f64, f64)) {
        self.inputs.panel_menu_for = Some(panel);
        self.inputs.panel_menu.open_at((at.0 as i64, at.1 as i64));
        self.woken = true;
    }

    /// What the menu of a panel meant: a line chosen plays its command.
    fn take_panel_menu(&mut self, intent: Intent) {
        let panel = self.inputs.panel_menu_for;
        if !self.inputs.panel_menu.is_open() {
            self.inputs.panel_menu_for = None;
        }
        let editor = &self.session.editor;
        let asked = match (intent, panel) {
            (Intent::Chosen(line), Some(panel)) => {
                let frame = self.detach_frame(panel);
                crate::panel_menu::ask((editor, panel), line, None, frame)
            }
            (Intent::ChosenIn(line, place), Some(panel)) => {
                let frame = self.detach_frame(panel);
                crate::panel_menu::ask((editor, panel), line, Some(place), frame)
            }
            _ => None,
        };
        if let Some(action) = asked {
            self.call(action, Source::Menu);
        }
        self.layer_stale = true;
        self.woken = true;
    }

    /// What the menu of a right click on a row of the tree meant: a line chosen plays its command
    /// on the entity of its row.
    fn take_scene_menu(&mut self, intent: Intent) {
        let entity = self.inputs.scene_menu_for;
        if !self.inputs.scene_menu.is_open() {
            self.inputs.scene_menu_for = None;
        }
        let (Intent::Chosen(line), Some(entity)) = (intent, entity) else {
            return;
        };
        match crate::scene_menu::ask(line) {
            Some(crate::scene_menu::SceneAsk::Rename) => self.start_rename(entity),
            Some(crate::scene_menu::SceneAsk::Frame) => {
                self.call(Action::Frame(entity), Source::Menu);
            }
            Some(crate::scene_menu::SceneAsk::Show) => {
                let shown = self.tree_rows.shown(entity).unwrap_or(true);
                self.call(Action::Show(entity, !shown), Source::Menu);
            }
            Some(crate::scene_menu::SceneAsk::Remove) => self.call(Action::Remove, Source::Menu),
            None => {}
        }
        self.layer_stale = true;
        self.woken = true;
    }

    /// Shows the box of files of the system asked, if one was: the one place every box of files of
    /// a field is shown from (the folder of a project has its own, [`Self::follow_project_box`]),
    /// never waited for. It waits for the box open.
    fn follow_files(&mut self) {
        if !self.file_asked || self.system_box_open() {
            return;
        }
        self.file_asked = false;
        let title = Label::BrowseFile.text(self.language);
        self.picking = Some(Picking::Box(asks::files(&self.window, title)));
    }

    /// Reads the paths the box of files of the system answered, if it did.
    fn read_files(&mut self) {
        let answer = match self.picking.as_mut() {
            Some(Picking::Box(pending)) => pending.answer(),
            _ => None,
        };
        if let Some(chosen) = answer {
            self.take_files(chosen);
        }
    }

    /// The paths chosen in the box of files open (none: it was cancelled): the engine reads no
    /// file of a field yet, and the log says so.
    fn take_files(&mut self, chosen: Option<Vec<std::path::PathBuf>>) {
        if self.picking.take().is_none() {
            return;
        }
        self.woken = true;
        let Some(chosen) = chosen.filter(|paths| !paths.is_empty()) else {
            return;
        };
        let count = chosen.len().to_string();
        self.log.noted(
            [
                Label::BrowseFile.text(self.language),
                &count,
                Label::NotYet.text(self.language),
            ],
            (LogLevel::Error, LogTopic::Library),
        );
    }

    /// Gives `event` to the bar of the collection of place `place`, and plays what it means.
    fn give_bar(&mut self, place: u8, event: widgets::Event<'_>) {
        let Some(rect) = self.ui.rect_of(Hit::Bar(place)) else {
            return;
        };
        let kept = self.bar_setup(place);
        let look = self.inputs.look;
        let Some(bar) = self.inputs.bars.get_mut(usize::from(place)) else {
            return;
        };
        let (intent, changed) = bar.event_seen(
            event,
            (&self.text, &look),
            (rect, kept.lay),
            (&kept.view(), &kept.words),
        );
        self.take_bar(place, intent);
        // Drawn again only when what it shows changed: a pointer moving over it at rest repaints
        // nothing.
        if changed {
            self.stale_hit(Hit::Bar(place));
        }
    }

    /// What the bar of the collection of place `place` means: the search kept by its command;
    /// for the file browser, the order by its command, the view and the side of the tiles
    /// kept by the browser; for the tree of the scene, the order kept by its list.
    fn take_bar(&mut self, place: u8, intent: widgets::BarIntent) {
        let searched = panels::bar_panel(place);
        match intent {
            widgets::BarIntent::Searched => {
                let words = self
                    .inputs
                    .bars
                    .get(usize::from(place))
                    .map_or_else(String::new, |bar| bar.query().to_owned());
                if let Some(index) = crate::ui::search_of(searched) {
                    self.filter(index, words);
                }
            }
            widgets::BarIntent::Order(order) if place == panels::BAR_SCENE => {
                self.choose_in_list(panels::LIST_SCENE_ORDER, order);
            }
            widgets::BarIntent::Order(order) => {
                let descending = order == 1;
                if descending != self.session.editor.kept().descending {
                    self.call(Action::Sort(descending), Source::Button);
                }
            }
            // The way the files show, kept by its command; the browser shows it after.
            widgets::BarIntent::View(grid) => {
                // The side of the tiles not sent yet is the one kept with the view.
                let tile = self
                    .files_tile_to
                    .take()
                    .unwrap_or(self.session.editor.kept().files_tile);
                self.call(Action::FilesView(grid, tile), Source::Button);
            }
            // The tiles take the side at once; the command keeps it, one call an image, the last
            // side, as a handle between two zones.
            widgets::BarIntent::Tile(side) => {
                self.inputs.files_tile = Some(side);
                self.files_tile_to = Some(tile_points(side, self.scale(), &self.look_values));
                self.woken = true;
            }
            widgets::BarIntent::None => {}
        }
    }

    /// Gives `event` to the bar of the log, and plays what it means.
    fn give_log_bar(&mut self, event: widgets::Event<'_>) {
        let Some(rect) = self.ui.rect_of(Hit::LogBar) else {
            return;
        };
        let values = panels::log_values(self.language);
        let facets = panels::log_facets(self.language, &values, &self.session.editor);
        let words = panels::log_words(self.language);
        let look = self.inputs.look;
        let (intent, changed) =
            self.inputs
                .log_bar
                .event_seen(event, (&self.text, &look), rect, (&facets, &words));
        self.take_log_bar(intent);
        // Drawn again only when what it shows changed.
        if changed {
            self.stale_hit(Hit::LogBar);
        }
    }

    /// What the bar of the log means: the search kept by its command, a family of filters by the
    /// command of the filters of the log.
    fn take_log_bar(&mut self, intent: widgets::LogIntent) {
        let editor = &self.session.editor;
        match intent {
            widgets::LogIntent::Searched => {
                let words = self.inputs.log_bar.query().to_owned();
                if let Some(place) = crate::ui::search_of(PanelId::Log) {
                    self.filter(place, words);
                }
            }
            widgets::LogIntent::Filtered(family, chosen) => {
                let (levels, topics) = if family == 0 {
                    (chosen, editor.kept().log_topics)
                } else {
                    (editor.kept().log_levels, chosen)
                };
                self.call(Action::LogFilter(levels, topics), Source::Menu);
            }
            widgets::LogIntent::None => {}
        }
    }

    /// The button of a log whose filters keep nothing: every line shown again, its filters and
    /// its search cleared.
    fn show_all_log(&mut self) {
        self.call(Action::LogFilter(0, 0), Source::Button);
        self.inputs.log_bar.clear_search();
        if let Some(place) = crate::ui::search_of(PanelId::Log) {
            self.filter(place, String::new());
        }
        self.layer_stale = true;
    }

    /// Plays what a press in the bars of tools asked; the bars are drawn again with the view.
    fn play_tools(&mut self, ask: ToolAsk) {
        match ask {
            ToolAsk::Play(action) => self.call(action, Source::Button),
            // Kept from one opening to the next, where the window of the settings keeps it.
            ToolAsk::Profile(profile) => {
                let name = crate::settings::NavigationSettings::PROFILE_NAME.to_owned();
                self.apply_settings(&[(name, profile.rank().to_string())]);
            }
            ToolAsk::None => {}
        }
        self.woken = true;
    }

    /// Gives `event` to the bar of tools `bar`: a tool pressed plays its command; a list asked by
    /// a click keeps the focus (its keys, a press away closing it), else the focus goes back at
    /// the release, so that the keys of the editor play again (a list the pointer opened in
    /// passing takes none).
    fn give_tools(&mut self, bar: view_tools::Bar, event: widgets::Event<'_>) -> bool {
        let state = (view_tools::Held::of(&self.session.editor), self.language);
        let setup = (&self.text, &self.inputs.look);
        let was_asked = self.tools.asked(bar);
        let ask = self.tools.event(bar, event, setup, state);
        let asked = self.tools.asked(bar);
        self.overlays_stale = true;
        self.play_tools(ask);
        if !asked && matches!(event, widgets::Event::Up(..)) {
            self.focus = None;
        }
        // A key a list took (Escape that closes it) plays nothing else.
        was_asked || asked || event.is_pointer()
    }

    /// When a menu of a button waits for the clock next (a submenu to open, a menu the pointer
    /// left to close): the loop wakes then.
    fn follow_menu_due(&mut self) {
        let mut due = None;
        self.visit_menus(None, &mut |menu| {
            due = [due, menu.due()].into_iter().flatten().min();
        });
        self.menu_due = due.map(|due| self.started + Duration::from_millis(due));
    }

    /// Visits each menu of a button of the main window, or those of `only`: the bars of tools
    /// over the view, the bar of the log, the bars of the collections, the overflow of the tabs,
    /// the chooser of the project. The one place the window reaches them all: the clock, the
    /// pointer over the window of a surface, the one menu kept open.
    fn visit_menus(
        &mut self,
        only: Option<Owner>,
        visit: &mut dyn FnMut(&mut widgets::MenuButton),
    ) {
        let wanted = |owner: Owner| only.is_none_or(|only| only == owner);
        for bar in view_tools::Bar::ALL {
            if wanted(Owner::Tools(bar)) {
                // A bar over the view shows of its menus only whether each is open: drawn again
                // only when a visit opened or closed one, never for a visit that reads them.
                let mut opened_or_closed = false;
                self.tools.menus_mut(bar).for_each(|menu| {
                    let open = menu.is_open();
                    visit(menu);
                    opened_or_closed |= menu.is_open() != open;
                });
                self.overlays_stale |= opened_or_closed;
            }
        }
        if wanted(Owner::LogBar) {
            self.inputs.log_bar.menus_mut().for_each(&mut *visit);
        }
        for (place, bar) in (0..).zip(self.inputs.bars.iter_mut()) {
            if wanted(Owner::Bar(place)) {
                bar.menus_mut().for_each(&mut *visit);
            }
        }
        if wanted(Owner::Tabs) {
            visit(self.inputs.documents.menu_mut());
        }
        if wanted(Owner::ProjectTabs) {
            visit(self.inputs.project_tabs.menu_mut());
        }
        if wanted(Owner::Project) {
            visit(&mut self.inputs.project_menu);
        }
    }

    /// Gives the clock to each menu of a button, before an event of the pointer: a menu whose
    /// instant came closes, or opens the submenu the pointer rested on; one the pointer leaves
    /// closes from now.
    fn clock_menus(&mut self) {
        let now = self.now_ms();
        self.visit_menus(None, &mut |menu| {
            let _ = menu.tick(now);
        });
    }

    /// One menu of a button open at a time, as one surface shows it: the one opened last closes
    /// the others at once (one the keys walk stays, and the others close).
    fn one_menu(&mut self) {
        let mut one = widgets::OneMenu::default();
        self.visit_menus(None, &mut |menu| one.see(menu));
        self.visit_menus(None, &mut |menu| one.keep(menu));
    }

    /// The middle of the item `index` of the bar `bar`, where the bar lays it: where `--open` and
    /// the self-test press it.
    fn tool_point(&mut self, bar: view_tools::Bar, index: usize) -> Option<(f64, f64)> {
        self.tools.frame(bar)?;
        let state = (view_tools::Held::of(&self.session.editor), self.language);
        let setup = (&self.text, &self.inputs.look);
        let rect = self.tools.item_rect(bar, setup, state, index)?;
        Some(rect.centre())
    }

    /// Whether a window of the editor has the focus: the application is the active one. A list
    /// and its submenu count, each a window of its own: a click on a line of a submenu gives its
    /// window the focus, the main window losing it.
    fn active(&self) -> bool {
        self.window.has_focus()
            || surfaces_hold_focus(self.surface.has_focus(), self.sub_surface.has_focus())
            || self
                .picker
                .as_ref()
                .is_some_and(|picker| picker.pane.window.has_focus())
            || self
                .settings_pane
                .as_ref()
                .is_some_and(|pane| pane.window.has_focus())
            || self
                .windows
                .iter()
                .any(|window| window.pane.window.has_focus())
    }

    /// Gives up the drag on the scene under way, if one is ([`given_up_drag`]): its release then
    /// does nothing. Whether one was.
    fn give_up_scene_drag(&mut self) -> bool {
        let Some(put_back) = self.drag.and_then(given_up_drag) else {
            return false;
        };
        self.drag = None;
        self.pressed_at = None;
        self.woken = true;
        if let Some(put_back) = put_back {
            self.call(put_back, Source::Mouse);
        }
        true
    }

    /// The application is no longer the active one (another came in front, `docs/specs/
    /// docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, « Fermeture »): what a control opened over the content closes, as the menus
    /// of the application do; what was typed in a field stays.
    fn leave(&mut self) {
        // The moves of a gesture not yet played are played before it ends.
        self.play_gesture_moves();
        // A drag under way ends there, the button's release may never come: a handle lets go
        // where it is, an axis dragged puts its entity back, a control held is let go.
        self.give_up_scene_drag();
        match self.drag.take() {
            Some(Drag::Edge(edge)) => self.give_sash(edge, widgets::Event::FocusLost),
            // The pill of the debugging stays where it was carried.
            Some(Drag::Pill { .. }) => {
                self.drop_pill();
            }
            // An icon of a rail carried goes back where it was.
            Some(Drag::Camera(..) | Drag::Rail(..) | Drag::Axis(_) | Drag::Rectangle { .. })
            | None => {}
        }
        // A flight ends with it: the keys and the button may come up elsewhere. The walk too.
        self.ends_walk();
        self.flight.end();
        self.pressed_at = None;
        if std::mem::take(&mut self.button_down) && self.focus.is_some() {
            self.give_focused(widgets::Event::FocusLost);
        }
        match self.surface.owner() {
            Some(Owner::Settings) => {
                self.give_settings(widgets::Event::FocusLost);
            }
            Some(Owner::ProjectLine) => {
                if let Some((index, ..)) = self.project_line_menu() {
                    self.give_window(index, widgets::Event::FocusLost);
                }
            }
            Some(_) => {
                self.give_focused(widgets::Event::FocusLost);
                self.focus = None;
            }
            None => {}
        }
        self.layer_stale = true;
        self.woken = true;
    }

    /// What the bubble of help of the pointer is read from.
    fn tip_sources(&self) -> TipSources<'_> {
        TipSources {
            config: self.config.as_ref(),
            shortcuts: &self.session.shortcuts,
            over_settings: self
                .settings_pane
                .as_ref()
                .is_some_and(|pane| pane.cursor.is_some()),
            ui: &self.ui,
            zones: &self.zones,
            language: self.language,
            tool: self.tool_tip.map(|(bar, index, rect)| {
                let held = view_tools::Held::of(&self.session.editor);
                (self.tools.tip_of(bar, index, held), rect)
            }),
            log: self.log_tip(),
            bar: self.bar_tip(),
            scene: &self.texts.scene_tip,
            readout: &self.texts.readout.bubble,
            debug: &self.session.debug,
            // The notes searched only while the pointer is over the run of the layouts.
            layout: (self.ui.hovered == Some(Hit::CalibratorLayouts))
                .then(|| self.ui.rect_of(Hit::CalibratorLayouts))
                .flatten()
                .and_then(|run| self.inputs.calibrator.layout_tip(&self.inputs.look, run)),
            recent: self
                .ui
                .rect_of(Hit::LibraryTiles(crate::ui::LibraryPlace::Start))
                .and_then(|tiles| {
                    let side = crate::theme::px(crate::theme::chart().library_tile, self.scale());
                    self.inputs
                        .documents
                        .recent_tip((&self.text, &self.inputs.look), (tiles, side))
                }),
            categories: categories_under(&self.ui, &self.inputs.look, self.pointer.at()),
            waiting: self.waiting_thing(),
        }
    }

    /// The thing of the panel of things to place under the pointer that waits, greyed, while a
    /// world is being made, where it lies, and why: what its bubble says.
    fn waiting_thing(&self) -> Option<(Rect, Label)> {
        if self.ui.hovered != Some(Hit::Shelves) {
            return None;
        }
        let catalog = panels::Palette::new(self.language, &self.session.editor);
        let ((category, index), at) = self.inputs.shelves.greyed_under(&catalog)?;
        Some((at, catalog.waits(category, index)?))
    }

    /// The count of the tiles the library at `place` shows: its recent documents in front, theirs;
    /// else the templates of its kind chosen whose name holds its search (the centre's has none).
    fn library_count(&self, place: crate::ui::LibraryPlace) -> usize {
        let searched = panels::library_searched(&self.session, place);
        panels::library_tile_count(&self.inputs, place, (searched, self.language))
    }

    /// The search of the bar of a collection under the pointer, where it lies, and the place of
    /// its bar: none over its button that clears nor over its other parts, which have their own
    /// words.
    fn bar_tip(&self) -> Option<(Rect, u8)> {
        let at = self.pointer.at()?;
        let Some(Hit::Bar(place)) = self.ui.at(at) else {
            return None;
        };
        let rect = self.ui.rect_of(Hit::Bar(place))?;
        let kept = self.bar_setup(place);
        let search = self.inputs.bars.get(usize::from(place))?.search_tip_at(
            (&self.text, &self.inputs.look),
            (rect, kept.lay),
            (&kept.view(), point_of(at)),
        )?;
        Some((search, place))
    }

    /// The button of a filter of the journal under the pointer, and what it writes.
    fn log_tip(&self) -> Option<(Rect, &str)> {
        let at = self.pointer.at()?;
        if self.ui.at(at) != Some(Hit::LogBar) {
            return None;
        }
        let rect = self.ui.rect_of(Hit::LogBar)?;
        let point = point_of(at);
        self.inputs
            .log_bar
            .tip_at((&self.text, &self.inputs.look), rect, point)
    }

    /// Opens the windows of the editor the commands asked, closes those they closed, brings to
    /// the front those asked again, and shows in them what the commands changed.
    fn follow_windows(&mut self, turn: &LoopTurn<'_>) {
        for kind in WindowKind::ALL {
            let place = kind.rank();
            let asked = self.session.editor.kept().windows[place];
            let open = self.windows.iter().position(|window| window.kind() == kind);
            match (open, asked) {
                (None, true) => {
                    let opened = main_marker().and_then(|main| {
                        EditorWindow::open(
                            (turn, &mut self.gpu),
                            (&self.window, main),
                            (kind, self.language, self.zoom),
                            (
                                &self.project,
                                &self.session.editor.scene.name,
                                &self.proxy,
                                self.system.buttons,
                            ),
                            (&self.text, &self.inputs.look),
                        )
                    });
                    match opened {
                        Ok(window) => self.windows.push(window),
                        Err(message) => {
                            t3dd_base::say_error!("t3dd-editor: {message}");
                            // Not open: what is kept says so, by the command that closes it.
                            self.call(ways_out::closing_of(kind, self.alone), Source::Button);
                        }
                    }
                }
                (Some(index), false) => {
                    let window = self.windows.swap_remove(index);
                    self.close_over(window.pane.id());
                    let name = editor_windows::snapshot_name(kind);
                    self.session.editor.windows_said.close(name);
                    if let Err(message) = window.pane.close(&mut self.gpu) {
                        t3dd_base::say_error!("t3dd-editor: {message}");
                    }
                }
                (Some(index), true) => {
                    self.windows[index].follow(&self.session.editor.kept().modules)
                }
                (None, false) => {}
            }
            if std::mem::take(&mut self.session.editor.windows_front[place])
                && let Some(window) = self.windows.iter().find(|window| window.kind() == kind)
            {
                bring_front(&window.pane.window, self.quiet);
            }
        }
    }

    /// Where the window of `panel` detached opens, in points of the screens: where the panel
    /// stands in the main window, at its size; else a little inside the main window, at the size
    /// of such a window. Never smaller than the least it may be.
    fn detach_frame(&self, panel: PanelId) -> t3dd_math::Rect {
        let scale = self.window.scale_factor();
        let origin = self
            .window
            .inner_position()
            .map_or((0.0, 0.0), |at| at.points(scale));
        let points = |pixels: i64| pixels as f64 / scale;
        let chart = theme::chart();
        let (least, offset, size) = (
            self.panel_least(panel),
            chart.panel_window_offset,
            chart.panel_window,
        );
        let shown = self.zones.of(self.session.editor.kept().layout.zone(panel));
        let (x, y, width, height) = shown.map_or((offset.0, offset.1, size.0, size.1), |rect| {
            let (x, y) = (points(rect.x), points(rect.y));
            (x, y, points(rect.w), points(rect.h))
        });
        t3dd_math::Rect {
            left: origin.0 + x,
            top: origin.1 + y,
            width: width.max(least.0),
            height: height.max(least.1),
        }
    }

    /// Opens a window of the system of its own for each panel the layout detached, at its frame
    /// brought onto a screen plugged in; closes those attached since; moves and sizes one whose
    /// frame a command changed. Each is drawn again with the layer.
    fn follow_detached(&mut self, turn: &LoopTurn<'_>) {
        for panel in PanelId::ALL {
            let kept = self.session.editor.kept().layout.window(panel);
            // Without a project, no panel has anything to show.
            let asked = kept.filter(|_| !self.alone && !self.opens_on_none);
            let shown = self.detached.iter().position(|one| one.panel == panel);
            match (shown, asked) {
                (None, Some(frame)) => {
                    let screens: Vec<t3dd_math::Rect> = turn
                        .screens()
                        .iter()
                        .map(|screen| points_of(screen.position, screen.size, screen.scale))
                        .collect();
                    let frame = crate::layout::on_screens(
                        frame,
                        &screens,
                        theme::chart().panel_window_shown,
                    );
                    let least = self.panel_least(panel);
                    let kind = PaneKind::Window {
                        title: crate::command::panel_title(panel).text(self.language),
                        least: Some(least),
                        under: self.system.buttons,
                        over: true,
                    };
                    let place = Place::Screen(&self.window, (frame.left, frame.top));
                    let size = (frame.width, frame.height);
                    let opened = main_marker().and_then(|main| {
                        Pane::open((turn, &mut self.gpu), kind, place, size, main)
                    });
                    match opened {
                        Ok(pane) => {
                            // Opened by its outer corner, at the density of the main window.
                            lay_content(turn, &pane.window, frame, least);
                            let frame = KeptFrame::new(frame, pane.window.scale_factor());
                            // At the main window's density until it is first drawn at its own.
                            self.detached.push(Detached {
                                panel,
                                name: panel_window_name(panel),
                                pane,
                                ui: Ui::new(),
                                look: self.inputs.look,
                                screen: None,
                                frame,
                                items: String::new(),
                                cursor_last: None,
                            });
                        }
                        Err(message) => {
                            t3dd_base::say_error!("t3dd-editor: {message}");
                            self.call(Action::Panel(panel, false), Source::Button);
                        }
                    }
                }
                (Some(index), None) => {
                    let detached = self.detached.swap_remove(index);
                    self.close_over(detached.pane.id());
                    self.session.editor.windows_said.close(&detached.name);
                    if let Err(message) = detached.pane.close(&mut self.gpu) {
                        t3dd_base::say_error!("t3dd-editor: {message}");
                    }
                    self.forget_densities();
                }
                (Some(index), Some(frame)) => {
                    let least = self.panel_least(panel);
                    let detached = &mut self.detached[index];
                    if detached.frame.follow(frame) {
                        let window = &detached.pane.window;
                        lay_content(turn, window, frame, least);
                        detached.frame.laid(window.scale_factor());
                    }
                    detached.pane.stale = true;
                }
                (None, None) => {}
            }
        }
    }

    /// The window of `panel` was moved or resized by the person: its frame is kept by the
    /// command that moves the panel there, never again given to its window.
    fn detached_moved(&mut self, panel: PanelId) {
        let Some(detached) = self.detached.iter_mut().find(|one| one.panel == panel) else {
            return;
        };
        detached.pane.stale = true;
        let window = &detached.pane.window;
        let read = frame_of(window);
        if let Some(frame) = read.and_then(|read| detached.frame.moved(read, window.scale_factor()))
        {
            self.call(Action::PanelDetach(panel, frame), Source::Button);
        }
    }

    /// Draws `panel` into its window of its own at the density of the screen it lies on, by the
    /// one function that draws it in a zone of the main window, its places and its density
    /// standing in the main window's: the text at that density made ready when it is not the main
    /// window's (made once, kept while a window of its own draws at it); then presents it.
    fn draw_detached(&mut self, panel: PanelId) -> Result<(), String> {
        let Some(index) = self.detached.iter().position(|one| one.panel == panel) else {
            return Ok(());
        };
        let screen = self.detached[index].pane.window.scale_factor();
        self.detached[index].screen = Some(screen);
        self.densities.ready(&self.text, screen * self.zoom);
        let result = self.standing_in(Some(index), |running| {
            running.inputs.look = running.chart();
            running.paint_detached(index, panel)
        });
        self.forget_densities();
        result
    }

    /// Forgets the texts at a density no window of its own draws at any more.
    fn forget_densities(&mut self) {
        let detached = &self.detached;
        self.densities.forget(&self.text, |scale| {
            detached.iter().any(|one| one.look.scale == scale)
        });
    }

    /// Paints `panel` into its window of its own at `index`, its places and its density standing
    /// in the main window's: its frame, then the panel under its head; then presents it.
    fn paint_detached(&mut self, index: usize, panel: PanelId) -> Result<(), String> {
        let main = main_marker()?;
        let scale = self.scale();
        let framed = self.system.buttons;
        let Detached {
            pane, items, name, ..
        } = &mut self.detached[index];
        let ui = &mut self.ui;
        pane.begin(&mut self.gpu, main)?;
        ui.begin_under();
        let bounds = pane.bounds();
        let setup = (&self.text, &self.inputs.look);
        // Framed as every window other than the main one: the title of the panel centred on the
        // line of the buttons, the rule under the bar. A bar of its own the system draws over it
        // holds that title: the panel has the whole window.
        let title = crate::command::panel_title(panel).text(self.language);
        let said = self.session.editor.windows_said.of(name);
        said.begin(title, "", &[]);
        let rect = if framed {
            panel_window::draw(&mut pane.canvas, setup, bounds, (panel, self.language))
        } else {
            widgets::Ground::window(&mut pane.canvas, setup.1, bounds);
            bounds
        };
        let mut paint = Paint {
            canvas: &mut pane.canvas,
            text: &self.text,
            scale,
            language: self.language,
            ui,
            inputs: &mut self.inputs,
        };
        // A copy of the folds kept (a few words), lent beside the session.
        let folds = self.session.editor.kept().folds;
        let mut sources =
            panel_sources!(self, &folds, items, (self.zones.view.w, self.zones.view.h));
        let result = paint_panel(&mut paint, rect, panel, &mut sources);
        pane.present(&mut self.gpu)?;
        // The log painted in its own window is painted: the loop does not ask it again.
        if panel == PanelId::Log {
            self.log_painted = self.log.version;
        }
        result
    }

    /// Gives `event` to the window of the editor at `index`, in the pixels of its window, and
    /// plays what it asks.
    fn give_window(&mut self, index: usize, event: widgets::Event<'_>) {
        let Some(window) = self.windows.get_mut(index) else {
            return;
        };
        let look = &self.inputs.look;
        let asked = window.event(
            event,
            (&self.text, look),
            &self.session.editor.kept().modules,
        );
        // Time passing that changed nothing it shows asks no image, nor another pointer.
        let changed = !matches!(event, widgets::Event::Tick(_)) || window.pane.stale;
        self.woken |= changed;
        // The pointer as the control under it says, after what the event changed.
        if changed && let Some(at) = window.pane.cursor {
            let shape = window.cursor_at((&self.text, look), point_of(at));
            window.pane.follow_pointer(shape);
        }
        // The keys of its window walk the menu of a project.
        if self.surface.owner() == Some(Owner::ProjectLine) {
            self.surface.touch();
        }
        self.play_asked(asked);
    }

    /// Plays what a window of the editor asked, if it asked something.
    fn play_asked(&mut self, asked: Option<Asked>) {
        match asked {
            Some(Asked::Call(action)) => self.call(action, Source::Button),
            Some(Asked::Question(question, place)) => {
                self.asked = Some((question, Asker::Module(place)));
            }
            Some(Asked::Project(asked)) => self.play_project_ask(asked),
            None => {}
        }
    }

    /// Asks, in an alert of the system, whether to forget the history of the scene, which cannot
    /// be undone: forgotten only once the person agrees ([`Self::answer_question`]).
    fn ask_clear_history(&mut self) {
        let language = self.language;
        let question = Question {
            title: Label::HistoryClear.text(language).to_owned(),
            message: format!(
                "{}\n\n{}",
                Label::HistoryClearHelp.text(language),
                Label::CannotBeUndone.text(language)
            ),
            confirm: Label::HistoryClear.text(language),
            cancel: Label::SetCancel.text(language),
        };
        self.asked = Some((question, Asker::History));
        self.woken = true;
    }

    /// The language the line of the language of the window of settings asks: the one the editor
    /// opened in for « System », else the one chosen.
    fn language_asked(&self) -> Language {
        let chosen = crate::sample_data::Samples::rank("general.language")
            .and_then(|rank| self.session.samples.value(rank));
        match chosen {
            Some(crate::sample_data::Value::Choice(rank)) if *rank > 0 => {
                Language::from_rank(usize::from(*rank) - 1).unwrap_or(self.opening_language)
            }
            _ => self.opening_language,
        }
    }

    /// The language applied changes the whole window: its panels, its menus, the window of
    /// settings (at the same place, on the same page), its title.
    fn follow_language(&mut self) {
        let asked = self.language_asked();
        if asked == self.language {
            return;
        }
        // The panels and the settings are made again in the language: the picker of a colour
        // closes, its colour kept.
        self.close_picker();
        self.language = asked;
        // The ideographs take the forms of the language, before anything is laid in it.
        self.text.set_language(asked.code());
        self.densities.set_language(asked.code());
        self.inputs.look.right_to_left = asked.runs_right_to_left();
        self.layer_stale = true;
        self.woken = true;
        self.texts.scene_tip.clear();
        self.say_title();
        self.install_menu();
        self.follow_calibrator();
        let bounds = self.settings_bounds();
        if let Some(pane) = self.settings_pane.as_mut() {
            pane.window.set_title(Label::SetTitle.text(asked));
            pane.stale = true;
        }
        for window in &mut self.windows {
            window.set_language(asked, &self.session.editor.scene.name);
        }
        for detached in &self.detached {
            let title = crate::command::panel_title(detached.panel).text(asked);
            detached.pane.window.set_title(title);
        }
        self.follow_least_sizes();
        if let Some(config) = self.config.take() {
            self.config = Some(remade_settings(
                config,
                &self.session,
                (asked, &self.inputs.look, &self.text),
                bounds,
                &mut self.config_press,
            ));
        }
    }

    /// The window of settings opened before the schema of the host came makes its lines again
    /// once it came (or says it could not be read), what waits in it kept.
    fn follow_schema(&mut self) {
        // Not under a text being typed nor a line held: made again once its edit or its gesture
        // ends, the focus kept meanwhile.
        if !self
            .config
            .as_ref()
            .is_some_and(|config| config.remade_for_schema(&self.session))
        {
            return;
        }
        let bounds = self.settings_bounds();
        if let Some(config) = self.config.take() {
            self.config = Some(remade_settings(
                config,
                &self.session,
                (self.language, &self.inputs.look, &self.text),
                bounds,
                &mut self.config_press,
            ));
        }
        if let Some(pane) = self.settings_pane.as_mut() {
            pane.stale = true;
        }
    }

    /// Puts the bar of menus of the system again, as the editor stands: its language, its
    /// ticks, the shortcuts of the session its rows hold.
    fn install_menu(&mut self) {
        match SystemMenu::install(sysmenu::MenuState {
            language: self.language,
            editor: &self.session.editor,
            shortcuts: &self.session.shortcuts,
            recent: self.inputs.documents.recent(),
            projects: self.session.recent_projects_shown(),
            measures: self.session.settings.measures_shown(),
            scale: self.window.scale_factor(),
        }) {
            Ok(menu) => self.system_menu = menu,
            Err(message) => t3dd_base::say_error!("t3dd-editor: {message}"),
        }
    }

    /// The bar of menus of the system holds its keys, or none while a capture of a shortcut
    /// waits in the window of settings: the system plays the keys of its menus first, and the
    /// capture is to take every combination. Read at each pass of the loop, for nothing: a
    /// capture that starts or ends anyhow, a bar put anew, the window closed, all follow it.
    fn follow_capture(&mut self) {
        let waits = self.config.as_ref().is_some_and(Config::capture_waits);
        self.system_menu.hold_keys(!waits, &self.session.shortcuts);
    }

    /// The whole image, in pixels: the window's size (the image takes it at the next image).
    fn bounds(&self) -> Rect {
        crate::surfaces::content_rect(&self.window)
    }

    /// A row of a menu of the system was clicked: its command plays.
    fn menu_event(&mut self, event: &muda::MenuEvent) {
        self.system_menu.clicked(event);
        // File › Recent documents: the document of the row opens again, by its command.
        if let Some(document) = sysmenu::recent_of(event) {
            let document = t3dd_base::saturated_u32(document);
            self.call(Action::DocumentOpen(document), Source::Menu);
            return;
        }
        // Tools › Debug: the calibrator, a test scene, the test image of a backend, by their
        // commands.
        if let Some(action) = sysmenu::debug_of(event) {
            self.call(action, Source::Menu);
            return;
        }
        // File › Recent projects: the project of the row opens again, by its command.
        if let Some(folder) = self.system_menu.recent_project(event) {
            let folder = folder.to_owned();
            self.open_another(folder, Source::Menu);
            return;
        }
        let row = sysmenu::line_of(event).map(|line| line.row);
        // File › Open a project: the system's box of folders.
        if row == Some(shell::Row::OpenProject) {
            self.project_asked = true;
            self.woken = true;
            return;
        }
        // File › New project: the page that makes one.
        if row == Some(shell::Row::NewProject) {
            self.show_new_project(None);
            return;
        }
        // File › Open: the system's box of files.
        if row == Some(shell::Row::OpenFile) {
            self.ask_file();
            return;
        }
        // File › Save, File › Save the scene as…: by their commands, a box of the system first
        // when the scene has no file.
        if row == Some(shell::Row::Save) {
            self.save_scene(None);
            return;
        }
        if row == Some(shell::Row::SaveAs) {
            self.ask_save_box(None);
            return;
        }
        // Window › Show › Engine statistics: by its setting; the tick the system put follows it.
        if row == Some(shell::Row::Measures) {
            let sent = self.session.settings.toggle_measures();
            self.sent_settings(crate::engine_settings::MEASURES, sent);
            let shown = self.session.settings.measures_shown();
            self.system_menu.follow_measures(shown);
            return;
        }
        // A panel in a window of its own: its row brings that window to the front.
        if let Some(shell::Row::Panel(panel)) = row
            && let Some(detached) = self.detached.iter().find(|one| one.panel == panel)
        {
            bring_front(&detached.pane.window, self.quiet);
        }
        let action = row.and_then(shell::Row::action);
        if let Some(action) = action {
            self.call(action, Source::Menu);
        }
    }

    /// Whether `at` lies on the view while it shows the scene (the document chosen): only then
    /// does the pointer turn the camera or choose.
    fn in_scene(&self, at: (f64, f64)) -> bool {
        // The window of a panel of its own never reaches the view.
        self.apart.is_none()
            && self.inputs.documents.scene_shown()
            && self.zones.view.contains_exact(at)
    }

    /// Gives `event` to the window of settings, if it is open, and plays what it asks; whether it
    /// took it (an open window takes every event: it is modal).
    fn give_settings(&mut self, event: widgets::Event<'_>) -> bool {
        let timed = matches!(event, widgets::Event::Tick(_));
        let typed = matches!(event, widgets::Event::Key(..) | widgets::Event::Text(_));
        let look = &self.inputs.look;
        let head = self.config.as_mut();
        match head.and_then(|config| config.head_button(event, look)) {
            Some(widgets::WindowButton::Close) => {
                self.close_settings_by_system();
                return true;
            }
            Some(button) => {
                if let Some(pane) = &self.settings_pane {
                    pane.window.press_button(button);
                }
            }
            None => {}
        }
        self.drive_settings(
            (timed, typed),
            settings_source(event),
            |config, setup, session| config.event(event, setup, session),
        )
    }

    /// Lets `drive` act on the window of settings, open, for `source`, then follows what it
    /// changed: only time passing (`timed`), or a value typed (`typed`). Whether it is open.
    fn drive_settings(
        &mut self,
        (timed, typed): (bool, bool),
        source: Source,
        drive: impl FnOnce(&mut Config, (&Text, &widgets::Look), &Session) -> ConfigIntent,
    ) -> bool {
        let Some(config) = self.config.as_mut() else {
            return false;
        };
        let bars = config.bars();
        // The words searched before the event, in a room kept from one event to the next.
        let searched = &mut self.settings_searched;
        searched.clear();
        searched.push_str(config.searched());
        let page_before = config.page_id();
        let intent = drive(config, (&self.text, &self.inputs.look), &self.session);
        // A page chosen in its list, a search typed: the window shows them at once, kept by the
        // command that opens it on them, asked to stay in place (it is in front already).
        let page = config.page_id();
        let asked = settings_asked(
            (page_before, page),
            (self.settings_searched.as_str(), config.searched()),
        );
        if let Some(args) = asked {
            self.send(
                command::commands::SettingsOpenCommand::REF.name,
                &args,
                Source::Mouse,
            );
        }
        let Some(config) = self.config.as_mut() else {
            return false;
        };
        // Time passing alone draws it again only when one of its bars shows or hides.
        let drawn = !timed || config.bars() != bars;
        if drawn {
            if let Some(pane) = self.settings_pane.as_mut() {
                pane.stale = true;
                // The pointer as the piece under it says, after what the event changed.
                if let Some(at) = pane.cursor {
                    let point = point_of(at);
                    pane.follow_pointer(config.cursor_at(&self.inputs.look, point));
                }
            }
            self.woken = true;
            self.surface.touch();
        }
        // A value of a line typed while the picker of its colour is open: the picker shows it.
        if let Some(picker) = self
            .picker
            .as_mut()
            .filter(|picker| typed && matches!(picker.owner, PickerOwner::Settings(_)))
        {
            picker.pane.stale = true;
        }
        self.play_settings(intent, source);
        true
    }

    /// Plays the parts of the windows other than the main one the commands asked, as the pointer
    /// and the keys do ([`crate::window_said::PartAsk`]); one gone since it was asked, or that is
    /// another part now, is said in the log.
    fn play_parts(&mut self) {
        for ask in std::mem::take(&mut self.session.editor.windows_said.asked) {
            // As the window is now, not as it was when asked, nor before the part just played.
            self.say_window(&ask.window);
            let found = self.session.editor.windows_said.find(&ask).is_ok();
            if !(found && self.play_part(&ask)) {
                let (window, part) = (&ask.window, ask.part);
                t3dd_base::say_error!("t3dd-editor: {window}: no part {part} to play");
            }
        }
    }

    /// Writes what the window `name` shows now, if it is open.
    fn say_window(&mut self, name: &str) {
        let modules = self.modules_on();
        let setup = (&self.text, &self.inputs.look);
        let windows_said = &mut self.session.editor.windows_said;
        if name == SETTINGS_WINDOW {
            if let Some(config) = self.config.as_mut() {
                config.say(windows_said.of(name), setup);
            }
        } else if name == PICKER_WINDOW {
            self.say_picker();
        } else if let Some(kind) = editor_windows::named(name)
            && let Some(window) = self.windows.iter_mut().find(|one| one.kind() == kind)
        {
            window.say(windows_said.of(name), setup, &modules);
        }
    }

    /// Draws the window of the editor at `index` and writes what it shows; then presents it.
    fn draw_window(&mut self, index: usize) -> Result<(), String> {
        let modules = self.modules_on();
        let Some(window) = self.windows.get_mut(index) else {
            return Ok(());
        };
        let setup = (&self.text, &self.inputs.look);
        let name = editor_windows::snapshot_name(window.kind());
        window.say(self.session.editor.windows_said.of(name), setup, &modules);
        window.draw(&mut self.gpu, setup, &modules, main_marker()?)
    }

    /// Which modules of the window of the modules are on.
    fn modules_on(&self) -> [bool; crate::sample_data::MODULE_COUNT] {
        let on = &self.session.editor.kept().modules;
        std::array::from_fn(|place| on.get(place).copied().unwrap_or_default())
    }

    /// Plays the part `ask` asks: whether its window has it to play.
    fn play_part(&mut self, ask: &crate::window_said::PartAsk) -> bool {
        let part = (ask.part, ask.words.as_deref());
        if ask.window == SETTINGS_WINDOW {
            let mut played = false;
            self.drive_settings((false, true), Source::Button, |config, setup, session| {
                let intent = config.play_part(part, setup, session);
                played = intent.is_some();
                intent.unwrap_or(ConfigIntent::None)
            });
            return played;
        }
        if ask.window == PICKER_WINDOW {
            return self.play_picker(part);
        }
        let named = editor_windows::named(&ask.window);
        let window = self
            .windows
            .iter_mut()
            .find(|window| named == Some(window.kind()));
        let asked = window.and_then(|window| {
            window.play_part(
                part,
                (&self.text, &self.inputs.look),
                &self.session.editor.kept().modules,
            )
        });
        self.woken = true;
        match asked {
            Some(asked) => {
                self.play_asked(asked);
                true
            }
            None => false,
        }
    }

    /// Plays a part of the picker open: a colour given in words waits as one picked, a button of
    /// its foot is pressed. Whether it has it.
    fn play_picker(&mut self, (part, words): (widgets::StopId, Option<&str>)) -> bool {
        let look = self.inputs.look;
        let foot = self.picker_words();
        let Some(window) = self.picker.as_mut() else {
            return false;
        };
        let owner = window.owner;
        if part == crate::picker::COLOUR_STOP.id {
            let Some(color) = words.and_then(widgets::parse_hex) else {
                return false;
            };
            window.content_changed(true);
            let field = colour_field(
                (&mut self.inputs, self.config.as_mut()),
                owner,
                self.language,
            );
            if let Some((field, _)) = field {
                field.set(color);
            }
            self.follow_picked(owner, widgets::ColorIntent::Changed(color));
            return true;
        }
        let stops = window.foot(foot, (&self.text, &look));
        let Some((stop, _)) = stops.iter().find(|(stop, _)| stop.id == part) else {
            return false;
        };
        let (at, mods) = (stop.rect.middle(), widgets::Mods::NONE);
        for event in [
            widgets::Event::Move(at, mods),
            widgets::Event::Down(at, mods),
            widgets::Event::Up(at, mods),
        ] {
            self.give_picker(event);
        }
        true
    }

    /// A key pressed (`logical`, at `physical` on the keyboard, which types `typed`) in the window
    /// of settings: its content takes it, a capture of a shortcut among it; else the shortcut that
    /// quits plays.
    fn settings_key(
        &mut self,
        logical: &LogicalKey<'_>,
        physical: Option<KeyPlace>,
        typed: Option<&str>,
    ) {
        let mods = mods_of(self.modifiers);
        // A way of the flight captured takes the place of the key, whatever it types; any other
        // shortcut captured tells a digit of the keypad from the one of the row of the letters.
        let placed = match self.config.as_ref() {
            Some(config) if config.capture_takes_places() => command::placed_key(physical, logical),
            Some(config) if config.capture_waits() => command::keypad_typed(logical, physical),
            _ => None,
        };
        match placed.or_else(|| control_key(logical, mods)) {
            Some(key) => {
                self.give_settings(widgets::Event::Key(key, mods));
            }
            None => {
                if let Some(text) = typed.filter(|text| !mods.command && !text.is_empty()) {
                    self.give_settings(widgets::Event::Text(text));
                } else if let Some(action @ Action::Quit) =
                    self.session.key_action(logical, physical, self.modifiers)
                {
                    self.call(action, Source::Key);
                }
            }
        }
    }

    /// Does what the window of settings asked, `source` having asked it: close, play calls, ask
    /// a question.
    fn play_settings(&mut self, intent: ConfigIntent, source: Source) {
        let closing = settings_closing(&intent, source);
        match intent {
            ConfigIntent::None | ConfigIntent::Close => {}
            ConfigIntent::Calls(calls, _) => {
                // The values of the engine applied together: one save a level for them all.
                let mut applied: Vec<(String, String)> = Vec::new();
                for (name, value) in calls {
                    let sample = crate::sample_data::Samples::rank(&name).is_some();
                    match value {
                        Some(words) if !sample => applied.push((name, words)),
                        // The button at the end of a line: the value taken back from the level
                        // that gives it (§3.4).
                        None if !sample => {
                            let sent = self.session.settings.put_back(&name).map(|_| ());
                            self.sent_settings(&name, sent);
                        }
                        value => self.call_setting(name, value),
                    }
                }
                self.apply_settings(&applied);
            }
            ConfigIntent::Ask(words) => {
                self.asked = Some((Question::of(words), Asker::Settings));
            }
            ConfigIntent::Shortcuts(places) => {
                for (action, slot, held) in places {
                    if let Some(call) = Action::shortcut_of(action, slot, held) {
                        self.call(call, source);
                    }
                }
            }
            ConfigIntent::Settings(asked) => self.ask_settings(asked),
        }
        // Closed once what it asked is played.
        if let Some(source) = closing {
            self.call(Action::Settings(false), source);
        }
    }

    /// Shows the question asked, as an alert of the system attached to the window that asked:
    /// the one function every question passes through. It waits for the box open.
    fn follow_question(&mut self) {
        if self.system_box_open() {
            return;
        }
        let Some((question, asker)) = self.asked.take() else {
            return;
        };
        let over = match asker {
            Asker::Settings => self.settings_pane.as_ref().map(|pane| &pane.window),
            Asker::Module(_) => self
                .windows
                .iter()
                .find(|window| window.kind() == WindowKind::Modules)
                .map(|window| &window.pane.window),
            Asker::Quit => None,
            // The panel of the history in a window of its own: the alert is attached there.
            Asker::History => window_apart(&self.detached, Some(PanelId::History)),
        };
        self.question = Some(Open::Alert(asks::alert(
            &question,
            over.unwrap_or_else(|| self.box_window()),
        )));
        self.asker = asker;
    }

    /// Reads the answer of the alert open, if the system gave it.
    fn read_answer(&mut self) {
        let answer = match self.question.as_mut() {
            Some(Open::Alert(pending)) => pending.answer(),
            _ => None,
        };
        if let Some(acts) = answer {
            self.answer_question(acts);
        }
    }

    /// The question was answered (`drop`: by the button that acts, else it keeps): the window
    /// that asked hears the answer.
    fn answer_question(&mut self, drop: bool) {
        if self.question.take().is_none() {
            return;
        }
        self.woken = true;
        if self.asker == Asker::Quit {
            if drop {
                self.leave_now(Leaving::Quit, false, Source::Window);
            }
            return;
        }
        if self.asker == Asker::History {
            if drop {
                self.call(Action::ClearHistory, Source::Button);
            }
            return;
        }
        if let Asker::Module(place) = self.asker {
            if let Some(window) = self
                .windows
                .iter_mut()
                .find(|window| window.kind() == WindowKind::Modules)
            {
                // The focus back to it, its field that held the keys all selected (18.15).
                window.focus_back();
                bring_front(&window.pane.window, self.quiet);
            }
            if drop {
                // Off, with the modules on that need it.
                let along = editor_windows::dependents(place, &self.session.editor.kept().modules);
                let off = along
                    .iter()
                    .enumerate()
                    .filter(|(_, on)| **on)
                    .map(|(one, _)| one)
                    .chain(std::iter::once(place));
                for one in off {
                    if let Ok(one) = u32::try_from(one) {
                        self.call(Action::Module(one, false), Source::Button);
                    }
                }
            }
            return;
        }
        if let Some(pane) = self.settings_pane.as_mut() {
            pane.stale = true;
            bring_front(&pane.window, self.quiet);
        }
        let Some(config) = self.config.as_mut() else {
            return;
        };
        match config.answer(drop, &self.session) {
            ConfigIntent::Close => self.call(Action::Settings(false), Source::Button),
            // Kept: the focus back to it, its field that held the keys all selected (18.15).
            _ => config.focus_back(),
        }
    }

    /// Gives the setting `name` the value `value` (in words), or puts it back (`None`): a line
    /// of example by the commands of the editor (`editor.sample.*`); a setting of the engine by
    /// those of its host (`setting.set`, `setting.clear`), its answer read at a wake. A value
    /// refused before it is sent is said, never in silence.
    fn call_setting(&mut self, name: String, value: Option<String>) {
        if crate::sample_data::Samples::rank(&name).is_some() {
            match value {
                Some(value) => self.send(
                    command::commands::SampleSetCommand::REF.name,
                    &command::SettingArgs { name, value },
                    Source::Button,
                ),
                None => self.send(
                    command::commands::SampleResetCommand::REF.name,
                    &command::SettingNameArgs { name },
                    Source::Button,
                ),
            }
            return;
        }
        // A value the program gives (the project opened, a list of a panel, the self-test): the
        // session, never a file; OK, Apply and the button of a line keep theirs where the target
        // places them ([`ConfigIntent::Calls`]).
        let sent = self
            .session
            .settings
            .give_from_program(&name, value.as_deref());
        self.sent_settings(&name, sent);
    }

    /// The values `applied` of the engine, given together by Apply or OK, each kept where the
    /// target chosen places it, by one save a level
    /// ([`crate::engine_settings::EngineSettings::apply`]); a refusal said for each.
    fn apply_settings(&mut self, applied: &[(String, String)]) {
        if applied.is_empty() {
            return;
        }
        let values: Vec<(&str, &str)> = applied
            .iter()
            .map(|(name, words)| (name.as_str(), words.as_str()))
            .collect();
        let sent = self.session.settings.apply(&values);
        for ((name, _), sent) in applied.iter().zip(sent) {
            self.sent_settings(name, sent.map(|_| ()));
        }
    }

    /// Plays what the window of settings asks of the host of the engine (its target, a dry run, a
    /// provenance, a value moved or taken back), by its commands `setting.*`.
    fn ask_settings(&mut self, asked: crate::config::SettingsAsk) {
        use crate::config::SettingsAsk;
        let settings = &mut self.session.settings;
        let sent = match &asked {
            SettingsAsk::Target(target) => settings.choose_target(*target),
            // Each dry run asked, each refusal said on its own setting.
            SettingsAsk::Foresee(values) => {
                for (name, words) in values {
                    let sent = self.session.settings.foresee(name, words);
                    self.sent_settings(name, sent);
                }
                return;
            }
            SettingsAsk::Origin(name) => settings.ask_origin(name),
            SettingsAsk::RemoveFrom(name, level) => settings.remove_from(name, *level),
            SettingsAsk::MoveTo(name, level) => settings.move_to(name, *level),
            SettingsAsk::WriteAt(name, words, level) => settings.write_at(name, words, *level),
            SettingsAsk::RemoveFromPlatform(name) => settings.remove_from_platform(name),
            // The editor's own command, asked of no host: its name on the clipboard of the system.
            SettingsAsk::CopyName(name) => {
                let args = command::SettingNameArgs { name: name.clone() };
                self.send(
                    command::commands::SettingCopyNameCommand::REF.name,
                    &args,
                    Source::Button,
                );
                return;
            }
            SettingsAsk::Module(name, act) => settings.switch_module(name, *act),
            SettingsAsk::Forget(name) => {
                settings.forget_foreseen(name.as_deref());
                Ok(())
            }
        };
        self.sent_settings(asked.name().unwrap_or_default(), sent);
    }

    /// What the window sent to the host for the setting `name` is sent in this turn, an answer
    /// ready at once read and drawn now; a refusal before it was sent is said in the log, never in
    /// silence.
    fn sent_settings(&mut self, name: &str, sent: Result<(), crate::engine_settings::Refusal>) {
        match sent {
            // Sent in the same turn, nothing else read: the host answers at a wake. A value given
            // while one of its line is in flight waits in its line, sent at its answer.
            // An answer ready at once (a refusal) is said and drawn now.
            Ok(()) => {
                if let Some(link) = self.host_link.as_mut()
                    && self.session.settings.send_calls(link)
                {
                    self.woken = true;
                }
                self.log_refused_settings();
            }
            // Refused before it was sent: said in the log, never in silence.
            Err(refusal) => {
                let why = match refusal {
                    crate::engine_settings::Refusal::Unknown
                    | crate::engine_settings::Refusal::Shown(_) => Label::RefusedSettingUnknown,
                    // The files of the project, or the build: as the greyed line says it.
                    crate::engine_settings::Refusal::Fixed => {
                        let settings = &self.session.settings;
                        settings
                            .key(name)
                            .and_then(|key| settings.greyed(key))
                            .unwrap_or(Label::SetByPlatformOrScene)
                    }
                    crate::engine_settings::Refusal::Unfit => Label::RefusedSetting,
                    crate::engine_settings::Refusal::NoHost => Label::EngineHostAbsent,
                };
                self.log.noted(
                    [name, why.text(self.language), ""],
                    (LogLevel::Error, LogTopic::Shell),
                );
                self.woken = true;
            }
        }
    }

    /// A page of the settings refused `busy` asked again once its delay has passed at `now`, the
    /// outcome of a module turned on or off too, and what came read then (no event of the host
    /// wakes the loop for it): nothing before.
    fn ask_settings_when_due(&mut self, now: Instant) {
        if self
            .session
            .settings
            .wake_due()
            .is_some_and(|due| due <= now)
        {
            self.read_host();
        }
    }

    /// Reads what came from the host ([`host_woken`]); when something moved, the language the host
    /// holds now, written from the window, a terminal or a program, followed at once, whether a
    /// command was applied or not, and an image asked, whose boundary follows every other setting.
    fn read_host(&mut self) {
        if host_woken(self, Self::serve_settings, Self::follow_link, |window| {
            &mut window.moved_outside
        }) {
            self.follow_language();
            self.woken = true;
        }
        self.debug_answers();
        self.follow_engine_window();
    }

    /// Shows the main window, then the panels the layout kept in windows of their own, on a screen:
    /// never before it, which would cover them.
    fn show(&mut self, turn: &LoopTurn<'_>) {
        self.shown = true;
        self.window.set_visible(!self.alone && !self.opens_on_none);
        self.follow_detached(turn);
    }

    /// After the requests of the module `window` were served, `lent` saying whether it has the main
    /// window: a window it let go of is asked again, one its loop refused once a module starts.
    fn follow_lent(&mut self, held: bool, lent: bool) {
        let Some(window) = self.engine_window.as_mut() else {
            return;
        };
        if held && !lent && window.id().is_some() {
            window.not_lent();
        } else if window.is_due() {
            self.follow_engine_window();
        }
    }

    /// A window of the editor the module `window` did not take, and `why`: said once in the journal of
    /// the events. The window works all the same; `window.list` alone does not say it.
    fn note_not_lent(&mut self, why: Option<String>) {
        if let Some(why) = why.filter(|why| self.not_lent.as_ref() != Some(why)) {
            self.events.fact(format_args!(
                "the module window does not hold a window of the editor: {why}"
            ));
            self.not_lent = Some(why);
        }
    }

    /// Whether a press on the main window drags it by its header all the same, without the service
    /// of the header.
    fn drags_by_header(&self) -> bool {
        !self.window.fills_screen()
            && self
                .pointer
                .at()
                .is_some_and(|at| self.own_header.drags_alone(at))
    }

    /// Follows the main window in the module `window` of the host: asked once the module runs, said
    /// in the journal of the events when it holds it, and why when it refuses it.
    fn follow_engine_window(&mut self) {
        let Some(window) = self.engine_window.as_mut() else {
            return;
        };
        let held = window.id();
        if let Some(why) = window.follow() {
            self.events.fact(format_args!(
                "the module window does not hold the main window: {why}"
            ));
        }
        if let Some(id) = window.id().filter(|id| held != Some(*id)) {
            self.events.fact(format_args!(
                "the module window holds the main window: {id:?}"
            ));
        }
    }

    /// Says to the engine what came before the image composed since `began`.
    fn say_lead(&self, began: Instant) {
        let millis = self.session.settings.followed().debug.now().follow_ms;
        let gap = Duration::from_secs_f64(millis / crate::readout::MILLI);
        self.presenter.say_lead(self.movement.lead(began, gap));
    }

    /// Follows whether the entry point of the host serves: the status bar painted again when it
    /// opens or is cut; nothing otherwise. Without a host, it never serves.
    fn follow_link(&mut self) {
        let open = self.wake.link_open();
        if open == self.link_open {
            return;
        }
        // The status bar lies in the main window alone.
        self.link_open = open;
        if open {
            // The engine serves again: the debugging reads it again by itself. Cut, it says nothing
            // more: an engine that stopped stays said so.
            self.debugging.try_again();
        }
        self.stale_parts.mark(Part::Status);
        self.woken = true;
    }

    /// Sends what the window asked of the host of the engine and reads what came from it
    /// ([`Session::serve_settings`]); whether anything moved. A write the host refused is said in
    /// the log. Nothing without a host.
    fn serve_settings(&mut self) -> bool {
        let Some(link) = self.host_link.as_mut() else {
            // What wakes the loop next calls it again.
            self.wake.lower();
            return false;
        };
        let moved = self.session.serve_settings(link);
        if moved {
            let shown = self.session.settings.measures_shown();
            self.system_menu.follow_measures(shown);
        }
        self.log_refused_settings();
        moved
    }

    /// Writes in the log the writes the host refused since the last look, each with its setting
    /// and why.
    fn log_refused_settings(&mut self) {
        let language = self.language;
        for (name, why) in self.session.settings.take_refused() {
            self.log.noted(
                [&name, Label::RefusedSetting.text(language), &why],
                (LogLevel::Error, LogTopic::Shell),
            );
        }
    }

    /// Sends the command `name` with `args`, lent, called by `source` and no step of a gesture:
    /// refused at once, its line of the log is written now, else at its answer
    /// ([`command::Log::sent`]).
    fn send(&mut self, name: &str, args: &dyn t3dd_reflect::Reflect, source: Source) {
        let refused = self.host.lend(name, args);
        if note_sent(
            (&mut self.host, &mut self.log),
            (name, source, false),
            refused,
            self.language,
        ) {
            self.note_waiting(name, None);
        }
    }

    /// A call of the command `name` the window sent waits for its answer (`scrolled`, the place of
    /// one that scrolls): what shows its gesture is held until it is answered
    /// ([`Self::answered`]).
    fn note_waiting(&mut self, name: &str, scrolled: Option<Option<u32>>) {
        if name == command::commands::FieldSetCommand::REF.name {
            self.forms_sent.waiting = self.forms_sent.waiting.saturating_add(1);
        } else if let Some(place) = scrolled {
            self.scrolls_waiting.push_back(place);
        }
    }

    /// A call of the command `name` the window sent is answered, in the order they were sent:
    /// what its gesture held is let go. Whether it scrolled a place.
    fn answered(&mut self, name: &str) -> bool {
        if name == command::commands::FieldSetCommand::REF.name {
            self.forms_sent.waiting = self.forms_sent.waiting.saturating_sub(1);
        } else if name == command::commands::ScrollMoveCommand::REF.name {
            return self.scrolls_waiting.pop_front().is_some();
        }
        false
    }

    /// The places held by their gesture, a bit each: scrolled since the last image and not sent,
    /// or sent and not answered.
    fn scrolls_held(&self) -> u32 {
        let mut held = 0;
        for (place, lines) in self.scroll_to.iter().enumerate() {
            if *lines != 0.0 {
                held |= 1 << place;
            }
        }
        for place in self.scrolls_waiting.iter().flatten() {
            if let Ok(place) = usize::try_from(*place)
                && place < SCROLL_PLACES
            {
                held |= 1 << place;
            }
        }
        held
    }

    /// What the panels and the frame show of the session, to know whether a command changed it:
    /// the choice, the panels, the tool, the tree, the files, the searches, the world, the
    /// history, the pause, the full screen.
    fn shown_by_panels(&mut self) -> PanelsShown {
        shown_of(&mut self.session)
    }

    /// Starts making a world of the entities that do not move and `boxes` boxes in its swarm, on
    /// a thread of its own: off the image. One at a time. The world read and the thread started,
    /// what edits the world under way is given up ([`Self::give_up_edits`]) and what it put back
    /// read again: a world that cannot start gives up nothing. No command is applied on the way:
    /// none reaches the world between the start and the rule that refuses its edits.
    fn make_world(&mut self, boxes: u64) {
        let mut still = match self.session.swarm.still() {
            Ok(still) => still,
            Err(message) => {
                t3dd_base::say_error!("t3dd-editor: {message}");
                self.log_scene_refused(Label::SectionWorld, &message);
                return;
            }
        };
        let (given, taken) = sync_channel::<Vec<EntityValues>>(1);
        let rate_hz = Some(self.host.rate_hz());
        let proxy = self.proxy.clone();
        let wake = move || {
            proxy.send(Wake::WorldMade);
        };
        let started = crate::answering::start(WORLD_MAKER, wake, move || {
            let values = taken.recv().map_err(|gone| gone.to_string())?;
            Swarm::carrying(&values, boxes, rate_hz)
        });
        let receiver = match started {
            Ok(receiver) => receiver,
            Err(error) => {
                t3dd_base::say_error!("t3dd-editor: a world of {boxes} boxes: {error}");
                self.log_scene_refused(Label::SectionWorld, &error.to_string());
                return;
            }
        };
        let put_back = self.give_up_edits();
        for entity in put_back {
            let read = self.session.swarm.read(entity);
            let kept = still.iter_mut().find(|(known, _)| *known == entity);
            if let (Some(values), Some((_, kept))) = (read, kept) {
                *kept = values;
            }
        }
        let (handles, values): (Vec<EntityHandle>, Vec<EntityValues>) = still.into_iter().unzip();
        // The thread gone since gives no world: its end is read as a world not made.
        let _ = given.send(values);
        self.session.editor.making = Some(boxes);
        self.making = Some((receiver, handles));
    }

    /// Takes the world made, if it is ready, in place of this one, which ends on a thread of its
    /// own. The entities carried over keep their edits and the choice, under their new handles;
    /// the edits of the others are forgotten, and the output says how many. Not made: the log says
    /// why, and the world shown stays, its changes not saved with it.
    fn take_made_world(&mut self) {
        let Some((made, old)) = crate::answering::taken(&mut self.making) else {
            return;
        };
        // Made or not, what was greyed while it was made follows at the next boundary, which no
        // command may reach: the rows of the menus, the hand and the choice.
        self.moved_outside = true;
        self.layer_stale = true;
        self.woken = true;
        let rate_hz = self.host.rate_hz();
        let (before, forgotten) =
            match crate::world_swap::world_made(&mut self.session, made, &old, rate_hz) {
                Ok(taken) => taken,
                Err(why) => {
                    t3dd_base::say_error!("t3dd-editor: {why}");
                    self.log_scene_refused(Label::SectionWorld, &why);
                    return;
                }
            };
        #[cfg(feature = "self-test")]
        {
            self.world_made = true;
        }
        if forgotten > 0 {
            t3dd_base::say_error!(
                "t3dd-editor: {forgotten} edits of boxes no longer there forgotten"
            );
        }
        self.view_kept.forget();
        end_world(before);
    }

    /// The entity whose box is under `point` of the view, the nearer of those met, if any.
    fn pick(&mut self, point: (f64, f64)) -> Option<EntityHandle> {
        self.met(point).map(|(entity, _)| entity)
    }

    /// The entity [`Self::pick`] gives, and where its box is met.
    fn met(&mut self, point: (f64, f64)) -> Option<(EntityHandle, Vec3)> {
        let ray = space::ray_through(&self.session.editor.camera, self.zones.view, point);
        let mut nearest: Option<(f32, (EntityHandle, Vec3))> = None;
        let walked = self.session.swarm.visit(|entity, seen| {
            if !seen.shown || !seen.kind.has_shape() {
                return;
            }
            let cube = seen.solid();
            if let (Some(distance), Some(point)) = (space::hit(&ray, cube), space::met(&ray, cube))
                && nearest.is_none_or(|(best, _)| distance < best)
            {
                nearest = Some((distance, (entity, point)));
            }
        });
        if let Err(message) = walked {
            t3dd_base::say_error!("t3dd-editor: {message}");
        }
        nearest.map(|(_, met)| met)
    }

    /// The handle of the entity chosen under the mouse pressed at `at`, taken to drag it; none when
    /// no tool shows one there.
    fn take_axis(&mut self, at: (f64, f64)) -> Option<Drag> {
        let handle = self.axis_at(at)?;
        // A gesture of its own: no move of one before is played for it.
        self.gesture_to.start();
        Some(Drag::Axis(handle))
    }

    /// The handle of the entity chosen under the pointer at `at`, as a press takes it; else none
    /// (the tool that chooses arms none, and one that is not drawn is not there).
    fn axis_at(&mut self, at: (f64, f64)) -> Option<Handle> {
        if !handles_drawn(self.view_by_engine, || self.presenter.draws_aids()) {
            return None;
        }
        let (entity, way) = armed(&self.session.editor)?;
        let values = self.session.swarm.read(entity)?;
        let solid = values.solid()?;
        let view = self.zones.view;
        let camera = self.session.editor.camera;
        let scene = space::Scene::new(&camera, view, None);
        let axis = scene.handle_under((solid, way), at, self.scale())?;
        let ray = space::ray_through(&camera, view, at);
        let grip = scene.grip((solid, way), axis, (at, &ray))?;
        Some(Handle {
            entity,
            way,
            axis,
            from: values.pose(),
            grip,
        })
    }

    /// The handle under the pointer at `at` (none away from the view or from a handle) is lit:
    /// the view is drawn again when that changed.
    fn light_axis(&mut self, at: Option<(f64, f64)>) {
        let under = at.and_then(|at| self.ui.at(at));
        self.light_axis_under(at, under);
    }

    /// [`Running::light_axis`], `under` the piece of the window already found under the pointer
    /// at `at`: a handle is lit only where no piece lies.
    fn light_axis_under(&mut self, at: Option<(f64, f64)>, under: Option<Hit>) {
        let lit = at
            .filter(|at| under.is_none() && self.in_scene(*at))
            .and_then(|at| self.axis_at(at))
            .map(|handle| handle.axis);
        if lit != self.axis_lit {
            self.axis_lit = lit;
            self.woken = true;
        }
    }

    /// What the drag of `handle` gives its entity ([`Pose::value`]), the mouse at `at`: by the
    /// steps of the bar of the view when the snapping is on, the three axes scaled by as much with
    /// Shift. None along an axis held, whose handle nothing follows.
    fn handle_value(&self, handle: Handle, at: (f64, f64)) -> Option<Vec3> {
        let Handle {
            entity,
            way,
            axis,
            from,
            grip,
        } = handle;
        if way == PoseWay::Move && self.axis_held(entity, axis) {
            return None;
        }
        let ray = space::ray_through(&self.session.editor.camera, self.zones.view, at);
        let snapping = self.session.editor.kept().snapping;
        let to = from.dragged(Dragged {
            way,
            axis,
            slid: grip.slid(&ray)?,
            reach: grip.reach,
            uniform: self.modifiers.holds(KeyModifiers::SHIFT),
            step: snapping.then(|| self.tools.step_of(way)),
        });
        Some(to.value(way))
    }

    /// Of the entities with a shape whose middle the view shows, the one nearest the eye, and
    /// where it is in the view: where `--open colour` and the self-test click to choose it.
    fn nearest_in_view(&mut self) -> Option<((f64, f64), EntityHandle)> {
        let view = self.zones.view;
        let camera = self.session.editor.camera;
        let scene = space::Scene::new(&camera, view, None);
        let eye = camera.eye();
        let mut nearest: Option<(f32, (f64, f64), EntityHandle)> = None;
        let walked = self.session.swarm.visit(|entity, seen| {
            if seen.kind != EntityKind::Cube || !seen.shown {
                return;
            }
            let distance = (seen.at - eye).length();
            if let Some(point) = scene
                .screen_of(seen.at)
                .filter(|point| view.contains_exact(*point))
                && nearest.is_none_or(|(best, _, _)| distance < best)
            {
                nearest = Some((distance, point, entity));
            }
        });
        walked.ok()?;
        nearest.map(|(_, point, entity)| (point, entity))
    }

    /// Gives `event` to the panel of things to place; a thing taken is placed, if the engine
    /// places it.
    fn give_shelves(&mut self, event: widgets::Event<'_>) {
        let Some(rect) = self.ui.rect_of(Hit::Shelves) else {
            return;
        };
        let catalog = panels::Palette::new(self.language, &self.session.editor);
        let all = Label::PlaceCategory.text(self.language);
        let before = self.inputs.shelves.offset();
        let intent = self.inputs.shelves.event_listed(
            event,
            (&self.text, &self.inputs.look),
            rect,
            (&catalog, all),
        );
        let after = self.inputs.shelves.offset();
        self.scrolled_by(PanelId::Palette.rank(), (before, after));
        self.take_shelf(intent);
    }

    /// Gives `event` to the tree of the scene and plays what it asks: a row chosen chooses its
    /// entity, its eye shows or hides it, Delete removes what is chosen; the row it scrolled to is
    /// the row of the session. Drawn again only when what it shows changed. Whether it took the
    /// event (a key it plays nothing for goes on to the shortcuts).
    fn give_tree(&mut self, event: widgets::Event<'_>) -> bool {
        let Some(rect) = self.ui.rect_of(Hit::Tree) else {
            return false;
        };
        // A name typed over takes the keys and the text, and a press in it; a press elsewhere
        // keeps what was typed, then plays on the tree.
        if self.inputs.renaming.is_some() && self.give_rename(rect, event) {
            return true;
        }
        // The menu of a right click open: the keys go to it; a press, the wheel or the loss of
        // the focus close it (the press then plays where it was given again), and a right click
        // closes it and opens the menu of its own row.
        if self.inputs.scene_menu.is_open() {
            let state = self.scene_state();
            let lines = crate::scene_menu::lines(self.language, state, &self.session.shortcuts);
            let intent = self
                .inputs
                .scene_menu
                .event_opener(event, &widgets::Entries(&lines));
            self.take_scene_menu(intent);
            if matches!(
                event,
                widgets::Event::Key(..)
                    | widgets::Event::Down(..)
                    | widgets::Event::Wheel(..)
                    | widgets::Event::FocusLost
            ) {
                return true;
            }
        }
        let look = self.inputs.look;
        let before = self.inputs.tree;
        let branches = panels::SceneBranches {
            rows: &self.tree_rows,
            root: Label::SceneRoot.text(self.language),
            chosen: &self.session.editor.kept().selection,
            open: panels::scene_open(&self.session.editor),
        };
        let intent = self.inputs.tree.event(event, &look, rect, &branches);
        let source = source_of(event);
        // The row it scrolled to is the session's, by the command that scrolls it.
        let first = self.inputs.tree.offset() / look.control.max(1);
        let moved = first - i64::try_from(self.inputs.tree_first).unwrap_or(i64::MAX);
        if moved != 0 {
            self.inputs.tree_first = usize::try_from(first).unwrap_or(0);
            let rows_per_line = self.session.settings.editor().wheel_rows;
            self.call(
                Action::Scroll(command::wheel_lines(moved, rows_per_line)),
                source,
            );
        }
        if self.inputs.tree != before || intent != widgets::TreeIntent::None {
            self.stale_panel(PanelId::SceneTree);
        }
        match intent {
            // The root stands for the scene: its chevron folds it, a press on it chooses nothing.
            widgets::TreeIntent::Row(0, widgets::RowIntent::Fold(open)) => {
                self.call(Action::SceneOpen(open), source);
            }
            widgets::TreeIntent::Row(0, widgets::RowIntent::Choose { .. }) => {
                self.call(Action::ChooseNone, source);
            }
            widgets::TreeIntent::Row(index, widgets::RowIntent::Choose { extend, add }) => {
                if let Some(entity) = self.tree_rows.entity(index) {
                    if extend {
                        self.call(Action::ChooseTo(entity), source);
                    } else {
                        self.choose(entity, add, source);
                    }
                }
            }
            // F2 opens the name of the entity of the row to be typed over.
            widgets::TreeIntent::Row(index, widgets::RowIntent::Rename) => {
                if let Some(entity) = self.tree_rows.entity(index) {
                    self.start_rename(entity);
                }
            }
            // Enter frames the entity, as the menu's « Cadrer la sélection » would.
            widgets::TreeIntent::Row(index, widgets::RowIntent::Open) => {
                if let Some(entity) = self.tree_rows.entity(index) {
                    self.call(Action::Frame(entity), source);
                }
            }
            widgets::TreeIntent::Row(index, widgets::RowIntent::Show(shown)) => {
                if let Some(entity) = self.tree_rows.entity(index) {
                    self.call(Action::Show(entity, shown), source);
                }
            }
            widgets::TreeIntent::Remove => self.call_key(Action::Remove),
            widgets::TreeIntent::Menu(index, point) => self.open_scene_menu(index, point),
            // F2 with no row walked to by the tree: the entity chosen, from the view.
            widgets::TreeIntent::None
                if matches!(event, widgets::Event::Key(widgets::Key::Rename, _)) =>
            {
                if let Some(entity) = self.session.editor.kept().selection.lead() {
                    self.start_rename(entity);
                }
            }
            _ => {}
        }
        intent != widgets::TreeIntent::None || event.is_pointer() || self.inputs.renaming.is_some()
    }

    /// Opens the name of `entity` in the tree to be typed over, all of it selected: what is
    /// typed replaces it.
    fn start_rename(&mut self, entity: EntityHandle) {
        // Not while a world is being made: the name would be refused.
        if self.session.editor.edits_refused().is_some() {
            return;
        }
        let Some(values) = self.session.swarm.read(entity) else {
            return;
        };
        // A gesture, not an image: its name is written once here.
        let mut name = String::new();
        panels::write_name(&mut name, values.naming, self.session.names.all());
        self.inputs.rename.open(&name);
        self.inputs.renaming = Some(entity);
        self.layer_stale = true;
        self.woken = true;
    }

    /// Gives `event` to the name typed over in the tree at `list`: validated (Enter, a press
    /// elsewhere, the focus lost), the name typed, its spaces at the ends left out, is given by
    /// its command if it is not empty and not the one it had; Escape leaves it as it was. Whether
    /// the field took the event (a press elsewhere goes on to the tree).
    fn give_rename(&mut self, list: Rect, event: widgets::Event<'_>) -> bool {
        // Time passing changes nothing of the name typed: the tree under it says if its bar hid.
        let Some(entity) = self
            .inputs
            .renaming
            .filter(|_| !matches!(event, widgets::Event::Tick(_)))
        else {
            return false;
        };
        // Where the name lies, if its row is in view; else nowhere: a press anywhere is
        // elsewhere.
        let look = self.inputs.look;
        let count = self.tree_rows.count();
        let none = crate::selection::Selection::default();
        let field = self
            .tree_rows
            .read()
            .find(|(_, read)| *read == entity)
            .map_or_else(Rect::default, |(index, _)| {
                let row = self.inputs.tree.row_rect(&look, list, (count, index));
                let branches = panels::SceneBranches {
                    rows: &self.tree_rows,
                    root: "",
                    chosen: &none,
                    open: true,
                };
                let spec = widgets::Branches::row(&branches, index);
                widgets::TreeRow::rename_rect(&look, row, (&spec, None))
            });
        self.layer_stale = true;
        self.woken = true;
        let renamed = match self.inputs.rename.event(event, field, &look, &self.text) {
            widgets::NameIntent::None => return Self::rename_takes(event, field),
            widgets::NameIntent::Closed => None,
            widgets::NameIntent::Renamed(words) => Some(words.to_owned()),
        };
        self.inputs.renaming = None;
        if let Some(name) = renamed {
            self.name_entity(entity, name);
        }
        Self::rename_takes(event, field)
    }

    /// Names `entity` `name`, by its command (`editor.entity_name.set`), typed in a field.
    fn name_entity(&mut self, entity: EntityHandle, name: String) {
        let args = command::NameArgs {
            entity: command::entity_args(entity),
            name,
        };
        self.send(
            command::commands::EntityNameSetCommand::REF.name,
            &args,
            Source::Key,
        );
    }

    /// Whether a name typed over at `field` keeps `event` from the tree: its keys and its text,
    /// a press in it.
    fn rename_takes(event: widgets::Event<'_>, field: Rect) -> bool {
        match event {
            widgets::Event::Down(point, _) => field.contains(point),
            widgets::Event::Key(..) | widgets::Event::Text(_) => true,
            _ => false,
        }
    }

    /// The rows of the tree of the folders of the file browser.
    fn folder_branches(&self) -> panels::FolderBranches<'_> {
        panels::FolderBranches {
            language: self.language,
            project: &self.project,
            collections: &self.inputs.collections,
            open: self.session.editor.kept().folders_open,
        }
    }

    /// Gives `event` to the tree of the folders of the file browser and plays what it asks:
    /// the « + » of the collections makes one, under the name the editor of the style gives a new
    /// one; the chevron of the collections or of the project (or Right and Left on its row) opens
    /// or folds it, by its command; the wheel scrolls it. Drawn again only when what it shows
    /// changed.
    fn give_folders(&mut self, event: widgets::Event<'_>) -> bool {
        let Some(rect) = self.ui.rect_of(Hit::Folders) else {
            return false;
        };
        let mut tree = self.inputs.folders;
        let branches = self.folder_branches();
        let given = give_rows(&mut tree, (event, &self.inputs.look, rect), &branches);
        let intent = given.intent;
        let folded = match intent {
            widgets::TreeIntent::Row(index, widgets::RowIntent::Fold(open)) => branches
                .branch_of(index)
                .map(|branch| Action::FolderBranch(branch, open)),
            _ => None,
        };
        self.inputs.folders = tree;
        if intent
            == widgets::TreeIntent::Row(panels::FOLDER_COLLECTIONS, widgets::RowIntent::Action)
        {
            let name = Label::CollectionNew.text(self.language).to_owned();
            let args = command::NamedArgs { name };
            self.send(
                command::commands::CollectionCreateCommand::REF.name,
                &args,
                Source::Button,
            );
        }
        if let Some(action) = folded {
            self.call(action, source_of(event));
        }
        self.browser_given(&given, crate::session::FOLDERS_SCROLL)
    }

    /// What follows an event given to a list of the file browser, whose place among the places that
    /// scroll is `place`: the browser drawn again when what it shows changed, its scroll kept.
    /// Whether the event was the list's.
    fn browser_given(&mut self, given: &GivenRows, place: usize) -> bool {
        if given.used {
            self.stale_panel(PanelId::Files);
        }
        self.scrolled_by(place, given.moved);
        given.used
    }

    /// Gives `event` to the list of the file browser shown as a list: a row chosen chooses its
    /// folder, by the command that chooses one; the wheel scrolls it. Drawn again only when what
    /// it shows changed.
    fn give_file_list(&mut self, event: widgets::Event<'_>) -> bool {
        let Some(rect) = self.ui.rect_of(Hit::FileList) else {
            return false;
        };
        let branches = panels::FileBranches {
            project: &self.project,
            rows: &self.file_rows,
            kind: ("", ""),
            chosen: self.session.editor.kept().folder,
        };
        let tree = &mut self.inputs.files_list;
        let given = give_rows(tree, (event, &self.inputs.look, rect), &branches);
        let source = source_of(event);
        match given.intent {
            widgets::TreeIntent::Row(index, widgets::RowIntent::Choose { .. }) => {
                if let Some(place) = self.file_rows.place(index)
                    && matches!(
                        usize::try_from(place)
                            .ok()
                            .and_then(|at| self.project.entry(at)),
                        Some(panels::FileEntry::Folder(_))
                    )
                {
                    self.call(Action::Folder(place), source);
                }
            }
            widgets::TreeIntent::Row(index, widgets::RowIntent::Open) => {
                self.open_scene_row(index, source);
            }
            _ => {}
        }
        self.browser_given(&given, PanelId::Files.rank())
    }

    /// Gives `event` to the trail of folders at the foot of the file browser: the folder shown
    /// (the project's, the browser walks no other yet), chosen, is shown whole again, its search
    /// emptied. Drawn again only when what it shows changed.
    fn give_crumbs(&mut self, event: widgets::Event<'_>) {
        let Some(rect) = self.ui.rect_of(Hit::Crumbs) else {
            return;
        };
        let before = self.inputs.crumbs;
        let items = [self.project.name.as_str()];
        let intent = self
            .inputs
            .crumbs
            .event(event, (&self.text, &self.inputs.look), rect, &items);
        let chosen_last = intent == Intent::Chosen(items.len() - 1);
        if self.inputs.crumbs != before {
            self.stale_panel(PanelId::Files);
        }
        if chosen_last {
            if let Some(bar) = self.inputs.bars.get_mut(usize::from(panels::BAR_FILES)) {
                bar.clear_query();
            }
            if let Some(index) = crate::ui::search_of(PanelId::Files) {
                self.filter(index, String::new());
            }
            self.layer_stale = true;
        }
    }

    /// The row of rank `rank` among the rows of entities of the tree drawn, where it lies and its
    /// entity (the self-test).
    fn tree_row(&self, rank: usize) -> Option<((f64, f64), EntityHandle)> {
        let list = self.ui.rect_of(Hit::Tree)?;
        let (index, entity) = self.tree_rows.read().nth(rank)?;
        let count = self.tree_rows.count();
        let row = self
            .inputs
            .tree
            .row_rect(&self.inputs.look, list, (count, index));
        Some((row.centre(), entity))
    }

    /// What the panel of things to place meant: drawn again only when what it shows changed; a
    /// thing taken is placed, if the engine places it.
    fn take_shelf(&mut self, intent: widgets::ShelfIntent) {
        // What the palette shows that is kept (its categories folded, the one shown, its
        // search), by their commands.
        self.take_palette_folds();
        if intent == widgets::ShelfIntent::Searched
            && let Some(place) = crate::ui::search_of(PanelId::Palette)
        {
            let words = self.inputs.shelves.query().to_owned();
            self.filter(place, words);
        }
        if intent == widgets::ShelfIntent::None {
            return;
        }
        self.layer_stale = true;
        self.woken = true;
        // What waits while a world is being made is greyed: never taken ([`panels::Palette`]).
        if let widgets::ShelfIntent::Take(category, index) = intent
            && let Some(action) = panels::placed(category, index)
        {
            self.call(action, Source::Button);
        }
    }

    /// Whether Enter breaks a line in the control with the focus (the prompt of a form, edited),
    /// so that the edit goes on after it.
    fn focus_breaks_lines(&self) -> bool {
        match self.focus {
            Some(Hit::Form(place)) => self
                .inputs
                .forms
                .get(usize::from(place))
                .is_some_and(widgets::Form::breaks_lines),
            _ => false,
        }
    }

    /// A press on `under`, another control than the one with the focus: its edit ends (it keeps
    /// what was typed), and the focus is let go.
    fn end_edit_off(&mut self, under: Option<Hit>) {
        if self.focus.is_some() && self.focus != under {
            self.give_focused(widgets::Event::FocusLost);
            self.focus = None;
        }
    }

    /// Gives `event` to the control that has the focus, if any, and turns what it meant into
    /// commands: a line of the transform moves its entity ([`Self::give_vector`]); a search keeps
    /// its words. Whether a control took it.
    fn give_focused(&mut self, event: widgets::Event<'_>) -> bool {
        let Some(focus) = self.focus else {
            return false;
        };
        let rect = self.ui.rect_of(focus).unwrap_or_default();
        let intent = match focus {
            Hit::Vector(place) => return self.give_vector(place, event),
            Hit::Search(index) => {
                let Some(field) = self.inputs.searches.get_mut(usize::from(index)) else {
                    return false;
                };
                field.event(event, rect, &self.inputs.look, &self.text)
            }
            Hit::EntityName => {
                let field = &mut self.inputs.entity_name;
                if !field.is_editing() {
                    self.naming = self.session.editor.kept().selection.lead();
                }
                let intent = field.event(event, rect, &self.inputs.look, &self.text);
                // The name kept names again the entity it was typed for, by its command: one step
                // of undo; an empty name is refused, and the field shows the name the entity keeps.
                let kept = (intent == Intent::Submitted && field.changed())
                    .then(|| field.text().to_owned());
                self.stale_hit(focus);
                if let (Some(name), Some(entity)) = (kept, self.naming) {
                    self.name_entity(entity, name);
                }
                return true;
            }
            Hit::Colour(place) => {
                // Its swatch opens its picker in a window of its own, or brings it to the front;
                // its value typed here changes the entity as it goes.
                let Some(field) = self.inputs.colours.get_mut(usize::from(place)) else {
                    return false;
                };
                let intent = field.event_field(event, rect, &self.inputs.look, &self.text);
                self.stale_hit(focus);
                // Its value typed while its picker is open: the picker shows it.
                if let Some(picker) = self.picker.as_mut()
                    && intent != widgets::ColorIntent::None
                    && picker.owner
                        == PickerOwner::Properties(
                            place,
                            self.session.editor.kept().selection.lead(),
                        )
                {
                    picker.pane.stale = true;
                }
                if intent == widgets::ColorIntent::Opened {
                    // The window of the picker takes the keys: the swatch gives the focus back.
                    self.picker_front = true;
                    self.focus = None;
                }
                self.follow_colour(self.session.editor.kept().selection.lead(), intent, None);
                return true;
            }
            Hit::Shelves => {
                self.give_shelves(event);
                return true;
            }
            Hit::Tree => return self.give_tree(event),
            Hit::Crumbs => {
                self.give_crumbs(event);
                return true;
            }
            Hit::Tools(bar) => return self.give_tools(bar, event),
            Hit::Bar(place) => {
                self.give_bar(place, event);
                return true;
            }
            Hit::LogBar => {
                self.give_log_bar(event);
                return true;
            }
            Hit::Project => return self.give_project(event, rect),
            Hit::Tabs => {
                let setup = (&self.text, &self.inputs.look);
                let ask = self.inputs.documents.event_band(event, setup, rect);
                self.take_documents(ask);
                return true;
            }
            Hit::ProjectTabs => {
                let setup = (&self.text, &self.inputs.look);
                let ask = self.inputs.project_tabs.event_band(event, setup, rect);
                self.take_strip(ask);
                return true;
            }
            Hit::CalibratorList => {
                self.give_calibrator_list(event, rect);
                return true;
            }
            Hit::CalibratorLayouts => return self.give_calibrator_layouts(event, rect),
            Hit::CalibratorSplit => {
                self.give_calibrator_split(event);
                return true;
            }
            Hit::Status(place) => {
                self.give_status(place, event, rect);
                return true;
            }
            // A list of folders or of files takes only the keys it moves or opens with: the
            // others (Command and Z, Delete…) go on to the editor.
            Hit::Folders => return self.give_folders(event),
            Hit::FileList => return self.give_file_list(event),
            Hit::FileTiles => {
                let side = self.inputs.files_tile.unwrap_or(self.inputs.look.tile.0);
                let count = self.file_rows.tiles();
                let before = self.inputs.files_tiles;
                let intent = self.inputs.files_tiles.event(
                    event,
                    (&self.text, &self.inputs.look),
                    (rect, self.inputs.files_tiles_offset),
                    (widgets::TileLay::Grid(side), count),
                );
                let used = self.inputs.files_tiles != before || intent != widgets::TileIntent::None;
                if let widgets::TileIntent::Open(index) = intent {
                    self.open_scene_row(index, Source::Mouse);
                }
                if used {
                    self.stale_hit(focus);
                }
                return used;
            }
            Hit::Form(place) => {
                let intent = panels::give_form(
                    &mut self.inputs,
                    &self.text,
                    (place, self.language),
                    (event, rect),
                );
                let kept = &self.session.editor.kept().fields.forms;
                // An edit given up (Escape) shows what is kept, which a command from elsewhere may
                // have written meanwhile: never the value of before sent over it.
                if let widgets::FormIntent::Cancelled(index) = intent {
                    panels::form_show_kept(&mut self.inputs, place, (index, kept));
                }
                // Every value final that differs from what is kept, by its command, whatever
                // ended its edit: read only when the event moved the form, and one sent is not
                // sent again while its call waits.
                if intent != widgets::FormIntent::None {
                    let to_keep = panels::form_to_keep(&self.inputs, place, kept);
                    for (field, words) in to_keep {
                        if self.forms_sent.first((&field, &words)) {
                            self.set_field(field, words, None);
                        }
                    }
                }
                self.stale_hit(focus);
                return true;
            }
            Hit::List(place) => {
                let (words, count, chosen) = self.list_choices(place);
                let Some(select) = self.inputs.lists.get_mut(usize::from(place)) else {
                    return false;
                };
                if let Intent::Chosen(now) =
                    select.event_field(event, rect, (&words[..count], chosen))
                {
                    self.choose_in_list(place, now);
                }
                self.layer_stale = true;
                self.woken = true;
                return true;
            }
            Hit::Model => {
                let size = if self.surface.owner() == Some(Owner::Model) {
                    self.surface.size()
                } else {
                    (0, 0)
                };
                let intent = self.inputs.model.event_field(
                    event,
                    (&self.text, &self.inputs.look),
                    (rect, &panels::SampleModels),
                    size,
                );
                if let widgets::ModelIntent::Chosen(index) = intent {
                    self.choose_model(index);
                }
                self.layer_stale = true;
                self.woken = true;
                return true;
            }
            Hit::Asset(place) => {
                let files = crate::sample_data::ASSET_FILES
                    .get(usize::from(place))
                    .copied()
                    .unwrap_or(&[]);
                let chosen = self
                    .inputs
                    .asset_chosen
                    .get(usize::from(place))
                    .copied()
                    .flatten();
                let spec = panels::asset_spec(place, self.language, chosen);
                let Some(field) = self.inputs.assets.get_mut(usize::from(place)) else {
                    return false;
                };
                let intent =
                    field.event_field(event, (&self.text, &self.inputs.look), (rect, &spec), files);
                self.take_asset(place, intent);
                self.layer_stale = true;
                self.woken = true;
                return true;
            }
            // The column of kinds and the tiles of the library take the pointer, and only the
            // keys they move or open with: the others (Command and Q, Command and Z…) go on to
            // the editor.
            Hit::LibraryKinds(place) => {
                let language = self.language;
                let changed =
                    panels::library_column_event(&mut self.inputs, (place, rect), event, language);
                if changed {
                    self.stale_hit(focus);
                    self.take_library(place);
                }
                return changed || event.is_pointer();
            }
            Hit::LibraryTiles(place) => {
                return self.give_library_tiles(place, event) || event.is_pointer();
            }
            _ => return false,
        };
        self.stale_hit(focus);
        if let (Hit::Search(index), Intent::Edited | Intent::Reverted) = (focus, intent) {
            let words = self
                .inputs
                .searches
                .get(usize::from(index))
                .map_or_else(String::new, |field| field.text().to_owned());
            self.filter(index, words);
        }
        true
    }

    /// The middle of the line of the recent documents in the column of the library of the
    /// welcome, as last laid, if it lists them.
    fn recent_family_point(&self) -> Option<(f64, f64)> {
        let place = crate::ui::LibraryPlace::Start;
        let rect = self.ui.rect_of(Hit::LibraryKinds(place))?;
        let (_, recent) = panels::library_recent(&self.inputs, place);
        let look = &self.inputs.look;
        let column = panels::LibraryColumn::new(self.language, recent, look.text);
        let lines = column.lines().0.len();
        if column.kind_at(0).is_some() {
            return None;
        }
        let line = self
            .inputs
            .library_at(place)
            .kinds
            .line_rect(look, rect, (lines, 0));
        Some(line.centre())
    }

    /// The middle of the tile of the recent document of place `document` in the welcome, its
    /// family in front, as last laid.
    fn recent_tile_point(&self, document: usize) -> Option<(f64, f64)> {
        let rect = self
            .ui
            .rect_of(Hit::LibraryTiles(crate::ui::LibraryPlace::Start))?;
        let rank = self
            .inputs
            .documents
            .recent()
            .iter()
            .position(|one| *one == document)?;
        let side = crate::theme::px(crate::theme::chart().library_tile, self.scale());
        let tile = widgets::Tiles::place(
            &self.text,
            &self.inputs.look,
            (rect, 0),
            widgets::TileLay::Grid(side),
            rank,
        );
        Some(tile.centre())
    }

    /// Gives `event`, a move of the pointer or its leaving, to `hit`: the band of the tabs of the
    /// documents, the tiles of a library, or the run of the layouts of the calibrator.
    fn give_tabs_or_tiles(&mut self, hit: Hit, event: widgets::Event<'_>) {
        match hit {
            Hit::CalibratorLayouts => {
                let rect = self.ui.rect_of(hit).unwrap_or_default();
                self.give_calibrator_layouts(event, rect);
            }
            Hit::Tabs => {
                let rect = self.ui.rect_of(hit).unwrap_or_default();
                let setup = (&self.text, &self.inputs.look);
                let ask = self.inputs.documents.event_band(event, setup, rect);
                self.take_documents(ask);
            }
            Hit::ProjectTabs => {
                let rect = self.ui.rect_of(hit).unwrap_or_default();
                let setup = (&self.text, &self.inputs.look);
                let ask = self.inputs.project_tabs.event_band(event, setup, rect);
                self.take_strip(ask);
            }
            Hit::LibraryTiles(place) => {
                self.give_library_tiles(place, event);
            }
            _ => {}
        }
    }

    /// Gives `event` to the tiles of the library at `place`, as last laid: the tile under the
    /// pointer lit, a template chosen, a recent document picked or opened again. Drawn again only
    /// when what they show changed, the session told which document is in front. Whether they
    /// changed.
    fn give_library_tiles(
        &mut self,
        place: crate::ui::LibraryPlace,
        event: widgets::Event<'_>,
    ) -> bool {
        let Some(rect) = self.ui.rect_of(Hit::LibraryTiles(place)) else {
            return false;
        };
        let side = crate::theme::px(crate::theme::chart().library_tile, self.scale());
        let found = (
            panels::library_searched(&self.session, place),
            self.language,
        );
        let ask = panels::library_tiles_event(
            &mut self.inputs,
            (place, (rect, side)),
            (event, &self.text),
            found,
        );
        if ask == crate::documents::DocumentAsk::Changed {
            self.take_library(place);
        }
        self.take_documents(ask);
        ask == crate::documents::DocumentAsk::Changed
    }

    /// Gives `event` to the line of the vector of place `place` and turns what it meant into
    /// commands. How an entity with a shape stands (its position, its rotation, its scale) follows
    /// its values: given to it while they change (no step of undo), once when they are final, or
    /// put back to their defaults (one step each), put back when the edit is undone; an axis held
    /// or let go is kept for the entity, a way of editing no undo takes back. A vector the engine
    /// does not move only unfolds: a press elsewhere than on its name is not given to it. Whether
    /// it took the event: a key or a text only while a value is typed (else it is a shortcut).
    fn give_vector(&mut self, place: u8, event: widgets::Event<'_>) -> bool {
        use widgets::VectorIntent;
        let Some(VectorPlayed {
            intent,
            taken,
            to,
            redrawn,
        }) = play_vector(&mut self.inputs, &self.ui, (place, event), &self.text)
        else {
            return false;
        };
        if redrawn {
            self.stale_hit(Hit::Vector(place));
        }
        let live = self.inputs.vector_live(place);
        let Some(entity) = self.session.editor.kept().selection.lead().filter(|_| live) else {
            return taken;
        };
        let Some(way) = panels::pose_way_of(place) else {
            return taken;
        };
        let stands = self.session.swarm.read(entity).map(|values| values.pose());
        let began = self.gesture.map(|(.., from)| from).or(stands);
        let axis = match intent {
            VectorIntent::Axis(axis, _) => Some(axis),
            _ => None,
        };
        let to = began.map_or(to, |began| field_asks((way, axis), began, to));
        match intent {
            VectorIntent::Axis(_, Intent::Changed(_)) => {
                if let Some(from) = began {
                    self.gesture = Some((entity, way, from));
                    self.call_step(Action::Place(entity, way, to), Source::Mouse);
                }
            }
            VectorIntent::Axis(_, Intent::Committed(_)) => {
                self.gesture = None;
                if began.is_some_and(|from| from.value(way) != to) {
                    self.call(Action::Move(entity, way, to), Source::Key);
                }
            }
            VectorIntent::Axis(_, Intent::Cancelled(_)) => {
                if let Some((entity, way, from)) = self.gesture.take() {
                    self.call(Action::Place(entity, way, from.value(way)), Source::Key);
                }
            }
            VectorIntent::Reset => {
                if stands.is_some_and(|from| from.value(way) != to) {
                    self.call(Action::Move(entity, way, to), Source::Button);
                }
            }
            VectorIntent::Held(axis, held) => {
                // Shown at once, kept by its command.
                self.set_field(format!("axis_held.{axis}"), held.to_string(), Some(entity));
                panels::hold_axis(&mut self.inputs.held_axes, (entity, axis), held);
            }
            _ => {}
        }
        taken
    }

    /// The time that passed, as the controls read it: the milliseconds since the opening.
    fn tick(&self) -> widgets::Event<'static> {
        widgets::Event::Tick(self.now_ms())
    }

    /// Whether a bar of a list of the main window still shows a moment after a scroll (its
    /// thumb let go, its track pressed): their hiding is then armed.
    fn bars_linger(&self) -> bool {
        self.inputs.tree.lingers()
            || self.inputs.folders.lingers()
            || self.inputs.files_list.lingers()
            || self.inputs.shelves.lingers()
    }

    /// Whether the bar of the list in the surface of `level` still shows a moment after a scroll
    /// (the lists with a bar: the models, the flyouts of the status bar).
    fn surface_lingers(&self, level: widgets::Level) -> bool {
        let host = match level {
            widgets::Level::List => &self.surface,
            widgets::Level::Sub => &self.sub_surface,
        };
        match host.owner() {
            Some(Owner::Model) => self.inputs.model.lingers(),
            Some(Owner::Status(place)) => self
                .inputs
                .status
                .get(usize::from(place))
                .is_some_and(widgets::StatusFlyout::lingers),
            _ => false,
        }
    }

    /// A view scrolled: where the bars show only while scrolling, they are due to hide a moment
    /// after, when the clock is given to them again ([`Self::hide_bars`]).
    fn scrolled(&mut self) {
        let look = self.inputs.look;
        if look.scroll_shown == widgets::ScrollShown::WhileScrolling {
            self.bars_due = Some(Instant::now() + Duration::from_millis(look.scroll_linger));
        }
    }

    /// Each turn of the loop, before the surfaces follow the controls: when a menu of a button
    /// waits for the clock and its instant came, the clock is given to the menus (the one the
    /// pointer left closes, the list open opens the submenu the pointer rested on, or closes the
    /// one open); then one menu stays open, and the loop learns when to wake next.
    fn menu_turn(&mut self, now: Instant) {
        if self.menu_due.is_some_and(|due| due <= now) {
            self.give_surface(widgets::Level::List, self.tick());
            self.layer_stale = true;
        }
        self.one_menu();
        self.follow_menu_due();
    }

    /// When the bars shown by a scroll are due: the clock is given to every control whose bar
    /// may show (the panel of things to place, the tree, the folders, the list of files, the
    /// window of settings, the other windows); each draws itself again only if its bar hides, so
    /// no image comes when no bar was showing.
    fn hide_bars(&mut self, now: Instant) {
        if self.bars_due.is_none_or(|due| due > now) {
            return;
        }
        self.bars_due = None;
        let tick = self.tick();
        self.give_shelves(tick);
        self.give_tree(tick);
        self.give_folders(tick);
        self.give_file_list(tick);
        self.give_settings(tick);
        for index in 0..self.windows.len() {
            self.give_window(index, tick);
        }
        // A list open in a surface of its own, its bar still showing: drawn again as it hides.
        for level in [widgets::Level::List, widgets::Level::Sub] {
            if self.surface_lingers(level) {
                self.give_surface(level, tick);
            }
        }
    }

    /// Whether the axis `axis` of the position of `entity` is held: nothing moves it.
    fn axis_held(&self, entity: EntityHandle, axis: usize) -> bool {
        let held = panels::axes_held(&self.inputs.held_axes, entity);
        held.get(axis).copied().unwrap_or(false)
    }

    /// Calls the command that keeps `words` in the search of place `index`.
    fn filter(&mut self, index: u8, words: String) {
        let args = command::FilterArgs {
            panel: u32::from(index),
            words,
        };
        self.send(
            command::commands::FilterSetCommand::REF.name,
            &args,
            Source::Key,
        );
        self.woken = true;
    }

    /// The mouse is at `cursor`: the piece under it is lit; the layer is painted again if that
    /// changed.
    fn hover(&mut self) {
        let under = self.pointer.at().and_then(|at| self.ui.at(at));
        self.hover_under(under);
    }

    /// [`Running::hover`], `under` the piece of the window already found under the pointer.
    fn hover_under(&mut self, under: Option<Hit>) {
        if under != self.ui.hovered {
            // Only what shows the piece left and the piece under the pointer is drawn again.
            let left = std::mem::replace(&mut self.ui.hovered, under);
            for hit in [left, under].into_iter().flatten() {
                self.stale_hit(hit);
            }
            self.woken = true;
        }
        self.follow_pointer();
    }

    /// Gives the window the shape of the pointer of what lies under it, as its control says, when
    /// it changed: the hand over what is pressed, the bar of text over a field, the arrows over
    /// an edge (all along its drag), not allowed over what cannot be played.
    fn follow_pointer(&mut self) {
        let wanted = self.pointer_wanted();
        // An event of the window of a panel of its own: its window takes the shape.
        if let Some(panel) = self.apart {
            if let Some(detached) = self.detached.iter_mut().find(|one| one.panel == panel) {
                detached.pane.follow_pointer(wanted);
            }
            return;
        }
        if wanted != self.pointer_shape {
            self.pointer_shape = wanted;
            self.window.set_cursor(crate::panes::system_pointer(wanted));
        }
    }

    /// The pointer left the window: what it lit is put out, each control that follows it told so,
    /// and the pointer given back its arrow.
    fn pointer_left(&mut self) {
        // A menu or a list a click opened lies in a window of its own, and the pointer leaves this
        // one to go to it: then the controls are told the pointer is gone, not that they lost the
        // focus, which would close it.
        let lost = left_event(self.surface.owner().is_some(), mods_of(self.modifiers));
        // Each piece is over nothing now: the one the pointer was over hears it left.
        if hovered(false, &mut self.over_shelves) {
            self.give_shelves(lost);
        }
        if hovered(false, &mut self.over_tree) {
            self.give_tree(lost);
        }
        if hovered(false, &mut self.over_folders) {
            self.give_folders(lost);
        }
        if hovered(false, &mut self.over_crumbs) {
            self.give_crumbs(lost);
        }
        for place in hovered_place(None, &mut self.over_bar) {
            self.give_bar(place, lost);
        }
        if hovered(false, &mut self.over_log_bar) {
            self.give_log_bar(lost);
        }
        if hovered(false, &mut self.over_project)
            && let Some(rect) = self.ui.rect_of(Hit::Project)
        {
            self.give_project(lost, rect);
        }
        for hit in hovered_place(None, &mut self.over_tabs_or_tiles) {
            self.give_tabs_or_tiles(hit, lost);
        }
        // A line of a vector being edited keeps its edit.
        for place in hovered_place(None, &mut self.over_vector) {
            if self.focus != Some(Hit::Vector(place)) {
                self.give_vector(place, lost);
            }
        }
        for bar in hovered_place(None, &mut self.over_tools) {
            let state = (view_tools::Held::of(&self.session.editor), self.language);
            let setup = (&self.text, &self.inputs.look);
            let _ = self.tools.event(bar, lost, setup, state);
            self.overlays_stale = true;
            self.tool_tip = None;
        }
        self.light_axis(None);
        self.layer_stale = true;
        self.woken = true;
        self.hover();
    }

    /// The shape of the pointer over the handle of `edge`, as the handle says.
    fn edge_cursor(&self, edge: Edge) -> widgets::Cursor {
        self.sash_place(edge)
            .map_or(widgets::Cursor::Default, |(_, spec, _)| {
                widgets::Sash::cursor(&spec)
            })
    }

    /// The shape of the pointer of what lies under it.
    fn pointer_wanted(&mut self) -> widgets::Cursor {
        use widgets::Cursor;
        if let Some(Drag::Edge(edge)) = self.drag {
            return self.edge_cursor(edge);
        }
        let Some(hit) = self.pointer.at().and_then(|at| self.ui.at(at)) else {
            return Cursor::Default;
        };
        let piece = self.ui.rect_of(hit).unwrap_or_default();
        if let Some(cursor) = status_cursor(&self.zones, piece) {
            return cursor;
        }
        if let Hit::Tools(bar) = hit {
            // The item of the bar under the pointer, as the bar says; between its items, the
            // arrow.
            let state = (view_tools::Held::of(&self.session.editor), self.language);
            return match self.tool_tip {
                Some((tipped, index, _)) if tipped == bar => self.tools.cursor(bar, index, state),
                _ => Cursor::Default,
            };
        }
        let inputs = &self.inputs;
        // Where the piece lies and the point over it, for the pieces that say it point by point.
        let rect = self.ui.rect_of(hit).unwrap_or_default();
        let point = self.pointer.at().map_or(NOWHERE, point_of);
        let setup = (&self.text, &inputs.look);
        match hit {
            Hit::Shelves => inputs
                .shelves
                .cursor(&panels::Palette::new(self.language, &self.session.editor)),
            Hit::Tree => {
                let branches = panels::SceneBranches {
                    rows: &self.tree_rows,
                    root: Label::SceneRoot.text(self.language),
                    chosen: &self.session.editor.kept().selection,
                    open: panels::scene_open(&self.session.editor),
                };
                inputs
                    .tree
                    .cursor_at(&inputs.look, rect, (&branches, point))
            }
            Hit::Folders => {
                let branches = self.folder_branches();
                inputs
                    .folders
                    .cursor_at(&inputs.look, rect, (&branches, point))
            }
            Hit::FileList => {
                let branches = panels::FileBranches {
                    project: &self.project,
                    rows: &self.file_rows,
                    kind: ("", ""),
                    chosen: self.session.editor.kept().folder,
                };
                inputs
                    .files_list
                    .cursor_at(&inputs.look, rect, (&branches, point))
            }
            Hit::Crumbs => inputs.crumbs.cursor(),
            Hit::Tabs => inputs.documents.cursor_at(setup, rect, point),
            Hit::ProjectTabs => inputs.project_tabs.cursor_at(setup, rect, point),
            Hit::CalibratorList => inputs.calibrator.list.cursor(),
            // A button of the web's switch: the hand (a greyed one is noted refused over it).
            Hit::CalibratorLayouts => Cursor::Pointer,
            Hit::CalibratorSplit => inputs
                .calibrator
                .split
                .cursor_at(point, &inputs.look, inputs.calibrator.body)
                .unwrap_or(Cursor::Default),
            Hit::Form(place) => {
                let (fields, count, offset) = panels::form_laid(inputs, place, self.language);
                inputs
                    .forms
                    .get(usize::from(place))
                    .map_or(Cursor::Default, |form| {
                        form.cursor_at(
                            (&self.text, &inputs.look),
                            (rect, offset),
                            (&fields[..count], point),
                        )
                    })
            }
            Hit::Bar(place) => {
                let kept = self.bar_setup(place);
                inputs
                    .bars
                    .get(usize::from(place))
                    .map_or(Cursor::Default, |bar| {
                        bar.cursor_at(setup, (rect, kept.lay), (&kept.view(), point))
                    })
            }
            Hit::LogBar => inputs.log_bar.cursor_at(setup, rect, point),
            Hit::FileTiles => {
                let side = inputs.files_tile.unwrap_or(inputs.look.tile.0);
                let count = self.file_rows.tiles();
                let lay = (widgets::TileLay::Grid(side), count);
                inputs
                    .files_tiles
                    .cursor_at(setup, (rect, inputs.files_tiles_offset), lay, point)
            }
            Hit::LibraryTiles(place) => {
                let count = self.library_count(place);
                let side = crate::theme::px(crate::theme::chart().library_tile, self.scale());
                let lay = (widgets::TileLay::Grid(side), count);
                let view = inputs.library_at(place);
                view.tiles.cursor_at(setup, (rect, view.offset), lay, point)
            }
            // The faces of the status bar keep the arrow, as a bar of the system's (those that
            // overhang it too).
            Hit::Status(_) => widgets::StatusFlyout::cursor(),
            Hit::Asset(place) => inputs
                .assets
                .get(usize::from(place))
                .map_or(Cursor::Default, widgets::AssetField::cursor),
            Hit::Model => inputs.model.cursor(),
            Hit::Edge(edge) => self.edge_cursor(edge),
            Hit::Vector(place) => {
                let line = self
                    .ui
                    .rect_of(hit)
                    .map(|block| panels::vector_line(&inputs.look, block));
                match (inputs.vectors.get(usize::from(place)), line) {
                    (Some(field), Some(line)) => {
                        field.cursor_line(&inputs.look, (&line, &panels::vector_spec(place)), point)
                    }
                    _ => Cursor::Default,
                }
            }
            Hit::Search(place) => inputs
                .searches
                .get(usize::from(place))
                .map_or(Cursor::Default, widgets::TextField::cursor),
            Hit::EntityName => inputs.entity_name.cursor(),
            Hit::Colour(place) => inputs
                .colours
                .get(usize::from(place))
                .map_or(Cursor::Default, |field| {
                    field.cursor_at(&inputs.look, rect, point)
                }),
            Hit::List(place) => inputs
                .lists
                .get(usize::from(place))
                .map_or(Cursor::Default, widgets::Select::cursor),
            Hit::Inert(_) | Hit::Unbuilt(..) | Hit::Refused(..) => Cursor::NotAllowed,
            // A name read: the arrow, as the column of names of the web.
            Hit::Name(_) | Hit::Scene | Hit::Head(_) => Cursor::Default,
            Hit::Accord
            | Hit::Act(_)
            | Hit::Readout
            | Hit::Rail(_)
            | Hit::Fold(_)
            | Hit::FoldAll(..)
            | Hit::LibraryKinds(_)
            | Hit::Project
            | Hit::Tools(_)
            | Hit::LogShowAll
            | Hit::RecentFold
            | Hit::RecentOpen => Cursor::hand(false),
            Hit::Debug(DebugHit::Chart(_)) => Cursor::Default,
            Hit::Debug(_) => Cursor::hand(false),
        }
    }

    /// Writes the readout of the engine (once its window of time ended), the counts of the status
    /// bar, the readout of the camera and the values of the bar of the view, in their rooms, before
    /// the image composed at `now`. Whether the period of the screen was read again.
    fn write_texts(&mut self, now: Instant) -> bool {
        // What the busy queue cost the windows, said in the bubble of the readout.
        let busy = self.busy_counts();
        self.readout.queue_busy(busy);
        let language = self.language;
        let texts = &mut self.texts;
        // The bubble of the scene of the header: its file; written again only once the language
        // changed (which empties it).
        if texts.scene_tip.is_empty() {
            labels::fill(
                &mut texts.scene_tip,
                Label::OpenSceneHint.text(language),
                &[&self.session.editor.scene.file_words],
            );
        }
        let counted = (self.period_ms, self.session.editor.kept().readout);
        let screen_read = self
            .readout
            .follow(&mut texts.readout, now, counted, language);
        if screen_read {
            self.period_ms = screen_period_ms(&self.window, self.gpu.assumed_period_ms);
        }
        texts.counts.clear();
        // The count of the entities written in a room on the stack: nothing allocated per image.
        let (mut digits, mut more) = ([0_u8; COUNT_DIGITS], [0_u8; COUNT_DIGITS]);
        let entities = write_count(&mut digits, self.session.swarm.entities());
        let chosen = self.session.editor.kept().selection.all().len();
        let chosen = write_count(&mut more, chosen as u64);
        labels::fill(
            &mut texts.counts,
            Label::EntitiesChosen.text(language),
            &[entities, chosen],
        );
        let camera = &self.session.editor.camera;
        let eye = camera.eye();
        let (yaw, pitch) = camera.yaw_pitch();
        texts.camera.clear();
        for (letter, value) in [("X", eye.x), ("Y", eye.y), ("Z", eye.z)] {
            if letter != "X" {
                texts.camera.push_str(" · ");
            }
            let _ = write!(texts.camera, "{letter} ");
            let sign = labels::decimal_sign();
            let _ =
                widgets::write_number(&mut texts.camera, f64::from(value), CAMERA_DECIMALS, sign);
        }
        let _ = write!(
            texts.camera,
            " {}   {} {:.0}° · {} {:.0}°",
            Label::Metres.text(language),
            Label::Yaw.text(language),
            yaw * DEGREES,
            Label::Pitch.text(language),
            -pitch * DEGREES
        );
        screen_read
    }

    /// Follows the screen of every window: the link of each asked the rate of its screen when it
    /// changed, the main window's of period `period_ms`. On the main thread. Cost: the period of
    /// the screen of each other window read of the system; one message to a link whose rate
    /// changed.
    fn follow_screens(&mut self) -> Result<(), String> {
        let main = main_marker()?;
        self.presenter.follow_screen(self.period_ms, main);
        self.for_each_pane(|pane, _| pane.follow_screen(main));
        Ok(())
    }

    /// The window `id` is back in sight: its link made anew, on the display it is on now. On the main
    /// thread.
    fn renew_link_of(&mut self, id: NativeWindowId) -> Result<(), String> {
        let main = main_marker()?;
        if id == self.window.id() {
            self.presenter.renew_link(main);
            return Ok(());
        }
        self.for_each_pane(|pane, _| {
            if pane.id() == id {
                pane.renew_link(main);
            }
            Ok(())
        });
        Ok(())
    }

    /// Follows the screen of the window `id`, moved or of a density changed: when it changed
    /// screen, its link is made anew (a screen unplugged moves its windows without hiding them, and
    /// a link may stay on it) and asks the rate of the screen it is on now, at once, not at the
    /// next figure of the readout ([`Self::follow_screens`] stays the net, for a screen whose rate
    /// changed). On the main thread. Cost: the screen of the window asked of the system; a walk of
    /// the windows; on another screen only, its period read, its link made anew, and one message to
    /// the link if the rate changed: nothing more at each step of a drag.
    fn follow_screen_of(&mut self, id: NativeWindowId) -> Result<(), String> {
        let main = main_marker()?;
        if id == self.window.id() {
            let Some(period_ms) = self.screen.changed(&self.window) else {
                return Ok(());
            };
            self.period_ms = period_ms;
            self.presenter.change_screen(self.period_ms, main);
            return Ok(());
        }
        self.for_each_pane(|pane, _| {
            if pane.id() == id {
                pane.follow_moved(main)
            } else {
                Ok(())
            }
        });
        Ok(())
    }

    /// The band kept free at the top of the window in pixels: the band of the menu bar in the
    /// full screen of the system (none out of it).
    fn top_band(&self) -> u32 {
        (self.own_header.band_pt() * self.scale()).round() as u32
    }

    /// Places the zones for an image of `width` by `height` pixels, under the band kept free at
    /// the top; the glyphs of the text are made for the density if it changed.
    fn place(&mut self, width: u32, height: u32) {
        let scale = self.scale();
        self.text.prepare(scale);
        let top = self.top_band();
        // A handle dragged: its size shown before its command applies it.
        let kept = self.session.editor.kept().layout.sizes;
        let sizes = self
            .sash_echo
            .and_then(|(edge, size)| kept.with(edge, size))
            .unwrap_or(kept);
        let zones = editor::arrange(
            (width, height.saturating_sub(top)),
            scale,
            &self.session.editor,
            sizes,
        )
        .below(i64::from(top));
        if zones != self.zones {
            self.zones = zones;
            self.layer_stale = true;
        }
    }

    /// Takes the layer into the image composed, but the rectangle `hole` the view lays its own
    /// pixels on: whole once the layer was painted whole (`painted`), the hole moved or the image
    /// changed size; else only the parts of it painted again alone, and the bands of the readout
    /// (in the header and the status bar), the one thing drawn over the layer outside the view,
    /// which the image keeps from one image to the next, once its words changed. What it writes is
    /// added to `self.changed`, in place. Whether the image held the hole, and what the view laid
    /// in it, already.
    ///
    /// Cost: a copy of the window once, then of the parts painted again and of two bands when the
    /// words of the readout changed, else none. No allocation.
    fn take_layer(&mut self, hole: Option<Rect>) -> bool {
        let _zone = t3dd_profiling::cpu_zone!("editor.image.layer_taken");
        let size = (self.layer.width(), self.layer.height());
        let held =
            self.frame_holds == Some(hole) && (self.frame.width(), self.frame.height()) == size;
        let area = hole.map(|view| view.numbers());
        let width = i64::from(size.0);
        if !held || self.painted.is_whole() {
            self.frame
                .copy_around(&self.layer, (0, 0, width, i64::from(size.1)), area);
            // Its words written again over the whole layer taken.
            self.readout.changed = true;
            self.changed.set_whole();
        } else {
            let readout = [self.readout.place, self.readout.status_place];
            for part in self.painted.areas() {
                self.frame.copy_around(&self.layer, part.numbers(), area);
                self.changed.add(*part);
                // A part under the readout took its words away: they are written again.
                if readout
                    .iter()
                    .any(|at| at.y < part.bottom() && part.y < at.y + at.height)
                {
                    self.readout.changed = true;
                }
            }
            if self.readout.changed {
                // Only the bands of the readout whose words changed; else the image keeps them.
                for at in readout {
                    let band = Rect::new(0, at.y, width, at.height);
                    self.frame.copy_around(&self.layer, band.numbers(), area);
                    self.changed.add(band);
                }
            }
        }
        self.frame_holds = Some(hole);
        held
    }

    /// Marks to paint again what `change` names: the layer whole, or each panel open that shows
    /// what changed (in its zone or its window of its own), the parts of the frame and the bars
    /// over the view.
    fn repaint_shown(&mut self, change: &ShownChange) {
        if change.whole {
            self.layer_stale = true;
            return;
        }
        for panel in PanelId::ALL {
            if change.panels[panel.rank()] && self.session.editor.open(panel) {
                self.stale_panel(panel);
            }
        }
        for part in change.frame.parts() {
            self.stale_parts.mark(part);
        }
        self.overlays_stale |= change.overlays;
    }

    /// While an event of a panel in a window of its own is given, its window is to be drawn
    /// again: true. False in the main window.
    fn mark_apart(&mut self) -> bool {
        let Some(panel) = self.apart else {
            return false;
        };
        if let Some(detached) = self.detached.iter_mut().find(|one| one.panel == panel) {
            detached.pane.stale = true;
        }
        self.woken = true;
        true
    }

    /// What shows `hit` is to be drawn again, and that alone: the part of the layer it lies in;
    /// the readout, or the bars over the view, which are drawn over the layer; the whole layer
    /// when it lies in no part (a handle between the zones). Nothing for a piece no longer drawn.
    fn stale_hit(&mut self, hit: Hit) {
        if self.mark_apart() {
            return;
        }
        self.woken = true;
        if hit == Hit::Readout {
            self.readout.changed = true;
            return;
        }
        let Some(rect) = self.ui.rect_of(hit) else {
            return;
        };
        if let Some(part) = self.part_holding(rect) {
            self.stale_parts.mark(part);
        } else if self.inputs.documents.scene_shown() && rect.within(&self.zones.view) {
            self.overlays_stale = true;
        } else {
            self.layer_stale = true;
        }
    }

    /// The panel `panel` is to be drawn again, and that alone: the zone it is shown in, or its
    /// window of its own; the whole layer when it is shown nowhere the editor knows.
    fn stale_panel(&mut self, panel: PanelId) {
        if self.mark_apart() {
            return;
        }
        let editor = &self.session.editor;
        let zone = editor.kept().layout.zone(panel);
        if editor.open_in(zone) == Some(panel) && self.zones.of(zone).is_some() {
            self.stale_parts.mark(Part::Zone(zone));
            self.woken = true;
        } else if let Some(detached) = self.detached.iter_mut().find(|one| one.panel == panel) {
            // One that waits already (put away, minimised) is drawn at its return: no image till then.
            self.woken |= newly_stale(&mut detached.pane.stale);
        }
        // Open but shown nowhere (its zone without room): nothing of it is seen, nothing painted.
    }

    /// The log, shown in the main window or in its own, painted again when a line was written in it
    /// since it was painted last (a call refused at once writes its line with no boundary): its
    /// zone alone ([`Self::stale_panel`]). At each image, before the layer is painted.
    fn follow_log(&mut self) {
        if log_to_paint(
            self.session.editor.open(PanelId::Log),
            self.log.version,
            self.log_painted,
        ) {
            self.stale_panel(PanelId::Log);
        }
    }

    /// The part of the layer that holds the whole of `rect`, if one does; the document only while
    /// the scene is not shown in it (the view then lies over its room).
    fn part_holding(&self, rect: Rect) -> Option<Part> {
        let width = self.layer.width();
        let scene = self.inputs.documents.scene_shown();
        (0..Part::COUNT).filter_map(Part::of_rank).find(|part| {
            part.rects(&self.zones, width, scene)
                .into_iter()
                .flatten()
                .any(|room| rect.within(&room))
        })
    }

    /// Paints the layer again: whole (the frame, the rails, the panels, the band of tabs), or only
    /// the parts of it stale, each on its own ground, its pieces noted again, and the handles
    /// between the zones that lie over them; a panel carried over the rails paints it whole. What
    /// it painted is in `painted`.
    fn paint_layer(&mut self) -> Result<(), String> {
        let _zone = t3dd_profiling::cpu_zone!("editor.image.layer");
        let (width, height) = (
            self.presenter.extent().width,
            self.presenter.extent().height,
        );
        let carried = match self.drag {
            Some(Drag::Rail(panel, held)) if held.carried => Some(shell::Carried {
                panel,
                aim: held.aim,
            }),
            _ => None,
        };
        let whole = self.layer_stale
            || carried.is_some()
            || (self.layer.width(), self.layer.height()) != (width, height);
        let parts = std::mem::take(&mut self.stale_parts);
        self.painted.clear();
        let scale = self.scale();
        self.inputs.look = self.chart();
        let zones = self.zones;
        let handles = Edge::ALL.map(|edge| self.sash_place(edge));
        let texts = std::mem::replace(
            &mut self.texts,
            Texts {
                readout: readout::Words::default(),
                counts: String::new(),
                camera: String::new(),
                items: String::new(),
                scene_tip: String::new(),
            },
        );
        // Each part painted again, and where: its rooms, which take their ground again.
        let scene = self.inputs.documents.scene_shown();
        let paints = |part: Part| whole || parts.has(part);
        let rooms = |part: Part| part.rects(&zones, width, scene);
        if whole {
            self.ui.begin_under();
            // Sized and grounded whole at once: a larger size is written once, never cleared first.
            widgets::Ground::window_sized(&mut self.layer, &self.inputs.look, (width, height));
            self.painted.set_whole();
        } else {
            for part in parts.parts() {
                for room in rooms(part).into_iter().flatten() {
                    self.ui.begin_under_within(room);
                    widgets::Ground::window(&mut self.layer, &self.inputs.look, room);
                    self.painted.add(room);
                }
            }
        }
        let state = FrameState {
            editor: &self.session.editor,
            project: &self.project.name,
            scene: &self.session.editor.scene.name,
            counts: &texts.counts,
            link_open: self.link_open,
            accord: self.accord_given(),
            buttons: self.own_header.drawn(),
            readout: &texts.readout,
        };
        let mut paint = Paint {
            canvas: &mut self.layer,
            text: &self.text,
            scale,
            language: self.language,
            ui: &mut self.ui,
            inputs: &mut self.inputs,
        };
        // The pieces each part notes are cut to its rooms: a part painted again alone forgets
        // all of its own, and the list of the pieces never grows.
        if paints(Part::Header) {
            self.readout.place = paint.within_rooms(&rooms(Part::Header), |paint| {
                shell::header(paint, zones.header, &state)
            });
            // In full screen, the band kept free over the header, black or of its ground.
            if zones.header.y > 0 {
                let fill = match self.own_header.band_fill() {
                    BandFill::Black => theme::chart().menu_band,
                    BandFill::Header => paint.inputs.look.chassis,
                };
                widgets::Ground::flat(
                    paint.canvas,
                    widgets::Rect::new(0, 0, i64::from(width), zones.header.y),
                    fill,
                );
            }
        }
        if paints(Part::Rails) {
            paint.within_rooms(&rooms(Part::Rails), |paint| {
                shell::rails(
                    paint,
                    (zones.left_rail, zones.right_rail),
                    &self.session.editor,
                    carried,
                );
            });
        }
        if paints(Part::Status) {
            self.readout.status_place = paint.within_rooms(&rooms(Part::Status), |paint| {
                shell::status(paint, zones.status, &state)
            });
        }
        if paints(Part::Document) {
            paint.within_rooms(&rooms(Part::Document), |paint| {
                crate::documents::paint(
                    paint,
                    (zones.document, zones.view),
                    (
                        (state.editor.history.unsaved(), &state.editor.scene.name),
                        &state.editor.kept().calibrator,
                    ),
                );
            });
            // The room of each test image in its pane, as laid: its program scales its next image
            // to it, off the loop.
            if let Some(children) = self.children.as_ref()
                && paint.inputs.documents.calibrator_shown()
            {
                for (view, room) in paint.inputs.calibrator.laid() {
                    children.set_room(view, room);
                }
            }
        }
        // Each zone shown draws the panel open in it, wherever the layout put it.
        let editor = &self.session.editor;
        let shown = PanelZone::ALL.map(|zone| {
            if !paints(Part::Zone(zone)) {
                return None;
            }
            Some((zone, zones.of(zone)?, editor.open_in(zone)?))
        });
        // The log is painted with the layer whole, or with its zone.
        let log_painted = whole
            || shown
                .iter()
                .flatten()
                .any(|(_, _, panel)| *panel == PanelId::Log);
        let mut items = texts.items;
        let mut result = Ok(());
        // A copy of the folds kept (a few words), lent beside the session.
        let folds = self.session.editor.kept().folds;
        let mut sources = panel_sources!(self, &folds, &mut items, (zones.view.w, zones.view.h));
        for (zone, rect, panel) in shown.into_iter().flatten() {
            let _zone = t3dd_profiling::cpu_zone!("editor.image.panel");
            let drawn = paint.within_rooms(&rooms(Part::Zone(zone)), |paint| {
                paint_panel(paint, rect, panel, &mut sources)
            });
            result = result.and(drawn);
        }
        // The handles a drag moves, in the gutters between the zones: each one a part painted
        // again lies under, drawn again over it.
        let look = paint.inputs.look;
        for (edge, handle) in Edge::ALL.into_iter().zip(handles) {
            if let Some((rect, _, _)) = handle {
                let place = Rect::new(rect.x, rect.y, rect.w, rect.h);
                let under = whole
                    || self
                        .painted
                        .areas()
                        .iter()
                        .any(|area| area.overlaps(&place));
                if under {
                    paint.ui.begin_under_within(place);
                    paint.note(place, Hit::Edge(edge));
                    self.sashes[edge.rank()].draw(paint.canvas, &look, rect);
                    self.painted.add(place);
                }
            }
        }
        // The zone where the panel carried would open, veiled; the icon carried, over
        // everything, at the pointer.
        if let (Some(_), Some(zone)) = (carried, self.arrival) {
            widgets::RailDrag::draw_zone(paint.canvas, &look, zone);
        }
        if let (Some(carried), Some(at)) = (carried, self.pointer.at()) {
            shell::carried_icon(&mut paint, carried.panel, at);
        }
        self.texts = Texts { items, ..texts };
        if whole {
            // The panels in windows of their own show what the layer shows: drawn again with it;
            // and the bars over the view, in the look it may have changed.
            for detached in &mut self.detached {
                detached.pane.stale = true;
            }
            self.overlays_stale = true;
        }
        self.layer_stale = false;
        if log_painted {
            self.log_painted = self.log.version;
        }
        result
    }
}

/// The farthest the camera goes at once in `session`, in metres (`editor.camera.travel_most_m`).
fn travel_most(session: &Session) -> f64 {
    session.settings.followed().camera.now().travel_most_m
}

/// The step of the camera a drag `gesture` plays as the pointer goes `from` a point `at` another,
/// the scale of the screen and the height of the view `sizes`, for `session` as it stands, and how
/// many times it is played: more than once when its distances are past [`travel_most`], for the
/// `moves` it folds ([`Action::in_steps`]).
fn camera_step(
    gesture: CameraGesture,
    (from, at, moves): ((f64, f64), (f64, f64), u32),
    sizes: (f64, f64),
    session: &Session,
) -> (Action, u32) {
    let moved = (at.0 - from.0, at.1 - from.1);
    let rules = session.settings.followed().navigation.now();
    gesture
        .action(moved, sizes, &session.editor.camera, rules)
        .in_steps(travel_most(session), moves)
}

/// Sends the command of `action` through `host` (`paused`, as [`Action::with_args`] reads it), called by
/// `source`, a step of a gesture or not (`step`): the journal of the events and the log of the
/// commands told ([`note_sent`]). Its name, and whether it waits for the boundary. Once its command
/// has its envelope kept, a step of a continuous gesture allocates nothing (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 1b).
fn send_action(
    (host, log, events): (&mut Host, &mut Log, &mut EventsLog),
    (action, paused): (Action, bool),
    (source, step): (Source, bool),
    language: Language,
) -> (&'static str, bool) {
    let (name, refused) = host.play(action, paused);
    note_queued(events, (name, source), refused.as_deref());
    let waits = note_sent((host, log), (name, source, step), refused, language);
    (name, waits)
}

/// The journal of the events told that the call of `name` by `source` is queued, or `refused` at
/// once.
fn note_queued(
    events: &mut EventsLog,
    (name, source): (&str, Source),
    refused: Option<&t3dd_command::Envelope>,
) {
    match refused {
        Some(envelope) => events.fact(format_args!(
            "command {name} from {source:?}: refused at once, {:?}",
            envelope.status
        )),
        None => events.fact(format_args!("command {name} from {source:?}: queued")),
    }
}

/// The log of the commands told that the call of `name` by `source`, a step of a gesture or not
/// (`step`), is sent; `refused`, its envelope when it was refused at once, written now in
/// `language`, then given back to `host`. Whether the call waits for the boundary.
fn note_sent(
    (host, log): (&mut Host, &mut Log),
    (name, source, step): (&str, Source, bool),
    refused: Option<Box<t3dd_command::Envelope>>,
    language: Language,
) -> bool {
    log.sent((name, source, step), refused.as_deref(), language);
    match refused {
        Some(envelope) => {
            host.give_back(envelope);
            false
        }
        None => true,
    }
}

/// Reads the answer `envelope` of a call applied: the journal of the events and the log of the
/// commands told, in `language`, then the envelope given back to `host`. The name of its command.
fn read_answer(
    (host, log, events): (&mut Host, &mut Log, &mut EventsLog),
    envelope: Box<t3dd_command::Envelope>,
    language: Language,
) -> &'static str {
    let name = host.name_of(&envelope);
    let for_good = host.loses_for_good(&envelope);
    events.fact(format_args!(
        "command {name} applied: {:?}",
        envelope.status
    ));
    log.answered((name, for_good), &envelope, language);
    host.give_back(envelope);
    name
}

/// Whether the log, open (`shown`), is to be painted again: a line was written in it (its
/// `version`) since the one it was painted at (`painted`).
fn log_to_paint(shown: bool, version: u64, painted: u64) -> bool {
    shown && version != painted
}

/// What the panels show, read and kept as they are drawn, wherever they are: in a zone of the
/// main window, or in a window of their own.
struct PanelSources<'a> {
    session: &'a mut Session,
    project: (&'a Project, &'a mut panels::FileRows),
    folds: &'a Folds,
    log: &'a Log,
    tree_rows: &'a mut TreeRows,
    properties: &'a mut PropertyTexts,
    /// How far the quality (with the room of its words) and the game setup are scrolled.
    scrolls: (
        &'a mut panels::QualityTexts,
        &'a widgets::Scroller,
        &'a widgets::Scroller,
    ),
    items: &'a mut String,
    /// The size of the view, in pixels.
    view: (i64, i64),
}

/// The text of the editor and the texts at the other densities take the settings of the text of
/// the controls when they changed since `seen`, the version they were taken at last: the one place
/// they are taken, the scale of the text among them. Whether the text is to be laid out again.
fn take_text_settings(
    settings: &crate::engine_settings::EngineSettings,
    seen: &mut u64,
    text: &mut Text,
    densities: &mut Densities,
) -> bool {
    if settings.text_version() == *seen {
        return false;
    }
    *seen = settings.text_version();
    let values = settings.text();
    densities.apply(values);
    text.apply(values)
}

/// Paints `panel` at `rect`: the one writing of each panel, in the main window or in its own.
fn paint_panel(
    paint: &mut Paint<'_>,
    rect: Rect,
    panel: PanelId,
    from: &mut PanelSources<'_>,
) -> Result<(), String> {
    match panel {
        PanelId::Palette => panels::palette(paint, rect, &from.session.editor),
        PanelId::Generation => panels::generation(paint, rect, from.folds, from.scrolls.2),
        PanelId::Library => panels::library(paint, rect, from.session),
        PanelId::Files => {
            let project = (from.project.0, &mut *from.project.1);
            panels::files(paint, rect, project, from.session, from.items);
        }
        PanelId::Problems => panels::empty_panel(
            paint,
            rect,
            (PanelId::Problems, Label::PanelProblems),
            (t3dd_controls::icons::Icon::Alert, Label::ProblemsEmpty),
        ),
        PanelId::History => panels::history(paint, rect, &from.session.editor),
        PanelId::Debug => crate::debug::view::paint(paint, rect, from.session, from.folds),
        PanelId::Log => panels::log(paint, rect, from.log, &from.session.editor),
        PanelId::SceneTree => return panels::tree(paint, rect, from.session, from.tree_rows),
        PanelId::Quality => {
            // The view is drawn at its whole size, its pixels each worked out.
            let drawn = paint.inputs.documents.scene_shown().then_some(from.view);
            let quality = (&from.session.samples, from.folds, &mut *from.scrolls.0);
            panels::quality(paint, rect, quality, drawn);
        }
        PanelId::GameSetup => panels::game_setup(
            paint,
            rect,
            (from.folds, &from.session.editor.scene.name),
            from.scrolls.1,
        ),
        PanelId::Properties => {
            panels::properties(paint, rect, from.session, from.folds, from.properties)
        }
    }
    Ok(())
}

/// A panel shown in a window of the system of its own: the window, the places of what it drew
/// there and the pointer over it, the look it was last drawn with and the pixels to the point of
/// its screen then (all stand in the main window's while it draws or an event of it is given),
/// the frame last given to its window or read from it, and the words of its items.
struct Detached {
    panel: PanelId,
    /// The name commands read it by.
    name: String,
    pane: Pane,
    ui: Ui,
    look: widgets::Look,
    screen: Option<f64>,
    frame: KeptFrame,
    items: String,
    /// Where the pointer was last over it while the main button is down: what a press let go
    /// out of it reads, as the main window's ([`Running::pointer`]).
    cursor_last: Option<(f64, f64)>,
}

/// The names a command gives the window of settings and that of the picker of a colour; the other
/// windows of the editor have theirs ([`editor_windows::snapshot_name`]).
const SETTINGS_WINDOW: &str = "settings";
/// See [`SETTINGS_WINDOW`].
const PICKER_WINDOW: &str = "picker";

/// The name a command gives the window of its own of `panel`: by the number of the panel.
fn panel_window_name(panel: PanelId) -> String {
    format!("panel_{}", panel.rank())
}

/// The frame of a window of the system, in points of the screens: the left and the top of its
/// content, its width and its height.
fn frame_of(window: &SystemWindow) -> Option<t3dd_math::Rect> {
    Some(points_of(
        window.inner_position()?,
        window.inner_size(),
        window.scale_factor(),
    ))
}

/// The rectangle at `at` of size `size`, in pixels of a screen of scale `scale`, in points.
fn points_of(at: PixelPoint, size: PixelSize, scale: f64) -> t3dd_math::Rect {
    let ((left, top), (width, height)) = (at.points(scale), size.points(scale));
    t3dd_math::Rect {
        left,
        top,
        width,
        height,
    }
}

/// The editor.
struct App {
    options: Options,
    /// What the keys type under the layout of the keyboard, as the system last said it.
    key_signs: t3dd_platform::KeySigns,
    /// The host of the engine started at the launch, until it is joined ([`Self::open_host`]).
    host: Option<crate::engine_host::HostStart>,
    /// That host joined, until the opening of the window takes it.
    joined: Option<JoinedHost>,
    /// What the first image needs, being made since the host was waited for, and the fonts it is
    /// made with.
    opening: Option<(Opening, opening::Fonts)>,
    /// Whether the module `window` of the host runs the loop ([`hosted`]): the main window is then
    /// lent to it.
    lends_its_window: bool,
    /// Until when the host joined last was waited for: the buttons of the main window are waited for
    /// no longer.
    host_due: Instant,
    /// How long the end of the engine is waited for once the editor closed, as its host held it.
    end_bound: Option<Duration>,
    /// The folders of the person the self-test gives its host, removed with it.
    #[cfg(feature = "self-test")]
    person: Option<self_test_loop::SelfTestFolders>,
    proxy: WakeSender,
    /// What the system asks of the program, heard until its end.
    system_stop: system_stop::SystemStop,
    running: Option<Running>,
    stats: Stats,
    /// What the self-test and `--spin` check at their end of the images they asked.
    cadence: Cadence,
    /// The steps `--sweep` made.
    sweep_steps: u64,
    /// The tabs of the command line, opened then shown again.
    tab_rounds: tab_rounds::TabRounds,
    deadline: Option<Instant>,
    failure: Option<String>,
    finished: bool,
    /// The self-test, while it runs, and whether it passed.
    #[cfg(feature = "self-test")]
    self_test: Option<SelfTest>,
    #[cfg(feature = "self-test")]
    self_test_passed: bool,
    /// The journal of the events, until the window opens: then the window's.
    events: EventsLog,
    /// The change of project under way, once the engine of the one before is asked to stop.
    change: Option<engine_change::EngineChange>,
    /// The streams its lines are said on, held from the launch to the close.
    lines_out: crate::lines_out::LinesOut,
}

impl App {
    fn new(
        options: Options,
        host: crate::engine_host::HostStart,
        proxy: WakeSender,
        (events, lines_out): (EventsLog, crate::lines_out::LinesOut),
    ) -> Self {
        let system_stop = system_stop::SystemStop::listening(proxy.clone());
        Self {
            events,
            lines_out,
            options,
            change: None,
            host: Some(host),
            joined: None,
            opening: None,
            lends_its_window: false,
            host_due: Instant::now(),
            end_bound: None,
            #[cfg(feature = "self-test")]
            person: None,
            system_stop,
            proxy,
            running: None,
            key_signs: t3dd_platform::KeySigns::UNKNOWN,
            stats: Stats::default(),
            cadence: Cadence::default(),
            sweep_steps: 0,
            tab_rounds: tab_rounds::TabRounds::default(),
            deadline: None,
            failure: None,
            finished: false,
            #[cfg(feature = "self-test")]
            self_test: None,
            #[cfg(feature = "self-test")]
            self_test_passed: false,
        }
    }

    fn exit_code(&self) -> ExitCode {
        if self.failure.is_some() {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    }

    fn fail(&mut self, turn: &LoopTurn<'_>, message: String) {
        t3dd_base::say_error!("t3dd-editor: {message}");
        self.failure.get_or_insert(message);
        turn.exit();
    }

    /// The engine that runs the loop stopped: the editor goes on without it
    /// ([`Running::go_on_alone`]).
    fn go_on_alone(&mut self) {
        t3dd_base::say_error!("t3dd-editor: the engine stopped: the editor goes on without it");
        let Some(running) = self.running.as_mut() else {
            // Before the window opened: its registry and its track ended with it. It opens as
            // without a host.
            let language = self.options.language.unwrap_or_else(Language::of_system);
            let why = Label::EngineStopped.text(language).to_owned();
            self.joined = Some(JoinedHost::without_host(why.into(), &self.options));
            self.lends_its_window = false;
            return;
        };
        if let Err(why) = running.go_on_alone() {
            t3dd_base::say_error!("t3dd-editor: the editor has no commands any more: {why}");
        }
    }

    /// Joins the host of the engine started at the launch, on the project of the editor, before its
    /// loop runs: the engine it started beside, which runs that loop, when there is one. What the
    /// first image needs is made meanwhile on a thread of its own.
    fn open_host(&mut self) -> Option<t3dd_engine::MainThreadEngine> {
        // The fonts first, on the font the command line gives and the declared values of the text;
        // made again only when the host gives others.
        let guessed = opening::Fonts {
            font: self.options.given_font(),
            values: t3dd_controls::settings::TextValues::default(),
            language: self.options.language.unwrap_or_else(Language::of_system),
        };
        self.opening = Some((Opening::start(guessed.clone()), guessed));
        let host = self.host.take()?;
        self.host_due = Instant::now() + self.options.host_wait();
        let mut joined = join_host(host, &self.options);
        self.options.adopt(&joined.settings);
        let recent = self.preferences_file(crate::session::RECENT_PROJECTS_FILE);
        let followed = joined.settings.followed();
        let project = followed.project.now();
        self.options
            .opens_on((project.at_launch, &project.path), || last_project(recent));
        // One project for the editor and for its host: the one the command line gives, else
        // `editor.project.path` as the host read it, else the sample. A host started on another
        // one is started again on it.
        if self.options.host_project_differs() {
            // The first host waited for until it ends, said in the journal, within
            // `editor.engine_host.restart_wait_factor` times the bound of its stop: the next one
            // starts only once none runs; one that does not stop leaves the editor without a host,
            // said as a start that failed.
            let bound = first_host_bound(&mut joined, self.options.host_wait(), &mut self.events);
            let JoinedHost {
                link: host_link,
                end: host_end,
                engine,
                ..
            } = joined;
            t3dd_base::say_error!(
                "t3dd-editor: waiting at most {} ms for the end of the host of the engine before another starts on {}",
                bound.as_millis(),
                self.options.project.display()
            );
            self.events.fact(format_args!(
                "waiting for the end of the host of the engine before another starts"
            ));
            let ended = host_link.is_none_or(|link| link.stop_within(bound))
                && host_end.is_none_or(|end| end.bounded(bound).finish());
            // What served the editor let go, its engine stops: it never ran.
            if let Some(engine) = engine {
                let _report = engine.stop();
            }
            if !ended {
                self.events.fact(format_args!(
                    "the host of the engine did not end within {} ms: left to the end of the program",
                    bound.as_millis()
                ));
            }
            let project = self.options.project.clone();
            let wake = Self::host_wake(&self.proxy);
            let more = self.host_facts();
            joined = if ended {
                let start = begin_host(
                    &self.options,
                    &project,
                    &more,
                    (wake, crate::engine_host::EDITOR_BESIDE),
                );
                self.host_due = Instant::now() + self.options.host_wait();
                join_host(start, &self.options)
            } else {
                let language = self.options.language.unwrap_or_else(Language::of_system);
                let why = Label::EngineHostNotStopped.text(language).to_owned();
                JoinedHost::without_host(why.into(), &self.options)
            };
            // What the editor opens with comes from the project kept: its size, its language, its
            // zoom, its font, its full screen.
            self.options
                .adopt_keeping_project(&joined.settings, project);
        }
        let engine = joined.engine.take();
        self.joined = Some(joined);
        engine
    }

    /// Opens the window, the device, the surface, the registry and the session.
    fn start(&mut self, turn: &LoopTurn<'_>) -> Result<Running, String> {
        let main = main_marker()?;
        // What the first image needs (the text ready for the density of the window, its two
        // images at its size), made on a thread of its own since before the host of the engine was
        // joined, while the window, the device, the surface and the session open: the first image
        // finds it ready.
        let (mut opening, guessed) = self
            .opening
            .take()
            .ok_or("the first image is prepared once")?;
        // What the system is, read once and kept for the look of the controls.
        let system = crate::panes::system_look(turn);
        // Every field of text copies to and pastes from the clipboard of the system.
        let given = crate::clipboard::give();
        debug_assert!(
            given,
            "the clipboard of the system given once, at the opening"
        );
        // Where the system puts the buttons of a window in its head (macOS: at its start), the
        // header is the bar of the title of the window: its title hidden, the content under it.
        let title_bar = system.buttons;
        // The self-test shows every size, down to a pixel.
        let least = if self.options.self_testing() {
            (1.0, 1.0)
        } else {
            crate::theme::chart().window_least
        };
        // The window of the system and the device, opened hidden, at the size the command line
        // gives (else the declared one); its size, its state and its title as the host gives them
        // are put before it shows: nothing moves on the screen (`009-editeur`).
        let title = TITLE.text(self.options.language.unwrap_or_else(Language::of_system));
        // Its scale is that of the first screen until it is made.
        let scale = turn.screens().first().map_or(1.0, |screen| screen.scale);
        let spec = main_spec((title, title_bar), &self.options, (least, scale));
        let window = turn.create(&spec, None)?;
        let adapter = presenter::choose_adapter()?;
        let JoinedHost {
            settings,
            link: mut host_link,
            end: host_end,
            track,
            engine: _,
            entry,
            absent,
            files_refused,
        } = self
            .joined
            .take()
            .ok_or("the host of the engine is joined once")?;
        let language = self.options.language.unwrap_or_else(Language::of_system);
        window.set_title(TITLE.text(language));
        // In the pixels of the screen it opened on.
        window.set_least_size(least);
        // The size first, then the state: the size set stays the standard frame the window takes
        // back once it leaves the state it filled the screen in (a size asked after would undo
        // that state: the system sets the size of the content under macOS, and clears the state
        // under Windows).
        window.resize(PixelSize::of_points(
            (self.options.width_points, self.options.height_points),
            window.scale_factor(),
        ));
        window.set_maximized(fills_the_screen(&self.options));
        turn.settle(&window);
        let fonts = opening::Fonts {
            font: self.options.font.clone(),
            values: settings.text().clone(),
            // The language alone never has the fonts read again: the text takes it once made.
            language: guessed.language,
        };
        if fonts != guessed {
            opening = Opening::start(fonts);
        }
        let followed = settings.followed();
        // The look and the chart of the editor, before the window they bound, read once; they
        // follow their settings and the theme of the window afterwards.
        let system_dark = input::system_is_dark();
        let (look_version, look_values, reduce_motion) = read_look(followed, system_dark);
        let present = followed.present.now();
        let images = usize::try_from(present.images_in_flight).unwrap_or(1);
        // The rate of the screen when it gives none (`editor.present.assumed_rate_hz`).
        let assumed_rate_hz = present.assumed_rate_hz;
        let ends = (
            Duration::from_millis(present.display_margin_ms),
            Duration::from_millis(present.close_wait_ms),
            Duration::from_micros(present.busy_wait_most_us),
        );
        let extent = extent_of(window.inner_size())
            .ok_or_else(|| "the window opened without a size".to_owned())?;
        let largest_pixels = turn
            .screens()
            .iter()
            .map(|screen| pixel_count(screen.size.width, screen.size.height))
            .max()
            .unwrap_or_default()
            .max(pixel_count(extent.width, extent.height));
        let opening = opening.told(opening::WindowFacts {
            scale: window.scale_factor() * self.options.zoom,
            largest_pixels,
            size: (extent.width, extent.height),
        });
        let assumed = crate::presenter::period_at(assumed_rate_hz);
        let mut gpu = Gpu::open(
            &adapter,
            self.proxy.clone(),
            (
                images,
                assumed,
                present.late_busy_retries,
                usize::try_from(present.changed_rects_most).unwrap_or(usize::MAX),
            ),
            ends,
        )?;
        gpu.set_link(present);
        self.events.follow(followed.measure.now());
        // The journal of the images: the times the screen showed the images of the main window,
        // kept while the journal is open.
        if self.events.on() {
            let most = followed.measure.now().journal_images;
            gpu.keep_times = usize::try_from(most).unwrap_or(usize::MAX);
        }
        let presenter = Presenter::new(
            &mut gpu,
            &window,
            (extent, largest_pixels),
            &MAIN_LAYER,
            main,
        )?;
        // Its own until the engine shows the window.
        let presenter = MainPresenter::new(presenter, largest_pixels, &gpu);
        let period_ms = screen_period_ms(&window, gpu.assumed_period_ms);
        let screen = ScreenOf::of(&window, gpu.assumed_period_ms);
        let rate_hz = window
            .screen()
            .and_then(|screen| screen.rate_hz)
            .map(|hz| hz.round() as u32);
        // The screen gives none: the steps follow `editor.present.assumed_rate_hz`.
        let rate = rate_hz.filter(|hz| *hz > 0).map_or(
            crate::session::StepRate {
                hz: assumed_rate_hz,
                follows_assumed: true,
            },
            |hz| crate::session::StepRate {
                hz,
                follows_assumed: false,
            },
        );
        let swarm = Swarm::new(self.options.swarm, Some(rate.hz))?;
        // One registry in the process: the host's, its main track opened here by the session, on
        // the thread that plays it, the entry point of the host opened then; without a host, the
        // editor's own (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md, step 3).
        let wake = host_link.as_ref().map_or_else(
            || Self::host_wake(&self.proxy),
            |link| std::sync::Arc::clone(link.wake()),
        );
        let (mut host, mut session) = Host::open(swarm, (rate, settings), track, &wake)?;
        // What came before the loop, read once the session holds the main track of the host: the
        // first page of the window asked then crosses it.
        if let Some(link) = host_link.as_mut() {
            session.settings.serve(link);
        }
        // The scene of the launch (`editor.scene_file.open_at_start`, `--scene`), in the folder
        // of the project, by its command: applied at the first boundary, refused as a call is.
        let project = std::path::absolute(&self.options.project)
            .unwrap_or_else(|_| self.options.project.clone());
        session.editor.scene.in_project(project.clone());
        session
            .editor
            .change
            .serves(project.display().to_string(), absent.is_some());
        // The rescue copies of the person; a measure is never stopped by their question.
        session.editor.rescue.folder = self.preferences_file(crate::rescue::FOLDER);
        // An editor without a project keeps the host of its launch the time to stop it: nothing of
        // the project of example shows. One whose host did not start says why, as any other.
        let opens_on_none = self.options.no_project && absent.is_none();
        session.editor.rescue.search =
            !opens_on_none && self.options.spin.is_none() && self.options.sweep.is_none();
        if opens_on_none {
            let point = session.editor.history.point();
            session.editor.change.ask_close(point, 0);
        } else {
            engine_change::open_first_scene(&mut host, &session);
        }
        let followed = session.settings.followed();
        // The camera at the speed of its setting, and the list of the speeds of the bar.
        let navigation = followed.navigation.now();
        session.editor.camera.set_speed(navigation.fly_speed as f32);
        let speeds = crate::view_tools::Speeds::of(navigation);
        let navigation_version = followed.navigation.version();
        let space = Space::new(largest_pixels, followed.view.now());
        // The layout the person left, unless the self-test or a snapshot wants the opening's.
        let mut log = Log::of(session.settings.editor());
        // The files a former writing of the preferences left beside them, a close cut short.
        let quiet = session
            .settings
            .followed()
            .preferences
            .now()
            .leftover_quiet_ms;
        let quiet = std::time::Duration::from_millis(u64::from(quiet));
        let now = std::time::SystemTime::now();
        let kept = [
            crate::layout::FILE_NAME,
            command::SHORTCUTS_FILE,
            crate::session::RECENT_PROJECTS_FILE,
        ];
        for name in kept {
            let Some(path) = self.preferences_file(name) else {
                continue;
            };
            tell_former_leftover(
                crate::kept_files::remove_former_leftover(&path, now, quiet),
                &mut self.events,
            );
        }
        if let Some(path) = self.preferences_file(crate::layout::FILE_NAME) {
            let log = (&mut log, language);
            restore_layout(&path, &mut session.editor, log, &mut self.events);
        }
        // The shortcuts the person gave, beside it.
        if let Some(path) = self.preferences_file(command::SHORTCUTS_FILE) {
            let log = (&mut log, language);
            let boost = session.settings.followed().navigation.now().boost_key;
            restore_shortcuts(
                (&path, boost),
                &mut session.shortcuts,
                log,
                &mut self.events,
            );
        }
        // Those of the profile of the navigation under them, a file kept or not.
        let rules = session.settings.followed().navigation.now();
        let scheme = crate::navigation_profile::Scheme::of(rules);
        session.shortcuts.follow_profile(scheme.keys());
        session.shortcuts.follow_signs(&self.key_signs);
        // The projects opened, beside them: File › Recent projects lists them.
        if let Some(path) = self.preferences_file(crate::session::RECENT_PROJECTS_FILE) {
            let most = session.recent_projects_most();
            let read = |text: &str| crate::session::recent_projects_read(text, most);
            let named = ("the recent projects", Label::RecentProjectsUnread);
            let log = (&mut log, language);
            if let Some(projects) = read_kept(&path, read, named, log, &mut self.events) {
                session.editor.restore_kept().recent_projects = projects;
            }
        }
        engine_change::log_files_refused(&mut log, language, &files_refused);
        // The project of the launch did not open: the person is asked what follows, as after a
        // change, the project opened last before it the one to go back to.
        let change_ask_due = absent.is_some() && !self.options.unattended();
        if let Some(why) = absent {
            engine_change::launch_failed((&mut session.editor, &mut log), language, why);
        }
        let recent_file = self
            .preferences_file(crate::session::RECENT_PROJECTS_FILE)
            .map(|path| RecentFile::new(path, session.recent_projects_shown()));
        let inputs = Inputs::new();
        let system_menu = SystemMenu::install(sysmenu::MenuState {
            language,
            editor: &session.editor,
            shortcuts: &session.shortcuts,
            recent: inputs.documents.recent(),
            projects: session.recent_projects_shown(),
            measures: session.settings.measures_shown(),
            scale: window.scale_factor(),
        })?;
        let text_bytes = || String::with_capacity(TEXT_BYTES);
        let (mut made, made_on, waited) = opening.take();
        made.text.set_language(language.code());
        let (read_in, ready_in, waited) =
            (millis(made.read_in), millis(made.ready_in), millis(waited));
        match made_on {
            opening::MadeOn::Thread => self.events.fact(format_args!(
                "opening: the fonts read in {read_in:.1} ms and the rest made in {ready_in:.1} ms \
                 on their own thread; the window waited {waited:.1} ms"
            )),
            opening::MadeOn::Window => self.events.fact(format_args!(
                "opening: no thread of its own could be started; the fonts read in {read_in:.1} \
                 ms and the rest made in {ready_in:.1} ms on the thread of the window"
            )),
            opening::MadeOn::WindowAfterTheThreadFailed
            | opening::MadeOn::WindowAfterTheThreadEnded => {
                let failed = made_on == opening::MadeOn::WindowAfterTheThreadFailed;
                t3dd_base::say_error!(
                    "t3dd-editor: the thread of the opening {} without the text; made on the \
                     thread of the window",
                    if failed { "failed" } else { "ended" }
                );
                self.events.fact(format_args!(
                    "opening: its thread {} without the text; the fonts read in {read_in:.1} ms \
                     and the rest made in {ready_in:.1} ms on the thread of the window, after \
                     {waited:.1} ms",
                    if failed { "failed" } else { "ended" }
                ));
            }
        }
        // The main window asked of the module `window`; without it, nothing presents on it but the
        // editor, and its buttons stay where the system puts them.
        let system_ui_on = session.settings.system_ui_on;
        let window_ask = host_link
            .as_ref()
            .filter(|_| self.lends_its_window)
            .map(|_| WindowAsk::new(system_ui_on));
        Ok(Running {
            presenter,
            window,
            engine_window: None,
            window_ask,
            view_notice: ViewNotice::default(),
            not_lent: None,
            own_header: OwnHeader::new(),
            shown_by: None,
            system,
            look_version,
            system_dark: (system_dark, system_dark),
            look_values,
            reduce_motion,
            text_version: session.settings.text_version(),
            navigation_version,
            readout_version: followed.readout.version(),
            kept_versions: kept_versions(followed),
            last_files: closing::LastFiles::default(),
            least_size: (!self.options.self_testing()).then_some(least),
            adapter_name: adapter.name,
            layer: made.layer,
            layer_stale: true,
            stale_parts: StaleParts::default(),
            link_open: false,
            overlays_stale: true,
            overlays_key: None,
            gesture_to: GestureMoves::default(),
            orbit_around: None,
            others_seen: crate::selection::OthersSeen::default(),
            walk_by: (0.0, 0.0),
            walk_shown: false,
            wheel_to: None,
            sash_echo: None,
            sash_to: None,
            files_tile_to: None,
            files_tile_sent: false,
            project_seen: 0,
            project_reading: None,
            scenes: crate::scene_thread::SceneThread::default(),
            leaves: Leaves::default(),
            scene_ask: None,
            rescue_ask: None,
            consent: std::cell::OnceCell::new(),
            left_alert: consent::LeftAlert::default(),
            wake,
            own_link: engine_change::OwnLink::of(entry),
            change_asked: None,
            opens_on_none,
            // The window of the projects is asked at the first turn.
            alone: false,
            shown: false,
            hide_example_due: false,
            turns: turns::Turns::new(
                self.preferences_file(turns::TURN_FILE)
                    .filter(|_| !self.options.unattended()),
            ),
            change_ask_due,
            change_ask: None,
            second_due: None,
            second_ask: None,
            tab_asks: project_tabs::TabAsks::default(),
            new_project: new_project::NewProjectAsks::default(),
            dropped: dropped::Dropped::default(),
            change_notice: None,
            first_scene_due: false,
            save_box_due: None,
            save_box: None,
            launch_project: (!opens_on_none).then(|| project.display().to_string()),
            edited_said: false,
            #[cfg(feature = "self-test")]
            kept_before: None,
            palette_sent: None,
            forms_sent: SentSince::default(),
            // Followed at the first boundary whatever was written.
            kept_followed: None,
            #[cfg(feature = "self-test")]
            calls_since: 0,
            #[cfg(feature = "self-test")]
            given_back: false,
            #[cfg(feature = "self-test")]
            world_made: false,
            scroll_to: [0.0; SCROLL_PLACES],
            scroll_seen: [0.0; SCROLL_PLACES],
            scrolls_waiting: std::collections::VecDeque::with_capacity(SCROLL_PLACES),
            scroll_answered: false,
            changed: Changed::none(),
            painted: Changed::none(),
            frame: made.frame,
            frame_holds: None,
            text: made.text,
            host,
            session,
            space,
            view_kept: ViewKept::new(),
            view_by_engine: false,
            marks_met_bars: false,
            view_aids: space::ViewAids::default(),
            zones: Zones::default(),
            sashes: [widgets::Sash::default(); Edge::ALL.len()],
            ui: Ui::new(),
            inputs,
            focus: None,
            over_shelves: false,
            over_tree: false,
            over_folders: false,
            over_crumbs: false,
            gesture: None,
            button_down: false,
            last_press: None,
            fullscreen_asked: false,
            log_painted: 0,
            parts: [Duration::ZERO; crate::readout::PART_COUNT],
            parts_count: 0,
            surface: SurfaceHost::default(),
            sub_surface: SurfaceHost::default(),
            tooltip: widgets::Tooltip::new(),
            tip_surface: SurfaceHost::default(),
            system_tips: SystemTips::default(),
            quiet: self.options.unattended(),
            focus_lost: false,
            hover_let_go: false,
            focused: None,
            tools: ViewTools::new(speeds),
            over_tools: None,
            over_bar: None,
            over_log_bar: false,
            over_project: false,
            over_tabs_or_tiles: None,
            over_vector: None,
            started: Instant::now(),
            bars_due: None,
            menu_due: None,
            tool_tip: None,
            axis_lit: None,
            tree_rows: TreeRows::new(),
            file_rows: panels::FileRows::default(),
            properties: PropertyTexts::new(),
            game_scroll: widgets::Scroller::default(),
            generation_scroll: widgets::Scroller::default(),
            quality: panels::QualityTexts::default(),
            debugging: debugging::Debugging::default(),
            texts: Texts {
                readout: readout::Words::with_room(READOUT_BYTES),
                counts: text_bytes(),
                camera: text_bytes(),
                items: text_bytes(),
                scene_tip: text_bytes(),
            },
            project: Project::named(&project),
            log,
            language,
            opening_language: language,
            zoom: self.options.zoom,
            system_menu,
            woken: true,
            composed: 0,
            drag: None,
            arrival: None,
            pressed_at: None,
            camera_moved: false,
            hand: Hand::View,
            flight: Flight::default(),
            moved_outside: false,
            naming: None,
            making: None,
            period_ms,
            screen,
            movement: crate::movement::Movement::default(),
            readout: Readout::new(Duration::from_secs_f64(
                self.options.readout_period_ms / crate::readout::MILLI,
            )),
            view_failed: None,
            pointer: crate::pointer::Pointer::default(),
            pointer_shape: widgets::Cursor::Default,
            modifiers: KeyModifiers::NONE,
            windows_due: false,
            host_link,
            host_ends: host_end.into_iter().collect(),
            config: None,
            settings_pane: None,
            settings_seen: 0,
            settings_replay: false,
            settings_searched: String::new(),
            config_goto: None,
            config_press: self.options.open.clone(),
            proxy: self.proxy.clone(),
            children: None,
            calibrator_seen: crate::calibrator::CalibratorKept::new(),
            asked: None,
            question: None,
            asker: Asker::Settings,
            file_asked: false,
            picking: None,
            project_asked: false,
            project_box: None,
            recent_file,
            kept_files: KeptFiles::default(),
            colour_before: None,
            picker: None,
            picker_front: false,
            windows: Vec::with_capacity(WindowKind::ALL.len()),
            detached: Vec::with_capacity(crate::session::PANEL_COUNT),
            #[cfg(feature = "self-test")]
            hidden_together: Vec::new(),
            apart: None,
            surface_from: None,
            densities: Densities::new(),
            screen_apart: None,
            events: std::mem::take(&mut self.events),
            floating: Floating::default(),
            gpu,
        })
    }

    /// Applies the commands waiting, then composes and presents one image.
    ///
    /// Cost: the boundary of the commands; the layer painted again when what it shows changed;
    /// its copy into the image, whole only then (else under the readout alone); the view, drawn
    /// on several cores, and its bars drawn over it; the presentation. Nothing at rest: this runs
    /// only when an image is asked.
    fn draw(&mut self, turn: &LoopTurn<'_>) -> Result<(), String> {
        let Some(running) = self.running.as_mut() else {
            return Ok(());
        };
        let woken = std::mem::take(&mut running.woken);
        let live_reason = running.live_reason();
        let cause = match (woken, live_reason) {
            (true, _) => "asked",
            (false, Some(reason)) => reason,
            (false, None) => "the system",
        };
        // No region of the ring free for an image yet: the image waits, asked again once one is
        // (the thread of presentation wakes the loop then). Never a wait here.
        if running.showing() && !running.presenter.ready(&running.gpu, false) {
            running.woken = true;
            running.events.fact(format_args!(
                "main: image by {cause} put off: no region of the ring free yet"
            ));
            return Ok(());
        }
        // An image asked only to write the readout again is not one the readout counts.
        let counted = !std::mem::take(&mut running.readout.refresh);
        let began = Instant::now();
        // The moves of a gesture since the last image, played as one call (§6).
        running.play_gesture_moves();
        closing::boundary(&mut running.closing_turn(turn));
        let on_screen = running.showing();
        // While the self-test runs, an image is composed even while the window is covered: the
        // test checks the image composed, not what the screen shows.
        #[cfg(feature = "self-test")]
        let testing = self.self_test.is_some();
        #[cfg(not(feature = "self-test"))]
        let testing = false;
        if !running.composes(testing) {
            crate::display::say_nothing_shown();
            running.events.fact(format_args!(
                "main: image by {cause} not composed: the window shows nothing"
            ));
            return Ok(());
        }
        let window_size = running.window.inner_size();
        let Some(extent) = extent_of(window_size) else {
            return Ok(());
        };
        running.follow_main(window_size, main_marker()?)?;
        let now = Instant::now();
        running.place(extent.width, extent.height);
        let scale = running.scale();
        let view = running.zones.view;
        let chosen = running
            .session
            .editor
            .kept()
            .selection
            .lead()
            .and_then(|entity| running.session.swarm.read(entity))
            .and_then(|values| values.solid());
        let selection = &running.session.editor.kept().selection;
        let selection_changes = selection.changes();
        let mut others_seen = std::mem::take(&mut running.others_seen);
        others_seen.follow(selection, &running.session.swarm);
        let towards_light = running.session.swarm.towards_sun();
        // The camera sees through the field of view chosen in the bar, on the shape of the view:
        // the image, a click and a frame all read it.
        let aspect = view.w.max(1) as f32 / view.h.max(1) as f32;
        let field = running.tools.field_of_view();
        running.session.editor.camera.set_lens(field, aspect);
        let camera = running.session.editor.camera;
        // The handles show with the tools that change how it stands; the one dragged is lit, else
        // the one under the pointer.
        let handles = armed(&running.session.editor)
            .filter(|_| chosen.is_some())
            .map(|(_, way)| way);
        let lit = match running.drag {
            Some(Drag::Axis(Handle { axis, .. })) => Some(axis),
            _ => running.axis_lit,
        };
        let grid_step = running.tools.grid_step();
        let rectangle = match running.drag {
            Some(Drag::Rectangle { from, .. }) => (running.pointer.dragged())
                .and_then(|to| running.rectangle(from, to))
                .map(|drawn| space::rectangle_corners(&camera, view, drawn)),
            _ => None,
        };
        let key = ViewKey {
            camera,
            grid_step,
            view,
            scale,
            chosen,
            selection: selection_changes,
            rectangle,
            towards_light,
            changes: running.session.swarm.changes(),
            handles: (handles, lit.filter(|_| handles.is_some())),
        };
        let scene = running.inputs.documents.scene_shown();
        let editor = running.session.settings.editor();
        let capture = (editor.capture_side_most, editor.capture_wait_ms);
        crate::display::say_capture(scene.then_some(view), capture);
        let moving = running.session.swarm.moving();
        // The engine draws the view once it has an image of it. The processor draws it before; past
        // the entities it draws as boxes, for the engine is given each of them; and in the
        // self-test and for a snapshot, which read the image composed.
        let settings = running.session.settings.followed().view.now();
        let visible_capacity = settings.visible_capacity;
        let by_engine = scene
            && !testing
            && self.options.snapshot.is_none()
            && settings.drawn_by_engine
            && running.session.swarm.entities() <= space::cubes_at_most();
        let shot = Shot {
            camera: &camera,
            grid_step,
            chosen,
            others: others_seen.boxes(),
            rectangle,
            towards_light,
            handles,
            lit,
        };
        // Said before the camera is placed too: the engine may show the view moved before the interface
        // of this image is handed.
        let changes = running.view_kept.changes(key, (scene, moving));
        running.movement.compose(changes);
        // Only when it changes: the first lead said is kept, and the view may still be drawn again.
        if on_screen && changes {
            running.say_lead(began);
        }
        running.presenter.set_visible_capacity(visible_capacity);
        let mut placed = running
            .presenter
            .follow_view(by_engine.then_some(view), &camera);
        if by_engine {
            let aids = running.view_aids.of(view, scale, &shot);
            running.presenter.lay_aids(aids);
        }
        if running.view_by_engine != placed.is_some() {
            // From the one that draws the view to the other: nothing of what is kept holds.
            running.view_by_engine = placed.is_some();
            running.view_kept.forget();
            running.overlays_stale = true;
        }
        running.follow_view_notice(by_engine);
        // The view is drawn again only when what it shows changed or the world moves: only such an
        // image has a rate; one for the interface alone lays the view kept and shows the memory.
        let draws_view = running.view_kept.draws(key, (scene, moving));
        // Only an image of a movement asks a reading of the debugging: none of its own does.
        if running.movement.compose(draws_view) {
            running.debugging.image(running.debug_period());
        }
        if running.write_texts(now) {
            running.follow_screens()?;
        }
        // What this image changes of the one before: only those rectangles go to the GPU.
        // With what the images composed but not handed over changed (the window covered, or no
        // region free): the image holds it, the GPU not yet.
        running.follow_log();
        if running.layer_stale || !running.stale_parts.none() {
            running.paint_layer()?;
            // The self-test holds every layer painted by parts to the same layer painted whole.
            #[cfg(feature = "self-test")]
            if testing && !running.painted.is_whole() {
                running.parts_paint_as_whole()?;
            }
        } else {
            running.painted.clear();
        }
        let painted = Instant::now();
        let view_held = running.take_layer(scene.then_some(view));
        // The readout is written over the image, the header and the status bar painted without
        // it: a new figure costs two lines of text, never the layer painted again; none while its
        // figures stay, the image keeping them.
        if std::mem::take(&mut running.readout.changed) {
            let _zone = t3dd_profiling::cpu_zone!("editor.image.readout");
            let look = &running.inputs.look;
            let ink = running.readout.ink(look);
            running.readout.button = shell::draw_readout(
                &mut running.frame,
                (&running.text, look),
                (running.readout.place, running.readout.status_place),
                (&running.texts.readout, ink),
                running.ui.look(Hit::Readout),
            );
        }
        running.play_steps_left_out(began);
        let copied = Instant::now();
        let frame = &mut running.frame;
        let space = &mut running.space;
        // The world steps whatever the document shown; the view draws it only under the scene.
        let mut shown = Ok(());
        if moving || draws_view {
            let _zone = t3dd_profiling::cpu_zone!("editor.image.view");
            shown = running.session.swarm.step_and_draw(|swarm| {
                if draws_view && placed.is_none() {
                    space.draw(frame, view, scale, swarm, &shot)
                } else {
                    Ok(())
                }
            });
        }
        running.others_seen = others_seen;
        if by_engine {
            let given = running.presenter.give_scene(&mut running.session.swarm);
            shown = shown.and(given);
        }
        if moving || draws_view || shown.is_err() {
            running.view_refused(shown);
        }
        // The bars over the view and the mark of the axes: drawn again with the view, or when
        // what they show changed; else the image holds them over the view it holds, untouched.
        let overlay_key = (
            view_tools::Held::of(&running.session.editor),
            running.language,
            scale,
        );
        let bars = scene
            && (!view_held || running.overlays_stale || running.overlays_key != Some(overlay_key));
        let overlays = scene && (draws_view || bars);
        // Over the view of the engine, the mark of the axes and its readout show in a place each.
        let marks = placed.as_ref().map(|_| {
            corner_areas(
                (&running.text, &running.inputs.look),
                view,
                &running.texts.camera,
            )
        });
        // Cleared, they would wipe the bar they lie over: the bars are drawn again with them.
        let bars = bars
            || draws_view
                && marks.is_some_and(|marks| {
                    running.marks_met_bars || running.tools.meets(&running.inputs.look, &marks)
                });
        let inset = crate::theme::px(crate::theme::chart().inset, scale);
        let held = (overlay_key.0, overlay_key.1);
        // The view drawn laid itself into the image; else the last one drawn is laid again under
        // the bars drawn again. That of the engine shows through what nothing paints: only what is
        // drawn over it is cleared, the rest of the view is never sent.
        if overlays && let Some(marks) = &marks {
            let look = &running.inputs.look;
            if bars {
                running
                    .tools
                    .place((&running.text, look), (view, inset), held);
            }
            let was = [running.debugging.reach(look), running.view_notice.reach()];
            if bars {
                running.lay_view_notice(marks, inset);
                running.lay_debug_pill(marks, inset);
            }
            let look = &running.inputs.look;
            let now = [running.debugging.reach(look), running.view_notice.reach()];
            let cards = was.into_iter().chain(now);
            let reaches = running.tools.reaches(look).chain(cards.flatten());
            let reaches = reaches.filter(|_| bars);
            for area in marks.iter().copied().chain(reaches) {
                if let Some(area) = area.cut_to(view) {
                    space::clear(&mut running.frame, area);
                    running.changed.add(area);
                }
            }
        } else if overlays && !draws_view {
            let _zone = t3dd_profiling::cpu_zone!("editor.image.view_laid");
            running.space.lay_kept(&mut running.frame);
        }
        if overlays && placed.is_none() {
            running.changed.add(view);
        }
        let viewed = Instant::now();
        running.ui.begin_over();
        // Its bubble says where the time of an image goes.
        running.ui.note_over(running.readout.rect(), Hit::Readout);
        // The window is dragged by its header, but by what is drawn in it.
        let header = running.zones.header;
        running
            .own_header
            .ask_row(&running.window, &mut running.events);
        running
            .own_header
            .lay(header, running.ui.pieces_in(header), &mut running.events);
        // The bars of tools over the view, each the component of a bar; what they hold, here.
        if overlays {
            running.overlays_stale = false;
            running.overlays_key = Some(overlay_key);
            draw_corner(
                &mut running.frame,
                (&running.text, &running.inputs.look),
                view,
                (&camera, &running.texts.camera),
            );
            // Over the view of the engine, the image keeps the bars while the camera alone moves.
            if bars || placed.is_none() {
                running.tools.draw(
                    &mut running.frame,
                    (&running.text, &running.inputs.look),
                    (view, inset),
                    held,
                );
                if placed.is_none() {
                    let marks = corner_areas(
                        (&running.text, &running.inputs.look),
                        view,
                        &running.texts.camera,
                    );
                    running.lay_view_notice(&marks, inset);
                    running.lay_debug_pill(&marks, inset);
                }
                running.draw_view_notice();
                running.draw_debug_pill();
            }
            running.marks_met_bars =
                marks.is_some_and(|marks| running.tools.meets(&running.inputs.look, &marks));
        }
        let mut cover = |area: Rect| {
            if let Some(place) = &mut placed {
                // Room for more rectangles than there are bars.
                let _ = place.cover(crate::display::area_of(area));
            }
        };
        for mark in marks.into_iter().flatten() {
            cover(mark);
        }
        if scene {
            for bar in view_tools::Bar::ALL {
                if let Some(frame) = running.tools.frame(bar) {
                    // With its shadow: the view shows through it and through its corners.
                    cover(widgets::Toolbar::reach(&running.inputs.look, frame));
                    running.ui.note_over(frame, Hit::Tools(bar));
                }
            }
            if let Some(card) = running.view_notice.reach() {
                cover(card);
            }
            if let Some(parts) = running.debugging.pill.parts {
                cover(parts.reach(&running.inputs.look));
                running.ui.note_over(parts.card, Hit::Debug(DebugHit::Pill));
                running
                    .ui
                    .note_over(parts.close, Hit::Debug(DebugHit::PillClose));
            }
        }
        // What this image drew may lack a letter: said by the next one.
        running.follow_letters();
        running.composed += 1;
        self.cadence.composed(on_screen);
        let barred = Instant::now();
        #[cfg(feature = "self-test")]
        let fingerprint = testing.then(|| {
            let pill = running.debugging.reach(&running.inputs.look);
            space::fingerprint(&running.frame, view, pill)
        });
        // A window covered is given no image by the system: the image composed is not presented.
        // Handed over to the thread of presentation, never waiting for the screen.
        let shown = if on_screen {
            // Said again: an image of the engine may have taken the first with the view moved.
            running.say_lead(began);
            Some(running.presenter.present_changed(
                &mut running.gpu,
                (&running.frame, &running.changed),
                placed.as_ref(),
            )?)
        } else {
            None
        };
        let presented = Instant::now();
        self.stats.took(presented - began);
        if shown == Some(true) {
            running.presenter.tell_capture(placed.is_some());
            // Sent: the next image starts from nothing changed.
            running.changed.clear();
            running.movement.hand(presented);
            let sent = running.presenter.sent();
            running.events.fact(format_args!(
                "main: image by {cause}, {:.1} ms, handed over at {:.6} s, {} bytes sent in {}",
                millis(presented - began),
                sent.last_handed_at,
                sent.last_bytes,
                SentAreas(sent.last_areas),
            ));
        } else {
            running.events.fact(format_args!(
                "main: image by {cause}, {:.1} ms, {shown:?}",
                millis(presented - began)
            ));
        }
        // An image refused (no region of the ring free) is composed again once one is.
        if shown == Some(false) {
            running.woken = true;
        }
        for (part, time) in running.parts.iter_mut().zip([
            painted - began,
            copied - painted,
            viewed - copied,
            presented - viewed,
        ]) {
            *part += time;
        }
        running.parts_count += 1;
        // The readout measures the work of the image, the wait for the screen left out (the loop
        // waits for it between two images): an image asked only to write the readout again is
        // not measured.
        if counted {
            let parts = [
                viewed - copied,
                (painted - began) + (barred - viewed),
                copied - painted,
                presented - barred,
            ];
            let was_shown = shown == Some(true);
            let period_ms = running.period_ms;
            running
                .readout
                .measure(presented, parts, (draws_view, was_shown), period_ms);
        } else {
            running.readout.skip();
        }
        #[cfg(feature = "self-test")]
        if let Some(test) = self.self_test.as_mut() {
            self_test_loop::report_image(test, running, shown, (window_size, extent), fingerprint);
        }
        if shown == Some(true) {
            self.stats.count(Instant::now(), running.readout.period);
        }
        Ok(())
    }

    /// The keys type `signs` now: the menus, the tooltips and the page of the shortcuts write the keys
    /// read by their place again.
    fn take_key_signs(&mut self, signs: &t3dd_platform::KeySigns) {
        self.key_signs = *signs;
        if let Some(running) = self.running.as_mut() {
            running.session.shortcuts.follow_signs(signs);
            running.layer_stale = true;
            running.woken = true;
        }
    }

    /// The key `logical` pressed in the main window, or in one of its own of a panel, of the place
    /// `code` on the keyboard ([`Self::key`]), with the text it types.
    fn key_event(&mut self, logical: &LogicalKey<'_>, code: Option<u16>) {
        let Some(running) = self.running.as_ref() else {
            return;
        };
        let typed = input::typed_by(logical, running.modifiers);
        self.key(logical, code.and_then(KeyPlace::of_usage), typed);
    }

    /// A key pressed (`logical`, at `physical` on the keyboard): the command that has it plays
    /// (see the keys of `command.rs`); a way of the flight is read by its place; Escape closes an
    /// open menu first.
    fn key(&mut self, logical: &LogicalKey<'_>, physical: Option<KeyPlace>, typed: Option<&str>) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        running.surface_from = running.apart;
        if matches!(logical, LogicalKey::Named(t3dd_platform::NamedKey::Escape))
            && running.ends_walk()
        {
            return;
        }
        // While a button holds the flight, the keys of its shortcuts are the camera's: S flies
        // back, it does not scale (`navigation.rs`); with Command or Control, a shortcut.
        if let Some(code) = physical
            && running.flight.held()
            && let Some(way) = running.session.shortcuts.way_of(
                (physical, logical),
                running.modifiers,
                running
                    .session
                    .settings
                    .followed()
                    .navigation
                    .now()
                    .boost_key,
            )
            && running.flight.key_down(way, code, Instant::now())
        {
            running.woken = true;
            return;
        }
        // The menu of a panel open takes the keys: the arrows, Enter, Escape.
        if running.inputs.panel_menu.is_open()
            && let Some(key) = control_key(logical, mods_of(running.modifiers))
            && let Some((panel, places)) = running.panel_places()
        {
            let lines = running.panel_lines(panel, &places);
            let event = widgets::Event::Key(key, mods_of(running.modifiers));
            let intent = running
                .inputs
                .panel_menu
                .event_opener(event, &widgets::Entries(&lines));
            running.take_panel_menu(intent);
            return;
        }
        // Escape gives up the rectangle that chooses, or puts back the entities carried.
        if matches!(logical, LogicalKey::Named(t3dd_platform::NamedKey::Escape))
            && running.give_up_scene_drag()
        {
            return;
        }
        // Escape lets an icon of a rail carried go back where it was.
        if matches!(logical, LogicalKey::Named(t3dd_platform::NamedKey::Escape))
            && let Some(Drag::Rail(_, held)) = running.drag
            && held.escape() == crate::carry::Step::Back
        {
            running.drag = None;
            running.arrival = None;
            running.layer_stale = true;
            return;
        }
        if running.focus.is_some() {
            let mods = mods_of(running.modifiers);
            let breaks_line = running.focus_breaks_lines();
            let key = control_key(logical, mods);
            let taken = match key {
                Some(key) => running.give_focused(widgets::Event::Key(key, mods)),
                None => match typed.filter(|text| !mods.command && !text.is_empty()) {
                    Some(text) => running.give_focused(widgets::Event::Text(text)),
                    None => false,
                },
            };
            // Tab passes from a field typed in to the next one (Shift and Tab, the one before),
            // unless it moved within the field (from an axis of a vector to the next).
            let walk = key.and_then(|key| widgets::tab_way(key, mods));
            if let Some(backward) = walk
                && let Some(from) = running.focus.filter(|hit| crate::ui::typed(*hit))
            {
                if !running.inputs.typing(from) {
                    running.give_focused(widgets::Event::FocusLost);
                    let inputs = &running.inputs;
                    running.focus = running
                        .ui
                        .field_after(from, backward, |hit| inputs.can_type(hit));
                    if let Some(next) = running.focus {
                        running.inputs.start_typing(next, backward);
                        running.naming = running.session.editor.kept().selection.lead();
                    }
                }
                running.layer_stale = true;
                running.woken = true;
                return;
            }
            if ends_edit(logical, walk.is_some(), breaks_line) {
                running.give_focused(widgets::Event::FocusLost);
                running.focus = None;
            }
            if taken {
                return;
            }
        }
        let action = running
            .session
            .key_action(logical, physical, running.modifiers);
        let yields =
            (running.session.shortcuts).yields_to_flight(logical, physical, running.modifiers);
        if let Some(action) = key_command(action, yields, || running.fly_free(logical, physical)) {
            running.call_key(action);
        }
    }

    /// A key let go in the main window: a flight of the camera stops going its way.
    fn key_up(&mut self, physical: Option<KeyPlace>) {
        if let (Some(running), Some(code)) = (self.running.as_mut(), physical) {
            running.flight.key_up(code, Instant::now());
        }
    }

    /// The mouse moved to `cursor`, in pixels of the image, or left the window (`None`). A drag
    /// under way follows it.
    fn cursor_moved(&mut self, cursor: Option<(f64, f64)>) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        // The pointer held: what the system says of its place is no move of the person.
        if running.walk_shown {
            return;
        }
        running.pointer.moved(cursor, running.button_down);
        // The clock first: a menu the pointer leaves closes from now.
        running.clock_menus();
        match (running.drag, cursor) {
            (Some(Drag::Camera(button, gesture, from)), Some(at)) => {
                // A walk waits for the pointer to leave the reach of a click: a hand that shakes
                // on a click still chooses; its first step covers the whole way from the press.
                if gesture.waits_for_a_drag(button, running.modifiers)
                    && !running.camera_moved
                    && running
                        .pressed_at
                        .is_some_and(|pressed| within_click(pressed, at, running.click_slop()))
                {
                    return;
                }
                // Played once per image, to the last point ([`Running::play_gesture_moves`]): a
                // pointer back where it was played last is a move all the same, which undoes the
                // one waiting; it asks an image only away from the point played last.
                if running.gesture_to.moved(at, Some(from)) {
                    running.woken = true;
                }
            }
            (Some(Drag::Axis(_)), Some(at)) => {
                // No point played to come back to: each move asks an image.
                running.gesture_to.moved(at, None);
                running.woken = true;
            }
            (Some(Drag::Rectangle { .. }), _) => running.woken = true,
            (Some(Drag::Rail { .. }), Some(at)) => running.carry_rail(at),
            (Some(Drag::Pill { grab, from }), Some(at)) => running.carry_pill(grab, from, at),
            (Some(Drag::Edge(edge)), Some(at)) => {
                let mods = mods_of(running.modifiers);
                running.give_sash(edge, widgets::Event::Move(point_of(at), mods));
                running.drag = Some(Drag::Edge(edge));
                running.follow_pointer();
            }
            (None, None) => running.pointer_left(),
            (None, Some(at)) if running.button_down && running.focus.is_some() => {
                let mods = mods_of(running.modifiers);
                running.give_focused(widgets::Event::Move(point_of(at), mods));
            }
            (None, Some(at)) => {
                // The piece under the pointer and the move told to those that follow it, found
                // once for the whole move: the pieces below, the handle lit and the piece lit
                // (none of them changes what lies where).
                let under = running.ui.at(at);
                let event = widgets::Event::Move(point_of(at), mods_of(running.modifiers));
                running.point_chart(under, at);
                // The panel of things to place lights the line under the pointer, and lets it
                // go when the pointer leaves.
                if hovered(under == Some(Hit::Shelves), &mut running.over_shelves) {
                    running.give_shelves(event);
                }
                // The tree of the scene, the same: the eye under the pointer is lit.
                if hovered(under == Some(Hit::Tree), &mut running.over_tree) {
                    running.give_tree(event);
                }
                // The tree of the folders of the browser, the same: the « + » under the pointer
                // is lit.
                if hovered(under == Some(Hit::Folders), &mut running.over_folders) {
                    running.give_folders(event);
                }
                // The trail of folders of the browser, the same: the crumb under the pointer is
                // underlined.
                if hovered(under == Some(Hit::Crumbs), &mut running.over_crumbs) {
                    running.give_crumbs(event);
                }
                // The bars of the collections, the same: the one left and the one under the
                // pointer (drawn again only when what they show changed).
                let bar = match under {
                    Some(Hit::Bar(place)) => Some(place),
                    _ => None,
                };
                for place in hovered_place(bar, &mut running.over_bar) {
                    running.give_bar(place, event);
                }
                // The bar of the log, the same.
                if hovered(under == Some(Hit::LogBar), &mut running.over_log_bar) {
                    running.give_log_bar(event);
                }
                // The chooser of the project, the same: its menu opens as the pointer comes over
                // it.
                let over = under == Some(Hit::Project);
                if (over || running.over_project)
                    && let Some(rect) = running.ui.rect_of(Hit::Project)
                {
                    running.over_project = over;
                    running.give_project(event, rect);
                }
                // The band of the tabs (the close of the tab under the pointer) and the tiles of a
                // library (the tile under it), the same.
                let tabs_or_tiles = match under {
                    Some(
                        hit @ (Hit::Tabs
                        | Hit::ProjectTabs
                        | Hit::LibraryTiles(_)
                        | Hit::CalibratorLayouts),
                    ) => Some(hit),
                    _ => None,
                };
                for hit in hovered_place(tabs_or_tiles, &mut running.over_tabs_or_tiles) {
                    running.give_tabs_or_tiles(hit, event);
                }
                // A line of a vector lights its button under the pointer, and lets it go when the
                // pointer leaves (a move away, which ends no edit).
                let vector = match under {
                    Some(Hit::Vector(place)) => Some(place),
                    _ => None,
                };
                for place in hovered_place(vector, &mut running.over_vector) {
                    running.give_vector(place, event);
                }
                // A bar of tools lights its item under the pointer, and lets it go when the
                // pointer leaves.
                let tools = match under {
                    Some(Hit::Tools(bar)) => Some(bar),
                    _ => None,
                };
                // What the bars show of the pointer before the move: drawn again only if it
                // changes; read only when the move is told to a bar, none changing else.
                let lit_before =
                    (running.over_tools.is_some() || tools.is_some()).then(|| BarsLit::of(running));
                let heard = view_tools::Bar::ALL
                    .into_iter()
                    .filter(|bar| [running.over_tools, tools].contains(&Some(*bar)));
                for bar in heard {
                    let state = (
                        view_tools::Held::of(&running.session.editor),
                        running.language,
                    );
                    let setup = (&running.text, &running.inputs.look);
                    let _ = running.tools.event(bar, event, setup, state);
                }
                running.over_tools = tools;
                // The handle of the entity chosen under the pointer is lit.
                running.light_axis_under(Some(at), under);
                // The item under the pointer, for the tooltip that names it.
                running.tool_tip = tools.and_then(|bar| {
                    let state = (
                        view_tools::Held::of(&running.session.editor),
                        running.language,
                    );
                    let setup = (&running.text, &running.inputs.look);
                    let (index, rect) = running.tools.tip(bar, setup, state)?;
                    Some((bar, index, rect))
                });
                // A pointer moved along an item, the same item lit, draws nothing again.
                if lit_before.is_some_and(|before| BarsLit::of(running) != before) {
                    running.overlays_stale = true;
                    running.woken = true;
                }
                running.hover_under(under);
            }
            _ => running.hover(),
        }
    }

    /// The wheel of the mouse, or two fingers on a trackpad: over the tree, it scrolls; over the
    /// view, the camera comes closer (or goes farther).
    fn wheel(&mut self, delta: (f64, WheelUnit)) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let Some(cursor) = running.pointer.at() else {
            return;
        };
        let lines = lines_moved(delta, (running.screen(), running.wheel_points()));
        // During the walk the wheel is the speed, wherever the pointer was held.
        if running.walk_shown {
            running.wheel_view(cursor, lines);
            return;
        }
        let step = (lines * running.inputs.look.control as f32) as i64;
        // The panel the wheel scrolls whole, if any: the one open in the right column's second
        // half under the pointer, or the one of the window of its own the wheel turns in.
        let scrolled = match running.apart {
            Some(panel) => Some(Some(panel)),
            None => running
                .zones
                .zone_at(cursor)
                .map(|zone| running.session.editor.open_in(zone)),
        };
        let hit = running.ui.at(cursor);
        // The log and the history, and the tiles of the file browser and of a library, scroll by
        // their command, drawn from what is kept: the history back from its end.
        let tiles = match hit {
            Some(Hit::FileTiles) => Some(PanelId::Files.rank()),
            Some(Hit::LibraryTiles(crate::ui::LibraryPlace::Band)) => Some(PanelId::Library.rank()),
            Some(Hit::LibraryTiles(crate::ui::LibraryPlace::Start)) => {
                Some(crate::session::WELCOME_SCROLL)
            }
            _ => None,
        };
        if let Some(place) = tiles {
            running.wheel_place(place, lines);
        } else if let Some(Some(panel @ (PanelId::Log | PanelId::History))) = scrolled {
            let lines = if panel == PanelId::History {
                -lines
            } else {
                lines
            };
            running.wheel_place(panel.rank(), lines);
        } else if let Some(panel) = scrolled
            .map(|under| under.unwrap_or(PanelId::Properties))
            .filter(|panel| running.panel_scroll(*panel).is_some())
        {
            // The properties, the game setup, the quality or the generation scroll, no further
            // down than their end.
            let end = running.inputs.scroll_ends[panel.rank()];
            let most = crate::session::lines_to_pixels(end, running.inputs.look.control);
            let moved = running.panel_scroll(panel).and_then(|scroll| {
                let before = scroll.offset;
                scroll.by(step, most).then_some((before, scroll.offset))
            });
            if let Some(moved) = moved {
                running.stale_panel(panel);
                running.scrolled_by(panel.rank(), moved);
            }
        } else if hit == Some(Hit::Shelves) {
            let down = -lines * running.inputs.look.control as f32;
            // The clock first: the bar shows from now.
            running.give_shelves(running.tick());
            running.give_shelves(widgets::Event::Wheel(point_of(cursor), down));
            running.scrolled();
        } else if hit == Some(Hit::Tree) {
            let rows_per_line = running.session.settings.editor().wheel_rows;
            let down = tree_rows(delta, lines, rows_per_line) * running.inputs.look.control as f32;
            // The clock first: the bar shows from now.
            running.give_tree(running.tick());
            running.give_tree(widgets::Event::Wheel(point_of(cursor), down));
            running.scrolled();
        } else if hit == Some(Hit::CalibratorList) {
            // The list of the test scenes of the calibrator scrolls its rows.
            let down = -lines * running.inputs.look.control as f32;
            let rect = running.ui.rect_of(Hit::CalibratorList).unwrap_or_default();
            let tick = running.tick();
            running.give_calibrator_list(tick, rect);
            running.give_calibrator_list(widgets::Event::Wheel(point_of(cursor), down), rect);
            running.scrolled();
        } else if let Some(hit @ (Hit::Folders | Hit::FileList)) = hit {
            let down = -lines * running.inputs.look.control as f32;
            let wheel = widgets::Event::Wheel(point_of(cursor), down);
            // The clock first: the bar shows from now.
            let tick = running.tick();
            if hit == Hit::Folders {
                running.give_folders(tick);
                running.give_folders(wheel);
            } else {
                running.give_file_list(tick);
                running.give_file_list(wheel);
            }
            running.scrolled();
        } else if running.in_scene(cursor) {
            running.wheel_view(cursor, lines);
        }
    }

    /// The mouse moved by `delta` points, whatever the pointer does: during the walk, the head
    /// turns.
    fn mouse_moved(&mut self, (across, down): (f64, f64)) {
        if let Some(running) = self.running.as_mut().filter(|running| running.walk_shown) {
            running.walk_by.0 += across;
            running.walk_by.1 += down;
            running.woken = true;
        }
    }

    /// The left button of the mouse went down or up. Down on a piece that plays, it is held;
    /// on the view, a drag starts (the camera turns, or with the tool that moves an axis of the
    /// entity chosen drags it); on an edge, the edge follows. Up, the piece held plays if the
    /// mouse is still over it, a click in the view chooses, a drag of an axis is one move.
    fn left_button(&mut self, down: bool) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        running.woken = true;
        running.surface_from = running.apart;
        // What the surface open hangs from: a press away from it that closes the surface is not
        // swallowed, it acts on what lies under it.
        let anchor = running.surface.anchor_in(running.events_window());
        let away = |at: (f64, f64)| anchor.is_some_and(|anchor| !anchor.contains_exact(at));
        match down {
            true => {
                let Some(at) = running.pointer.pressed() else {
                    return;
                };
                running.button_down = true;
                // A press away closes the menu of a panel.
                if running.inputs.panel_menu.is_open() {
                    let _ = running.inputs.panel_menu.close();
                    running.inputs.panel_menu_for = None;
                }
                if running.apart.is_none()
                    && let Some(part) = pressed_part(&running.zones, at)
                    && running.session.editor.focused != part
                {
                    running.session.editor.focused = part;
                    running.layer_stale = true;
                }
                running.take_hand(at);
                running.put_letters_away(at);
                let under = running.ui.at(at);
                let point = point_of(at);
                let mods = running.press_mods(running.events_window(), point);
                // A press elsewhere ends the edit of the control that had the focus (it keeps
                // what was typed).
                if running.focus.is_some() && running.focus != under {
                    running.give_focused(widgets::Event::Down(point, mods));
                    running.give_focused(widgets::Event::FocusLost);
                    running.focus = None;
                }
                if let Some(
                    hit @ (Hit::Vector(_)
                    | Hit::Search(_)
                    | Hit::EntityName
                    | Hit::Colour(_)
                    | Hit::Shelves
                    | Hit::Tree
                    | Hit::Crumbs
                    | Hit::Form(_)
                    | Hit::LibraryKinds(_)
                    | Hit::LibraryTiles(_)
                    | Hit::List(_)
                    | Hit::Model
                    | Hit::Asset(_)
                    | Hit::Bar(_)
                    | Hit::LogBar
                    | Hit::FileTiles
                    | Hit::Project
                    | Hit::Folders
                    | Hit::FileList
                    | Hit::Tools(_)
                    | Hit::Tabs
                    | Hit::ProjectTabs
                    | Hit::CalibratorList
                    | Hit::CalibratorLayouts
                    | Hit::CalibratorSplit
                    | Hit::Status(_)),
                ) = under
                {
                    let same = running.focus == Some(hit);
                    running.focus = Some(hit);
                    // The clock first: a bar a press scrolls (its track) shows from now.
                    running.give_focused(running.tick());
                    running.give_focused(widgets::Event::Down(point, mods));
                    // The press closed the surface its own control had open, away from what
                    // opened it (another item of the same bar): given again, it acts there.
                    if same && away(at) && running.surface_asked().is_none() {
                        running.give_focused(widgets::Event::Down(point, mods));
                    }
                    return;
                }
                if let Some(Hit::Edge(edge)) = under {
                    running.give_sash(edge, widgets::Event::Down(point, mods));
                    running.drag = Some(Drag::Edge(edge));
                    return;
                }
                // The pill of the debugging held, the same.
                if under == Some(Hit::Debug(DebugHit::Pill)) {
                    running.ui.press(at);
                    running.drag = running.take_pill(at);
                    return;
                }
                // The icon of a rail held: a click, unless the pointer carries it away.
                if let Some(Hit::Rail(panel)) = under {
                    running.ui.press(at);
                    running.drag = Some(Drag::Rail(panel, crate::carry::Held::new(at)));
                    running.layer_stale = true;
                    return;
                }
                if running.ui.press(at).is_some() {
                    running.layer_stale = true;
                    return;
                }
                // A gesture of the camera another button holds goes on alone: the press takes
                // neither a handle nor the camera, and its release chooses nothing.
                if !running.in_scene(at) || running.drag.is_some() {
                    return;
                }
                // A handle of the entity chosen takes the press; else the camera, as the keys
                // held say (`navigation.rs`).
                running.camera_moved = false;
                running.pressed_at = Some(at);
                match running.take_axis(at) {
                    Some(axis) => running.drag = Some(axis),
                    None => running.start_camera(ViewButton::Left, at),
                }
            }
            false => {
                running.button_down = false;
                let dragged = running.pointer.dragged();
                // Let go over the window, or out of it ([`crate::pointer::Pointer::released`]): a
                // drag keeps what it gave, a click is given up. Read once, for every control that
                // took the press.
                let up = running
                    .pointer
                    .released()
                    .map(|at| widgets::Event::Up(at, mods_of(running.modifiers)));
                if let (Some(_), Some(up)) = (running.focus, up) {
                    running.give_focused(running.tick());
                    running.give_focused(up);
                    // A bar pressed on its track or dragged by its thumb hides a moment after;
                    // a click on nothing that scrolls arms nothing.
                    if running.bars_linger() {
                        running.scrolled();
                    }
                }
                // The moves of the gesture not yet played are played first: the camera turned by
                // them is a camera moved, whose release chooses nothing.
                running.play_gesture_moves();
                // A gesture of the camera another button holds goes on.
                let drag = match running.drag {
                    Some(Drag::Camera(button, ..)) if button != ViewButton::Left => None,
                    _ => running.drag.take(),
                };
                running.end_flight(ViewButton::Left);
                // The icon held is let go: a click, or carried, it lands where it is aimed.
                if let Some(Drag::Rail(panel, held)) = drag {
                    running.drop_rail(panel, held);
                    // No piece was lit while it was carried: the one under the pointer now is.
                    running.hover();
                    return;
                }
                if matches!(drag, Some(Drag::Pill { .. })) && running.drop_pill() {
                    let _ = running.ui.release();
                    return;
                }
                if let Some(Drag::Edge(edge)) = drag {
                    // Let go where the press is let go, then put out: the handle is lit only under
                    // the pointer and while it is dragged.
                    if let Some(up) = up {
                        running.give_sash(edge, up);
                    }
                    running.give_sash(edge, widgets::Event::FocusLost);
                    running.follow_pointer();
                    return;
                }
                if let Some(Drag::Rectangle { from, add }) = drag
                    && let Some(to) = dragged
                    && running.end_rectangle((from, to), add)
                {
                    running.pressed_at = None;
                    return;
                }
                if let Some(Drag::Axis(handle)) = drag {
                    // How the mouse leaves the entity: the moves of the gesture are applied at the
                    // next boundary, the world does not hold them yet. Back as it was, the gesture
                    // is ended all the same, and makes no step.
                    let to = dragged.and_then(|at| running.handle_value(handle, at));
                    if let Some(to) = to {
                        let carry = Action::Carry(handle.entity, handle.way, to, false);
                        running.call(carry, Source::Mouse);
                    }
                    running.pressed_at = None;
                    return;
                }
                // A click chooses; not one during which the camera moved (a walk there and back,
                // a flight on the keys), which moved the view (charte §5.1).
                let camera_moved = std::mem::take(&mut running.camera_moved);
                if let (Some(from), Some(to)) = (running.pressed_at.take(), running.pointer.at())
                    && within_click(from, to, running.click_slop())
                    && !camera_moved
                {
                    let picked = running.pick(to);
                    let add = adds_to_chosen(running.modifiers);
                    match picked {
                        Some(entity) => running.choose(entity, add, Source::Mouse),
                        None if add => {}
                        None => running.call(Action::ChooseNone, Source::Mouse),
                    }
                }
                running.layer_stale = true;
                if let Some(hit) = running.ui.release() {
                    play(running, hit);
                }
            }
        }
    }

    /// A right click in the main window, or in a window of its own of a panel: the tree of the
    /// scene under it takes it (the menu of its row), and the focus with it; the icon or the head
    /// of a panel opens its menu; elsewhere it ends the edit of the control that had the focus
    /// (which keeps what was typed), and plays nothing.
    fn right_button(&mut self) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let Some(at) = running.pointer.at() else {
            return;
        };
        running.woken = true;
        running.surface_from = running.apart;
        running.take_hand(at);
        let point = point_of(at);
        let mods = mods_of(running.modifiers);
        let under = running.ui.at(at);
        running.end_edit_off(under);
        if running.inputs.panel_menu.is_open() {
            let _ = running.inputs.panel_menu.close();
            running.inputs.panel_menu_for = None;
        }
        match under {
            Some(Hit::Tree) => {
                running.focus = Some(Hit::Tree);
                running.give_tree(widgets::Event::Secondary(point, mods));
            }
            // The icon of a panel on its rail, or its head: the menu of the panel, from the window
            // clicked (its head in a window of its own opens it there, at its density).
            Some(Hit::Rail(panel) | Hit::Head(panel)) => running.open_panel_menu(panel, at),
            // The view, away from its bars: the head turns, or with Option the camera comes
            // closer, while no other gesture of the camera goes on (`navigation.rs`).
            None if running.in_scene(at) && running.drag.is_none() => {
                running.start_camera(ViewButton::Right, at);
            }
            _ => {}
        }
    }

    /// `button` of the mouse went down or up, as its event plays it.
    fn view_button(&mut self, button: ViewButton, down: bool) {
        // A press ends the walk, and does nothing else.
        if down && self.running.as_mut().is_some_and(Running::ends_walk) {
            return;
        }
        match (button, down) {
            (ViewButton::Left, _) => self.left_button(down),
            (ViewButton::Middle, _) => self.middle_button(down),
            (ViewButton::Right, true) => self.right_button(),
            (ViewButton::Right, false) => self.right_released(),
        }
    }

    /// The right button of the mouse went up: the gesture of the camera it held ends.
    fn right_released(&mut self) {
        if let Some(running) = self.running.as_mut() {
            running.end_camera(ViewButton::Right);
        }
    }

    /// The middle button of the mouse went down or up: down in the view, away from its bars, it
    /// slides the view while no other gesture of the camera goes on; it gives the hand as any
    /// press does, and ends the edit of the control that had the focus elsewhere (it keeps what
    /// was typed).
    fn middle_button(&mut self, down: bool) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        running.woken = true;
        match down {
            true => {
                let Some(at) = running.pointer.at() else {
                    return;
                };
                running.take_hand(at);
                let under = running.ui.at(at);
                running.end_edit_off(under);
                if running.in_scene(at) && under.is_none() && running.drag.is_none() {
                    running.start_camera(ViewButton::Middle, at);
                }
            }
            false => running.end_camera(ViewButton::Middle),
        }
    }

    /// An event of the window of its own of `panel` detached: the pointer, the buttons, the wheel
    /// and the keys play on the panel as in the main window, the view out of their reach; its
    /// button that closes puts the panel back at its place on its rail, closed; moved or
    /// resized, its frame is kept; it draws when it changed.
    fn panel_window_event(&mut self, panel: PanelId, event: &PlatformEvent<'_>) {
        #[cfg(feature = "self-test")]
        if self.ignores_a_person(event) {
            return;
        }
        let Some(running) = self.running.as_mut() else {
            return;
        };
        if !matches!(event, PlatformEvent::RedrawRequested { .. }) {
            running.woken = true;
        }
        match event {
            PlatformEvent::CloseRequested { .. } => {
                running.call(Action::Panel(panel, false), Source::Button)
            }
            PlatformEvent::Modifiers { held, .. } => running.modifiers = *held,
            PlatformEvent::RedrawRequested { .. } => {
                window_drawn(running.draw_detached(panel));
            }
            PlatformEvent::PointerMoved { position_px, .. } => {
                let at = Some(input::cursor_in_image(*position_px));
                self.through(panel, |app| app.cursor_moved(at));
            }
            PlatformEvent::PointerLeft { .. } => self.through(panel, |app| app.cursor_moved(None)),
            PlatformEvent::MouseButton {
                button: input::LEFT_BUTTON,
                down,
                ..
            } => self.through(panel, |app| app.left_button(*down)),
            PlatformEvent::MouseButton {
                button: input::RIGHT_BUTTON,
                down: true,
                ..
            } => self.through(panel, App::right_button),
            PlatformEvent::Wheel {
                delta: [_, down],
                unit,
                ..
            } => self.through(panel, |app| app.wheel((*down, *unit))),
            PlatformEvent::Key {
                logical,
                code,
                down: true,
                synthetic: false,
                ..
            } => {
                self.through(panel, |app| app.key_event(logical, *code));
            }
            _ => {}
        }
    }

    /// Plays `give` on the editor for an event of the window of `panel` detached: the places it
    /// drew and its pointer stand in the main window's for that time, so the event plays as in
    /// the main window; the view stays out of reach ([`Running::in_scene`]).
    fn through(&mut self, panel: PanelId, give: impl FnOnce(&mut Self)) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let Some(index) = running.detached.iter().position(|one| one.panel == panel) else {
            return;
        };
        running.trade_places(index);
        running.apart = Some(panel);
        give(self);
        let Some(running) = self.running.as_mut() else {
            return;
        };
        running.apart = None;
        running.trade_places(index);
    }

    /// An event of the window `heard`, other than the main one: by the one distributor of the events
    /// of a window ([`desk::hear`]), to the content of that window.
    fn pane_event(&mut self, heard: Heard, event: &PlatformEvent<'_>) {
        #[cfg(feature = "self-test")]
        if self.ignores_a_person(event) {
            return;
        }
        #[cfg(feature = "self-test")]
        let played = self.self_test.is_some();
        #[cfg(not(feature = "self-test"))]
        let played = false;
        let Some(running) = self.running.as_mut() else {
            return;
        };
        if heard == Heard::Settings && !matches!(event, PlatformEvent::RedrawRequested { .. }) {
            running.woken = true;
        }
        let mut to = PaneReceiver {
            running,
            heard,
            played,
        };
        desk::hear(&mut to, event);
    }

    /// Whether the header of the main window is told where the pointer of the person is: not while
    /// the self-test plays its own.
    fn header_hears_pointer(&self) -> bool {
        #[cfg(feature = "self-test")]
        let heard = self.self_test.is_none();
        #[cfg(not(feature = "self-test"))]
        let heard = true;
        heard
    }

    /// Whether the header of the main window is told a press of the person: as the pointer, but not
    /// while a box of the system is open.
    fn header_hears_press(&self) -> bool {
        self.header_hears_pointer() && !self.running.as_ref().is_some_and(Running::system_box_open)
    }

    /// Drags the main window by its header without the service of the header, for a press on
    /// `window`: whether it did. A system that refuses leaves it where it is.
    fn drag_by_header(&mut self, natives: &mut dyn NativeWindows, window: NativeWindowId) -> bool {
        let Some(running) = self
            .running
            .as_mut()
            .filter(|running| running.window.id() == window && running.drags_by_header())
        else {
            return false;
        };
        let dragged = natives.drag(window);
        if let Err(refused) = &dragged {
            running
                .events
                .fact(format_args!("header: the window not dragged: {refused}"));
        }
        dragged.is_ok()
    }

    /// Asks the row of the buttons in the main window as it is now.
    fn ask_header_row(&mut self) {
        if let Some(running) = self.running.as_mut() {
            running
                .own_header
                .ask_row(&running.window, &mut running.events);
        }
    }

    /// Draws at once, and ends the editor on a failure; nothing while the main window waits to be
    /// shown.
    fn draw_or_fail(&mut self, turn: &LoopTurn<'_>) {
        if self
            .running
            .as_ref()
            .is_some_and(|running| running.shown_by.is_some())
        {
            return;
        }
        if let Err(message) = self.draw(turn) {
            self.fail(turn, message);
        }
    }

    /// `--open <name>` without `--settings`: once the main window has drawn its pieces, presses
    /// the control of that name, as the mouse would: its list or its picker opens in a window of
    /// its own (and its image is written beside the snapshot).
    fn open_named(&mut self) {
        if self.options.settings.is_some() || self.options.self_testing() {
            return;
        }
        let drawn = self.running.as_ref().is_some_and(|running| {
            running.composed > 0 && !running.layer_stale && running.showing()
        });
        let Some(name) = self.options.open.take_if(|_| drawn) else {
            return;
        };
        // The picker of the colour of the box nearest the eye: the box chosen first, its swatch
        // pressed once the properties show it.
        if name == "colour" {
            if let Err(message) = self.play_open(OpenGesture::ChooseNearest) {
                t3dd_base::say_error!("t3dd-editor: {message}");
            }
            self.options.open = Some("swatch".to_owned());
            return;
        }
        // The calibrator, its views opened by the command each row of Tools › Debug plays.
        if let Some(views) = name.strip_prefix(CALIBRATOR_OPEN) {
            if let Err(message) = self.open_calibrator(views) {
                t3dd_base::say_error!("t3dd-editor: {message}");
            }
            return;
        }
        // The welcome with its recent documents in front, or one of them opened from it: the tab
        // of the scene closed first, the rest once an image drew the welcome.
        let then = match name.split_once('.') {
            _ if name == "welcome.recent" => Some("recent".to_owned()),
            Some(("document", place)) => Some(format!("recent.{place}")),
            _ => None,
        };
        if then.is_some() {
            if let Err(message) = self.close_tab() {
                t3dd_base::say_error!("t3dd-editor: {message}");
            }
            self.options.open = then;
            return;
        }
        let gesture = match name.split_once('.') {
            Some(("view", item)) => {
                let chosen = self.running.as_ref().is_some_and(|running| {
                    running.session.editor.kept().selection.lead().is_some()
                });
                view_tools::ViewTools::item_named(item, chosen)
                    .map(|(bar, index)| OpenGesture::ClickTool(bar, index))
            }
            Some(("palette", "category")) => Some(OpenGesture::Categories),
            Some(("browser", "order")) => Some(OpenGesture::BarMenu(panels::BAR_FILES)),
            Some(("scene_tree", "order")) => Some(OpenGesture::BarMenu(panels::BAR_SCENE)),
            Some(("status", "jobs")) => {
                Some(OpenGesture::ClickPiece(Hit::Status(crate::ui::STATUS_JOBS)))
            }
            Some(("status", "activity")) => Some(OpenGesture::ClickPiece(Hit::Status(
                crate::ui::STATUS_ACTIVITY,
            ))),
            _ if name == "project" => Some(OpenGesture::ClickPiece(Hit::Project)),
            _ if name == "swatch" => Some(OpenGesture::Swatch),
            // The welcome: the tab of the scene closed.
            _ if name == "welcome" => Some(OpenGesture::CloseTab),
            _ => panels::list_named(&name).map(|place| OpenGesture::ClickPiece(Hit::List(place))),
        };
        // The welcome drawn: its recent documents in front, or one of them opened from it.
        let recent = match name.split_once('.') {
            Some(("recent", place)) => Some(place.parse::<usize>().ok()),
            _ => None,
        };
        let played = match recent {
            _ if name == "recent" => self.show_recent(),
            Some(Some(document)) => self.play_open(OpenGesture::OpenRecent(document)),
            _ => gesture
                .ok_or_else(|| format!("--open: no control {name} in the main window"))
                .and_then(|gesture| self.play_open(gesture)),
        };
        if let Err(message) = played {
            t3dd_base::say_error!("t3dd-editor: {message}");
        }
    }

    /// `--open calibrator.<views>`: opens each of `views` (apart by commas, each the name of a
    /// test scene, `@` and a backend after it for a test image) in the calibrator, by the command
    /// its row of Tools › Debug plays, as a person would.
    fn open_calibrator(&mut self, views: &str) -> Result<(), String> {
        // Every name read first: one that names nothing refuses the whole list, none opened.
        let subjects = crate::calibrator::subjects_named(views)
            .map_err(|view| format!("--open: no test scene {view} in the calibrator"))?;
        let running = self.running.as_mut().ok_or("no window")?;
        for subject in subjects {
            running.call(Action::CalibratorOpen(subject), Source::Menu);
        }
        Ok(())
    }

    /// Plays `gesture` of `--open` through the very functions the events of the mouse call, with
    /// the positions and the clicks given, as a person would (the self-test plays them too).
    fn play_open(&mut self, gesture: OpenGesture) -> Result<(), String> {
        match gesture {
            OpenGesture::BarMenu(place) => {
                let running = self.running.as_mut().ok_or("no window")?;
                running.open_bar_menu(place)
            }
            OpenGesture::Categories => {
                let running = self.running.as_ref().ok_or("no window")?;
                let rect = running
                    .ui
                    .rect_of(Hit::Shelves)
                    .ok_or("no panel of things to place drawn")?;
                // Its list, at the end of its bar, where the panel lays it.
                let list = widgets::Shelves::categories_rect(&running.inputs.look, rect)
                    .ok_or("the panel of things to place shows no list of categories")?;
                self.click_at(list.centre());
                Ok(())
            }
            OpenGesture::ClickTool(bar, index) => {
                let point = self
                    .running
                    .as_mut()
                    .and_then(|running| running.tool_point(bar, index))
                    .ok_or_else(|| format!("no item {index} of the bar {bar:?} drawn"))?;
                self.click_at(point);
                Ok(())
            }
            OpenGesture::CloseTab => self.close_tab(),
            OpenGesture::OpenRecent(document) => {
                self.show_recent()?;
                let running = self.running.as_mut().ok_or("no window")?;
                let tile = running
                    .recent_tile_point(document)
                    .ok_or_else(|| format!("no tile of the recent document {document}"))?;
                self.cursor_moved(Some(tile));
                for _ in 0..DOUBLE_CLICK {
                    self.left_button(true);
                    self.left_button(false);
                }
                Ok(())
            }
            OpenGesture::ClickPiece(hit) => {
                let point = self
                    .running
                    .as_ref()
                    .and_then(|running| running.ui.rect_of(hit))
                    .map(|rect| rect.centre())
                    .ok_or_else(|| format!("no piece {hit:?} drawn"))?;
                self.click_at(point);
                Ok(())
            }
            OpenGesture::Swatch => {
                let running = self.running.as_mut().ok_or("no window")?;
                let rect = running
                    .ui
                    .rect_of(Hit::Colour(0))
                    .ok_or("no field of a colour drawn")?;
                // The swatch: the square of the field's height at its start.
                let point = rect.square_at_start(rect.h).centre();
                self.click_at(point);
                Ok(())
            }
            OpenGesture::ChooseNearest => {
                let nearest = self
                    .running
                    .as_mut()
                    .and_then(Running::nearest_in_view)
                    .ok_or("no box in the view")?;
                self.click_at(nearest.0);
                // The self-test checks that the entity seen there is the one chosen.
                #[cfg(feature = "self-test")]
                self.clicked_entity(nearest.1);
                Ok(())
            }
        }
    }

    /// Moves the mouse to `point`, presses and releases there, as the mouse would.
    fn click_at(&mut self, point: (f64, f64)) {
        self.cursor_moved(Some(point));
        self.left_button(true);
        self.left_button(false);
    }

    /// Clicks the family of the recent documents, first in the column of the library of the
    /// welcome, where it lies: their tiles come in front, laid when this gives back.
    fn show_recent(&mut self) -> Result<(), String> {
        let family = self
            .running
            .as_ref()
            .and_then(Running::recent_family_point)
            .ok_or("no family of the recent documents in the welcome")?;
        self.click_at(family);
        let running = self.running.as_mut().ok_or("no window")?;
        running.paint_layer()?;
        // Laid now for what follows; the next image takes the layer again.
        running.layer_stale = true;
        Ok(())
    }

    /// Clicks the button that closes the tab shown, where the band of the tabs lays it.
    fn close_tab(&mut self) -> Result<(), String> {
        let close = self
            .running
            .as_ref()
            .and_then(|running| {
                let band = running.ui.rect_of(Hit::Tabs)?;
                let setup = (&running.text, &running.inputs.look);
                running.inputs.documents.close_place(setup, band)
            })
            .ok_or("no button that closes the tab shown")?;
        self.click_at(close.centre());
        Ok(())
    }

    /// One step of `--sweep`: the pointer over the next of the first two rows of the tree of the
    /// scene, or a letter typed in its search then taken away (the search clicked first).
    fn sweep_step(&mut self, sweep: args::Sweep) -> Result<(), String> {
        self.sweep_steps += 1;
        let step = self.sweep_steps;
        let running = self.running.as_mut().ok_or("no window")?;
        match sweep {
            args::Sweep::Hover => {
                let rank = usize::from(step.is_multiple_of(SWEEP_TURN));
                let (point, _) = running
                    .tree_row(rank)
                    .ok_or("--sweep hover: the tree of the scene shows fewer than two rows")?;
                self.cursor_moved(Some(point));
            }
            args::Sweep::Type => {
                let search = crate::ui::search_of(PanelId::SceneTree)
                    .map(Hit::Search)
                    .ok_or("--sweep type: the tree of the scene has no search")?;
                if running.focus != Some(search) {
                    let point = running
                        .ui
                        .rect_of(search)
                        .map(|rect| rect.centre())
                        .ok_or("--sweep type: the search of the tree is not drawn")?;
                    self.click_at(point);
                } else if step.is_multiple_of(SWEEP_TURN) {
                    running.give_focused(widgets::Event::Text("a"));
                } else {
                    running.give_focused(widgets::Event::Key(
                        widgets::Key::Backspace,
                        widgets::Mods::default(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Writes the end: the snapshot, then the line of the counts; ends the surface, then the
    /// window. Once.
    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        if let Some(running) = self.running.as_mut() {
            running.turns.let_go();
        }
        let Some(mut running) = self.running.take() else {
            // Never opened: no settings of the session to read.
            let until = declared_end();
            self.events.close(until);
            self.lines_out.close(until);
            return;
        };
        // The folder of a project being read is let go, never waited for: its answer finds no one
        // and it ends on its own.
        running.project_reading = None;
        running.events.fact(format_args!("the editor closes"));
        // From here a saving is written before its call is answered: no window is left to say that
        // it was refused.
        let proxy = running.proxy.clone();
        let start = move || {
            let proxy = proxy.clone();
            crate::scene_file::SceneFiles::start(move || {
                proxy.send(Wake::SceneFile);
            })
        };
        let files = std::mem::take(&mut running.scenes);
        // One limit for every wait of the close, what the window waited for the disk comprised.
        let began = running.leaves.began().unwrap_or_else(Instant::now);
        let limits = ClosingFiles::begin(&mut running.session, (files, began), start.clone());
        // The last boundaries of the main track first: the calls of a terminal or an agent still
        // waiting are played on the session, a panel opened among them, before the layout and the
        // preferences are written; what still waits past the bound is answered by the closing of
        // the track.
        let turns = running
            .session
            .settings
            .followed()
            .engine_host
            .now()
            .close_boundaries;
        if running.host.play_waiting(&mut running.session, turns) {
            running.events.fact(format_args!(
                "calls or reads still waited on the main track after {turns} boundaries at the \
                 close: answered by its closing"
            ));
        }
        // Every saving asked is written or refused before the window goes, those given before the
        // close too; an opening is read by nobody. A refusal is said, whatever closed the editor.
        let refused = ClosingFiles::finish(&mut running.session);
        for refused in &refused {
            let (path, why) = (refused.path.display(), &refused.why);
            t3dd_base::say_error!(
                "t3dd-editor: the scene is not written as the editor closes: {path} {why}"
            );
            running
                .events
                .fact(format_args!("the scene is not written: {path} {why}"));
        }
        // The changes no file holds, the editor failed, the system asked its end or a saving not
        // finished, are kept in a rescue copy, written while the rest ends.
        let unasked = self.failure.is_some() || self.system_stop.asked();
        let lost = (unasked, refused.as_slice());
        let rescue = begin_rescue(&mut running.session, lost, start);
        // The programs of the test images stopped, their folder removed meanwhile too.
        let images = running.children.take().map(crate::child::Children::end);
        // The layout and the shortcuts kept for the next session, where the person's preferences
        // lie.
        let durable = running
            .session
            .settings
            .followed()
            .preferences
            .now()
            .durable;
        if let Some(path) = self.preferences_file(crate::layout::FILE_NAME) {
            let editor = &running.session.editor;
            let open = editor.panels_kept();
            let kept = editor.kept();
            let ways = crate::layout::Ways::of(kept);
            let words = crate::layout::written(&kept.layout, &open, &ways);
            running.kept_files.keep(&path, words, "the layout", durable);
        }
        if let Some(path) = self.preferences_file(command::SHORTCUTS_FILE) {
            let words = running.session.shortcuts.written();
            running
                .kept_files
                .keep(&path, words, "the shortcuts", durable);
        }
        if let Some(file) = running.recent_file.as_mut() {
            let projects = running.session.recent_projects_shown();
            let most = running.session.recent_projects_most();
            file.follow((projects, most), &mut running.kept_files, durable);
        }
        // The host of the engine stopped in its order: what the files of the person wait for is
        // written before it returns (`engine.stop.user_files_budget_ms`). The main track the
        // session holds is let go first: played on no world while the window waits, what it asked
        // of the host crosses it
        // (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md,
        // step 3); then it is closed, before the host is told to stop.
        let left = || limits.files.saturating_duration_since(Instant::now());
        let host_wait = self.options.host_wait().min(left());
        // Nobody answers an AI any more: its requests are refused at once from now on.
        let _shown = running.consent.take();
        let host_link = &mut running.host_link;
        let bound = running
            .host
            .close_after(&mut running.session, |session, host| {
                session
                    .settings
                    .stop_wait(host_link.as_mut(), host_wait, &mut || host.play_alone())
            });
        self.end_bound = Some(bound);
        let bound = bound.min(left());
        let mut ended = running
            .host_link
            .take()
            .is_none_or(|link| link.stop_within(bound));
        // The hosts that were still starting, or stopping, when the editor stopped waiting for them,
        // and those of a change of project, end too, within the same bound.
        running.own_link.close();
        let changing = self
            .change
            .take()
            .map(engine_change::EngineChange::into_ends);
        let ends = std::mem::take(&mut running.host_ends);
        for end in ends.into_iter().chain(changing.into_iter().flatten()) {
            ended &= end.bounded(bound.min(left())).finish();
        }
        if !ended {
            running.events.fact(format_args!(
                "the host of the engine did not end within {} ms: left to the end of the program",
                bound.as_millis()
            ));
        }
        // What was written meanwhile, waited for no longer than the limit of the whole close.
        for end in rescue.end(limits.files) {
            tell_rescue(&end, &mut running.events);
        }
        for end in running.kept_files.finish(limits.files) {
            tell_kept(&end, &mut running.events);
        }
        if let Some(Err(why)) = images.map(|images| images.wait(limits.files)) {
            let message = format!(
                "the folder of the test images stays, left to the next launch of one: {why}"
            );
            tell_end(&message, &mut running.events);
        }
        #[cfg(feature = "self-test")]
        if self.self_test.is_some() && !self.self_test_passed && self.failure.is_none() {
            let message = "self-test: ended before its last step".to_owned();
            t3dd_base::say_error!("t3dd-editor: {message}");
            self.failure = Some(message);
        }
        // A measured run fails when the images it asked were not presented, or the loop turned
        // empty: a check that passes while the window shows nothing measures nothing.
        if (self.options.self_testing()
            || self.options.spin.is_some()
            || self.options.sweep.is_some())
            && let Some(message) = self.cadence.failure(
                running.presenter.times().presented,
                running.period_ms,
                Instant::now(),
                &crate::args::CadenceRules::of(running.session.settings.followed().measure.now()),
            )
        {
            t3dd_base::say_error!("t3dd-editor: {message}");
            self.failure.get_or_insert(message);
        }
        if let Some(path) = &self.options.snapshot {
            // The main window in the file named; the window of settings, if open, in its own
            // file beside it (« -settings » after the name).
            let settings = running
                .settings_pane
                .as_ref()
                .map(|pane| (&pane.canvas, beside(path, "settings")));
            let windows = running.windows.iter().map(|window| {
                let name = editor_windows::snapshot_name(window.kind());
                (&window.pane.canvas, beside(path, name))
            });
            // What a control opened over the content, in its own window: « -surface ».
            let surfaces = running
                .surface
                .canvas()
                .map(|canvas| (canvas, beside(path, "surface")));
            // The submenu open from a line of that list, in its own window: « -submenu ».
            let submenu = running
                .sub_surface
                .canvas()
                .map(|canvas| (canvas, beside(path, "submenu")));
            // The picker of a colour, in its window: « -picker ».
            let picker = running
                .picker
                .as_ref()
                .map(|picker| (picker.canvas(), beside(path, "picker")));
            let shots = std::iter::once((&running.frame, path.clone()))
                .chain(settings)
                .chain(windows)
                .chain(surfaces)
                .chain(submenu)
                .chain(picker);
            for (canvas, path) in shots {
                match snapshot::write(canvas, &path) {
                    Ok(()) => {
                        t3dd_base::say!("t3dd-editor: snapshot written to {}", path.display())
                    }
                    Err(message) => {
                        t3dd_base::say_error!("t3dd-editor: {message}");
                        self.failure.get_or_insert(message);
                    }
                }
            }
        }
        let extent = running.presenter.extent();
        let (world_ms, drawing_ms) = running.session.swarm.mean_times_ms();
        let span = self.stats.span().as_secs_f64();
        let times = running.presenter.times();
        t3dd_base::say!(
            "t3dd-editor: {} images composed, {} handed over in {span:.2} s ({:.1} per second while \
             they followed one another); frame time mean {:.2} ms, worst {:.2} ms (every image \
             counted, on the main thread); screen period {:.2} ms; image {}x{} pixels; adapter \
             {}; {}; {} entities, world step {world_ms:.2} ms, drawing {drawing_ms:.2} ms",
            running.composed,
            self.stats.handed,
            self.stats.per_second(),
            millis(self.stats.mean()),
            millis(self.stats.worst_of_all()),
            running.period_ms,
            extent.width,
            extent.height,
            running.adapter_name,
            api_name(running.gpu.api()),
            running.session.swarm.entities(),
        );
        t3dd_base::say!(
            "t3dd-editor: the thread of presentation of the main window: {} presented, {} replaced \
             by a newer one, {} of a size passed, {} updates without an image; the wait of an \
             image for the screen mean {:.2} ms, longest {:.2} ms; longest acquisition {:.3} ms; \
             longest gap between two presentations {:.2} ms (a rest of the window included); \
             {} submissions sent again with the queue busy, {} images put off to the next update \
             for it, at most {} sent again for one image, {} images of the screen let go",
            times.presented,
            times.replaced,
            times.unfit,
            times.no_image,
            millis(times.mean_wait),
            millis(times.longest_wait),
            millis(times.longest_acquire),
            millis(times.longest_gap),
            times.busy.retries,
            times.busy.put_off,
            times.busy.longest_run,
            times.busy.let_go,
        );
        let count = running.parts_count.max(1);
        let [layer, copy, view, rest] = running.parts.map(|part| millis(part / count));
        t3dd_base::say!(
            "t3dd-editor: an image, mean: boundary and panels {layer:.2} ms, copy of the layer \
             {copy:.2} ms, 3D view {view:.2} ms, bars and presentation {rest:.2} ms"
        );
        // Every window closed by its own end: its thread ends, its surface with it, and what it
        // holds on the device is let go, before the device ends.
        running.gpu.closes_by(limits.graphics);
        // What is open over a window goes before it.
        if let Err(message) = running.tip_surface.close(&mut running.gpu) {
            tell_end(&message, &mut running.events);
        }
        if let Err(message) = running.sub_surface.close(&mut running.gpu) {
            tell_end(&message, &mut running.events);
        }
        if let Err(message) = running.surface.close(&mut running.gpu) {
            tell_end(&message, &mut running.events);
        }
        let panes = running
            .picker
            .take()
            .map(|picker| picker.pane)
            .into_iter()
            .chain(running.settings_pane.take())
            .chain(running.windows.drain(..).map(|window| window.pane))
            .chain(running.detached.drain(..).map(|one| one.pane));
        for pane in panes {
            if let Err(message) = pane.close(&mut running.gpu) {
                tell_end(&message, &mut running.events);
            }
        }
        // The main window's last, then the device; the window itself after its surface.
        let Running {
            presenter,
            mut gpu,
            mut events,
            window,
            ..
        } = running;
        let sent = presenter.sent();
        match presenter.close_keeping_times(&mut gpu) {
            Ok(kept) => write_kept_times((&mut events, limits.journal), &kept, sent),
            Err(message) => tell_end(&message, &mut events),
        }
        // The module `window` lets go of it only as its loop leaves, just after.
        window.set_visible(false);
        events.close(limits.journal);
        self.lines_out.close(limits.journal);
        drop(gpu);
    }
}

/// Fixed (text): the settings a last part of the close too short is put right by.
const LAST_FILES_SETTINGS: &str =
    "editor.scene_file.rescue_wait_most_ms, editor.scene_file.close_wait_most_ms";

/// Says `message`, of something that did not end as it should as the editor closes, on the stream of
/// errors and in the journal of the events.
fn tell_end(message: &str, events: &mut EventsLog) {
    t3dd_base::say_error!("t3dd-editor: {message}");
    events.fact(format_args!("{message}"));
}

/// Says in the journal of the events, and on the stream of errors, why a rescue copy with nothing
/// left to keep is not removed.
fn tell_not_removed(why: &str, events: &mut EventsLog) {
    tell_end(&format!("rescue copy not removed: {why}"), events);
}

/// Says in the journal of the events what the search of a rescue copy left behind: the copies as
/// saved and not removed, on the stream of errors too, and those not read, each with why.
fn tell_search(found: &crate::rescue::Found, events: &mut EventsLog) {
    for why in &found.not_removed {
        tell_not_removed(why, events);
    }
    for (copy, why) in &found.damaged {
        let lies = copy.display();
        events.fact(format_args!("rescue copy not read: {lies}: {why}"));
    }
}

/// Says in the journal of the events, and on the stream of errors, what became of the rescue copies
/// as the editor closed, the one the scene was restored from comprised.
fn tell_rescue(end: &RescueEnd, events: &mut EventsLog) {
    let mut said = String::new();
    if said_of_rescue(end, &mut said) {
        t3dd_base::say_error!("t3dd-editor: {said}");
    }
    events.fact(format_args!("{said}"));
    let RescueEnd::Written(rescued) = end else {
        return;
    };
    match &rescued.restored {
        None => {}
        Some(RestoredEnd::NotRemoved(why)) => tell_not_removed(why, events),
        Some(RestoredEnd::Unread(why)) => {
            let said = format!(
                "rescue copy restored not read, the new one made from the file of the scene: {why}"
            );
            tell_end(&said, events);
        }
    }
}

/// Writes into `said` what the journal says of the rescue copy `end`: whether the stream of errors
/// says it too. A copy written without a lock, on a disk that keeps none, says so.
fn said_of_rescue(end: &RescueEnd, said: &mut String) -> bool {
    // Writing into a text never fails.
    let _ = match end {
        RescueEnd::Written(rescued) => {
            let copy = rescued.copy.display();
            match (&rescued.written, &rescued.partial) {
                (Err(why), _) => write!(said, "the rescue copy is not written: {copy}: {why}"),
                (Ok(Locking::Held), None) => write!(said, "rescue copy written: {copy}"),
                (Ok(Locking::Unheld), None) => write!(
                    said,
                    "rescue copy written without a lock (the disk keeps none): {copy}"
                ),
                (Ok(Locking::Held), Some(why)) => write!(
                    said,
                    "rescue copy written without what the editor does not show: {copy}: {why}"
                ),
                (Ok(Locking::Unheld), Some(why)) => write!(
                    said,
                    "rescue copy written without a lock (the disk keeps none), without what the \
                     editor does not show: {copy}: {why}"
                ),
            }
        }
        RescueEnd::Unanswered(copy) => write!(
            said,
            "the rescue copy is not written: {}: {NO_ANSWER}",
            copy.display()
        ),
        RescueEnd::Removed(Ok(())) => {
            let _ = write!(said, "rescue copy removed: nothing left to keep");
            return false;
        }
        RescueEnd::Removed(Err(why)) => write!(said, "a rescue copy is not removed: {why}"),
    };
    true
}

/// Says in the journal of the events what came of a file of the preferences as the editor closed;
/// one not written, on the stream of errors too.
fn tell_kept(end: &KeptEnd, events: &mut EventsLog) {
    let why = match &end.written {
        Some(Ok(())) => {
            events.fact(format_args!("{} kept in {}", end.what, end.path.display()));
            return;
        }
        Some(Err(why)) => why.as_str(),
        None => NO_ANSWER,
    };
    let said = crate::kept_files::not_kept(end.what, &end.path, why);
    tell_end(&said, events);
}

/// Fixed (structure): the steps of `--sweep` come back every two: a row of the tree and the next,
/// a letter typed then taken away.
const SWEEP_TURN: u64 = 2;

/// Writes the journal of the images of the main window into `events`, at its end: what it sent to
/// the GPU, then each time the screen showed one of its images (seconds of the clock of the
/// display, « shown », or « not shown » when a later image showed first or the time is estimated),
/// and the times lost past the room kept; waits for the disk until `until` at the latest.
fn write_kept_times(
    (events, until): (&mut EventsLog, Instant),
    kept: &presenter::KeptTimes,
    sent: presenter::Sent,
) {
    events.fact_at_closing(
        until,
        format_args!(
            "images: {} handed over, {} bytes sent to the GPU in all",
            sent.images, sent.bytes
        ),
    );
    for (seconds, shown) in &kept.times {
        // An image not shown: a later one showed first, or its time is estimated.
        if *shown {
            events.fact_at_closing(until, format_args!("screen: image shown at {seconds:.6} s"));
        } else {
            events.fact_at_closing(
                until,
                format_args!("screen: image not shown at {seconds:.6} s"),
            );
        }
    }
    events.fact_at_closing(
        until,
        format_args!(
            "screen: {} times kept, {} lost past the room kept, {} lost by the surface",
            kept.times.len(),
            kept.lost,
            kept.surface_lost
        ),
    );
}

/// What the tooltip of the pointer is read from: the window of settings and whether the pointer
/// is over it, the pieces of the main window, its zones, the language.
struct TipSources<'a> {
    config: Option<&'a Config>,
    /// The shortcuts of the session, whose words a tooltip writes.
    shortcuts: &'a command::Shortcuts,
    over_settings: bool,
    ui: &'a Ui,
    zones: &'a Zones,
    language: Language,
    /// What the tooltip of the item of a bar of tools under the pointer says, and where it lies.
    tool: Option<(view_tools::ToolTip, Rect)>,
    /// The button of a filter of the journal under the pointer, and what it writes.
    log: Option<(Rect, &'a str)>,
    /// The search of the bar of a collection under the pointer, and the place of its bar.
    bar: Option<(Rect, u8)>,
    /// What the bubble of the scene of the header says.
    scene: &'a str,
    /// What the bubble of the readout of the engine says: where the time of an image goes.
    readout: &'a str,
    /// The debugging of the engine, whose steps say their passes.
    debug: &'a crate::debug::Debug,
    /// The tile of the recent document of the welcome under the pointer, and what it says of
    /// itself: its kind in its folder.
    recent: Option<(Rect, &'a str)>,
    /// The layout of the calibrator under the pointer, and what showing it gives.
    layout: Option<(Rect, &'a str)>,
    /// The list of the categories of the things to place, if under the pointer.
    categories: Option<Rect>,
    /// The thing to place under the pointer that waits, greyed, where it lies, and why.
    waiting: Option<(Rect, Label)>,
}

/// The versions of the settings of the history, of the presentation and of the measures: what
/// `Running::kept_versions` keeps.
fn kept_versions(followed: &crate::engine_settings::FollowedSets) -> (u64, u64, u64) {
    (
        followed.history.version(),
        followed.present.version(),
        followed.measure.version(),
    )
}

/// The look of the controls as its settings (`controls.look.*`, its variants, `editor.look.*`)
/// and what the system says make it: their version, its values, whether the motions are cut; the
/// chart of the editor set to the theme of the window. At the opening and at a change of one.
/// `dark`, whether the system is dark now.
fn read_look(
    followed: &crate::engine_settings::FollowedSets,
    dark: bool,
) -> (u64, LookValues, bool) {
    let (dark_chart, light_chart) = followed.charts();
    theme::replace(dark_chart, light_chart, followed.light(dark));
    (
        followed.look_version(),
        followed.look_values(dark),
        followed.reduce_motion(input::system_reduces_motion()),
    )
}

/// The list of the categories at the end of the bar of the panel of things to place, as `ui` last
/// laid it with `look`, if the pointer at `at` is over it.
fn categories_under(ui: &Ui, look: &widgets::Look, at: Option<(f64, f64)>) -> Option<Rect> {
    let at = at?;
    let shelves = ui.rect_of(Hit::Shelves)?;
    let list = widgets::Shelves::categories_rect(look, shelves)?;
    (ui.at(at) == Some(Hit::Shelves) && list.contains_exact(at)).then_some(list)
}

/// The bubble of the search of the bar of place `place`: its name, and what it finds.
fn search_tip(place: u8, language: Language) -> widgets::Tip<'static> {
    widgets::Tip {
        name: Label::Search.text(language),
        shortcut: "",
        explains: panels::search_help(place).text(language),
    }
}

/// The tooltip of what is under the pointer, if it has one: in the window of settings while the
/// pointer is over it, else in the main window. The control it hangs from, where, what it says,
/// and whether it is in the window of settings.
fn tip_asked(
    sources: TipSources<'_>,
) -> Option<(Rect, widgets::Placement, widgets::Tip<'_>, bool)> {
    if sources.over_settings {
        let (anchor, tip) = sources.config?.tip()?;
        return Some((anchor, widgets::Placement::Bottom, tip, true));
    }
    if let (Some(Hit::Tools(_)), Some((said, anchor))) = (sources.ui.hovered, sources.tool) {
        let language = sources.language;
        let tip = widgets::Tip {
            name: said.name.text(language),
            shortcut: said
                .action
                .and_then(|action| sources.shortcuts.words(action))
                .unwrap_or_default(),
            explains: said.explains.map_or("", |label| label.text(language)),
        };
        return Some((anchor, widgets::Placement::Bottom, tip, false));
    }
    // A filter of the journal: what it writes, and how its menu keeps its values.
    if let Some((anchor, name)) = sources.log {
        let tip = widgets::Tip {
            name,
            shortcut: "",
            explains: Label::LogFilterHelp.text(sources.language),
        };
        return Some((anchor, widgets::Placement::Bottom, tip, false));
    }
    if let Some((anchor, place)) = sources.bar {
        let tip = search_tip(place, sources.language);
        return Some((anchor, widgets::Placement::Bottom, tip, false));
    }
    let hit = sources.ui.hovered?;
    let anchor = sources.ui.rect_of(hit)?;
    // The scene of the header: its file, and what its mark says.
    if hit == Hit::Scene {
        let tip = widgets::Tip {
            name: "",
            shortcut: "",
            explains: sources.scene,
        };
        return Some((anchor, widgets::Placement::Bottom, tip, false));
    }
    // The readout of the engine: where the time of an image goes, and the budget of the screen;
    // nothing until an image drew the view.
    if hit == Hit::Readout {
        let tip = widgets::Tip {
            name: "",
            shortcut: "",
            explains: sources.readout,
        };
        return (!sources.readout.is_empty()).then_some((
            anchor,
            widgets::Placement::Bottom,
            tip,
            false,
        ));
    }
    // A line of the debugging that says more than what it is: why it stands so, or has no value.
    if let Hit::Debug(DebugHit::Line { row, .. }) = hit
        && let Some((name, explains)) = sources.debug.explained(row)
    {
        let tip = widgets::Tip {
            name,
            shortcut: "",
            explains,
        };
        return Some((anchor, placement_of(sources.zones, hit, anchor), tip, false));
    }
    // A step of an image: its plain name, then the passes of the engine it is made of.
    if let Hit::Debug(DebugHit::Step(rank)) = hit {
        let step = sources.debug.step(rank)?;
        let tip = widgets::Tip {
            name: &step.name,
            shortcut: "",
            explains: &step.passes,
        };
        return Some((anchor, placement_of(sources.zones, hit, anchor), tip, false));
    }
    // A thing to place that waits while a world is being made: why, as every control that waits.
    if let (Hit::Shelves, Some((at, why))) = (hit, sources.waiting) {
        let tip = widgets::Tip {
            name: why.text(sources.language),
            shortcut: "",
            explains: "",
        };
        return Some((at, widgets::Placement::Bottom, tip, false));
    }
    // The list of the categories of the things to place: what it keeps, in the web editor's words.
    if let (Hit::Shelves, Some(list)) = (hit, sources.categories) {
        let language = sources.language;
        let tip = widgets::Tip {
            name: Label::PlaceCategory.text(language),
            shortcut: "",
            explains: Label::PlaceCategoryHint.text(language),
        };
        return Some((list, widgets::Placement::Bottom, tip, false));
    }
    // A layout of the calibrator: what showing it gives, as the web's switch says it; a recent
    // document of the welcome: its kind in its folder.
    let said = match hit {
        Hit::CalibratorLayouts => sources.layout,
        Hit::LibraryTiles(crate::ui::LibraryPlace::Start) => sources.recent,
        _ => None,
    };
    if let Some((piece, hint)) = said {
        let tip = widgets::Tip {
            name: hint,
            shortcut: "",
            explains: "",
        };
        return Some((piece, widgets::Placement::Bottom, tip, false));
    }
    let (name, shortcut, explains) = tip_of(hit)?;
    let language = sources.language;
    let tip = widgets::Tip {
        name: name.text(language),
        shortcut: shortcut
            .and_then(|action| sources.shortcuts.words(action))
            .unwrap_or_default(),
        explains: explains.map_or("", |label| label.text(language)),
    };
    Some((anchor, placement_of(sources.zones, hit, anchor), tip, false))
}

/// The bubble of the line of `menu` (showing `lines`) under `pointer`, in the pixels of its
/// surface `size` large, which lies at `placed` in the window that opened it: where the line lies
/// in that window, the bubble at its right, and what it says; none over a line without words for
/// it, a rule or a margin.
fn menu_line_tip<'a>(
    menu: &widgets::Menu,
    look: &widgets::Look,
    lines: &[widgets::MenuEntry<'a>],
    (placed, size, pointer): (Rect, (i64, i64), (f64, f64)),
) -> Option<(Rect, widgets::Placement, widgets::Tip<'a>, bool)> {
    let point = point_of(pointer);
    let (index, row) = menu.line_at(look, &widgets::Entries(lines), (size, point))?;
    let widgets::MenuEntry::Item(item) = lines.get(index).copied()? else {
        return None;
    };
    (!item.tip.is_empty()).then(|| {
        let anchor = Rect::new(placed.x + row.x, placed.y + row.y, row.w, row.h);
        let tip = widgets::Tip {
            name: item.label,
            shortcut: "",
            explains: item.tip,
        };
        (anchor, widgets::Placement::Right, tip, false)
    })
}

/// The side of the piece `hit` at `anchor` its bubble of help sits at: a button of a rail at its
/// side, the settings of the header at its left (at the end of the window), any other under it.
fn placement_of(zones: &Zones, hit: Hit, anchor: Rect) -> widgets::Placement {
    if hit == Hit::Act(Action::Settings(true)) {
        widgets::Placement::Left
    } else if anchor.x < zones.left_rail.right() || anchor.x >= zones.right_rail.x {
        widgets::Placement::Right
    } else if let Hit::Debug(piece) = hit
        && piece.in_panel()
    {
        // Beside its panel, over the view: under its line, it would hide the values of the next ones.
        if anchor.x > zones.view.x {
            widgets::Placement::Left
        } else {
            widgets::Placement::Right
        }
    } else {
        widgets::Placement::Bottom
    }
}

/// Where a press at `at` lands, as the hand reads it (`hand.rs`): in the window of its own of the
/// panel `apart`, that panel; in the document, the document; in the zone of a panel, the panel
/// `editor` has open there; on a rail, the header or the status bar, a bar; in a gutter, nowhere:
/// the hand stays, as the focus does ([`pressed_part`]).
fn pressed_for_hand(
    zones: &Zones,
    editor: &crate::session::Editor,
    apart: Option<PanelId>,
    at: (f64, f64),
) -> Option<Pressed> {
    let bars = [
        zones.left_rail,
        zones.right_rail,
        zones.header,
        zones.status,
    ];
    match apart {
        Some(panel) => Some(Pressed::Panel(Some(panel))),
        None if zones.document.contains_exact(at) => Some(Pressed::Document),
        None => match zones.zone_at(at) {
            Some(zone) => Some(Pressed::Panel(editor.open_in(zone))),
            None => bars
                .iter()
                .any(|bar| bar.contains_exact(at))
                .then_some(Pressed::Bar),
        },
    }
}

/// The part of the frame a press at `at` gives the focus to: that of the panel pressed in, none in
/// the document; `None` elsewhere (a rail, the header, the status bar, a gutter), where the focus
/// stays.
fn pressed_part(zones: &Zones, at: (f64, f64)) -> Option<Option<u8>> {
    if zones.document.contains_exact(at) {
        return Some(None);
    }
    zones.zone_at(at).map(|zone| Some(zone.part()))
}

/// The shape of the pointer over the piece at `piece` when the status bar decides it: a piece of
/// the status bar (its middle on it: its buttons overhang it) keeps the arrow, as a bar of the
/// system's; any other piece, none.
fn status_cursor(zones: &Zones, piece: Rect) -> Option<widgets::Cursor> {
    let middle = piece.centre();
    zones
        .status
        .contains_exact(middle)
        .then(widgets::StatusFlyout::cursor)
}

/// What the tooltip of the piece `hit` says: its name, the action whose shortcut it writes, and
/// what it does or why it cannot.
fn tip_of(hit: Hit) -> Option<(Label, Option<Action>, Option<Label>)> {
    Some(match hit {
        Hit::Act(action @ Action::Settings(true)) => {
            (action.label(), Some(action), Some(Label::SetHelp))
        }
        Hit::Act(action @ Action::ClearLog) => (action.label(), None, Some(Label::LogClearHelp)),
        Hit::Act(action @ Action::ClearHistory) => {
            (action.label(), None, Some(Label::HistoryClearHelp))
        }
        // A step of the history: its row says what it did.
        Hit::Act(Action::HistoryGo(_)) => return None,
        // A button of a rail: the name of its panel, and the key that opens it.
        Hit::Rail(panel) => {
            let action = Action::Panel(panel, true);
            (action.label(), Some(action), None)
        }
        // The chooser of the project: what its menu offers.
        Hit::Project => (Label::ProjectSwitchHint, None, None),
        Hit::Act(action) => (action.label(), Some(action), None),
        Hit::Inert(_) => (Label::NotYet, None, None),
        // A line greyed: why first, then what the setting does.
        Hit::Unbuilt(_, help) => (Label::NotYet, None, help),
        // Its word follows what a click does; what folds or opens, as the panel says.
        Hit::FoldAll(panel, folding) => (
            if folding {
                Label::FoldAll
            } else {
                Label::UnfoldAll
            },
            None,
            Some(panels::FoldRows::of(panel).hint(folding)),
        ),
        // A control greyed for now: why.
        Hit::Refused(_, why) => (why, None, None),
        // A name cut in its column: its whole name.
        Hit::Name(name) => (name, None, None),
        Hit::Search(_) => (Label::Search, None, None),
        Hit::Crumbs => (Label::CrumbHere, None, None),
        Hit::Vector(place) => (
            match place {
                panels::VECTOR_POSITION => Label::FieldPosition,
                panels::VECTOR_ROTATION => Label::FieldRotation,
                panels::VECTOR_SCALE => Label::FieldScale,
                _ => Label::FieldVelocity,
            },
            None,
            None,
        ),
        Hit::Colour(_) => (Label::FieldColour, None, None),
        Hit::EntityName => (Label::FieldName, None, None),
        Hit::Debug(hit) => return hit.tip(),
        _ => return None,
    })
}

/// Plays the piece `hit` the mouse released over.
fn play(running: &mut Running, hit: Hit) {
    match hit {
        // Forgetting the history cannot be undone: the person agrees first, in an alert.
        Hit::Act(Action::ClearHistory) => running.ask_clear_history(),
        Hit::Act(action) => running.call(action, Source::Button),
        // A click on the icon of a rail opens its panel, or closes it.
        Hit::Rail(panel) => {
            // In a window of its own, its icon brings that window to the front.
            let apart = running.detached.iter().find(|one| one.panel == panel);
            if let Some(detached) = apart {
                bring_front(&detached.pane.window, running.quiet);
                return;
            }
            let open = running.session.editor.open(panel);
            running.call(Action::Panel(panel, !open), Source::Button);
        }
        Hit::Edge(_)
        | Hit::Vector(_)
        | Hit::Search(_)
        | Hit::EntityName
        | Hit::Colour(_)
        | Hit::Shelves
        | Hit::Tree
        | Hit::Crumbs
        | Hit::Form(_)
        | Hit::LibraryKinds(_)
        | Hit::LibraryTiles(_)
        | Hit::List(_)
        | Hit::Model
        | Hit::Asset(_)
        | Hit::Tools(_)
        | Hit::Bar(_)
        | Hit::LogBar
        | Hit::FileTiles
        | Hit::Project
        | Hit::Folders
        | Hit::FileList
        | Hit::Tabs
        | Hit::ProjectTabs
        | Hit::CalibratorList
        | Hit::CalibratorLayouts
        | Hit::CalibratorSplit
        | Hit::Status(_)
        | Hit::Inert(_)
        | Hit::Unbuilt(..)
        | Hit::Refused(..)
        | Hit::Scene
        | Hit::Head(_)
        | Hit::Name(_) => {}
        Hit::Accord => running.end_accords(),
        // A click on the readout switches its way of counting, by its command.
        Hit::Readout => {
            let next = running.session.editor.kept().readout.other();
            running.call(
                Action::ReadoutPerImage(next == crate::readout::ReadoutMode::Image),
                Source::Button,
            );
        }
        Hit::LogShowAll => running.show_all_log(),
        Hit::Debug(hit) => running.play_debug(hit),
        // The head of the recent documents of the welcome folds their tiles, or shows them.
        Hit::RecentFold => {
            let folded = running.inputs.documents.start.recent_folded;
            let welcome = t3dd_base::saturated_u32(panels::WELCOME_FOLDS);
            running.call(Action::Fold(welcome, 0, folded), Source::Button);
        }
        // The button of the card of the recent document picked opens it again.
        Hit::RecentOpen => {
            if let Some(document) = running.inputs.documents.start.picked {
                let document = t3dd_base::saturated_u32(document);
                running.call(Action::DocumentOpen(document), Source::Button);
            }
        }
        Hit::Fold(fold) => {
            let open = running
                .session
                .editor
                .kept()
                .folds
                .open(fold.panel, fold.section);
            let panel = t3dd_base::saturated_u32(fold.panel.rank());
            running.call(
                Action::Fold(panel, u32::from(fold.section), !open),
                Source::Button,
            );
        }
        Hit::FoldAll(panel, _) => {
            let places = panels::FoldPlaces {
                folds: &running.session.editor.kept().folds,
                shelves: &running.inputs.shelves,
                editor: &running.session.editor,
                entities: running.session.swarm.entities() > 0,
            };
            match places.fold_all(panel) {
                panels::FoldAsk::None => {}
                panels::FoldAsk::SceneOpen(open) => {
                    running.call(Action::SceneOpen(open), Source::Button);
                }
                panels::FoldAsk::Sections {
                    place,
                    sections,
                    open,
                } => running.fold_sections(place, sections, open),
            }
        }
    }
}

/// What woke a turn of the loop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Woke {
    /// Nothing yet: the first turn.
    Opening,
    /// Images asked one after another.
    Again,
    /// The time the turn before said.
    Time,
    /// An event, or a wake from another thread.
    Event,
}

impl App {
    /// A turn of the loop begins. One that an event from outside woke (the mouse or the keys of a
    /// person at the machine, the system, a menu) is not a spin: the self-test does not count it.
    fn turn_begins(&mut self, woke: Woke) {
        if let Some(running) = self.running.as_mut() {
            let by = match woke {
                Woke::Again => "images asked one after another",
                Woke::Event => "an event",
                Woke::Time => "its time",
                Woke::Opening => "the opening",
            };
            running.events.fact(format_args!("loop woken by {by}"));
        }
        if woke == Woke::Time {
            self.cadence.woken_by_time();
        }
        #[cfg(feature = "self-test")]
        if let (Woke::Event, Some(test)) = (woke, self.self_test.as_mut()) {
            test.woken_by_the_machine();
        }
    }

    /// Takes what another thread woke the loop for.
    fn take_wake(&mut self, wake: Wake) {
        // Before the window opens too: it then never does.
        if matches!(wake, Wake::SystemStop) {
            self.system_stop.ask();
            return;
        }
        let Some(running) = self.running.as_mut() else {
            return;
        };
        match wake {
            Wake::Menu(event) => {
                running.woken = true;
                running.events.fact(format_args!(
                    "system menu: row {} taken by the loop",
                    event.id.0
                ));
                running.menu_event(&event);
            }
            Wake::WorldMade => {
                running.woken = true;
                running.events.fact(format_args!("a world was made"));
            }
            // Only the window that reads them draws again: the main one has nothing new.
            Wake::ProjectRead => running.take_project_read(),
            // Opened by the turn that follows.
            Wake::DropRead => running.woken = true,
            Wake::FoldersRead => {
                for window in &mut running.windows {
                    window.take_read();
                }
            }
            // The turn of the loop that follows reads what the thread of presentation did.
            Wake::Presentation => running.woken |= crate::display::view_came(),
            Wake::TestImage => running.take_test_images(),
            // Read at the next image, after its boundary, as a world made is.
            Wake::SceneFile => running.woken = true,
            // What the host answered, the copies of the sets followed, the events of the topics
            // the window follows: read now, a turn of the loop asked only when something moved.
            Wake::EngineHost => running.read_host(),
            // Taken above, with or without a window.
            Wake::SystemStop => {}
        }
    }

    fn resumed(&mut self, turn: &LoopTurn<'_>) {
        if self.running.is_some() || self.finished || self.system_stop.asked() {
            return;
        }
        match self.start(turn) {
            Ok(mut running) => {
                let now = Instant::now();
                self.deadline = self
                    .options
                    .seconds
                    .map(|seconds| now + Duration::from_secs_f64(seconds));
                #[cfg(feature = "self-test")]
                if self.options.self_test {
                    let size = running.window.inner_size();
                    let scale = running.window.scale_factor();
                    let entities = running.session.swarm.entities();
                    self.self_test = Some(SelfTest::new(size, scale, entities, now));
                }
                // Shown only now, everything made: from its first sight it answers its first click.
                // The buttons of the system are on the line of its header from its first sight: the
                // module that puts them there is waited for no longer than the host, both together.
                running.ask_engine_window();
                if running.engine_window.is_some() && running.session.settings.system_ui_on {
                    running.shown_by = Some(self.host_due);
                } else {
                    running.show(turn);
                }
                self.running = Some(running);
                // `--settings`: the window of settings open at the opening, on its page, by its
                // command.
                if let (Some(page), Some(running)) = (self.options.settings, self.running.as_mut())
                {
                    running.call(Action::SettingsPage(page), Source::Menu);
                }
                // `--panel`: panels open at the opening.
                if let Some(running) = self.running.as_mut() {
                    for panel in &self.options.panels {
                        running.call(Action::Panel(*panel, true), Source::Menu);
                    }
                }
                // `--camera`: the camera placed at the opening, by the commands that restore and
                // move it.
                if let (Some((eye, yaw, tilt)), Some(running)) =
                    (self.options.camera, self.running.as_mut())
                {
                    let eye = Vec3::new(eye[0], eye[1], eye[2]);
                    let (across, up, closer) = space::Camera::moves_to(eye, (yaw, tilt));
                    running.call(Action::CameraBack, Source::Menu);
                    running.call(Action::Camera(across, up, closer), Source::Menu);
                }
                // `--window`: a window of the editor open at the opening.
                if let (Some(kind), Some(running)) = (self.options.window, self.running.as_mut()) {
                    running.call(Action::Window(kind, true), Source::Menu);
                }
                // `--full-screen`: the window in the full screen of the system at the opening.
                if self.options.full_screen
                    && let Some(running) = self.running.as_mut()
                {
                    running.call(Action::FullScreen(true), Source::Menu);
                }
            }
            Err(message) => self.fail(turn, message),
        }
    }

    /// The window `id` moved, was resized, or its density changed: its link follows the screen it is
    /// on now, and the frame of a panel detached is kept, drawn again at its density.
    fn window_moved(&mut self, turn: &LoopTurn<'_>, id: NativeWindowId) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        if let Err(message) = running.follow_screen_of(id) {
            self.fail(turn, message);
            return;
        }
        if let Route::Panel(panel) = running.route(id) {
            running.woken = true;
            running.detached_moved(panel);
        }
    }

    /// An event of the window `id` of the system. The text a key types is read with the key
    /// ([`input::typed_by`]), never by the event of a text.
    fn window_event(&mut self, turn: &LoopTurn<'_>, id: NativeWindowId, event: &PlatformEvent<'_>) {
        if let Some(running) = self.running.as_mut()
            && running.events.on()
        {
            let window = running.window_name(id);
            tell_event(&mut running.events, window, event, running.modifiers);
        }
        if let (
            PlatformEvent::Occluded {
                occluded: false, ..
            },
            Some(running),
        ) = (event, self.running.as_mut())
            && let Err(message) = running.renew_link_of(id)
        {
            self.fail(turn, message);
            return;
        }
        // The window of the editor that had the focus let it go: to another of its windows, or
        // to another application; read once the events of this turn are given. An application
        // never active (opened behind another) has nothing to leave.
        if let (PlatformEvent::Focus { focused, .. }, Some(running)) =
            (event, self.running.as_mut())
        {
            if *focused {
                running.focused = Some(id);
            } else if running.focused == Some(id) {
                running.focused = None;
                running.focus_lost = true;
            }
        }
        // The appearance of the system changed, as the main window hears it: the theme « System »
        // follows it, the look and the charts made again.
        if let (PlatformEvent::AppearanceChanged { dark, .. }, Some(running)) =
            (event, self.running.as_mut())
            && id == running.window.id()
        {
            running.system_dark.0 = *dark;
            running.woken = true;
        }
        if let Some(running) = self.running.as_mut()
            && id == running.window.id()
            && makes_a_movement(event, running.ui.hovered)
        {
            running.movement.act(Instant::now());
        }
        // A press, the wheel or a key, in any window: the bubble of help goes until the pointer
        // leaves its control. Its own window takes no input: it is only drawn.
        if let Some(running) = self.running.as_mut() {
            let pressed = match event {
                PlatformEvent::MouseButton { down, .. } | PlatformEvent::Key { down, .. } => *down,
                PlatformEvent::Wheel { .. } => true,
                _ => false,
            };
            if pressed {
                running.tooltip.put_away();
            }
        }
        // Without the editor made, only the main window can exist.
        let route = self
            .running
            .as_ref()
            .map_or(Route::Main, |running| running.route(id));
        match route {
            Route::Bubble => {
                if let Some(running) = self.running.as_mut()
                    && matches!(event, PlatformEvent::RedrawRequested { .. })
                {
                    window_drawn(running.draw_tip());
                }
                return;
            }
            Route::Surface(level) => {
                self.pane_event(Heard::Surface(level), event);
                return;
            }
            // A window over the content hidden since: its last events (covered, focus lost) are
            // no other window's, the main one's least of all; one taken for the main window
            // would say it covered, and the editor would draw no image any more.
            Route::Unknown => {
                if let Some(running) = self.running.as_mut() {
                    running
                        .events
                        .fact(format_args!("hidden window: event ignored"));
                }
                return;
            }
            Route::Main | Route::Settings | Route::Picker | Route::Window(_) | Route::Panel(_) => {}
        }
        // While a box or a question of the system is open, it alone takes the input: the other
        // windows drop theirs.
        let modal = self.running.as_ref().is_some_and(Running::system_box_open);
        if modal
            && matches!(
                event,
                PlatformEvent::Key { .. }
                    | PlatformEvent::MouseButton { .. }
                    | PlatformEvent::Wheel { .. }
                    | PlatformEvent::FileDropped { .. }
            )
        {
            return;
        }
        // On any window of the editor: it opens as by the menu.
        if let (PlatformEvent::FileDropped { path, .. }, Some(running)) =
            (event, self.running.as_mut())
        {
            running.drop_file(path);
            running.woken = true;
            return;
        }
        match route {
            Route::Settings => {
                self.pane_event(Heard::Settings, event);
                return;
            }
            Route::Picker => {
                self.pane_event(Heard::Picker, event);
                return;
            }
            Route::Window(index) => {
                self.pane_event(Heard::Window(index), event);
                return;
            }
            Route::Panel(panel) => {
                self.panel_window_event(panel, event);
                return;
            }
            Route::Main | Route::Surface(_) | Route::Bubble | Route::Unknown => {}
        }
        // The self-test plays the mouse and the keys itself: those of a person at the machine
        // meanwhile would change what it checks.
        #[cfg(feature = "self-test")]
        if self.ignores_a_person(event) {
            return;
        }
        if let Some(running) = self.running.as_mut()
            && !matches!(
                event,
                PlatformEvent::RedrawRequested { .. } | PlatformEvent::PointerMoved { .. }
            )
        {
            running.woken = true;
        }
        match event {
            PlatformEvent::CloseRequested { .. } => {
                let quiet = self.running.as_ref().map(|running| running.quiet);
                let asked = self.running.as_mut().zip(ways_out::closing_main(quiet));
                match asked {
                    Some((running, action)) => running.call(action, Source::Window),
                    None => turn.exit(),
                }
            }
            PlatformEvent::Modifiers { held, .. } => {
                if let Some(running) = self.running.as_mut() {
                    running.modifiers = *held;
                }
            }
            PlatformEvent::Key {
                logical,
                code,
                down: true,
                synthetic: false,
                ..
            } => {
                self.key_event(logical, *code);
            }
            // A key let go: the flight of the camera stops going its way.
            PlatformEvent::Key {
                code, down: false, ..
            } => self.key_up(code.and_then(KeyPlace::of_usage)),
            // Another window has the keys now, one of the editor's too: the keys held come up
            // there, and a flight they go on for would never end. Not while the self-test runs: it
            // plays that loss itself.
            PlatformEvent::Focus { focused: false, .. } => {
                if let Some(running) = self.running.as_mut() {
                    running.follow_walk();
                }
                #[cfg(feature = "self-test")]
                if self.self_test.is_some() {
                    return;
                }
                if let Some(running) = self.running.as_mut() {
                    running.flight.lose_keys();
                }
            }
            PlatformEvent::PointerMoved { position_px, .. } => {
                let at = input::cursor_in_image(*position_px);
                // Over a window not in front, the pointer only goes: its controls are told once
                // it left them (what lit goes out, a menu it opened in passing closes), and where
                // it is is kept for the click that brings the window in front.
                let pass = self.running.as_mut().map_or(Pass::Play, |running| {
                    pass_of(running.hover_plays(), &mut running.hover_let_go)
                });
                if pass == Pass::LetGo {
                    self.cursor_moved(None);
                }
                match (pass, self.running.as_mut()) {
                    (Pass::Play, _) => self.cursor_moved(Some(at)),
                    (_, Some(running)) => running.pointer.passes(at),
                    (_, None) => {}
                }
            }
            PlatformEvent::PointerLeft { .. } => self.cursor_moved(None),
            PlatformEvent::MouseButton { button, down, .. } => {
                let button = match *button {
                    input::LEFT_BUTTON => Some(ViewButton::Left),
                    input::MIDDLE_BUTTON => Some(ViewButton::Middle),
                    input::RIGHT_BUTTON => Some(ViewButton::Right),
                    _ => None,
                };
                if let Some(button) = button {
                    self.view_button(button, *down);
                }
            }
            PlatformEvent::Wheel {
                delta: [_, down],
                unit,
                ..
            } => self.wheel((*down, *unit)),
            PlatformEvent::RedrawRequested { .. } => self.draw_or_fail(turn),
            // Drawn at once at the new size: while the system resizes the window by hand, it
            // shows the image of the right size, never the one before stretched.
            // Its full screen is followed by its header alone, once the window is read again
            // (`Running::serve_header`): read here, one just asked would be taken back.
            PlatformEvent::Resized { .. } => self.draw_or_fail(turn),
            PlatformEvent::ScaleChanged { .. } => {
                if let Some(running) = self.running.as_mut() {
                    running.layer_stale = true;
                }
            }
            _ => {}
        }
    }

    /// An image is asked when an event came or something asks for images (the world moves, a
    /// world is being made, the self-test runs); otherwise the loop waits for the next event,
    /// the end asked by `--seconds`, or the next instant of the self-test.
    fn about_to_wait(&mut self, turn: &LoopTurn<'_>) {
        let now = Instant::now();
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            turn.exit();
            return;
        }
        if self.follow_system_stop(turn) {
            return;
        }
        // The main window shows once its header is laid: nothing is played nor drawn before.
        if let Some(running) = self.running.as_mut()
            && let Some(until) = running.shown_by
        {
            running.serve_header();
            if !running.own_header.settled() && now < until {
                turn.wait(Pace::Until(until));
                return;
            }
            if !running.own_header.settled() {
                running.events.fact(format_args!(
                    "the main window shows before its buttons are on the line of its header"
                ));
            }
            running.shown_by = None;
            running.show(turn);
            running.woken = true;
        }
        // The calls that reached the main track from another thread (a terminal, an agent, the
        // service, whose call woke the loop) or that the window deposited outside of an image:
        // played at once, without waiting for an image nor asking one; an image is asked only when
        // a call was applied or answered, for what it changed to show. One atomic read when none
        // waits.
        if let Some(running) = self.running.as_mut()
            && !running.woken
            && running.host.calls_waiting()
            && running.boundary(turn) > 0
        {
            closing::settle(&mut running.closing_turn(turn));
            running.woken = true;
        }

        // The windows asked at an event, where none is made.
        if let Some(running) = self.running.as_mut()
            && running.windows_due
        {
            running.follow_own_windows(turn);
        }

        #[cfg(feature = "self-test")]
        let wake = self.self_test_turn(turn, now);
        #[cfg(not(feature = "self-test"))]
        let wake = None;
        // A page of the settings refused `busy` is asked again once its delay has passed, and the
        // outcome of a module turned on or off; the loop wakes for them.
        let settings_due = self.running.as_mut().and_then(|running| {
            running.ask_settings_when_due(now);
            running.session.settings.wake_due()
        });
        // The bars shown by a scroll hide when due; the loop wakes for it.
        let bars = self.running.as_mut().and_then(|running| {
            running.hide_bars(now);
            running.bars_due
        });
        // A submenu opens when the pointer has rested on its line, a list the pointer left closes
        // a moment after; the loop wakes for them.
        let submenu = self.running.as_mut().and_then(|running| {
            running.menu_turn(now);
            running.menu_due
        });
        // The full screen entered or left by the system ends with no event of the window: its
        // header, served at each wait, follows it; the editor says it and paints again only when
        // it changed. Served before the loop reads when to wake.
        if let Some(running) = self.running.as_mut() {
            running.serve_header();
        }
        let wake = [wake, settings_due, bars, submenu]
            .into_iter()
            .flatten()
            .min();
        self.open_named();
        // `--tab` and `--returns`: a folder that does not open fails a run nobody follows; a person
        // is told of it by the editor.
        if let Some(running) = self.running.as_mut()
            && let Err(message) = running.turn_tabs(&mut self.tab_rounds, &self.options)
            && self.options.unattended()
        {
            self.fail(turn, message);
        }
        // `--spin`: the camera turns at every image, as a drag would turn it: once the image
        // before is taken by the screen.
        if let (Some(spin), Some(running)) = (self.options.spin, self.running.as_mut())
            && running.showing()
            && running.presenter.ready(&running.gpu, true)
        {
            running.call_step(Action::Camera(spin as f32, 0.0, 0.0), Source::Mouse);
            self.cadence
                .spinning(now, running.presenter.times().presented);
        }
        // `--sweep`: a little of the interface changes at every image, at the same pace.
        if let (Some(sweep), Some(running)) = (self.options.sweep, self.running.as_mut())
            && running.showing()
            && running.presenter.ready(&running.gpu, true)
        {
            let presented = running.presenter.times().presented;
            self.cadence.spinning(now, presented);
            if let Err(message) = self.sweep_step(sweep) {
                self.fail(turn, message);
            }
        }
        // Whether the self-test runs: never in a build without it.
        #[cfg(feature = "self-test")]
        let testing = self.self_test.is_some();
        #[cfg(not(feature = "self-test"))]
        let testing = false;
        // The application passed to the background: what is open over the content closes. Not
        // while the self-test runs: it plays that loss itself, a person's click elsewhere would
        // change what it checks.
        if let Some(running) = self.running.as_mut()
            && std::mem::take(&mut running.focus_lost)
            && !testing
        {
            if running.active() {
                running.close_project_line_left();
            } else {
                running.leave();
            }
        }
        // The question asked is shown by the system; its answer is read when it comes. While the
        // self-test runs, none is shown: the test answers it.
        let mut closing = None;
        if let Some(running) = self.running.as_mut() {
            let files = running.session.settings.followed().scene_file.now();
            let wait = closing::Wait::of(files);
            let mut turn = running.closing_turn(turn);
            #[cfg(feature = "self-test")]
            {
                turn.testing = testing;
            }
            closing = closing::questions(&mut turn, now, wait);
            #[cfg(feature = "self-test")]
            if testing {
                running.asks_to_the_test();
            }
            // One read that waited for what was under way.
            running.take_project_read();
            running.follow_outside();
            running.follow_question();
            running.read_answer();
            running.follow_files();
            running.read_files();
            running.follow_project_close();
            running.follow_first_scene();
            running.follow_project_box();
            running.read_project_box();
            running.follow_new_project();
            running.follow_change_ask();
            running.follow_second_ask();
            running.follow_tabs();
            running.follow_save_box();
            running.read_save_box();
            running.follow_rescue_ask();
            running.read_rescue_ask();
            // Not in a self-test, which has no person.
            if !self.options.self_testing() {
                running.follow_consent();
            }
        }
        // What the controls open over the content follows them, in windows of its own; the
        // picker of a colour too, in a window of the editor.
        if let Some(running) = self.running.as_mut()
            && let Err(message) = running
                .follow_picker(turn)
                .and_then(|()| running.follow_surfaces(turn))
        {
            t3dd_base::say_error!("t3dd-editor: {message}");
        }
        // The threads of presentation of every window: a failure ends the editor; a surface
        // lent is set to its size and sent back. Never a wait.
        if let Some(Err(message)) = self.running.as_mut().map(Running::follow_presentation) {
            self.fail(turn, message);
            return;
        }
        if let Some(running) = self.running.as_mut() {
            let whole = testing || self.options.spin.is_some() || self.options.sweep.is_some();
            running.follow_turns(whole, now);
            running.follow_put_away();
            running.follow_capture();
            running.tell_floating();
            // A pause after the last image the readout says it rests: one image asked for that
            // alone when none other is drawn, once; at rest nothing wakes. A window that shows
            // nothing draws no image to write it in: no wake for it then.
            if readout_wants_image(
                running
                    .readout
                    .wake_at()
                    .filter(|_| running.composes(testing)),
                now,
                running.woken || running.live_turn(now).0 || testing,
            ) {
                running.woken = true;
                running.readout.refresh = true;
            }
            // An image is asked now: the readout counts the time of the next one from here if
            // none was presented since (a rest before it is not its time).
            let live = running.live_turn(now).0 || testing;
            let wanted = wants_image(running.woken, live, running.composes(testing));
            // `--spin` turns the camera once the image before is taken: its next is wanted all along.
            let spins = self.options.spin.is_some() && running.showing();
            running.movement.want(wanted || spins, now);
            if wanted {
                running.readout.ask(now);
            }
        }
        let Some(running) = self.running.as_mut() else {
            return;
        };
        // A bubble of help shows once the pointer has rested on its control, the readout once its
        // period ends; the loop wakes for them.
        let readout_due = running
            .readout
            .wake_at()
            .filter(|_| running.composes(testing));
        // The next reading of the engine by its debugging, while the window shows.
        let debug_due = running.debug_turn(running.composes(testing));
        // What the engine refused, asked again: the main window, and by its module the view.
        let window_due = running.ask_engine_window();
        let settings = running.session.settings.followed();
        let host = settings.engine_host.now();
        crate::display::say_ask_again(host.ask_again_ms, host.step_look_ms);
        let wake = [
            wake,
            running.tip_due(),
            readout_due,
            closing,
            debug_due,
            window_due,
            running.live_turn(now).1,
            running.play_unseen(now),
            running.work_due_at(now),
            running.keep_rescues(now),
        ]
        .into_iter()
        .flatten()
        .min();
        // The window of settings and the other windows draw only when what they show changed,
        // once their presenter can take an image (else their thread wakes the loop when it can).
        let gpu = &running.gpu;
        if let Some(pane) = running.settings_pane.as_mut()
            && pane.wants_drawing(gpu)
        {
            pane.window.request_redraw();
        }
        for window in &mut running.windows {
            if window.pane.wants_drawing(gpu) {
                window.pane.window.request_redraw();
            }
        }
        for detached in &mut running.detached {
            if detached.pane.wants_drawing(gpu) {
                detached.pane.window.request_redraw();
            }
        }
        let live = running.live_turn(now).0 || testing;
        // On the screen, an image waits for the presenter of the window: for a region of the ring
        // free, and for the image before to be taken by the screen, so that images follow its
        // rate (the events that came meanwhile all go into the next one), never more composed
        // than it shows. Else its thread wakes the loop when it can.
        let owed = wants_image(running.woken, live, running.composes(testing));
        let takes = owed && (!running.showing() || running.presenter.ready(&running.gpu, true));
        if takes {
            turn.wait(Pace::Again);
            if running.showing() {
                running.window.request_redraw();
            } else {
                // Covered while the self-test runs: the system asks no drawing of the window, so
                // the image the test checks is composed here.
                self.draw_or_fail(turn);
            }
        } else {
            // The window shows nothing (covered, put away, hidden): no image is composed, but the
            // commands called are applied all the same: a row of a menu of the system, a key held
            // with Command (Quit among them) never waits for the window to be seen again.
            if applies_without_image(running.woken, running.composes(testing))
                && let Some(running) = self.running.as_mut()
            {
                running.woken = false;
                crate::display::say_nothing_shown();
                closing::boundary(&mut running.closing_turn(turn));
                running.events.fact(format_args!(
                    "main: commands applied without an image: the window shows nothing"
                ));
                // What it left to do is done at a turn of its own: the loop does not sleep on it.
                if running.close_turns_again() || running.change_turns_again() {
                    turn.wait(Pace::Again);
                    return;
                }
            }
            // An image owed to the presenter waits for its thread, which wakes the loop once it
            // can take one: a time already past (the readout due, a look of the self-test) would
            // only turn the loop empty until then.
            let wake = wake.filter(|due| !owed || *due > now);
            let until = match (wake, self.deadline) {
                (Some(wake), Some(deadline)) => Some(wake.min(deadline)),
                (wake, deadline) => wake.or(deadline),
            };
            turn.wait(until.map_or(Pace::Rest, Pace::Until));
        }
    }

    /// Also reached by Cmd+Q from the menu of the application: the end is written here.
    fn exiting(&mut self, turn: &LoopTurn<'_>) {
        #[cfg(feature = "self-test")]
        if self.self_test.as_ref().is_some_and(SelfTest::done) {
            self.conclude_self_test(turn);
        }
        // The loop is read by the self-test alone, at its end.
        #[cfg(not(feature = "self-test"))]
        let _ = turn;
        self.finish();
    }
}

/// The window of settings made again for `session` ([`Config::in_language`]), what waits in it kept,
/// and the line `--open` named (`press`), kept until the schema of the host came, pressed once it
/// came: wherever the window is made again (its language, the schema come), never lost.
fn remade_settings(
    config: Config,
    session: &crate::session::Session,
    (language, look, text): (Language, &t3dd_controls::widgets::Look, &Text),
    bounds: Rect,
    press: &mut Option<String>,
) -> Config {
    let mut config = config.in_language(session, (language, look, text), bounds);
    if let Some(name) = press.take() {
        *press = config.press_when_ready(name, (text, look), session);
    }
    config
}

/// The full screen still to be asked of the window: it was `asked`, and the window that `fills` the
/// screen or not did not do it.
fn full_screen_owed(asked: bool, fills: bool) -> Option<bool> {
    (asked != fills).then_some(asked)
}

/// Whether the handles of the entity chosen are drawn: the processor draws them with its view; in that
/// of the engine (`by_engine`), once `aids` says its card draws them.
fn handles_drawn(by_engine: bool, aids: impl FnOnce() -> bool) -> bool {
    !by_engine || aids()
}

/// What closes the window of settings, if `intent` asks it to close: `source`, what closed it
/// (Escape, a key; its button or OK, a button), as the log tells it.
fn settings_closing(intent: &ConfigIntent, source: Source) -> Option<Source> {
    matches!(intent, ConfigIntent::Close | ConfigIntent::Calls(_, true)).then_some(source)
}

/// Where a call made by `event` comes from: the mouse, or a key.
fn source_of(event: widgets::Event<'_>) -> Source {
    if event.is_pointer() {
        Source::Mouse
    } else {
        Source::Key
    }
}

/// What an event given to a list that scrolls did ([`give_rows`]).
struct GivenRows {
    /// What it means.
    intent: widgets::TreeIntent,
    /// Whether the event was the list's ([`panels::browser_took`]).
    used: bool,
    /// How far the list was scrolled down before it and is after it, in pixels.
    moved: (i64, i64),
}

/// Gives `event` to `tree`, a list of the file browser at `rect` whose rows are `branches`.
fn give_rows(
    tree: &mut widgets::ScrolledTree,
    (event, look, rect): (widgets::Event<'_>, &widgets::Look, Rect),
    branches: &impl widgets::Branches,
) -> GivenRows {
    let before = *tree;
    let intent = tree.event(event, look, rect, branches);
    GivenRows {
        intent,
        used: panels::browser_took(*tree != before, intent),
        moved: (before.offset(), tree.offset()),
    }
}

/// The rows `delta`, `lines` lines, scrolls the tree of the scene down by: a notch of a wheel the
/// rows its setting says (`rows_per_line`, `editor.wheel_rows`), as the command that scrolls it;
/// two fingers on a trackpad follow the fingers, a line a row, as every other list.
fn tree_rows((_, unit): (f64, WheelUnit), lines: f32, rows_per_line: f32) -> f32 {
    match unit {
        WheelUnit::Lines => command::wheel_rows(lines, rows_per_line),
        WheelUnit::Pixels => -lines,
    }
}

/// What asked what the window of settings does on `event`, as the log tells it: a key for a key
/// pressed in it (a capture of a shortcut, Escape that closes it), else one of its buttons
/// (replace, the default, OK).
fn settings_source(event: widgets::Event<'_>) -> Source {
    match event {
        widgets::Event::Key(..) | widgets::Event::Text(_) => Source::Key,
        _ => Source::Button,
    }
}

/// The lines of the flyout of the face `place` of the status bar, read in their order, and their
/// count: the generation of example under way (the operation chosen in the panel of generation,
/// its share); or the activity, the lines of `log` the levels and the subjects of `filter` keep
/// (those of the journal; its search is the journal's own), the newest first. Read from the log
/// as they are drawn: nothing copied, no allocation; their count kept by the log, counted again
/// only once it changed ([`Log::kept_count`]).
fn status_lines<'a>(
    place: u8,
    (log, language, filter): (&'a Log, Language, (u32, u32)),
    (samples, chosen): (&crate::sample_data::Samples, &[usize; panels::LISTS]),
) -> (
    impl Iterator<Item = widgets::StatusLine<'a>> + Clone + 'a,
    usize,
) {
    let jobs = place == crate::ui::STATUS_JOBS;
    let task = jobs.then(|| {
        let (words, count, at) =
            panels::list_choices(panels::LIST_GEN_OPERATION, language, (samples, chosen));
        let operation = words[..count].get(at).copied().unwrap_or_default();
        (operation, Some(crate::sample_data::GENERATION_DONE))
    });
    let activity = log
        .kept(filter)
        .rev()
        .take(if jobs { 0 } else { usize::MAX })
        .map(|line| (line.text.as_str(), None));
    let count = if jobs {
        usize::from(task.is_some())
    } else {
        log.kept_count(filter, "")
    };
    (task.into_iter().chain(activity), count)
}

/// The field of a colour `owner` names, among the controls of the main window and the lines of
/// the window of settings, and the title of its picker: the name of its line, in `language`.
fn colour_field<'a>(
    (inputs, config): (&'a mut Inputs, Option<&'a mut Config>),
    owner: PickerOwner,
    language: Language,
) -> Option<(&'a mut widgets::ColorField, &'a str)> {
    match owner {
        PickerOwner::Properties(place, _) => {
            let title = panels::COLOUR_LABELS
                .get(usize::from(place))?
                .text(language);
            Some((inputs.colours.get_mut(usize::from(place))?, title))
        }
        PickerOwner::Settings(index) => config?.colour_field(index),
    }
}

/// Tells the journal of the events `event`, given by the system to the window `window`, the
/// modifiers held being `modifiers`: the moves of the pointer in runs; an image asked by the system
/// of the main window is told when it is drawn. Nothing when the journal is off.
fn tell_event(
    events: &mut EventsLog,
    window: &'static str,
    event: &PlatformEvent<'_>,
    modifiers: KeyModifiers,
) {
    if !events.on() {
        return;
    }
    match event {
        PlatformEvent::PointerMoved {
            position_px: [x, y],
            ..
        } => events.moved(window, (*x, *y)),
        PlatformEvent::PointerLeft { .. } => events.fact(format_args!("{window}: pointer left")),
        PlatformEvent::MouseButton { button, down, .. } => {
            let state = if *down { "pressed" } else { "released" };
            events.fact(format_args!("{window}: button {button} {state}"));
        }
        PlatformEvent::Wheel { delta, unit, .. } => {
            events.fact(format_args!("{window}: wheel {delta:?} {unit:?}"));
        }
        PlatformEvent::Key {
            logical,
            down,
            repeat,
            ..
        } => events.fact(format_args!(
            "{window}: key {logical:?} {}{} with {modifiers:?}",
            if *down { "pressed" } else { "released" },
            if *repeat { " (repeat)" } else { "" }
        )),
        PlatformEvent::Modifiers { held, .. } => {
            events.fact(format_args!("{window}: modifiers {held:?}"));
        }
        PlatformEvent::Focus { focused, .. } => events.fact(format_args!(
            "{window}: focus {}",
            if *focused { "gained" } else { "lost" }
        )),
        PlatformEvent::Occluded { occluded, .. } => events.fact(format_args!(
            "{window}: {}",
            if *occluded { "hidden" } else { "shown" }
        )),
        PlatformEvent::Minimized { minimized, .. } => events.fact(format_args!(
            "{window}: {}",
            if *minimized {
                "minimised"
            } else {
                "given back"
            }
        )),
        PlatformEvent::CloseRequested { .. } => {
            events.fact(format_args!("{window}: close asked"));
        }
        PlatformEvent::Resized {
            size_px: [width, height],
            ..
        } => events.fact(format_args!("{window}: size {width} x {height}")),
        PlatformEvent::ScaleChanged { scale, .. } => {
            events.fact(format_args!("{window}: scale {scale}"));
        }
        PlatformEvent::Moved {
            position_px: [x, y],
            ..
        } => events.fact(format_args!("{window}: moved to {x}, {y}")),
        PlatformEvent::RedrawRequested { .. } if window != "main" => {
            events.fact(format_args!("{window}: image asked"));
        }
        _ => {}
    }
}

/// A press of the main button: its window, its time, its point.
#[derive(Clone, Copy, Debug)]
struct Press {
    window: NativeWindowId,
    at: Instant,
    point: (f32, f32),
}

/// Whether `press` is the second of a double click after the press `last`, as the system counts
/// clicks: in the same window, within `interval` of it and no farther from it than `slack`.
fn second_of_double(last: Option<Press>, press: Press, (interval, slack): (Duration, f32)) -> bool {
    last.is_some_and(|last| {
        last.window == press.window
            && press.at.saturating_duration_since(last.at) <= interval
            && (press.point.0 - last.point.0).abs() <= slack
            && (press.point.1 - last.point.1).abs() <= slack
    })
}

/// Whether the key `logical` ends the edit of the control with the focus, which gives the focus
/// back: Escape always; Tab when it walks between the fields (`walks`, [`widgets::tab_way`]);
/// Enter unless it breaks a line in the control (`breaks_line`, a box of several lines), where the
/// edit goes on.
fn ends_edit(logical: &LogicalKey<'_>, walks: bool, breaks_line: bool) -> bool {
    use t3dd_platform::NamedKey;
    match logical {
        LogicalKey::Named(NamedKey::Escape) => true,
        LogicalKey::Named(NamedKey::Tab) => walks,
        LogicalKey::Named(NamedKey::Enter) => !breaks_line,
        _ => false,
    }
}

/// Whether the loop asks an image now (EX-2, EX-3): when an event asked one, or something asks
/// for images one after another; never for a window that shows nothing.
fn wants_image(woken: bool, live: bool, showing: bool) -> bool {
    showing && (woken || live)
}

/// What a pass of the pointer over the main window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass {
    /// It plays the controls under it.
    Play,
    /// The window is not in front: its controls are told the pointer left them, once.
    LetGo,
    /// The window is not in front, its controls already told: only where it is is kept.
    Keep,
}

/// What a pass of the pointer does over the main window, whose controls take it if `plays`, and
/// were told it left them if `let_go` (which follows).
fn pass_of(plays: bool, let_go: &mut bool) -> Pass {
    if plays {
        *let_go = false;
        Pass::Play
    } else if std::mem::replace(let_go, true) {
        Pass::Keep
    } else {
        Pass::LetGo
    }
}

/// Whether what a control opened over the content holds the focus of the application: its list
/// (`list`), or the submenu of a line of it (`sub`), each in a window of its own.
fn surfaces_hold_focus(list: bool, sub: bool) -> bool {
    list || sub
}

/// What came of the drawing of a window other than the main one: a failure is kept by the window,
/// which is closed alone at the same turn of the loop ([`Running::close_failed`]).
fn window_drawn(came: Result<(), String>) {
    if let Err(message) = came {
        t3dd_base::say_error!("t3dd-editor: a window is not drawn: {message}");
    }
}

/// The command that closes the window `route`, if a command does, `kind_at` the kind of the window
/// of the editor at a place: never one that closes the editor.
fn closing_action(
    route: Route,
    kind_at: impl FnOnce(usize) -> Option<WindowKind>,
) -> Option<Action> {
    match route {
        Route::Settings => Some(Action::Settings(false)),
        Route::Window(index) => kind_at(index).map(|kind| Action::Window(kind, false)),
        Route::Panel(panel) => Some(Action::Panel(panel, false)),
        Route::Main | Route::Surface(_) | Route::Bubble | Route::Picker | Route::Unknown => None,
    }
}

/// Which window of the editor an event came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    /// The main window.
    Main,
    /// The list a control opened, or its submenu.
    Surface(widgets::Level),
    /// The bubble of help.
    Bubble,
    /// The window of settings.
    Settings,
    /// The picker of a colour.
    Picker,
    /// The window of the editor at this place in its list.
    Window(usize),
    /// The window of its own of a panel detached.
    Panel(PanelId),
    /// None the editor shows: a window over the content hidden since, whose last events (covered,
    /// focus lost) still come.
    Unknown,
}

/// The windows the editor shows, by their identifiers: the main one, and those over it, when
/// shown.
struct KnownWindows {
    main: NativeWindowId,
    menu: Option<NativeWindowId>,
    submenu: Option<NativeWindowId>,
    bubble: Option<NativeWindowId>,
    settings: Option<NativeWindowId>,
    picker: Option<NativeWindowId>,
}

/// Which of the windows `known`, or of the windows of the editor `windows`, the window `id` is.
fn route_of(
    id: NativeWindowId,
    known: &KnownWindows,
    windows: impl IntoIterator<Item = NativeWindowId>,
) -> Route {
    let is = |shown: Option<NativeWindowId>| shown == Some(id);
    if id == known.main {
        Route::Main
    } else if is(known.menu) {
        Route::Surface(widgets::Level::List)
    } else if is(known.submenu) {
        Route::Surface(widgets::Level::Sub)
    } else if is(known.bubble) {
        Route::Bubble
    } else if is(known.settings) {
        Route::Settings
    } else if is(known.picker) {
        Route::Picker
    } else {
        windows
            .into_iter()
            .position(|window| window == id)
            .map_or(Route::Unknown, Route::Window)
    }
}

/// Whether an image is asked only to write the readout at rest: a pause passed at `now` since the
/// last image (`due`, while it does not rest yet) and no image is drawn anyway (`drawing`).
fn readout_wants_image(due: Option<Instant>, now: Instant, drawing: bool) -> bool {
    !drawing && due.is_some_and(|due| now >= due)
}

/// Whether the commands called are applied without an image: an event came while the window
/// shows nothing, where no image would apply them.
fn applies_without_image(woken: bool, showing: bool) -> bool {
    woken && !showing
}

/// What the line of a vector made of an event ([`play_vector`]): what it meant, whether it took
/// the event, its values after it, and whether it is to be drawn again.
struct VectorPlayed {
    intent: widgets::VectorIntent,
    taken: bool,
    to: Vec3,
    redrawn: bool,
}

/// Gives `event` to the line of the vector of place `place` in `inputs`, laid where `ui` drew it:
/// one not drawn (scrolled out of view) is laid nowhere, and so still ends a value typed, as
/// leaving it does, validated and never lost. A vector the engine does not move only unfolds: a
/// press elsewhere than on its name is taken and not given to it. Whether it took the event: a key
/// or a text only while a value is typed (else it is a shortcut). None for no vector of that
/// place.
fn play_vector(
    inputs: &mut Inputs,
    ui: &Ui,
    (place, event): (u8, widgets::Event<'_>),
    text: &Text,
) -> Option<VectorPlayed> {
    let block = ui.rect_of(Hit::Vector(place)).unwrap_or_default();
    let look = inputs.look;
    let line = panels::vector_line(&look, block);
    let live = inputs.vector_live(place);
    let field = inputs.vectors.get_mut(usize::from(place))?;
    let values = |field: &widgets::VectorField| {
        let [x, y, z] = field.values().map(|value| value as f32);
        Vec3::new(x, y, z)
    };
    if !live
        && let widgets::Event::Down(point, _) = event
        && !line.label.contains(point)
    {
        return Some(VectorPlayed {
            intent: widgets::VectorIntent::None,
            taken: true,
            to: values(field),
            redrawn: false,
        });
    }
    let lit = field.lit();
    let typing = field.editing().is_some();
    let intent = field.event_line(event, &line, &panels::vector_spec(place), (&look, text));
    Some(VectorPlayed {
        intent,
        taken: typing
            || field.editing().is_some()
            || !matches!(event, widgets::Event::Key(..) | widgets::Event::Text(_)),
        to: values(field),
        redrawn: intent != widgets::VectorIntent::None
            || field.lit() != lit
            || !matches!(event, widgets::Event::Move(..)),
    })
}

/// What a field of how an entity stands asks of it, for what `way` changes, `shown` its three
/// values, `axis` the one edited, if one alone is: a scale at the bounds of what an entity may
/// have; the angles the entity had when the edit `began`, but the one edited. The other two follow
/// the rotation as it is shown (90 degrees passed about y turns them by 180): read again on the
/// way, they would turn the entity elsewhere.
fn field_asks((way, axis): (PoseWay, Option<usize>), began: Pose, shown: Vec3) -> Vec3 {
    match (way, axis) {
        (PoseWay::Scale, _) => kept_scale(shown),
        (PoseWay::Turn, Some(edited)) => {
            let mut angles = began.value(way).to_array();
            for (axis, (angle, shown)) in angles.iter_mut().zip(shown.to_array()).enumerate() {
                if axis == edited {
                    *angle = shown;
                }
            }
            Vec3::from_array(angles)
        }
        (PoseWay::Turn, None) | (PoseWay::Move, _) => shown,
    }
}

/// Whether the control `focus` lets the focus go when what edits the world is given up
/// ([`give_up_edits`]): those whose edit it gives up, and those alone.
fn given_up_with_edits(focus: Hit) -> bool {
    WORLD_FIELDS.contains(&focus)
}

/// The entity whose handles are armed in the view, the one chosen, and what its tool changes; none
/// with the tool that chooses, as the web editor's (a click picks, a drag moves nothing).
fn armed(editor: &crate::session::Editor) -> Option<(EntityHandle, PoseWay)> {
    let kept = editor.kept();
    kept.selection
        .lead()
        .zip(kept.tool)
        .filter(|_| editor.edits_refused().is_none())
}

/// The red, green and blue of `pixel`, as the commands of a colour take them.
fn rgb_of([blue, green, red, _]: t3dd_controls::canvas::Pixel) -> crate::command::Rgb {
    [red, green, blue]
}

/// What edits the world under way, beside the fields ([`give_up_edits`]): the gesture of a field of
/// how the entity stands, a drag, the colour of the entity before its field changed it, and the
/// entity chosen.
struct UnderWay<'a> {
    gesture: &'a mut Option<(EntityHandle, PoseWay, Pose)>,
    drag: &'a mut Option<Drag>,
    colour_before: &'a mut Option<(EntityHandle, crate::command::Rgb)>,
    chosen: Option<EntityHandle>,
}

/// What the edits given up showed of the world, to put back: the entity a field of the properties
/// moved, turned or scaled and how it stood, the one a handle of the view did, the entity its
/// colour field changed and the colour it had.
#[derive(Debug, PartialEq)]
struct GivenUp {
    field: Option<(EntityHandle, PoseWay, Pose)>,
    handle: Option<(EntityHandle, PoseWay, Pose)>,
    colour: Option<(EntityHandle, crate::command::Rgb)>,
}

impl GivenUp {
    /// Puts back in `session` what the edits given up showed of its world, as it was, those a
    /// handle carried with its entity too, no step of undo: on
    /// the world itself, by no command, so that nothing else reaches the world between the start of
    /// a world and the rule that refuses its edits. The entities whose values are put back.
    fn put_back(&self, session: &mut Session) -> Vec<EntityHandle> {
        // Turned or scaled, a box of the swarm moved on by itself meanwhile: it stays where it is.
        let [field, handle] = [self.field, self.handle].map(|edited| {
            let (entity, way, pose) = edited?;
            let at = match way {
                PoseWay::Move => pose.at,
                PoseWay::Turn | PoseWay::Scale => session.swarm.look(entity)?.position.at,
            };
            Some((entity, way, Pose { at, ..pose }))
        });
        let carried = handle.map(|handle| session.carried_back(handle));
        let alone = [field, handle].into_iter().flatten();
        let placed =
            (alone.map(|(entity, _, pose)| (entity, pose))).chain(carried.into_iter().flatten());
        let mut put_back = Vec::new();
        for (entity, pose) in placed {
            session.swarm.stand(entity, pose);
            put_back.push(entity);
        }
        if let Some((entity, [red, green, blue])) = self.colour {
            (session.swarm).paint(entity, swarm::Tint { red, green, blue });
            put_back.push(entity);
        }
        put_back
    }
}

/// Gives up, in `inputs` and `under_way`, all that edits the world under way, as a world being made
/// refuses it from now: the position, the rotation or the scale dragged in its field, the colour
/// chosen in its picker, a handle of the view dragged; a text typed after the world was called, in
/// the same image (what was typed before is validated at that call,
/// [`Running::leave_typed_edits`]): the name in the properties or over a row of the tree, the
/// position or the colour ([`WORLD_FIELDS`]). Each is left as it was before, no step of undo; what
/// it showed of the world on the way is to be put back by what it gives ([`GivenUp::put_back`]).
/// The one writing of that moment.
fn give_up_edits(inputs: &mut Inputs, under_way: UnderWay<'_>) -> GivenUp {
    inputs.entity_name.give_up();
    inputs.rename.give_up();
    inputs.renaming = None;
    for field in &mut inputs.vectors {
        field.give_up();
    }
    let field = under_way.gesture.take();
    let handle = match under_way.drag.take() {
        Some(Drag::Axis(Handle {
            entity, way, from, ..
        })) => Some((entity, way, from)),
        other => {
            *under_way.drag = other;
            None
        }
    };
    let given_up = inputs
        .colours
        .get_mut(usize::from(panels::ENTITY_COLOUR))
        .map_or(widgets::ColorIntent::None, widgets::ColorField::give_up);
    let shown_on = under_way.colour_before.take().map(|(entity, _)| entity);
    let colour = match given_up {
        widgets::ColorIntent::Cancelled(colour) => shown_on
            .or(under_way.chosen)
            .map(|entity| (entity, rgb_of(colour))),
        _ => None,
    };
    GivenUp {
        field,
        handle,
        colour,
    }
}

/// What the controls of a window are told when the pointer leaves it, `open` whether a menu or a
/// list a click opened is shown: then only that the pointer is gone, which leaves it open; else
/// the loss of the focus, which lets go of every hover and press.
fn left_event(open: bool, mods: widgets::Mods) -> widgets::Event<'static> {
    if open {
        widgets::pointer_gone(mods)
    } else {
        widgets::Event::FocusLost
    }
}

/// Whether a piece of the window that follows the pointer hears a move, `over` whether the pointer
/// is now over it, `was` whether it was (kept up to date): the piece under the pointer, and the
/// one it just left, which puts out what it lit.
fn hovered(over: bool, was: &mut bool) -> bool {
    let heard = over || *was;
    *was = over;
    heard
}

/// The places of a piece of the window, one of several alike, that hear a move, `over` the place
/// the pointer is now over, `was` the one it was over (kept up to date): the place it just left,
/// first, then the one under it; one place only when it did not leave it.
fn hovered_place<T: Copy + PartialEq>(
    over: Option<T>,
    was: &mut Option<T>,
) -> impl Iterator<Item = T> + use<T> {
    let left = std::mem::replace(was, over).filter(|place| Some(*place) != over);
    [left, over].into_iter().flatten()
}

/// The main window at its opening, of the title `title`, under the header of the editor where the
/// system puts its buttons in it (`own`): of the size `options` give and never less than `least`, in
/// points at `scale` pixels to the point. Asked hidden: it is shown once the device, the text, the
/// registry and the session are made, so that a window seen never ignores a click.
fn main_spec(
    (title, own): (&str, bool),
    options: &Options,
    (least, scale): ((f64, f64), f64),
) -> WindowSpec {
    let pixels = |points| {
        let size = PixelSize::of_points(points, scale);
        Some([size.width, size.height])
    };
    WindowSpec {
        title: title.into(),
        size_px: pixels((options.width_points, options.height_points)),
        mode: WindowMode::Windowed,
        decorations: true,
        header: if own {
            WindowHeader::Own
        } else {
            WindowHeader::System
        },
        ime: false,
        placement: WindowPlacement {
            least_size_px: pixels(least),
            visible: false,
            active: !options.unattended(),
            ..WindowPlacement::default()
        },
    }
}

/// Whether the main window fills the screen at its opening (the system's zoom): unless a size was
/// given or the self-test runs, whose measures and checks take the size asked.
fn fills_the_screen(options: &Options) -> bool {
    !options.size_given && !options.self_testing()
}

/// Brings `window` to the front with the focus, the application made active; never in a run that
/// closes by itself (`quiet`), which leaves the hand to the application the person works in.
fn bring_front(window: &SystemWindow, quiet: bool) {
    if !quiet {
        window.focus_window();
    }
}

impl App {
    /// The file of the name `name` a preference of the person is kept in from one session to the
    /// next (the layout, the shortcuts), in the folder of the program's own files of the person
    /// (`~/Library/Application Support/<program>/`); none while the self-test runs or a snapshot
    /// is asked, which want those of the opening.
    fn preferences_file(&self, name: &str) -> Option<std::path::PathBuf> {
        let own = self.options.self_testing()
            || self.options.snapshot.is_some()
            || self.options.returns.is_some();
        if own {
            return None;
        }
        let home = std::env::var_os("HOME")?;
        let mut path = std::path::PathBuf::from(home);
        path.push(crate::layout::PREFERENCES_FOLDER);
        path.push(crate::labels::PROGRAM_NAME);
        path.push(name);
        Some(path)
    }
}

/// Lets `world` go off the loop: a large world takes a while to end, never during an
/// image.
fn end_world(world: Swarm) {
    if let Err(error) = crate::answering::start(WORLD_ENDER, || (), move || drop(world)) {
        t3dd_base::say_error!("t3dd-editor: the end of a world: {error}");
    }
}

/// How far the walk of a project for its scenes goes (`editor.scene_file.most_listed`,
/// `.most_walked`).
fn scene_walk(session: &Session) -> panels::SceneWalk {
    let settings = session.settings.followed().scene_file.now();
    let most = |count: u32| usize::try_from(count).unwrap_or(usize::MAX);
    panels::SceneWalk {
        most_listed: most(settings.most_listed),
        most_walked: most(settings.most_walked),
    }
}

/// What a file of the person's preferences that cannot be read is renamed to, beside it: its
/// name, then this. The next close writes the file again, never over it.
const UNREAD_AFTER: &str = ".unread";

/// Where the file at `path` is put when it cannot be read: beside it ([`UNREAD_AFTER`]).
pub(crate) fn put_aside(path: &std::path::Path) -> std::path::PathBuf {
    crate::kept_files::with_end(path, UNREAD_AFTER)
}

/// Says in the journal of the events what became of a file a former writing of the preferences
/// left (`crate::kept_files::remove_former_leftover`); nothing when there was none.
fn tell_former_leftover(leftover: crate::kept_files::Leftover, events: &mut EventsLog) {
    use crate::kept_files::Leftover;
    match leftover {
        Leftover::None => {}
        Leftover::Removed(left) => events.fact(format_args!(
            "a file a cut writing of the preferences left is removed: {}",
            left.display()
        )),
        Leftover::Left(left) => events.fact(format_args!(
            "a file a writing of the preferences left is kept, held or changed lately: {}",
            left.display()
        )),
        Leftover::Failed(left, why) => events.fact(format_args!(
            "a file a writing of the preferences left is not removed: {}: {why}",
            left.display()
        )),
    }
}

/// The folder of the project opened last that is still there, by the file `recent` that keeps the
/// projects opened: none without such a file, nor in one that is not read, which the start says.
fn last_project(recent: Option<std::path::PathBuf>) -> Option<std::path::PathBuf> {
    let text = std::fs::read_to_string(recent?).ok()?;
    let folders = crate::session::recent_projects_read(&text, usize::MAX).ok()?;
    let mut folders = folders.into_iter().map(std::path::PathBuf::from);
    folders.find(|folder| folder.is_dir())
}

/// What the file kept at `path` says, as `read` reads it (`what` names it in the events log). No
/// file: none, said nowhere. A file that cannot be read, of another version or wrong: none too,
/// the file put aside ([`put_aside`]), so that the close does not write over what the person
/// kept, and the log says it in the words of `unread`, where it now lies (the events log says
/// why).
fn read_kept<T>(
    path: &std::path::Path,
    read: impl FnOnce(&str) -> Result<T, String>,
    (what, unread): (&str, Label),
    (log, language): (&mut Log, Language),
    events: &mut EventsLog,
) -> Option<T> {
    let read = match std::fs::read_to_string(path) {
        Ok(text) => read(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => Err(error.to_string()),
    };
    match read {
        Ok(kept) => {
            events.fact(format_args!("{what} read from {}", path.display()));
            Some(kept)
        }
        Err(why) => {
            events.fact(format_args!("{what} of {} unread: {why}", path.display()));
            let aside = put_aside(path);
            let lies = match std::fs::rename(path, &aside) {
                Ok(()) => {
                    events.fact(format_args!("{what} put aside at {}", aside.display()));
                    aside.as_path()
                }
                Err(error) => {
                    t3dd_base::say_error!("t3dd-editor: {what} not put aside: {error}");
                    path
                }
            };
            let shown = lies.display().to_string();
            log.noted(
                [unread.text(language), &why, &shown],
                (command::LogLevel::Warning, command::LogTopic::Shell),
            );
            None
        }
    }
}

/// What the mark of the axes and the place `camera` of the camera take in the corner of `view`:
/// nothing when the person took them off (`editor.chart.corner_axes_shown`).
fn corner_areas(
    drawn: (&Text, &widgets::Look),
    view: Rect,
    camera: &str,
) -> [Rect; widgets::AxisMark::PARTS] {
    if theme::chart().corner_axes_shown {
        widgets::AxisMark::areas(drawn, view, camera)
    } else {
        [Rect::default(); widgets::AxisMark::PARTS]
    }
}

/// Draws the axes of the world as `camera` sees them, and `place` under them, in the corner of `view`:
/// nothing when the person took them off, as [`corner_areas`].
fn draw_corner(
    canvas: &mut t3dd_controls::canvas::Canvas,
    drawn: (&Text, &widgets::Look),
    view: Rect,
    (camera, place): (&space::Camera, &str),
) {
    if theme::chart().corner_axes_shown {
        widgets::AxisMark::draw(canvas, drawn, view, space::axes_seen(camera), place);
    }
}

/// Reads the layout kept at `path` into `editor`. No file, or one that cannot be read, of another
/// version or wrong: the layout of the opening ([`read_kept`]).
fn restore_layout(
    path: &std::path::Path,
    editor: &mut crate::session::Editor,
    log: (&mut Log, Language),
    events: &mut EventsLog,
) {
    let named = ("the layout", Label::LayoutUnread);
    if let Some((layout, open, ways)) = read_kept(path, crate::layout::read, named, log, events) {
        let kept = editor.restore_kept();
        kept.layout = layout;
        kept.panels = open;
        ways.restore(kept);
    }
}

/// Reads the shortcuts kept at `path` into `shortcuts`. No file, or one that cannot be read, of
/// another version or wrong: the keys by default ([`read_kept`]).
fn restore_shortcuts(
    (path, boost): (&std::path::Path, crate::settings::BoostKey),
    shortcuts: &mut command::Shortcuts,
    log: (&mut Log, Language),
    events: &mut EventsLog,
) {
    let named = ("the shortcuts", Label::ShortcutsUnread);
    let (log, language) = log;
    let Some((kept, left_out, signs_read)) = read_kept(
        path,
        |text| command::Shortcuts::read(text, boost),
        named,
        (&mut *log, language),
        events,
    ) else {
        return;
    };
    *shortcuts = kept;
    // A file of the version before gave a way of the flight the sign its key typed: read now by
    // the place of the key, which may be another key on another layout. Said once, at the
    // reading.
    if signs_read {
        log.noted(
            [
                Label::ShortcutsOfVersionBefore.text(language),
                "",
                Label::PageShortcuts.text(language),
            ],
            (command::LogLevel::Warning, command::LogTopic::Shell),
        );
    }
    // A combination of the file another row keeps, taken from another action, or one the flight
    // may not hold: said, with why and the action that loses it, as the window of the shortcuts
    // would say it.
    for (combination, action, why) in left_out {
        let keys = command::combination_words(combination);
        log.noted(
            [why.text(language), &keys, action.label().text(language)],
            (command::LogLevel::Warning, command::LogTopic::Shell),
        );
    }
}

/// The path of the snapshot of another window beside `path`: `-` and `what` after its name.
fn beside(path: &std::path::Path, what: &str) -> std::path::PathBuf {
    let stem = path
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    let extension = path
        .extension()
        .map_or_else(String::new, |ext| ext.to_string_lossy().into_owned());
    path.with_file_name(format!("{stem}-{what}.{extension}"))
}

/// The size of the images for a window of `size` pixels, if not empty.
fn extent_of(size: PixelSize) -> Option<LayerExtent> {
    (size.width > 0 && size.height > 0).then_some(LayerExtent {
        width: size.width,
        height: size.height,
    })
}

fn main_marker() -> Result<MainThreadMarker, String> {
    main_thread().map_err(|error| format!("the main thread: {error}"))
}

/// The host of the surface of `level`, of the host of the list `list` and of the submenu `sub`.
fn host_of<'h>(
    level: widgets::Level,
    list: &'h mut SurfaceHost,
    sub: &'h mut SurfaceHost,
) -> &'h mut SurfaceHost {
    match level {
        widgets::Level::List => list,
        widgets::Level::Sub => sub,
    }
}

/// The window a surface opens from: the window of settings when its control opened it (if it is
/// open), else the main window.
fn opener_of<'w>(
    window: &'w SystemWindow,
    settings: Option<&'w Pane>,
    from_settings: bool,
) -> &'w SystemWindow {
    match settings {
        Some(pane) if from_settings => &pane.window,
        _ => window,
    }
}

/// Lays the content of `window`, a panel in a window of its own no smaller than `least`, on `frame`, in
/// points of the screens. The system gives it the density of the screen it goes to, read once it is there: its
/// size and its least size are asked in those pixels.
fn lay_content(
    turn: &LoopTurn<'_>,
    window: &SystemWindow,
    frame: t3dd_math::Rect,
    least: (f64, f64),
) {
    turn.read_screens();
    place_content(window, frame);
    turn.settle(window);
    window.set_least_size(least);
    let size = PixelSize::of_points((frame.width, frame.height), window.scale_factor());
    if window.inner_size() != size {
        window.resize(size);
        // The system may keep its bottom edge as it is sized.
        turn.settle(window);
        place_content(window, frame);
    }
}

/// Moves `window` for its content to lie at the corner of `frame`, in points of the screens: the
/// system places a window by its outer corner, which may stand above its content by its bar of
/// title; read off the window itself, the move never slides by that bar.
fn place_content(window: &SystemWindow, frame: t3dd_math::Rect) {
    let scale = window.scale_factor();
    let Some((inner, outer)) = window.inner_position().zip(window.outer_position()) else {
        window.set_place((frame.left, frame.top));
        return;
    };
    let (inner, outer) = (inner.points(scale), outer.points(scale));
    if inner != (frame.left, frame.top) {
        window.set_place(crate::layout::outer_corner(frame, inner, outer));
    }
}

/// The look of the controls made from `values` with what the editor read of the system, `system`,
/// at `screen` pixels to the point times `zoom`: made again at each density and each value
/// changed, `system` given each time. The system's bar is as high at any zoom of the editor: in
/// the pixels of the screen.
fn look_of(
    values: &LookValues,
    system: &widgets::SystemLook,
    (screen, zoom): (f64, f64),
) -> widgets::Look {
    let mut look = widgets::Look::chart(values, system, screen * zoom);
    look.window_bar = (system.title_bar * screen).round() as i64;
    look
}

/// The window of its own of `panel`, among those `detached`, if it shows in one.
fn window_apart(detached: &[Detached], panel: Option<PanelId>) -> Option<&SystemWindow> {
    let panel = panel?;
    let one = detached.iter().find(|one| one.panel == panel)?;
    Some(&one.pane.window)
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * crate::readout::MILLI
}

fn api_name(api: ApiPath) -> &'static str {
    match api {
        ApiPath::Metal3 => "Metal 3",
        ApiPath::Metal4 => "Metal 4",
    }
}

// The part of the loop the self-test plays: only in a build of the self-test.
#[cfg(feature = "self-test")]
mod self_test_loop;

// What a turn of the loop plays of a close on the window.
mod closing_turn;
mod consent;
/// The debugging of the engine in the window.
mod debugging;
// What a person drops on a window.
mod dropped;
mod engine_change;
mod engine_window;
pub(crate) mod hosted;
mod kept_frame;
mod lent_windows;
mod new_project;
pub(crate) mod panel_window;
// What each window other than the main one does of its events.
mod pane_receiver;
mod project_tabs;
mod system_stop;
mod system_tip;
mod tab_rounds;
mod turns;
mod view_notice;
mod ways_out;

use engine_window::{EngineWindow, WindowAsk};
pub(crate) use hosted::WINDOW;
use kept_frame::KeptFrame;
pub(crate) use new_project::Filled;
use pane_receiver::{Heard, PaneReceiver};
use system_tip::{SystemTips, TipDrawer, tip_drawer};
use view_notice::ViewNotice;

// The steps of a continuous gesture, which allocate nothing once warm.
#[cfg(test)]
mod gesture_tests;

// An agent of MCP that works in an editor that runs.
#[cfg(test)]
mod agent_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// A change of the settings of the measures is seen as those of the history are: the journal of
    /// the events takes its lines at once. Fault caught: their version left out, the lines changed
    /// only once another setting moves.
    #[test]
    fn a_change_of_the_measures_is_followed() {
        let mut followed = crate::engine_settings::FollowedSets::default();
        let before = super::kept_versions(&followed);
        assert!(followed.give("editor.measure.journal_lines", "128"));
        assert_ne!(super::kept_versions(&followed), before);
    }

    /// An engine that stops while the window leaves the full screen, or enters it, leaves the change to
    /// the editor. Fault seen failing: the change left to an engine that is gone.
    #[test]
    fn a_full_screen_the_engine_leaves_undone_is_asked_again() {
        assert_eq!(full_screen_owed(false, true), Some(false));
        assert_eq!(full_screen_owed(true, false), Some(true));
        assert_eq!(full_screen_owed(true, true), None);
        assert_eq!(full_screen_owed(false, false), None);
    }

    /// Handles the card does not draw are not taken; the processor always draws those of its view.
    /// Fault seen failing: the handles taken wherever they would be.
    #[test]
    fn handles_not_drawn_are_not_taken() {
        assert!(!handles_drawn(true, || false));
        assert!(handles_drawn(true, || true));
        assert!(handles_drawn(false, || false));
    }

    /// A window that failed closes by its own command, and no other: never the editor nor another
    /// window. The fault: the failure of a secondary window closed the editor.
    #[test]
    fn a_window_that_failed_closes_alone() {
        let kind = WindowKind::ALL[0];
        let panel = PanelId::Log;
        let closing = |route| closing_action(route, |index| (index == 0).then_some(kind));
        assert_eq!(closing(Route::Settings), Some(Action::Settings(false)));
        assert_eq!(closing(Route::Window(0)), Some(Action::Window(kind, false)));
        assert_eq!(
            closing(Route::Panel(panel)),
            Some(Action::Panel(panel, false))
        );
        for route in [Route::Main, Route::Bubble, Route::Picker, Route::Unknown] {
            assert_eq!(closing(route), None, "{route:?}: no command closes it");
        }
    }

    /// A rescue copy written without a lock, on a disk that keeps none, is said so in the journal;
    /// one written under its lock is not. The fault: nothing told the person that the copy had no
    /// lock (request 70).
    #[test]
    fn the_journal_says_a_copy_written_without_a_lock() {
        let said = |written, partial: Option<&str>| {
            let mut said = String::new();
            let end = RescueEnd::Written(crate::scene_file::Rescued {
                copy: std::path::PathBuf::from("a.rescue"),
                partial: partial.map(str::to_owned),
                written,
                restored: None,
                held: None,
            });
            let told = said_of_rescue(&end, &mut said);
            (said, told)
        };
        for partial in [None, Some("unread")] {
            let (unheld, told) = said(Ok(Locking::Unheld), partial);
            assert!(unheld.contains("without a lock"), "{unheld}");
            assert!(told, "on the stream of errors too");
            let (held, _) = said(Ok(Locking::Held), partial);
            assert!(!held.contains("without a lock"), "{held}");
        }
    }

    /// A rescue copy refused by the disk is said with its path once, then the cause. The fault: the
    /// cause named the copy a second time.
    #[test]
    fn a_rescue_copy_refused_is_said_with_its_path_once() {
        let folder = t3dd_base::test_support::TestFolder::new("rescue-copy-refused");
        // Its folder is a file: no disk writes it.
        let file = folder.path().join("a-file");
        assert!(std::fs::write(&file, "").is_ok());
        let copy = file.join("a.rescue");
        let written = crate::rescue::write(&copy, (folder.path(), None), "a scene");
        assert!(written.is_err(), "{written:?}");
        let named = copy.display().to_string();
        let end = RescueEnd::Written(crate::scene_file::Rescued {
            copy,
            partial: None,
            written,
            restored: None,
            held: None,
        });
        let mut said = String::new();
        assert!(
            said_of_rescue(&end, &mut said),
            "on the stream of errors too"
        );
        assert_eq!(said.matches(&named).count(), 1, "named once: {said}");
    }

    /// The journal says a file of the preferences refused with its path once, then the cause, whether
    /// the disk refuses it or its path names no file. The fault: the causes of a path that names no
    /// file said it a second time (request 220).
    #[test]
    fn the_journal_says_a_file_refused_with_its_path_once() {
        let folder = t3dd_base::test_support::TestFolder::new("kept-file-refused");
        let file = folder.path().join("a-file");
        assert!(std::fs::write(&file, "").is_ok());
        for path in [file.join("layout"), folder.path().join("..")] {
            let written = crate::kept_files::write_whole(&path, "", false);
            assert!(written.is_err(), "{written:?}");
            let named = path.display().to_string();
            let end = KeptEnd {
                what: "the layout",
                path,
                written: Some(written),
            };
            let journal = journal_of("journal-kept-file", |events| tell_kept(&end, events));
            assert_eq!(journal.matches(&named).count(), 1, "named once: {journal}");
        }
    }

    /// The journal says why the copy a scene was restored from is not removed, or was not read, as
    /// the editor closes. The fault (request 80): the first was on the stream of errors alone, the
    /// second nowhere.
    #[test]
    fn the_journal_says_what_became_of_the_copy_restored() {
        let journal = journal_of("journal-copy-restored", |events| {
            for restored in [
                RestoredEnd::NotRemoved("a.rescue: held".to_owned()),
                RestoredEnd::Unread("b.rescue: cut".to_owned()),
            ] {
                let end = RescueEnd::Written(crate::scene_file::Rescued {
                    copy: std::path::PathBuf::from("new.rescue"),
                    partial: None,
                    written: Ok(Locking::Held),
                    restored: Some(restored),
                    held: None,
                });
                tell_rescue(&end, events);
            }
        });
        for said in [
            "rescue copy not removed: a.rescue: held",
            "made from the file of the scene: b.rescue: cut",
        ] {
            assert!(journal.contains(said), "{said}: {journal}");
        }
    }

    /// The journal says why a copy as saved is not removed at a launch, and why another is not read.
    /// The fault (request 80): the first was on the stream of errors alone.
    #[test]
    fn the_journal_says_what_the_search_of_a_copy_left() {
        let found = crate::rescue::Found {
            offer: None,
            damaged: vec![(std::path::PathBuf::from("b.rescue"), "cut".to_owned())],
            not_removed: vec!["a.rescue: held".to_owned()],
        };
        let journal = journal_of("journal-copy-searched", |events| {
            tell_search(&found, events);
        });
        for said in [
            "rescue copy not removed: a.rescue: held",
            "rescue copy not read: b.rescue: cut",
        ] {
            assert!(journal.contains(said), "{said}: {journal}");
        }
    }

    /// The journal of the events `tell` writes, in a folder of the test `name`.
    fn journal_of(name: &str, tell: impl FnOnce(&mut EventsLog)) -> String {
        let folder = t3dd_base::test_support::TestFolder::new(name);
        let path = folder.path().join("events.log");
        let Ok(mut events) = EventsLog::open(Some(&path), Instant::now()) else {
            panic!("the journal is opened");
        };
        tell(&mut events);
        events.close(Instant::now() + t3dd_base::test_support::TEST_WAIT_LIMIT);
        std::fs::read_to_string(&path).unwrap_or_default()
    }
    use t3dd_controls::widgets::test_kit::canvas as test_canvas;

    /// A window of the test: the wake of its host, and what its status bar says of the link.
    struct LinkWindow {
        wake: std::sync::Arc<crate::engine_host::HostWake>,
        shown: bool,
        follows: bool,
    }

    /// A wake of the host whose entry point opens while the window reads: the permit raised by an
    /// earlier answer (no new event when the link opens), the link opened during the read, then
    /// the permit lowered as the read does. The status bar says the link open. Fault caught: the
    /// link read before the lowering, its change swallowed, the bar left on « bridge off ».
    #[test]
    fn a_link_opened_while_the_window_reads_is_shown() {
        let wake = crate::engine_host::HostWake::new();
        // An answer came: the permit is up, its one event of the loop on its way.
        wake.wake();
        let mut window = LinkWindow {
            wake,
            shown: false,
            follows: false,
        };
        let serve = |window: &mut LinkWindow| {
            // The entry point opens as the window reads: the permit is up, no event comes.
            window.wake.set_link_open(true);
            window.wake.lower();
            false
        };
        let follow = |window: &mut LinkWindow| window.shown = window.wake.link_open();
        assert!(!host_woken(&mut window, serve, follow, |window| {
            &mut window.follows
        }));
        assert!(window.shown, "the status bar says the link open");
        assert!(!window.follows, "no setting moved");
    }

    /// The pointer over a chart of the debugging, read at rest, makes no movement; elsewhere, and a key,
    /// it does. Fault to see failing: the sample pointed at drawn again, and the images of the panel
    /// taken for those of the view.
    #[test]
    fn reading_the_debugging_makes_no_movement() {
        let window = t3dd_platform::NativeWindowId(1);
        let moved = PlatformEvent::PointerMoved {
            window,
            position_px: [3.0, 4.0],
        };
        let typed = PlatformEvent::Text { window, text: "a" };
        let chart = Some(Hit::Debug(DebugHit::Chart(crate::debug::Chart::Images)));
        assert!(!makes_a_movement(&moved, chart));
        assert!(makes_a_movement(&typed, chart));
        for over in [None, Some(Hit::Debug(DebugHit::Pill)), Some(Hit::Scene)] {
            assert!(makes_a_movement(&moved, over), "{over:?}");
        }
    }

    /// A setting another program writes in the host is followed at the next boundary, which applies
    /// no command. Fault posed: what moved not told to the boundary, and the new key of the boost
    /// waits for the next command (the first step of a flight).
    #[test]
    fn a_setting_moved_in_the_host_is_followed_with_no_command() {
        struct Served {
            session: Session,
            link: crate::engine_host::EngineHostLink,
            follows: bool,
        }
        use crate::settings::{BoostKey, NavigationSettings};
        let (mut turn, _host, session, link) = crate::test_kit::opened_on_host(0);
        let mut window = Served {
            session,
            link,
            follows: false,
        };
        let navigation = |window: &Served| {
            let followed = &window.session.settings.followed().navigation;
            (followed.version(), followed.now().boost_key)
        };
        let before = navigation(&window);
        assert_eq!(before.1, BoostKey::Shift);
        let mut agent = turn.link();
        let name = NavigationSettings::BOOST_KEY_NAME;
        let _ = agent.call(
            "setting.set",
            &format!(r#"{{"name":"{name}","value":"alt"}}"#),
        );
        let moved = crate::test_kit::until(|| {
            while agent.next_answer().is_some() {}
            host_woken(
                &mut window,
                |window| window.session.serve_settings(&mut window.link),
                |_| {},
                |window| &mut window.follows,
            );
            navigation(&window).1 == BoostKey::Alt
        });
        assert!(moved, "the host gave the new value");
        assert_ne!(navigation(&window).0, before.0);
        assert!(follows_now(0, window.follows), "no command to wait for");
        assert!(!follows_now(0, false), "nothing moved, nothing to follow");
    }

    /// A failure met at every image is said once, then again only after a success. Fault caught: the
    /// log filled at each image, or a second failure kept silent.
    #[test]
    fn a_failure_of_every_image_is_said_once() {
        let mut failing = None;
        let failed = || Err("a step".to_owned());
        assert_eq!(newly_failed(&mut failing, Ok(())), None);
        assert_eq!(
            newly_failed(&mut failing, failed()).as_deref(),
            Some("a step")
        );
        assert_eq!(newly_failed(&mut failing, failed()), None);
        assert_eq!(newly_failed(&mut failing, Ok(())), None);
        assert_eq!(
            newly_failed(&mut failing, failed()).as_deref(),
            Some("a step")
        );
    }

    /// A press on the button that closes a tab, let go after the pointer left the window, closes
    /// nothing: the click is given up, as a desktop application gives it up; let go over it, it
    /// closes the tab.
    #[test]
    fn a_tab_pressed_then_let_go_out_of_the_window_is_not_closed() {
        use crate::documents::{DocumentAsk, Documents};
        let text = crate::test_kit::text(2.0);
        let look = crate::test_kit::look(2.0);
        let setup = (&text, &look);
        let band = crate::ui::Rect::new(0, 0, 2000, look.control);
        let mut documents = Documents::new();
        documents.open_document(2);
        let Some(close) = documents.close_place(setup, band) else {
            panic!("the button that closes the tab laid");
        };
        let at = close.middle();
        let over = (f64::from(at.0), f64::from(at.1));
        let mods = widgets::Mods::default();
        let mut let_go = |cursor| {
            documents.event_band(widgets::Event::Down(at, mods), setup, band);
            let mut pointer = crate::pointer::Pointer::default();
            pointer.moved(Some(over), false);
            let _pressed = pointer.pressed();
            pointer.moved(cursor, true);
            let Some(point) = pointer.released() else {
                panic!("a point to let go at");
            };
            documents.event_band(widgets::Event::Up(point, mods), setup, band)
        };
        assert!(
            !matches!(let_go(None), DocumentAsk::Close(_)),
            "let go out of the window: given up"
        );
        assert!(
            matches!(let_go(Some(over)), DocumentAsk::Close(_)),
            "let go over it: closed"
        );
    }

    /// A place whose content shrinks a moment (a library folded then opened again) is shown at its
    /// end while it is short, then back where it is kept once it is long again: what is kept, not
    /// what was shown, is bounded.
    #[test]
    fn a_place_shrunk_a_moment_comes_back_where_it_is_kept() {
        let place = 2;
        let mut kept = [0.0; SCROLL_PLACES];
        kept[place] = 5.0;
        let mut ends = [f32::INFINITY; SCROLL_PLACES];
        let mut seen = kept;
        ends[place] = 0.0;
        let shown = places_to_show((&kept, &ends), (&mut seen, 0), false);
        assert_eq!(
            (shown, seen[place]),
            (1 << place, 0.0),
            "folded: at its end"
        );
        ends[place] = 10.0;
        let shown = places_to_show((&kept, &ends), (&mut seen, 0), false);
        assert_eq!(
            (shown, seen[place]),
            (1 << place, 5.0),
            "opened: where kept"
        );
        let shown = places_to_show((&kept, &ends), (&mut seen, 0), false);
        assert_eq!(shown, 0, "nothing moved: nothing shown again");
        // Its gesture not sent yet, or its call not answered (a boundary may leave it for the
        // next): left as its gesture shows it.
        ends[place] = 0.0;
        let shown = places_to_show((&kept, &ends), (&mut seen, 1 << place), false);
        assert_eq!(shown, 0, "its own gesture waits: left to it");
    }

    /// A value of a form is sent once while its call waits; once every call of a field the window
    /// sent is answered at a boundary, kept or refused (a boundary may leave some for the next),
    /// it is forgotten: a value shown again after another one a terminal wrote is sent, not taken
    /// for the one sent before it.
    #[test]
    fn a_value_shown_again_after_a_write_from_elsewhere_is_sent() {
        let mut sent = SentSince::default();
        let name = "form.0.1".to_owned();
        let (first, other) = ("1".to_owned(), "2".to_owned());
        assert!(sent.first((&name, &first)), "shown");
        assert!(!sent.first((&name, &first)), "its call waits");
        assert!(sent.first((&name, &other)), "another, before the boundary");
        assert!(
            sent.first((&name, &first)),
            "the first again, its call waits no more"
        );
        // Three calls sent; a boundary answers two, and leaves one for the next: still kept.
        sent.waiting = 1;
        assert!(!sent.forget(), "a call still waits");
        assert!(!sent.first((&name, &first)), "not sent again meanwhile");
        // The last answered, kept or refused, and a terminal wrote the other: forgotten, the
        // field shown again is sent.
        sent.waiting = 0;
        assert!(sent.forget(), "something was sent");
        assert!(
            sent.first((&name, &first)),
            "shown again after the boundary"
        );
        assert!(sent.forget());
        assert!(!sent.forget(), "nothing sent since");
    }

    /// The slider of the tiles gives a side its command keeps at any density: at 1.1 pixels to
    /// the point, its ends rounded (70 and 229 pixels) give the least and the most side, never a
    /// fraction past them that the command refuses.
    #[test]
    fn the_ends_of_the_slider_of_the_tiles_are_kept_at_any_density() {
        let look = crate::test_kit::settings().followed().look_values(false);
        let scale = 1.1;
        let least = (look.tile_least * scale).round() as i64;
        let most = (look.tile_most * scale).round() as i64;
        // Every pixel of the slider gives a side within the bounds, at most half a pixel from it.
        let half = 0.5 / scale;
        for side in least..=most {
            let points = tile_points(side, scale, &look);
            assert!(
                (look.tile_least..=look.tile_most).contains(&points),
                "{side} px: {points}"
            );
            assert!(
                (points - side as f64 / scale).abs() <= half,
                "{side} px: {points}"
            );
        }
    }

    /// What shows what is kept is made again when a write moved it, and as well when the density
    /// moved (a side of a tile, a place scrolled are laid in pixels of it) or the look was laid
    /// again (forgotten): never again for nothing.
    #[test]
    fn what_is_kept_is_shown_again_at_another_density_or_look() {
        let mut followed = None;
        let at = |version, scale| FollowedFrom { version, scale };
        assert_eq!(
            follow_due(&mut followed, at(1, 1.0)),
            Some(true),
            "the first image"
        );
        assert_eq!(follow_due(&mut followed, at(1, 1.0)), None, "nothing moved");
        assert_eq!(
            follow_due(&mut followed, at(2, 1.0)),
            Some(false),
            "a write"
        );
        assert_eq!(
            follow_due(&mut followed, at(2, 2.0)),
            Some(true),
            "another density, nothing written"
        );
        assert_eq!(follow_due(&mut followed, at(2, 2.0)), None);
        followed = None;
        assert_eq!(
            follow_due(&mut followed, at(2, 2.0)),
            Some(true),
            "the look laid again"
        );
    }

    /// A search of the window of settings typed over another of the same length is kept: the
    /// words are compared, not their length; a page chosen is kept by its name; nothing moved,
    /// nothing asked.
    #[test]
    fn a_search_of_the_settings_of_the_same_length_is_kept() {
        let general = Some(crate::sample_data::PageId::General);
        let Some(asked) = settings_asked((general, general), ("fog", "fox")) else {
            panic!("another search of the same length is asked");
        };
        assert_eq!(asked.search.as_deref(), Some("fox"));
        assert!(
            asked.in_place,
            "asked by the window itself: it stays in place"
        );
        let shortcuts = Some(crate::sample_data::PageId::Shortcuts);
        let Some(asked) = settings_asked((general, shortcuts), ("", "")) else {
            panic!("a page chosen is asked");
        };
        assert_eq!(
            asked.page.as_deref(),
            Some(crate::config::page_name(
                crate::sample_data::PageId::Shortcuts
            ))
        );
        assert!(settings_asked((general, general), ("fog", "fog")).is_none());
    }

    /// A line of the settings named before the schema of the host came is gone to later: while
    /// the schema has not come, and once it came while the window has not made its lines of it
    /// (the window follows what is asked after it made them); found, or not there once the lines
    /// are made, it is gone to no more.
    #[test]
    fn a_line_named_before_the_schema_is_gone_to_once_its_lines_are_made() {
        assert!(goes_to_later(false, (true, false)), "the schema not come");
        assert!(
            goes_to_later(false, (false, true)),
            "come, its lines not made yet"
        );
        assert!(!goes_to_later(false, (false, false)), "no such line");
        assert!(!goes_to_later(true, (true, true)), "found");
    }

    /// The bubbles of the system by default where the engine asks them, the editor's own elsewhere
    /// (`editor.tooltip.host`; DEC-276 (2), the step 8b of the editor). With the module that asks them
    /// off, the editor draws them: a person has their help, nothing set. Fault seen failing: none shown.
    #[test]
    fn the_bubbles_are_the_systems_by_default_where_the_engine_asks_them() {
        let host = crate::settings::TooltipSettings::default().host;
        let ready = cfg!(target_os = "macos");
        assert_eq!(host == crate::settings::TooltipHost::System, ready);
        let drawer = tip_drawer(host, false, ready);
        assert_eq!(drawer == TipDrawer::System, ready);
        assert_eq!(tip_drawer(host, false, false), TipDrawer::Editor);
        assert_eq!(tip_drawer(host, true, ready), TipDrawer::Editor);
        let settings = crate::test_kit::settings();
        assert_eq!(settings.followed().tooltip.now().host, host);
    }

    /// The bubble of the readout is the editor's whoever draws the others: the system cannot draw its
    /// curves. Where the engine asks none of the system, `system` shows no other, the capacity blocked;
    /// the setting is written like any other.
    #[test]
    fn the_readout_curves_are_the_editors_whoever_draws_the_others() {
        let (_turn, _host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        let written = crate::test_kit::write_setting(
            &mut session,
            &mut link,
            "editor.tooltip.host",
            Some("1"),
        );
        assert_eq!(written, Ok(()));
        let host = session.settings.followed().tooltip.now().host;
        assert_eq!(host, crate::settings::TooltipHost::System);
        assert_eq!(tip_drawer(host, true, true), TipDrawer::Editor);
        assert_eq!(tip_drawer(host, true, false), TipDrawer::Editor);
        assert_eq!(tip_drawer(host, false, true), TipDrawer::System);
        let shown = tip_drawer(host, false, false) != TipDrawer::Nobody;
        assert_eq!(shown, cfg!(target_os = "macos"));
    }

    /// The height of a bar of title the probe reads, in points: another than the default of macOS,
    /// so that what was read shows.
    const READ_BAR: f64 = 32.0;

    /// Under macOS, with what the editor reads of the system, the head of a window other than the
    /// main one draws no button of its own, at every density and with a value of the look changed,
    /// the height of the bar read or the probe refused: the system's buttons are not drawn twice.
    /// A system that puts no button in the head leaves the head its own (lot E1b, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md).
    #[test]
    fn a_head_draws_no_button_where_the_system_puts_its_own_at_every_density_and_value() {
        use crate::panes::{MACOS_HEAD, OWN_BUTTONS_HEAD, system_look_of};
        use widgets::{Cursor, FrameSpec, SystemLook, WindowFrame};
        let read = system_look_of(MACOS_HEAD, Some(READ_BAR));
        assert_eq!(
            read,
            SystemLook {
                buttons: true,
                title_bar: READ_BAR
            },
            "the bar as read"
        );
        // A probe refused, or one that read no height: the buttons still the system's, its bar the
        // height of its default.
        for refused in [None, Some(0.0), Some(f64::NAN)] {
            assert_eq!(
                system_look_of(MACOS_HEAD, refused),
                MACOS_HEAD,
                "{refused:?}"
            );
        }
        let changed = LookValues {
            accent: 0x12_34_56,
            control: 32.0,
            ..LookValues::default()
        };
        let width = 600;
        let text = crate::test_kit::text(1.0);
        // What the pointer looks like over each point of the head: the hand over a button.
        let shapes = |look: &widgets::Look| {
            let frame = WindowFrame::WINDOW;
            let room = Rect::new(0, 0, width, width);
            let places = frame.places((&text, look), room, &FrameSpec::default());
            (0..width)
                .flat_map(|x| (0..places.head.h).map(move |y| (x as f32, y as f32)))
                .filter_map(|point| frame.cursor_at(look, &places, point))
                .collect::<Vec<_>>()
        };
        let systems = [read, MACOS_HEAD];
        let looks = [LookValues::default(), changed];
        for (system, values) in systems
            .iter()
            .flat_map(|system| looks.iter().map(move |values| (system, values)))
        {
            for (screen, zoom) in [(1.0, 1.0), (2.0, 1.0), (2.0, 1.5), (3.0, 0.75)] {
                let look = look_of(values, system, (screen, zoom));
                assert!(look.system_buttons, "kept at {screen} × {zoom}");
                let bar = (system.title_bar * screen).round() as i64;
                assert_eq!(look.window_bar, bar, "the system's bar, at any zoom");
                assert_eq!(WindowFrame::WINDOW.head_height(&look), bar);
                assert!(
                    shapes(&look).iter().all(|shape| *shape == Cursor::Default),
                    "no button of its own at {screen} × {zoom}"
                );
            }
        }
        let none = system_look_of(OWN_BUTTONS_HEAD, None);
        assert!(!none.buttons);
        let look = look_of(&LookValues::default(), &none, (2.0, 1.0));
        assert!(
            shapes(&look).contains(&Cursor::hand(false)),
            "its own buttons where the system draws none"
        );
    }

    #[test]
    fn a_second_press_is_a_double_click_in_the_same_window_soon_enough_and_near_enough() {
        let start = Instant::now();
        let press = |window: u64, after: u64, point| Press {
            window: NativeWindowId(window),
            at: start + Duration::from_millis(after),
            point,
        };
        let first = Some(press(1, 0, (10.0, 10.0)));
        let limits = (Duration::from_millis(500), 4.0);
        assert!(second_of_double(first, press(1, 300, (12.0, 9.0)), limits));
        assert!(
            !second_of_double(None, press(1, 300, (10.0, 10.0)), limits),
            "no first press"
        );
        assert!(
            !second_of_double(first, press(1, 600, (10.0, 10.0)), limits),
            "too late"
        );
        assert!(
            !second_of_double(first, press(1, 300, (20.0, 10.0)), limits),
            "too far"
        );
        assert!(
            !second_of_double(first, press(2, 300, (10.0, 10.0)), limits),
            "another window"
        );
    }

    /// The axes of the world and the place of the camera leave the corner of the view when the person
    /// takes them off (`editor.chart.corner_axes_shown`): nothing drawn, no room kept over the view.
    /// Fault to see failing: the axes drawn, or their room kept, whatever the setting.
    #[test]
    fn the_corner_of_the_view_is_empty_without_the_axes() {
        let (look, text) = (crate::test_kit::look(1.0), crate::test_kit::text(1.0));
        let view = Rect::new(0, 0, 400, 300);
        let ground = t3dd_controls::canvas::rgb(1, 2, 3);
        let camera = space::Camera::start();
        let drawn = || {
            let mut canvas = t3dd_controls::widgets::test_kit::canvas(400, 300);
            canvas.fill(0, 0, 400, 300, ground);
            draw_corner(&mut canvas, (&text, &look), view, (&camera, "1.0 2.0 3.0"));
            let left = t3dd_controls::widgets::test_kit::count_of(&canvas, ground);
            (
                left < 400 * 300,
                corner_areas((&text, &look), view, "1.0 2.0 3.0"),
            )
        };
        let (marked, areas) = drawn();
        assert!(marked && areas.iter().all(|area| area.w > 0));
        let values = crate::settings::ChartValues {
            corner_axes_shown: false,
            ..crate::settings::ChartValues::default()
        };
        let chart = theme::Chart::of(&values, None, &LookValues::default(), None);
        theme::replace(chart.clone(), chart, false);
        let (marked, areas) = drawn();
        assert!(!marked);
        assert!(areas.iter().all(|area| *area == Rect::default()));
    }

    #[test]
    fn the_layout_kept_is_taken_back_and_one_unreadable_leaves_the_opening_s_and_says_so() {
        // Removed whatever ends the test; its files removed by the test to read the case of no
        // file, the folder left to its guard.
        let kept = t3dd_base::test_support::TestFolder::new("t3dd-editor-layout");
        let path = kept.path().join(crate::layout::FILE_NAME);
        let mut events = EventsLog::default();
        let mut moved = crate::session::Editor::new(crate::history::DEPTH);
        moved.kept_mut(command::Writ::for_tests()).layout.place(
            PanelId::Log,
            crate::session::PanelZone::RightTop,
            0,
        );
        // The readout switched to its window of time, by its command: kept for the next launch.
        let (mut host, mut session) = crate::test_kit::opened(0);
        session.editor = moved;
        let (_, refused) = host.play(Action::ReadoutPerImage(false), false);
        assert!(refused.is_none(), "refused at once");
        assert_eq!(host.boundary(&mut session), 1);
        let mut moved = session.editor;
        assert_eq!(moved.kept().readout, crate::readout::ReadoutMode::Period);
        // What the log and the files show is kept too.
        let kept_now = moved.kept_mut(command::Writ::for_tests());
        (kept_now.log_levels, kept_now.log_topics) = (6, 1);
        (kept_now.files_grid, kept_now.files_tile) = (true, 96.0);
        let words = crate::layout::written(
            &moved.kept().layout,
            &moved.kept().panels,
            &crate::layout::Ways::of(moved.kept()),
        );
        let written = std::fs::write(&path, &words);
        assert!(written.is_ok(), "{written:?}");
        let mut log = Log::new(command::LOG_ROOM);
        let mut editor = crate::session::Editor::new(crate::history::DEPTH);
        assert_eq!(editor.kept().readout, crate::readout::ReadoutMode::Image);
        restore_layout(
            &path,
            &mut editor,
            (&mut log, Language::French),
            &mut events,
        );
        assert_eq!(editor.kept().layout, moved.kept().layout, "taken back");
        assert_eq!(
            crate::layout::Ways::of(editor.kept()),
            crate::layout::Ways::of(moved.kept()),
            "the ways of looking back"
        );
        let quiet = log.version;
        // Of the version before, whose panels had other names: refused, the opening's, the file
        // put aside, and a line of the log.
        let before = words.replacen("layout 3", "layout 2", 1);
        assert_ne!(before, words);
        let written = std::fs::write(&path, &before);
        assert!(written.is_ok(), "{written:?}");
        let mut editor = crate::session::Editor::new(crate::history::DEPTH);
        restore_layout(
            &path,
            &mut editor,
            (&mut log, Language::French),
            &mut events,
        );
        assert_eq!(editor.kept().layout, crate::layout::Layout::opening());
        assert_eq!(log.version, quiet + 1, "the log says it");
        assert!(!path.exists(), "not left where the close writes");
        assert_eq!(
            std::fs::read_to_string(put_aside(&path)).ok(),
            Some(before),
            "put aside"
        );
        // No file: the opening's, said nowhere.
        let removed = std::fs::remove_file(put_aside(&path));
        assert!(removed.is_ok(), "{removed:?}");
        restore_layout(
            &path,
            &mut editor,
            (&mut log, Language::French),
            &mut events,
        );
        assert_eq!(log.version, quiet + 1);
    }

    /// The shortcuts kept at the close are taken back at the next opening; a file that cannot
    /// be read leaves the keys by default and the log says so; no file says nothing.
    #[test]
    fn the_shortcuts_kept_are_taken_back_and_unreadable_ones_leave_the_defaults_and_say_so() {
        // Removed whatever ends the test; its files removed by the test to read the case of no
        // file, the folder left to its guard.
        let kept = t3dd_base::test_support::TestFolder::new("t3dd-editor-shortcuts");
        let path = kept.path().join(command::SHORTCUTS_FILE);
        let mut events = EventsLog::default();
        let mut given = command::Shortcuts::new();
        let undo_u = (
            widgets::Key::Letter('u'),
            widgets::Mods::NONE.with_command(true),
        );
        assert!(given.set(Action::Undo, 0, command::Held::Given(Some(undo_u))));
        assert!(crate::kept_files::write_whole(&path, &given.written(), true).is_ok());
        let mut log = Log::new(command::LOG_ROOM);
        let mut shortcuts = command::Shortcuts::new();
        let french = Language::French;
        let boost = crate::settings::BoostKey::Shift;
        restore_shortcuts(
            (&path, boost),
            &mut shortcuts,
            (&mut log, french),
            &mut events,
        );
        assert_eq!(shortcuts.combinations(Action::Undo)[0], Some(undo_u));
        let quiet = log.version;
        // Of the version before, read by numbers: taken; no way of the flight given a letter in
        // it, the log has nothing to say of their places (said only for one read,
        // `Shortcuts::read`).
        let numbered = "trillion3d-editor-shortcuts 1\nplace 3 0 ⌘U\n";
        assert!(std::fs::write(&path, numbered).is_ok());
        let mut shortcuts = command::Shortcuts::new();
        restore_shortcuts(
            (&path, crate::settings::BoostKey::Shift),
            &mut shortcuts,
            (&mut log, french),
            &mut events,
        );
        assert_eq!(shortcuts.combinations(Action::Undo)[0], Some(undo_u));
        assert_eq!(
            log.version, quiet,
            "no way of the flight read: nothing said"
        );
        // Unreadable: the keys by default, and a line of the log.
        let later = "trillion3d-editor-shortcuts 9\nplace 3 0 ⌘U\n";
        let written = std::fs::write(&path, later);
        assert!(written.is_ok(), "{written:?}");
        let mut shortcuts = command::Shortcuts::new();
        restore_shortcuts(
            (&path, crate::settings::BoostKey::Shift),
            &mut shortcuts,
            (&mut log, french),
            &mut events,
        );
        assert_eq!(
            shortcuts.combinations(Action::Undo),
            command::defaults(Action::Undo)
        );
        assert_eq!(log.version, quiet + 1, "the log says it");
        // Put aside, whole: the close writes the file again, never over what the person kept.
        let aside = put_aside(&path);
        assert!(!path.exists(), "moved");
        assert!(crate::kept_files::write_whole(&path, &shortcuts.written(), true).is_ok());
        let read_aside = std::fs::read_to_string(&aside);
        assert_eq!(read_aside.ok().as_deref(), Some(later), "kept aside");
        // No file: the defaults, said nowhere.
        for file in [&path, &aside] {
            let removed = std::fs::remove_file(file);
            assert!(removed.is_ok(), "{removed:?}");
        }
        restore_shortcuts(
            (&path, crate::settings::BoostKey::Shift),
            &mut shortcuts,
            (&mut log, french),
            &mut events,
        );
        assert_eq!(log.version, quiet + 1);
    }

    /// A profile of the navigation chosen as the list of the view chooses it, and a shortcut given,
    /// are kept by the files of the person: the editor closed and opened again, both are in force,
    /// the keys of the profile with them.
    #[test]
    fn the_navigation_profile_and_the_shortcuts_are_in_force_at_the_next_opening() {
        use crate::navigation_profile::{NavigationProfile, Scheme};
        use crate::settings::NavigationSettings;
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let open = || match folder.start(&[]) {
            Ok((link, served)) => (
                link,
                crate::engine_settings::EngineSettings::of_host(served.follows),
            ),
            Err(why) => panic!("the host starts: {why}"),
        };
        let path = folder.user().join(command::SHORTCUTS_FILE);
        let chosen = NavigationProfile::WalkAndFly;
        let pause_j = (widgets::Key::Letter('j'), widgets::Mods::NONE);

        let (mut link, mut settings) = open();
        let opened = settings.followed().navigation.now().profile;
        assert_eq!(opened, NavigationProfile::Studio);
        assert!(settings.serve_until(&mut link, |settings| {
            !settings.schema_pending() && !settings.waits()
        }));
        let rank = chosen.rank().to_string();
        let sent = settings.apply(&[(NavigationSettings::PROFILE_NAME, &rank)]);
        assert!(sent.iter().all(Result::is_ok), "{sent:?}");
        assert!(settings.serve_until(&mut link, |settings| {
            !settings.waits() && settings.followed().navigation.now().profile == chosen
        }));
        let mut shortcuts = command::Shortcuts::new();
        shortcuts.follow_profile(Scheme::of(settings.followed().navigation.now()).keys());
        let given = command::Held::Given(Some(pause_j));
        assert!(shortcuts.set(Action::TogglePause, 0, given));
        assert!(crate::kept_files::write_whole(&path, &shortcuts.written(), true).is_ok());
        link.stop();

        let (link, settings) = open();
        let rules = settings.followed().navigation.now();
        assert_eq!(rules.profile, chosen, "kept in the file of the person");
        let mut shortcuts = command::Shortcuts::new();
        let mut log = Log::new(command::LOG_ROOM);
        restore_shortcuts(
            (&path, rules.boost_key),
            &mut shortcuts,
            (&mut log, Language::French),
            &mut EventsLog::default(),
        );
        shortcuts.follow_profile(Scheme::of(rules).keys());
        assert_eq!(
            shortcuts.combinations(Action::TogglePause)[0],
            Some(pause_j)
        );
        assert_eq!(shortcuts.words(Action::ToolMove), Some("W"));
        link.stop();
    }

    /// A profile of the navigation that no longer exists, in the file of the person, opens the
    /// editor on the profile by default: the reading of the file refuses the value alone.
    #[test]
    fn an_unknown_navigation_profile_of_the_person_opens_on_the_default() {
        use crate::navigation_profile::NavigationProfile;
        use crate::settings::NavigationSettings;
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let open = || match folder.start(&[]) {
            Ok((link, served)) => (
                link,
                crate::engine_settings::EngineSettings::of_host(served.follows),
            ),
            Err(why) => panic!("the host starts: {why}"),
        };
        let chosen = NavigationProfile::WalkAndFly;
        let (mut link, mut settings) = open();
        assert!(settings.serve_until(&mut link, |settings| {
            !settings.schema_pending() && !settings.waits()
        }));
        let rank = chosen.rank().to_string();
        let sent = settings.apply(&[(NavigationSettings::PROFILE_NAME, &rank)]);
        assert!(sent.iter().all(Result::is_ok), "{sent:?}");
        assert!(settings.serve_until(&mut link, |settings| {
            !settings.waits() && settings.followed().navigation.now().profile == chosen
        }));
        link.stop();

        let mut replaced = 0;
        for path in crate::test_kit::files_under(&folder.user()) {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if text.contains("\"walk_and_fly\"") {
                let text = text.replace("\"walk_and_fly\"", "\"a_profile_gone\"");
                assert!(std::fs::write(&path, text).is_ok());
                replaced += 1;
            }
        }
        assert_eq!(replaced, 1, "the profile is kept in one file of the person");

        let (link, settings) = open();
        let opened = settings.followed().navigation.now().profile;
        assert_eq!(opened, NavigationProfile::Studio);
        link.stop();
    }

    /// A world begun lets go of the focus of the controls whose edit it gives up (the name, the
    /// colour, the position, the rotation and the scale of the entity chosen), and of those alone: the colour of the
    /// ground of the view, typed, keeps its keys.
    #[test]
    fn a_world_begun_lets_go_of_the_focus_of_the_controls_it_gives_up_alone() {
        for hit in [
            Hit::EntityName,
            Hit::Colour(panels::ENTITY_COLOUR),
            Hit::Vector(panels::VECTOR_POSITION),
            Hit::Vector(panels::VECTOR_ROTATION),
            Hit::Vector(panels::VECTOR_SCALE),
        ] {
            assert!(given_up_with_edits(hit), "{hit:?}");
        }
        for hit in [
            Hit::Colour(panels::VIEWPORT_COLOUR),
            Hit::Vector(panels::VECTOR_SCALE + 1),
            Hit::Shelves,
        ] {
            assert!(!given_up_with_edits(hit), "{hit:?}");
        }
    }

    /// The field of the rotation goes by a degree a point, a tenth with Option; a small scale typed
    /// is kept and shown whole. Fault posed: both with the step and the decimals of a position.
    #[test]
    fn a_rotation_is_dragged_by_degrees_and_a_small_scale_is_typed() {
        let look = crate::test_kit::look(1.0);
        let text = crate::test_kit::text(1.0);
        let spec = panels::vector_spec(panels::VECTOR_ROTATION);
        let rect = Rect::new(0, 0, 200, look.control);
        let alt = widgets::Mods {
            alt: true,
            ..widgets::Mods::NONE
        };
        for (mods, turned) in [(widgets::Mods::NONE, 30.0), (alt, 3.0)] {
            let mut field = widgets::NumberField::new(0.0);
            for event in [
                widgets::Event::Down((50.0, 5.0), mods),
                widgets::Event::Move((80.0, 5.0), mods),
                widgets::Event::Up((80.0, 5.0), mods),
            ] {
                field.event(event, rect, &spec, &look, &text);
            }
            assert_eq!(field.value(), turned, "{mods:?}");
        }
        let mut inputs = Inputs::new();
        inputs.look = look;
        let place = panels::VECTOR_SCALE;
        let spec = panels::vector_spec(place);
        let line = panels::vector_line(&look, Rect::new(0, 0, 400, look.control));
        let field = &mut inputs.vectors[usize::from(place)];
        field.set([1.0; 3]);
        field.start_typing(false, &spec, &look);
        for event in [widgets::Event::Text("0.0015"), widgets::Event::FocusLost] {
            field.event_line(event, &line, &spec, (&look, &text));
        }
        assert_eq!(field.values()[0], 0.0015);
        assert!(
            spec.trimmed && spec.decimals >= 4,
            "written « 0.0015 », and « 1 »"
        );
    }

    /// The line of the position scrolled out of view while a value is typed in it: leaving it, as
    /// a world called does, still validates the value typed, never lost.
    #[test]
    fn a_position_typed_out_of_view_is_validated_as_it_is_left() {
        let look = crate::test_kit::look(1.0);
        let text = crate::test_kit::text(1.0);
        let mut inputs = Inputs::new();
        inputs.look = look;
        let line = panels::vector_line(&look, Rect::new(0, 0, 400, look.control));
        let spec = panels::vector_spec(panels::VECTOR_POSITION);
        let field = &mut inputs.vectors[usize::from(panels::VECTOR_POSITION)];
        field.start_typing(false, &spec, &look);
        field.event_line(widgets::Event::Text("5"), &line, &spec, (&look, &text));
        let ui = Ui::new();
        assert_eq!(ui.rect_of(Hit::Vector(panels::VECTOR_POSITION)), None);
        let played = play_vector(
            &mut inputs,
            &ui,
            (panels::VECTOR_POSITION, widgets::Event::FocusLost),
            &text,
        );
        assert_eq!(
            played.map(|played| played.intent),
            Some(widgets::VectorIntent::Axis(0, Intent::Committed(5.0)))
        );
        assert_eq!(inputs.vectors[0].editing(), None, "the typing ended");
    }

    #[test]
    fn the_list_of_the_categories_to_place_has_its_bubble_in_the_web_editors_words() {
        let scale = 2.0;
        let text = crate::test_kit::text(scale);
        let mut canvas = test_canvas(1200, 1400);
        let mut ui = Ui::new();
        let mut inputs = Inputs::new();
        inputs.look = crate::test_kit::look(scale);
        let look = inputs.look;
        let mut paint = Paint {
            canvas: &mut canvas,
            text: &text,
            scale,
            language: Language::French,
            ui: &mut ui,
            inputs: &mut inputs,
        };
        let editor = crate::session::Editor::new(crate::history::DEPTH);
        panels::palette(&mut paint, Rect::new(0, 0, 1000, 1300), &editor);
        let Some(shelves) = ui.rect_of(Hit::Shelves) else {
            panic!("the panel of things to place is laid");
        };
        let Some(list) = widgets::Shelves::categories_rect(&look, shelves) else {
            panic!("its list of the categories");
        };
        let middle = list.centre();
        assert_eq!(categories_under(&ui, &look, Some(middle)), Some(list));
        // Beside it, its search: the bubble is the list's alone.
        let search = ((list.x - look.gap * 2) as f64, middle.1);
        assert_eq!(categories_under(&ui, &look, Some(search)), None);
        assert_eq!(categories_under(&ui, &look, None), None);
        assert_eq!(
            Label::PlaceCategoryHint.text(Language::French),
            "Ne montre qu’une famille d’acteurs : lumières, formes, volumes, effets…"
        );
    }

    #[test]
    fn the_pointer_leaving_the_window_for_an_open_menu_does_not_close_it() {
        let mods = widgets::Mods::NONE;
        let lines = [widgets::MenuEntry::Item(widgets::MenuItem::new("Cube"))];
        let rect = Rect::new(10, 10, 120, 28);
        let mut button = widgets::MenuButton::default();
        button.event_button(
            widgets::Event::Down((20.0, 20.0), mods),
            rect,
            &widgets::Entries(&lines),
        );
        button.event_button(
            widgets::Event::Up((20.0, 20.0), mods),
            rect,
            &widgets::Entries(&lines),
        );
        assert!(button.is_open());
        button.event_button(
            left_event(button.is_open(), mods),
            rect,
            &widgets::Entries(&lines),
        );
        assert!(button.is_open(), "still open for the pointer to reach it");
        assert_eq!(left_event(false, mods), widgets::Event::FocusLost);
    }

    #[test]
    fn the_events_of_a_window_hidden_since_are_none_of_the_main_window() {
        let [main, menu, bubble, settings, editor] = [1, 2, 3, 4, 5].map(NativeWindowId);
        // The menu and the bubble just hidden: the editor knows their windows no more.
        let known = KnownWindows {
            main,
            menu: None,
            submenu: None,
            bubble: None,
            settings: Some(settings),
            picker: None,
        };
        for hidden in [menu, bubble] {
            assert_eq!(
                route_of(hidden, &known, [editor]),
                Route::Unknown,
                "covered or focus lost, a hidden window's event is not the main window's"
            );
        }
        assert_eq!(route_of(main, &known, []), Route::Main);
        assert_eq!(route_of(settings, &known, []), Route::Settings);
        assert_eq!(route_of(editor, &known, [editor]), Route::Window(0));
        let shown = KnownWindows {
            menu: Some(menu),
            bubble: Some(bubble),
            ..known
        };
        assert_eq!(
            route_of(menu, &shown, []),
            Route::Surface(widgets::Level::List)
        );
        assert_eq!(route_of(bubble, &shown, []), Route::Bubble);
    }

    #[test]
    fn a_measured_run_fails_when_its_images_are_not_presented_or_its_loop_turns_empty() {
        let rules = args::CadenceRules::of(&crate::settings::MeasureSettings::default());
        let period_ms = 1000.0 / 120.0;
        let start = Instant::now();
        let end = start + Duration::from_secs(5);
        // Every image composed on the screen presented, at the rate of the screen: it passes.
        let mut good = Cadence::default();
        good.spinning(start, 0);
        for _ in 0..594 {
            good.composed(true);
        }
        good.woken_by_time();
        assert_eq!(good.failure(594, period_ms, end, &rules), None);
        // 8619 images composed on the screen, 109 presented: it fails.
        let mut unshown = Cadence::default();
        for _ in 0..8619 {
            unshown.composed(true);
        }
        let said = unshown.failure(109, period_ms, end, &rules);
        assert!(
            said.as_deref()
                .is_some_and(|said| said.contains("109 presented"))
        );
        // Composed while the window was off the screen: not asked to be presented.
        let mut hidden = Cadence::default();
        for _ in 0..8619 {
            hidden.composed(false);
        }
        assert_eq!(hidden.failure(0, period_ms, end, &rules), None);
        // `--spin` for 5 s at 120 a second, 3 images composed and presented: it fails.
        let mut stalled = Cadence::default();
        stalled.spinning(start, 0);
        for _ in 0..3 {
            stalled.composed(true);
        }
        let said = stalled.failure(3, period_ms, end, &rules);
        assert!(said.as_deref().is_some_and(|said| said.contains("--spin")));
        // The loop woken by its time again and again without an image: it fails.
        let mut empty = Cadence::default();
        empty.composed(true);
        for _ in 0..=rules.most_idle_wakes {
            empty.woken_by_time();
        }
        empty.composed(true);
        let said = empty.failure(2, period_ms, end, &rules);
        assert!(
            said.as_deref()
                .is_some_and(|said| said.contains("in a row"))
        );
    }

    #[test]
    fn the_main_window_is_asked_hidden_and_shown_once_everything_is_made() {
        let options = crate::test_kit::run_options(std::iter::empty());
        let spec = main_spec(("", true), &options, ((1.0, 1.0), 1.0));
        assert!(!spec.placement.visible);
    }

    /// The view of the opening, at 1440 by 900 at 2 pixels a point, the world still: what an
    /// image shows of it, the camera `camera`.
    fn view_key(camera: space::Camera) -> ViewKey {
        let (_, _, zones) = crate::test_kit::opening_layout(2.0);
        ViewKey {
            camera,
            grid_step: crate::theme::chart().grid_step,
            view: zones.view,
            scale: 2.0,
            chosen: None,
            selection: 0,
            rectangle: None,
            towards_light: None,
            changes: 0,
            handles: (None, None),
        }
    }

    #[test]
    fn a_click_on_the_interface_draws_no_view_and_a_turn_of_the_camera_draws_it() {
        let mut kept = ViewKept::new();
        let mut camera = crate::session::Editor::new(crate::history::DEPTH).camera;
        assert!(
            kept.draws(view_key(camera), (true, false)),
            "the first image"
        );
        // Hovers and clicks in a panel, the scene still: images of the interface alone.
        for _ in 0..15 {
            assert!(!kept.draws(view_key(camera), (true, false)));
        }
        assert_eq!(kept.drawn, 1);
        camera.turn(0.01, 0.0);
        assert!(
            kept.draws(view_key(camera), (true, false)),
            "the camera turned"
        );
        assert_eq!(kept.drawn, 2);
        // Another step of the grid chosen in the bar of the view: the floor changes.
        let stepped = ViewKey {
            grid_step: crate::theme::chart().grid_step * 2.0,
            ..view_key(camera)
        };
        assert!(kept.draws(stepped, (true, false)), "the step of the grid");
        assert_eq!(kept.drawn, 3);
    }

    #[test]
    fn by_default_the_readout_writes_each_image_and_reads_the_memory_once_a_pause() {
        // The camera dragged, images 8, 20 and 11 ms apart in turn for 3.1 seconds, by default:
        // each image writes its own images a second (120 at most, the screen's; 50; 91), never
        // their mean (77); the memory read once 200 ms, not at each of the 240 images.
        let Ok(Parsed::Run(options)) = args::parse(std::iter::empty()) else {
            panic!("the default options");
        };
        let period = Duration::from_secs_f64(options.readout_period_ms / crate::readout::MILLI);
        assert_eq!(period, Duration::from_millis(200));
        let mode = crate::session::Editor::new(crate::history::DEPTH)
            .kept()
            .readout;
        let mut readout = Readout::new(period);
        let mut words = readout::Words::with_room(READOUT_BYTES);
        let (mut at, mut reads) = (Instant::now(), 0);
        let parts = [Duration::from_millis(2); 4];
        let mut rates = std::collections::BTreeSet::new();
        for gap in [8_u64, 20, 11].iter().cycle().take(240) {
            reads += usize::from(readout.follow(&mut words, at, (8.3, mode), Language::French));
            readout.measure(at, parts, (true, true), 8.3);
            rates.extend(words.rate.split(' ').next().map(str::to_owned));
            at += Duration::from_millis(*gap);
        }
        assert!((14..=16).contains(&reads), "{reads}");
        for rate in ["120", "50", "91"] {
            assert!(rates.contains(rate), "{rate}: {rates:?}");
        }
        assert!(!rates.contains("77"), "{rates:?}");
    }

    #[test]
    fn the_main_window_opens_filling_the_screen_unless_a_size_is_given() {
        let read = |line: &str| {
            crate::test_kit::run_options(line.split_whitespace().map(std::ffi::OsString::from))
        };
        let fills = |line: &str| fills_the_screen(&read(line));
        assert!(fills(""), "filling the screen by default");
        let options = read("");
        let smaller = PixelSize::of_points((options.width_points, options.height_points), 2.0);
        assert_eq!(
            main_spec(("", true), &options, ((1.0, 1.0), 2.0)).size_px,
            Some([smaller.width, smaller.height]),
            "the size it takes back once made smaller"
        );
        for line in ["--width 640", "--height 720", "--width 640 --height 720"] {
            assert!(!fills(line), "{line}: the size asked");
        }
        #[cfg(feature = "self-test")]
        assert!(!fills("--self-test"), "the self-test's size");
        assert!(
            fills("--full-screen"),
            "the full screen from a window filling the screen"
        );
    }

    /// A pause is told by the period the readout has now, not the one it had at the opening
    /// (finding B7): the same second between two images is a pause under a short period, the
    /// time of an image under a longer one.
    #[test]
    fn a_pause_is_told_by_the_period_the_readout_has_now() {
        let start = Instant::now();
        let mut stats = Stats::default();
        stats.count(start, Duration::from_millis(200));
        stats.count(start + Duration::from_secs(1), Duration::from_millis(200));
        assert_eq!(stats.intervals, 0, "a pause");
        stats.count(start + Duration::from_secs(2), Duration::from_secs(2));
        assert_eq!(
            stats.intervals, 1,
            "the time of an image under the period written since"
        );
    }

    #[test]
    fn the_counts_say_the_rate_of_the_images_handed_over_whatever_asks_them_a_pause_left_out() {
        let period = Duration::from_millis(200);
        let mut stats = Stats::default();
        let start = Instant::now();
        let step = Duration::from_micros(8_333);
        // A camera moved by the pointer, an image an event: 120 a second; then a rest of a second,
        // and ten more, one of them refused while no region of the ring was free.
        let mut at = start;
        for _ in 0..120 {
            stats.count(at, period);
            at += step;
        }
        at += Duration::from_secs(1);
        for index in 0..10 {
            if index != 5 {
                stats.count(at, period);
            }
            at += step;
        }
        assert_eq!(stats.handed, 129);
        // The times between two images handed over that follow one another: the rest left out,
        // the refused image making one of them twice as long.
        assert_eq!(stats.intervals, 119 + 8);
        assert_eq!(stats.worst, 2 * step, "the worst is the refused image's");
        assert_eq!(stats.worst_of_all(), 2 * step);
        // A turn of the loop that took a second on the main thread: the worst says it.
        stats.took(Duration::from_secs(1));
        assert_eq!(stats.worst_of_all(), Duration::from_secs(1));
        let rate = stats.per_second();
        assert!((115.0..121.0).contains(&rate), "{rate}");
        let mean = millis(stats.mean());
        assert!((8.3..8.7).contains(&mean), "{mean}");
    }

    #[test]
    fn the_rest_of_the_readout_wakes_the_loop_unless_an_image_is_drawn_anyway() {
        let start = Instant::now();
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = readout::Words::with_room(READOUT_BYTES);
        let counted = (8.3, crate::readout::ReadoutMode::Image);
        readout.follow(&mut words, start, counted, Language::French);
        assert_eq!(readout.wake_at(), None, "at rest from the start");
        readout.measure(start, [Duration::from_millis(1); 4], (true, true), 8.3);
        let due = readout.wake_at().unwrap_or(start);
        assert_eq!(due, start + readout.period);
        assert!(readout_wants_image(Some(due), due, false));
        assert!(!readout_wants_image(Some(due), due, true), "drawn anyway");
    }

    #[test]
    fn a_count_is_written_on_the_stack_as_its_digits() {
        let mut room = [0_u8; COUNT_DIGITS];
        assert_eq!(write_count(&mut room, 0), "0");
        assert_eq!(write_count(&mut room, 1_204), "1204");
        assert_eq!(write_count(&mut room, u64::MAX), u64::MAX.to_string());
    }

    #[test]
    fn the_bubbles_of_the_header_are_the_web_editor_s_words() {
        let words = |hit: Hit| tip_of(hit).map(|(name, _, _)| name.text(Language::French));
        assert_eq!(
            words(Hit::Project),
            Some("Ouvrir un autre projet de cette machine, ou en créer un")
        );
        let mut scene = String::new();
        labels::fill(
            &mut scene,
            Label::OpenSceneHint.text(Language::French),
            &[panels::SCENE_FILE],
        );
        assert_eq!(
            scene,
            "La scène ouverte : Scenes/Main.scene.toml. Un point orange après son nom dit \
             qu’elle a des modifications non enregistrées."
        );
        assert!(tip_of(Hit::Scene).is_none(), "its words are its file's");
    }

    /// The box of the scene of the opening, in `session`.
    #[track_caller]
    fn scene_cube(session: &mut Session) -> EntityHandle {
        let pick = |seen: &crate::swarm::Seen| seen.kind == EntityKind::Cube;
        crate::test_kit::first_entity(session, "the box of the scene", pick).0
    }

    #[test]
    fn the_tool_that_chooses_arms_no_handle_and_the_others_arm_the_entity_chosen() {
        let (_host, mut session) = crate::test_kit::opened(0);
        let cube = scene_cube(&mut session);
        let editor = &mut session.editor;
        editor
            .kept_mut(command::Writ::for_tests())
            .selection
            .choose(cube);
        editor.kept_mut(command::Writ::for_tests()).tool = None;
        assert_eq!(armed(editor), None, "the tool that chooses: nothing armed");
        for way in PoseWay::ALL {
            editor.kept_mut(command::Writ::for_tests()).tool = Some(way);
            assert_eq!(armed(editor), Some((cube, way)), "its handles");
        }
        editor
            .kept_mut(command::Writ::for_tests())
            .selection
            .clear();
        assert_eq!(armed(editor), None, "nothing chosen, nothing armed");
        // While a world is being made, no handle: it would move what the world refuses to move.
        editor
            .kept_mut(command::Writ::for_tests())
            .selection
            .choose(cube);
        editor.making = Some(1);
        assert_eq!(armed(editor), None, "a world being made: nothing armed");
    }

    /// As a world starts to be made, what edits the world under way is given up: the name typed
    /// in the properties and over a row of the tree, the position typed or dragged, the colour
    /// typed, a handle dragged. What they showed is put back on the world, no step of undo, while
    /// the rule that refuses edits already holds: a call waiting then is refused. A drag of another
    /// sort goes on.
    #[test]
    fn what_edits_the_world_under_way_is_given_up_and_put_back_as_a_world_starts_to_be_made() {
        let (mut host, mut session) = crate::test_kit::opened(0);
        let cube = scene_cube(&mut session);
        let read = |session: &mut Session| match session.swarm.read(cube) {
            Some(values) => (values.pose(), values.tint),
            None => panic!("the box is there"),
        };
        let (from, tint) = read(&mut session);
        let mut play = |session: &mut Session, action: Action| {
            crate::test_kit::played(&mut host, session, action);
        };
        // The box dragged by the field of its position, shown in red by its field of colour.
        play(
            &mut session,
            Action::Place(cube, PoseWay::Move, from.at + Vec3::X),
        );
        play(&mut session, Action::ColourShown(cube, [255, 0, 0]));
        let depths = session.editor.history.depths();
        let look = crate::test_kit::look(1.0);
        let text = crate::test_kit::text(1.0);
        let mut inputs = Inputs::new();
        inputs.entity_name.start_selected();
        inputs.rename.open("Box");
        inputs.renaming = Some(cube);
        let spec = panels::vector_spec(panels::VECTOR_POSITION);
        inputs.vectors[usize::from(panels::VECTOR_POSITION)].start_typing(false, &spec, &look);
        let colour = &mut inputs.colours[usize::from(panels::ENTITY_COLOUR)];
        colour.set(t3dd_controls::canvas::rgb(tint.red, tint.green, tint.blue));
        colour.start_typing();
        let rect = Rect::new(0, 0, 400, look.control);
        let typed = colour.event_field(widgets::Event::Text("#FF0000"), rect, &look, &text);
        assert!(
            matches!(typed, widgets::ColorIntent::Changed(_)),
            "{typed:?}"
        );
        let mut gesture = Some((cube, PoseWay::Move, from));
        let mut colour_before = Some((cube, [tint.red, tint.green, tint.blue]));
        let mut drag = Some(handle_held((cube, PoseWay::Move), from));
        let given_up = give_up_edits(
            &mut inputs,
            UnderWay {
                gesture: &mut gesture,
                drag: &mut drag,
                colour_before: &mut colour_before,
                chosen: Some(cube),
            },
        );
        let shown = Some((cube, [tint.red, tint.green, tint.blue]));
        assert_eq!(
            given_up,
            GivenUp {
                field: Some((cube, PoseWay::Move, from)),
                handle: Some((cube, PoseWay::Move, from)),
                colour: shown,
            }
        );
        assert!(drag.is_none() && gesture.is_none() && colour_before.is_none());
        assert!(!inputs.entity_name.is_editing(), "the name typed");
        assert!(inputs.renaming.is_none(), "the name typed over a row");
        assert_eq!(inputs.vectors[0].editing(), None, "the position typed");
        assert!(!inputs.colours[0].is_typing(), "the colour typed");
        // Put back on the world while the world asked already refuses edits: as it was, no step;
        // a call waiting at that moment, a second world or an edit, is refused at its boundary.
        session.editor.asked_world = Some(1);
        for (name, args) in [("editor.swarm.add", "{}"), ("editor.entity.create", "{}")] {
            assert!(host.call_json(name, args).is_none(), "{name} taken");
        }
        assert_eq!(given_up.put_back(&mut session), [cube; 3]);
        assert_eq!(read(&mut session), (from, tint));
        assert_eq!(session.editor.history.depths(), depths, "no step of undo");
        session.gesture_put_back(&[cube; 3]);
        assert_eq!(
            session.editor.history.depths(),
            (0, 0),
            "neither gesture left a step"
        );
        assert!(!session.editor.history.unsaved());
        let entities = session.swarm.entities();
        // A boundary under load may leave a call to the next: boundaries until both are answered.
        let mut refused = 0;
        crate::test_kit::until(|| {
            host.boundary(&mut session);
            while let Some(envelope) = host.answer() {
                assert_ne!(envelope.status, t3dd_command::Status::Done, "{envelope:?}");
                refused += 1;
            }
            refused >= 2
        });
        assert_eq!(refused, 2, "both answered");
        assert_eq!(session.editor.asked_world, Some(1), "no second world");
        assert_eq!(session.swarm.entities(), entities, "no edit");
        // Nothing under way: nothing to put back. A drag of a handle between zones goes on.
        let mut drag = Some(Drag::Edge(Edge::ALL[0]));
        let given_up = give_up_edits(
            &mut inputs,
            UnderWay {
                gesture: &mut None,
                drag: &mut drag,
                colour_before: &mut None,
                chosen: Some(cube),
            },
        );
        assert_eq!(
            given_up,
            GivenUp {
                field: None,
                handle: None,
                colour: None,
            }
        );
        assert!(matches!(drag, Some(Drag::Edge(_))));
    }

    #[test]
    fn the_button_that_folds_everything_names_what_each_sort_of_panel_folds_in_the_web_s_words() {
        let said = |hit: Hit, language| {
            tip_of(hit)
                .map(|(name, _, help)| (name.text(language), help.map(|help| help.text(language))))
        };
        let fr = Language::French;
        assert_eq!(
            said(Hit::FoldAll(PanelId::Properties, true), fr),
            Some((
                "Tout replier",
                Some("Replie tous les groupes d’un coup, pour retrouver le début du panneau")
            ))
        );
        assert_eq!(
            said(Hit::FoldAll(PanelId::Quality, false), fr),
            Some(("Tout déplier", Some("Rouvre tous les groupes d’un coup")))
        );
        assert_eq!(
            said(Hit::FoldAll(PanelId::Palette, false), fr),
            Some((
                "Tout déplier",
                Some("Rouvre d’un coup toutes les catégories")
            ))
        );
        assert_eq!(
            said(Hit::FoldAll(PanelId::SceneTree, true), Language::English),
            Some((
                "Fold everything",
                Some(
                    "Folds at once the groups and the actors that carry others, to see only the \
                     top of the scene"
                )
            ))
        );
        let refusal = |panel| {
            panels::FoldRows::of(panel)
                .refusal()
                .map(|why| why.text(fr))
        };
        assert_eq!(
            refusal(PanelId::Palette),
            Some("Rien à replier : la liste ne montre aucune catégorie.")
        );
        assert_eq!(
            refusal(PanelId::SceneTree),
            Some(
                "Rien à replier : seuls un groupe et un acteur qui en porte d’autres se replient."
            )
        );
        assert_eq!(
            refusal(PanelId::Properties),
            None,
            "a panel of sections is never greyed"
        );
    }

    #[test]
    fn the_button_that_clears_the_history_says_what_it_forgets_or_why_it_is_greyed() {
        let clear = tip_of(Hit::Act(Action::ClearHistory));
        assert_eq!(
            clear,
            Some((Label::HistoryClear, None, Some(Label::HistoryClearHelp)))
        );
        assert_eq!(
            tip_of(Hit::Refused(0, Label::HistoryClearNone)),
            Some((Label::HistoryClearNone, None, None))
        );
        // A row of the history says what it did itself: no bubble over it.
        assert_eq!(tip_of(Hit::Act(Action::HistoryGo(0))), None);
    }

    /// A button of a rail has its bubble: the name of its panel and the key that opens it.
    #[test]
    fn a_button_of_a_rail_says_its_panel() {
        let open = Action::Panel(PanelId::Log, true);
        assert_eq!(
            tip_of(Hit::Rail(PanelId::Log)),
            Some((open.label(), Some(open), None))
        );
    }

    #[test]
    fn a_line_of_the_menu_of_the_tree_says_at_its_right_what_it_does_or_why_it_waits() {
        let look = crate::test_kit::look(1.0);
        let state = crate::scene_menu::SceneState {
            shown: true,
            locked: false,
            refused: None,
        };
        let shortcuts = command::Shortcuts::new();
        let lines = crate::scene_menu::lines(Language::French, state, &shortcuts);
        let mut menu = widgets::Menu::default();
        menu.open_at((500, 200));
        let size = (360, 600);
        let placed = Rect::new(500, 200, size.0, size.1);
        let step = look.control + look.menu_gap;
        let at_line = |line: i64| (100.0, (look.menu_padding + line * step + 4) as f64);
        let Some((anchor, placement, tip, in_settings)) =
            menu_line_tip(&menu, &look, &lines, (placed, size, at_line(1)))
        else {
            panic!("a bubble over « Couper »");
        };
        assert_eq!(tip.name, "Couper");
        assert_eq!(tip.explains, "Pas encore développé");
        assert_eq!(placement, widgets::Placement::Right);
        assert!(!in_settings);
        // The line where it lies in the main window: the menu's place, plus the line's.
        assert_eq!(anchor.x, 500 + look.menu_padding);
        assert_eq!(anchor.y, 200 + look.menu_padding + step);
        assert_eq!(anchor.h, look.control);
        let rename = menu_line_tip(&menu, &look, &lines, (placed, size, at_line(0)));
        assert_eq!(
            rename.map(|(_, _, tip, _)| tip.explains),
            Some(Label::RenameObjectHelp.text(Language::French))
        );
        assert!(menu_line_tip(&menu, &look, &lines, (placed, size, (-5.0, 10.0))).is_none());
    }

    #[test]
    fn a_button_of_the_status_bar_keeps_the_arrow_as_the_web_editor_s_and_a_rail_s_does_not() {
        // At 1440 by 900: the status bar from 877.5; its button « Navigateur de contenu » a
        // control high, overhanging it; the button of the same panel on the rail.
        let zones = Zones {
            status: Rect::new(0, 877, 1440, 23),
            ..Zones::default()
        };
        let line = zones.status;
        let button = Rect::new(14, line.y - 2, 137, 28);
        assert_eq!(
            status_cursor(&zones, button),
            Some(widgets::Cursor::Default)
        );
        let rail = Rect::new(6, 791, 36, 36);
        assert_eq!(status_cursor(&zones, rail), None);
    }

    #[test]
    fn a_press_in_a_panel_gives_its_part_the_focus_one_in_the_document_takes_it_and_a_rail_keeps_it()
     {
        let (_, _, zones) = crate::test_kit::opening_layout(1.0);
        let Some(tree) = zones.right_top else {
            panic!("the tree at the opening");
        };
        assert_eq!(
            pressed_part(&zones, tree.centre()),
            Some(Some(PanelId::SceneTree.home().part()))
        );
        assert_eq!(pressed_part(&zones, zones.view.centre()), Some(None));
        assert_eq!(pressed_part(&zones, zones.right_rail.centre()), None);
    }

    /// After a press in the body of the properties, Delete still removes the entity chosen; after
    /// one in the file browser, it does not; a press in the view gives the view the hand back with
    /// all its keys; after a button of a rail, of the status bar or of the header, Delete plays and
    /// the letters of the tools wait for a press in the view.
    #[test]
    fn delete_plays_after_a_press_in_the_properties_and_not_after_one_in_the_file_browser() {
        let (editor, _, zones) = crate::test_kit::opening_layout(1.0);
        let in_zone = |panel: PanelId| {
            let zone = editor.kept().layout.zone(panel);
            let Some(rect) = zones.of(zone) else {
                panic!("{panel:?} shown at the opening");
            };
            assert_eq!(editor.open_in(zone), Some(panel));
            rect.centre()
        };
        let press = |at| match pressed_for_hand(&zones, &editor, None, at) {
            Some(pressed) => Hand::after_press(pressed),
            None => panic!("{at:?} gives the hand"),
        };
        let properties = press(in_zone(PanelId::Properties));
        assert!(
            properties.hears(Action::Remove),
            "Delete from the properties"
        );
        assert!(!properties.hears(Action::ToolMove), "G is the view's");
        let browser = press(in_zone(PanelId::Files));
        assert!(!browser.hears(Action::Remove), "Delete kept by the browser");
        assert_eq!(press(zones.view.centre()), Hand::View);
        for bar in [zones.right_rail, zones.status, zones.header] {
            let after = press(bar.centre());
            assert!(after.hears(Action::Remove), "Delete after a bar");
            assert!(!after.hears(Action::ToolMove), "G waits for the view");
        }
        let apart = pressed_for_hand(&zones, &editor, Some(PanelId::Properties), (0.0, 0.0));
        assert!(apart.is_some_and(|apart| Hand::after_press(apart).hears(Action::Remove)));
        // The gutter between the view and the column of the right: the hand stays, as the focus.
        let Some(right) = zones.right_top else {
            panic!("the right column at the opening");
        };
        let gutter = Rect {
            x: zones.view.right(),
            w: right.x - zones.view.right(),
            ..right
        }
        .centre();
        assert_eq!(pressed_part(&zones, gutter), None, "the focus stays");
        assert_eq!(
            pressed_for_hand(&zones, &editor, None, gutter),
            None,
            "the hand stays"
        );
    }

    #[test]
    fn the_bubble_of_the_settings_sits_at_their_left_a_rail_s_at_its_side_another_under_it() {
        // web editor's note 01 (header): the bubble of the wheel at the left of the button.
        let (_, _, zones) = crate::test_kit::opening_layout(1.0);
        let header = Rect::new(1406, 6, 28, 28);
        let settings = Hit::Act(Action::Settings(true));
        assert_eq!(
            placement_of(&zones, settings, header),
            widgets::Placement::Left
        );
        let rail = Rect::new(1398, 113, 36, 36);
        let properties = Hit::Act(Action::Panel(PanelId::Properties, false));
        assert_eq!(
            placement_of(&zones, properties, rail),
            widgets::Placement::Right
        );
        assert_eq!(
            placement_of(&zones, Hit::Crumbs, Rect::new(600, 700, 80, 20)),
            widgets::Placement::Bottom
        );
        // Over a line of the debugging, it would hide the values under it: beside its panel, over the
        // view, whichever side the panel is on.
        let line = Hit::Debug(DebugHit::Line {
            row: 0,
            known: true,
        });
        let (view, row) = (zones.view, |x| Rect::new(x, 300, 200, 24));
        assert_eq!(
            placement_of(&zones, line, row(view.right() + 4)),
            widgets::Placement::Left
        );
        assert_eq!(
            placement_of(&zones, line, row(zones.left_rail.right() + 4)),
            widgets::Placement::Right
        );
        assert_eq!(
            placement_of(&zones, Hit::Debug(DebugHit::Pill), row(view.x + 40)),
            widgets::Placement::Bottom
        );
    }

    /// What floats (a menu, a submenu, a list, a bubble) asks a layer that is not opaque, its
    /// rounded corners and its shadow showing what lies under; the main window, the settings and
    /// the windows of the editor an opaque one.
    #[test]
    fn a_pass_of_the_pointer_over_a_window_not_in_front_opens_nothing_and_lets_go_once() {
        let mut let_go = false;
        assert_eq!(super::pass_of(true, &mut let_go), super::Pass::Play);
        // The window goes behind another: what the pointer lit is let go once, then the pointer
        // only goes, whatever it crosses.
        assert_eq!(super::pass_of(false, &mut let_go), super::Pass::LetGo);
        for _ in 0..3 {
            assert_eq!(super::pass_of(false, &mut let_go), super::Pass::Keep);
        }
        // In front again: it plays; behind again: let go again.
        assert_eq!(super::pass_of(true, &mut let_go), super::Pass::Play);
        assert_eq!(super::pass_of(false, &mut let_go), super::Pass::LetGo);
    }

    #[test]
    fn each_floating_window_asks_a_layer_not_opaque_and_every_other_window_an_opaque_one() {
        // The main window, checked as the test is built.
        const { assert!(MAIN_LAYER.opaque) };
        for takes_pointer in [true, false] {
            let kind = PaneKind::Surface { takes_pointer };
            assert!(!crate::presenter::layer(kind.opaque()).opaque, "{kind:?}");
        }
        for least in [None, Some((480.0, 320.0))] {
            let kind = PaneKind::Window {
                title: "settings",
                least,
                under: true,
                over: least.is_none(),
            };
            assert!(crate::presenter::layer(kind.opaque()).opaque, "{kind:?}");
        }
    }

    /// The fault: a line written in the log with no boundary (a call refused at once) was taken
    /// as painted by the next layer painted by parts for something else, and never shown. The
    /// log is painted again while its version is not the one painted.
    #[test]
    fn a_line_of_the_log_written_without_a_boundary_is_painted_at_the_next_image() {
        let (painted, written) = (3, 4);
        assert!(log_to_paint(true, written, painted), "the refusal's line");
        assert!(!log_to_paint(true, written, written), "painted");
        assert!(
            !log_to_paint(false, written, painted),
            "closed: nothing to paint"
        );
    }

    /// The fault: in a window too small for it, a panel drew over the status bar; the layer painted
    /// whole kept it, the status bar painted again alone put it out: the two images differed. Each
    /// part painted again alone gives the pixels of the layer painted whole. The panel of every zone
    /// is the palette, the one a test makes alone. Fault to see failing: the drawing of a part not cut
    /// to its rooms.
    #[test]
    fn a_part_painted_alone_in_a_small_window_gives_the_pixels_of_the_whole() {
        let (size, scale) = ((320, 200), 2.0);
        let mut frame = crate::test_kit::OpeningFrame::sized(size, scale);
        let zones = frame.zones;
        let look = crate::test_kit::look(scale);
        let paint_part = |frame: &mut crate::test_kit::OpeningFrame, part: Part| {
            let rooms = part.rects(&zones, size.0, true);
            for room in rooms.into_iter().flatten() {
                widgets::Ground::window(&mut frame.canvas, &look, room);
            }
            let (mut paint, state) = frame.paint();
            paint.within_rooms(&rooms, |paint| match part {
                Part::Header => {
                    shell::header(paint, zones.header, &state);
                }
                Part::Rails => {
                    let rails = (zones.left_rail, zones.right_rail);
                    shell::rails(paint, rails, state.editor, None);
                }
                Part::Status => {
                    shell::status(paint, zones.status, &state);
                }
                Part::Document => {}
                Part::Zone(zone) => {
                    if let Some(rect) = zones.of(zone) {
                        panels::palette(paint, rect, state.editor);
                    }
                }
            });
        };
        let parts: Vec<Part> = (0..Part::COUNT)
            .filter_map(Part::of_rank)
            .filter(|part| part.rects(&zones, size.0, true).iter().any(Option::is_some))
            .collect();
        assert!(
            parts.iter().any(|part| matches!(part, Part::Zone(_))),
            "a panel is shown"
        );
        widgets::Ground::window_sized(&mut frame.canvas, &look, size);
        for part in &parts {
            paint_part(&mut frame, *part);
        }
        let whole = frame.canvas.pixels().to_vec();
        for part in &parts {
            paint_part(&mut frame, *part);
            let differs = frame
                .canvas
                .pixels()
                .iter()
                .zip(&whole)
                .position(|(a, b)| a != b);
            let at = differs.map(|at| (at % size.0 as usize, at / size.0 as usize));
            assert_eq!(at, None, "{part:?} painted alone");
        }
    }

    /// What a hover over a panel costs, once warmed: the piece lit, the part found and marked, the
    /// zone of the panel painted again alone (its pieces noted again and cut to it), taken into the
    /// image, the change added, and what the bars over the view show read; no allocation. The
    /// window is not made in a test, and `hover`, `paint_layer`, `take_layer`, `stale_hit` and
    /// `BarsLit::of` are methods of `Running`, which holds it (its window, its surface, its
    /// presenter on the device): the test plays their steps on the same pieces, the ones they call,
    /// and holds them to it in a debug build as in a release one.
    #[test]
    fn a_hover_painted_again_by_parts_allocates_nothing() {
        let scale = 2.0;
        let (editor, size, zones) = crate::test_kit::opening_layout(scale);
        let Some(zone) = zones.left else {
            panic!("the palette has its zone at the opening");
        };
        let text = crate::test_kit::text(scale);
        let canvas = || {
            let mut canvas = Canvas::with_capacity(pixel_count(size.0, size.1));
            canvas.resize(size.0, size.1);
            canvas
        };
        let (mut layer, mut frame) = (canvas(), canvas());
        let mut ui = Ui::new();
        let mut inputs = Inputs::new();
        inputs.look = crate::test_kit::look(scale);
        let tools = view_tools::ViewTools::new(view_tools::Speeds::of(
            &crate::settings::NavigationSettings::default(),
        ));
        let mut changed = Changed::none();
        let mut stale = StaleParts::default();
        let mut hover = |ui: &mut Ui, inputs: &mut Inputs, layer: &mut Canvas, lit: bool| {
            // The piece under the pointer, and the part that holds it.
            ui.hovered = lit.then_some(Hit::Shelves);
            if let Some(part) = (0..Part::COUNT)
                .filter_map(Part::of_rank)
                .find(|part| part.rects(&zones, size.0, true).contains(&Some(zone)))
            {
                stale.mark(part);
            }
            // The zone painted again alone, its pieces noted again and cut to it.
            ui.begin_under_within(zone);
            widgets::Ground::window(layer, &inputs.look, zone);
            let from = ui.pieces_noted();
            let mut paint = Paint {
                canvas: layer,
                text: &text,
                scale,
                language: Language::French,
                ui,
                inputs,
            };
            panels::palette(&mut paint, zone, &editor);
            ui.keep_within(from, &[Some(zone), None]);
            // Taken into the image, and sent.
            frame.copy_around(layer, zone.numbers(), None);
            changed.clear();
            changed.add(zone);
            let _ = view_tools::Bar::ALL.map(|bar| tools.face(bar));
        };
        // Warmed: the text, the icons and the room of the pieces made once.
        for lit in [true, false, true] {
            hover(&mut ui, &mut inputs, &mut layer, lit);
        }
        let counted = allocation_counter::measure(|| {
            for lit in [false, true, false, true] {
                hover(&mut ui, &mut inputs, &mut layer, lit);
            }
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    /// The fault: a continuous gesture called a command at every move of the pointer, several
    /// within one image. The moves of an image are played as one, to the last point; a pointer
    /// back where it was played last asks no image; a gesture of its own takes no point of the one
    /// before. (The release and `leave` play the point waiting before the gesture ends: they call
    /// `play_gesture_moves` first, on the window, which a test does not make.)
    #[test]
    fn the_moves_of_a_gesture_within_an_image_play_as_one_call() {
        let mut moves = GestureMoves::default();
        let played = (0.0, 0.0);
        for step in 1..=5 {
            assert!(
                moves.moved((f64::from(step), 1.0), Some(played)),
                "an image asked"
            );
        }
        assert_eq!(
            moves.take(),
            Some(((5.0, 1.0), 5)),
            "one call, to the last point, its moves counted"
        );
        assert_eq!(moves.take(), None, "nothing more until the pointer moves");
        // Back where it was played: no image asked, the point kept to undo the one waiting.
        assert!(!moves.moved(played, Some(played)));
        assert_eq!(moves.take(), Some((played, 1)));
        // A gesture of its own: the point of the one before is not played for it.
        moves.moved((9.0, 9.0), None);
        moves.start();
        assert_eq!(moves.take(), None);
    }

    /// The walk holds the pointer only where the person can walk, the window with the keys and the
    /// scene in front: begun elsewhere (a command, another application in front), or once the keys
    /// are lost, it ends by its command and holds nothing. Fault posed: the pointer held all the same.
    #[test]
    fn a_walk_holds_the_pointer_only_where_the_person_can_walk() {
        assert_eq!(walk_step(true, false, false), WalkStep::Refuse, "asked");
        assert_eq!(walk_step(true, true, false), WalkStep::Refuse, "keys lost");
        assert_eq!(
            walk_step(false, true, false),
            WalkStep::LetGo,
            "then let go"
        );
        assert_eq!(walk_step(false, false, false), WalkStep::Stay);
        assert_eq!(walk_step(true, false, true), WalkStep::Hold);
        assert_eq!(walk_step(true, true, true), WalkStep::Stay);
        assert_eq!(walk_step(false, true, true), WalkStep::LetGo);
    }

    /// The handle x of `way` on `entity`, which stood so, held where the test does not look.
    fn handle_held((entity, way): (EntityHandle, PoseWay), from: Pose) -> Drag {
        Drag::Axis(Handle {
            entity,
            way,
            axis: 0,
            from,
            grip: space::Grip {
                origin: from.at,
                along: Vec3::X,
                grab: 0.0,
                reach: 1.0,
            },
        })
    }

    /// An angle dragged past 90 degrees about y goes on: the two others, shown turned by 180 from
    /// there, are not taken. A scale stays within its bounds. Fault posed: the three angles shown
    /// taken at each move.
    #[test]
    fn an_angle_dragged_past_a_quarter_turn_goes_on() {
        let began = Pose {
            at: Vec3::ZERO,
            turn: crate::pose::turn_of(Vec3::new(0.0, 80.0, 0.0)),
            scale: Vec3::ONE,
        };
        let mut shown = began.value(PoseWay::Turn);
        for y in [89.0, 95.0, 120.0] {
            shown.y = y;
            let to = began.with(
                PoseWay::Turn,
                field_asks((PoseWay::Turn, Some(1)), began, shown),
            );
            let wanted = crate::pose::turn_of(Vec3::new(0.0, y, 0.0)).rotate(Vec3::X);
            assert!((to.turn.rotate(Vec3::X) - wanted).length() < 1e-3, "{y}");
            // What the fields show from then on.
            shown = to.value(PoseWay::Turn);
        }
        assert!(shown.x.abs() > 90.0, "shown otherwise: {shown:?}");
        let small = field_asks((PoseWay::Scale, Some(0)), began, Vec3::new(-1.0, 1.0, 2.0));
        assert_eq!(small, Vec3::new(crate::pose::SCALE_LEAST, 1.0, 2.0));
    }

    /// Cubes chosen, the last one leading, carried by a drag not over ([`carried`]).
    struct Carried<const COUNT: usize> {
        host: crate::session::Host,
        session: Session,
        cubes: [EntityHandle; COUNT],
        drag: Drag,
        /// The steps of undo before the drag.
        steps: (usize, usize),
    }

    impl<const COUNT: usize> Carried<COUNT> {
        fn play(&mut self, action: Action) {
            let done = crate::test_kit::played(&mut self.host, &mut self.session, action);
            assert_eq!(done, Some(t3dd_command::Status::Done), "{action:?}");
        }

        /// Where each cube stands along x, each at its own place along z; none for one removed.
        fn along(&self) -> [Option<f32>; COUNT] {
            self.cubes.map(|cube| {
                let at = self.session.swarm.look(cube)?.position.at;
                Some(at.x)
            })
        }
    }

    /// `COUNT` cubes at 0 along x, all chosen, carried 3 metres along x by a drag not over.
    fn carried<const COUNT: usize>() -> Carried<COUNT> {
        let (mut host, mut session) = crate::test_kit::opened(0);
        let mut z = 0.0;
        let cubes = [(); COUNT].map(|()| {
            let cube = crate::test_kit::box_made(&mut host, &mut session);
            z += 1.0;
            assert!(session.swarm.place(cube, Vec3::Z * z));
            cube
        });
        let lead = cubes[COUNT - 1];
        let Some(stood) = session.swarm.look(lead).map(|values| values.pose()) else {
            panic!("the cube is there");
        };
        let mut carried = Carried {
            steps: session.editor.history.depths(),
            host,
            session,
            cubes,
            drag: handle_held((lead, PoseWay::Move), stood),
        };
        for cube in cubes {
            carried.play(Action::ChooseToo(cube));
        }
        carried.play(Action::Carry(
            lead,
            PoseWay::Move,
            Vec3::new(3.0, 0.0, z),
            true,
        ));
        assert_eq!(carried.along(), [Some(3.0); COUNT]);
        carried
    }

    /// A drag of several entities given up (Escape, the application left) puts them all back, with
    /// no step of undo, even when another choice was made meanwhile. Fault posed: those chosen now
    /// alone go back → the other stays on its way.
    #[test]
    fn a_drag_of_several_entities_given_up_puts_them_all_back() {
        let mut carried = carried::<2>();
        carried.play(Action::ChooseNone);
        let Some(Some(put_back)) = given_up_drag(carried.drag) else {
            panic!("a drag of entities is given up");
        };
        carried.play(put_back);
        assert_eq!(carried.along(), [Some(0.0); 2]);
        let steps = carried.session.editor.history.depths();
        assert_eq!(steps, carried.steps, "no step of undo");
        let rectangle = Drag::Rectangle {
            from: (0.0, 0.0),
            add: false,
        };
        assert_eq!(given_up_drag(rectangle), Some(None), "it chooses nothing");
        assert_eq!(given_up_drag(Drag::Edge(Edge::ALL[0])), None, "it goes on");
    }

    /// A drag of several entities is one step of undo, whatever is chosen before its end. Fault
    /// posed: those chosen now carried → the other stays where it was at that moment.
    #[test]
    fn a_drag_carries_those_it_began_with_whatever_is_chosen_meanwhile() {
        let mut carried = carried::<2>();
        let lead = carried.cubes[1];
        carried.play(Action::Choose(lead));
        carried.play(Action::Carry(
            lead,
            PoseWay::Move,
            Vec3::new(5.0, 0.0, 2.0),
            false,
        ));
        assert_eq!(carried.along(), [Some(5.0); 2]);
        carried.play(Action::Undo);
        assert_eq!(carried.along(), [Some(0.0); 2], "one step");
        // The drag over, the next one carries what is chosen then.
        carried.play(Action::Choose(lead));
        carried.play(Action::Carry(
            lead,
            PoseWay::Move,
            Vec3::new(4.0, 0.0, 2.0),
            false,
        ));
        assert_eq!(carried.along(), [Some(0.0), Some(4.0)]);
    }

    /// A drag begun with one entity carries it alone until its end, though others are chosen on the
    /// way; given up, it leaves those others where they stand. Fault posed: those chosen now carried
    /// → the other goes as far back as the drag had gone.
    #[test]
    fn a_drag_begun_alone_never_moves_those_chosen_on_its_way() {
        let mut carried = carried::<2>();
        let [other, lead] = carried.cubes;
        let Some(Some(put_back)) = given_up_drag(carried.drag) else {
            panic!("a drag of entities is given up");
        };
        carried.play(put_back);
        for end in [
            put_back,
            Action::Carry(lead, PoseWay::Move, Vec3::new(5.0, 0.0, 2.0), false),
        ] {
            carried.play(Action::Choose(lead));
            carried.play(Action::Carry(
                lead,
                PoseWay::Move,
                Vec3::new(3.0, 0.0, 2.0),
                true,
            ));
            carried.play(Action::ChooseToo(other));
            carried.play(Action::ChooseToo(lead));
            carried.play(end);
            assert_eq!(carried.along()[0], Some(0.0), "{end:?}");
        }
        assert_eq!(carried.along()[1], Some(5.0));
    }

    /// A world being made gives up the drag of several entities: all are put back on the world, by
    /// no command and no step; also when one of them went away on the way, which begins the gesture
    /// again. Fault posed: the one that leads alone put back.
    #[test]
    fn a_world_being_made_puts_back_every_entity_carried() {
        let give_up = |carried: &mut Carried<3>| {
            let given_up = give_up_edits(
                &mut Inputs::new(),
                UnderWay {
                    gesture: &mut None,
                    drag: &mut Some(carried.drag),
                    colour_before: &mut None,
                    chosen: None,
                },
            );
            let put_back = given_up.put_back(&mut carried.session);
            carried.session.gesture_put_back(&put_back);
        };
        let mut whole = carried::<3>();
        give_up(&mut whole);
        assert_eq!(whole.along(), [Some(0.0); 3]);
        let steps = whole.session.editor.history.depths();
        assert_eq!(steps, whole.steps, "no step of undo");

        let mut fewer = carried::<3>();
        let [gone, _, lead] = fewer.cubes;
        assert!(matches!(fewer.session.swarm.remove(gone), Ok(Some(_))));
        fewer.play(Action::Carry(
            lead,
            PoseWay::Move,
            Vec3::new(5.0, 0.0, 3.0),
            true,
        ));
        assert_eq!(fewer.along(), [None, Some(5.0), Some(5.0)]);
        give_up(&mut fewer);
        assert_eq!(fewer.along(), [None, Some(0.0), Some(0.0)]);
    }

    /// The fault: a command that changed one panel (an entity chosen) painted the whole layer
    /// again. Only the panels and the parts of the frame that show what changed are marked; the
    /// layer whole only for the panels open or the full screen.
    #[test]
    fn a_command_that_changes_one_panel_paints_only_what_shows_it() {
        let before = PanelsShown {
            chosen: (None, None),
            selection: 0,
            panels: [true; crate::session::PANEL_COUNT],
            tool: (None, false),
            tree: 0,
            files: (None, false),
            filters: [0; crate::session::SEARCH_COUNT],
            log_filter: (0, 0),
            world: (5, false),
            edits: (0, 0),
            making: false,
            history: ((0, 0), false),
            fullscreen: false,
            parts: 0,
        };
        let marked = |panels: &[PanelId]| {
            let mut mask = [false; crate::session::PANEL_COUNT];
            for panel in panels {
                mask[panel.rank()] = true;
            }
            mask
        };
        // A row of the tree clicked: the properties and the tree, the count of the status bar.
        let stood = Pose {
            at: Vec3::X,
            turn: t3dd_math::Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        let chosen = PanelsShown {
            chosen: (None, Some((stood, swarm::Tint::default(), true))),
            ..before
        };
        let change = ShownChange::of(&before, &chosen);
        assert!(!change.whole, "{change:?}");
        assert_eq!(
            change.panels,
            marked(&[PanelId::Properties, PanelId::SceneTree])
        );
        assert_eq!(change.frame.parts().collect::<Vec<_>>(), [Part::Status]);
        // A level of the log: its panel alone.
        let logged = PanelsShown {
            log_filter: (1, 0),
            ..before
        };
        let change = ShownChange::of(&before, &logged);
        assert!(!change.whole && change.frame.none());
        assert_eq!(change.panels, marked(&[PanelId::Log]));
        // An edit undone: the history, the tab and the header that mark the scene not saved.
        let undone = PanelsShown {
            history: ((1, 0), false),
            ..before
        };
        let change = ShownChange::of(&before, &undone);
        assert_eq!(change.panels, marked(&[PanelId::History]));
        assert_eq!(
            change.frame.parts().collect::<Vec<_>>(),
            [Part::Header, Part::Document]
        );
        // A world of another count: the tree, the properties (its counts while nothing is
        // chosen), the status bar.
        let grown = PanelsShown {
            world: (6, false),
            ..before
        };
        let change = ShownChange::of(&before, &grown);
        assert_eq!(
            change.panels,
            marked(&[PanelId::Properties, PanelId::SceneTree])
        );
        // A panel opened: the whole layer.
        let mut opened = before;
        opened.panels[0] = false;
        assert!(ShownChange::of(&before, &opened).whole);
        assert_eq!(ShownChange::of(&before, &before), ShownChange::default());
    }

    /// The fault: a rename of the entity chosen, an eye changed on another, and a search of the
    /// same length typed again changed none of what the panels were compared by, and the tree
    /// and the properties stayed as they were. Played by their commands on a session, each marks
    /// what shows it.
    #[test]
    fn a_rename_an_eye_and_a_search_of_the_same_length_mark_their_panels() {
        let (mut host, mut session) = crate::test_kit::opened(crate::swarm::BASE_ENTITIES);
        let mut play = |session: &mut Session, name: &str, args: &dyn t3dd_reflect::Reflect| {
            assert!(host.lend(name, args).is_none(), "{name} taken");
            host.boundary(session);
            while host.answer().is_some() {}
        };
        let mut entities = Vec::new();
        let walked = session.swarm.visit(|entity, _| entities.push(entity));
        let (Ok(()), &[chosen, other, ..]) = (walked, &entities[..]) else {
            panic!("two entities in the world");
        };
        Action::Choose(chosen).with_args(false, |name, args| play(&mut session, name, args));
        let tree_and_properties = |before: &PanelsShown, after: &PanelsShown| {
            let change = ShownChange::of(before, after);
            !change.whole
                && change.panels[PanelId::SceneTree.rank()]
                && change.panels[PanelId::Properties.rank()]
        };
        // The entity chosen renamed.
        let before = shown_of(&mut session);
        let named = command::NameArgs {
            entity: command::entity_args(chosen),
            name: "Lamp".to_owned(),
        };
        play(&mut session, "editor.entity_name.set", &named);
        assert!(
            tree_and_properties(&before, &shown_of(&mut session)),
            "a rename"
        );
        // An eye changed on an entity not chosen.
        let before = shown_of(&mut session);
        Action::Show(other, false).with_args(false, |name, args| play(&mut session, name, args));
        assert!(
            tree_and_properties(&before, &shown_of(&mut session)),
            "an eye"
        );
        // A search typed, then other words of the same length.
        let Some(place) = crate::ui::search_of(PanelId::SceneTree) else {
            panic!("the tree has its search");
        };
        for words in ["light", "shade"] {
            let before = shown_of(&mut session);
            let args = command::FilterArgs {
                panel: u32::from(place),
                words: words.to_owned(),
            };
            play(&mut session, "editor.filter.set", &args);
            let change = ShownChange::of(&before, &shown_of(&mut session));
            assert!(change.panels[PanelId::SceneTree.rank()], "{words}");
        }
    }

    /// Each part of the layer is marked alone, and found by its rank; the parts marked come in
    /// their order; a zone of a panel lies where its zone lies.
    #[test]
    fn a_part_of_the_layer_is_marked_alone_and_lies_where_its_zone_lies() {
        let mut stale = StaleParts::default();
        assert!(stale.none());
        let zone = Part::Zone(PanelZone::RightTop);
        stale.mark(zone);
        stale.mark(Part::Header);
        assert!(stale.has(zone) && stale.has(Part::Header) && !stale.has(Part::Status));
        assert_eq!(stale.parts().collect::<Vec<_>>(), [Part::Header, zone]);
        for rank in 0..Part::COUNT {
            assert_eq!(Part::of_rank(rank).map(Part::rank), Some(rank));
        }
        assert_eq!(Part::of_rank(Part::COUNT), None);
        let editor = crate::session::Editor::new(crate::history::DEPTH);
        let zones =
            crate::editor::arrange((1600, 1000), 1.0, &editor, crate::editor::Sizes::opening());
        assert_eq!(zone.rects(&zones, 1600, true), [zones.right_top, None]);
        // The fault: the room of the view was a room of the document, painted and sent with the
        // band of tabs while the scene showed over it. The band alone, which never covers the
        // view; the room of the view besides only while the scene is not shown.
        let [Some(band), None] = Part::Document.rects(&zones, 1600, true) else {
            panic!("under the scene, the document is its band of tabs alone");
        };
        assert!(
            !band.overlaps(&zones.view),
            "{band:?} over {:?}",
            zones.view
        );
        assert!(band.within(&zones.document) && band.bottom() == zones.view.y);
        assert_eq!(
            Part::Document.rects(&zones, 1600, false),
            [Some(band), Some(zones.view)]
        );
        let [Some(header), None] = Part::Header.rects(&zones, 1600, true) else {
            panic!("the header lies in one rectangle");
        };
        assert!(zones.header.within(&header), "with the band over it");
    }

    #[test]
    fn at_rest_no_image_is_asked() {
        // A hundred turns of the loop without an event, the world still: no image.
        let asked = (0..100).filter(|_| wants_image(false, false, true)).count();
        assert_eq!(asked, 0);
        assert!(wants_image(true, false, true), "an event asks one");
        assert!(
            wants_image(false, true, true),
            "a world that moves asks them all"
        );
        assert!(!wants_image(true, true, false), "never for a window hidden");
    }

    #[test]
    fn a_click_in_a_submenu_keeps_the_menu_open_though_its_window_takes_the_focus() {
        // The path of a click on a line of a submenu, each level a window of its own: the main
        // window (or the list, if it was clicked) loses the focus, the submenu's takes it. The
        // editor is still the active application, and the menu stays open for the release that
        // plays the line.
        let (list_focused, sub_focused) = (false, true);
        assert!(surfaces_hold_focus(list_focused, sub_focused));
        // Back from the submenu to its list: the same.
        assert!(surfaces_hold_focus(true, false));
        // To another application, or to the main window: what was opened closes.
        assert!(!surfaces_hold_focus(false, false));
    }

    #[test]
    fn a_command_called_while_the_window_shows_nothing_is_applied_without_an_image() {
        // Each turn of the loop applies the commands called: by an image when the window shows
        // one, else without (Quit chosen in the bar of menus while the window is covered).
        for (woken, showing) in [(true, true), (true, false), (false, true), (false, false)] {
            let applied =
                wants_image(woken, false, showing) || applies_without_image(woken, showing);
            assert_eq!(applied, woken, "woken {woken}, showing {showing}");
        }
        assert!(!applies_without_image(true, true), "the image applies them");
    }

    #[test]
    fn enter_ends_an_edit_except_in_a_box_where_it_breaks_a_line() {
        use t3dd_platform::NamedKey;
        let enter = LogicalKey::Named(NamedKey::Enter);
        assert!(ends_edit(&enter, false, false), "a line of text");
        assert!(!ends_edit(&enter, false, true), "a prompt goes on");
        for key in [NamedKey::Escape, NamedKey::Tab] {
            assert!(ends_edit(&LogicalKey::Named(key), true, true), "{key:?}");
        }
        let tab = LogicalKey::Named(NamedKey::Tab);
        assert!(
            !ends_edit(&tab, false, false),
            "Tab held with Command walks nowhere"
        );
        assert!(!ends_edit(
            &LogicalKey::Named(NamedKey::ArrowDown),
            false,
            false
        ));
    }

    #[test]
    fn the_search_of_a_bar_says_its_name_and_what_it_finds_there() {
        let language = Language::French;
        let scene = search_tip(panels::BAR_SCENE, language);
        assert_eq!(scene.name, Label::Search.text(language));
        assert_eq!(scene.explains, Label::SceneSearchHelp.text(language));
        let files = search_tip(panels::BAR_FILES, language);
        assert_eq!(files.explains, Label::FilesSearchHelp.text(language));
        let library = search_tip(panels::BAR_LIBRARY, language);
        assert_eq!(library.explains, Label::LibrarySearchHelp.text(language));
    }

    #[test]
    fn a_name_cut_in_its_column_tells_its_whole_name_and_plays_nothing() {
        assert_eq!(
            tip_of(Hit::Name(Label::FieldBackgroundColour)),
            Some((Label::FieldBackgroundColour, None, None))
        );
    }

    /// A shortcut changed in the window of settings is logged as what changed it: a key for a
    /// capture, a button for replace or the default (a press, then the release).
    #[test]
    fn a_change_in_the_window_of_settings_is_logged_as_the_key_or_the_button_that_made_it() {
        let none = widgets::Mods::NONE;
        assert_eq!(
            settings_source(widgets::Event::Key(widgets::Key::Escape, none)),
            Source::Key
        );
        assert_eq!(settings_source(widgets::Event::Text("p")), Source::Key);
        for pointer in [
            widgets::Event::Down((1.0, 1.0), none),
            widgets::Event::Up((1.0, 1.0), none),
        ] {
            assert_eq!(settings_source(pointer), Source::Button);
        }
    }

    /// The most bytes the lines of a flyout of the status bar take, whatever the log keeps: a
    /// reading of the log, not a copy of its lines (a line is the size of two words and more).
    const STATUS_LINES_WEIGHT: usize = 256;

    /// The window of settings closed is told by what closed it: Escape a key, its button or OK a
    /// button; nothing closes it when its intent does not ask it.
    #[test]
    fn the_window_of_settings_closed_is_told_by_what_closed_it() {
        let mods = widgets::Mods::NONE;
        let escape = settings_source(widgets::Event::Key(widgets::Key::Escape, mods));
        assert_eq!(
            settings_closing(&ConfigIntent::Close, escape),
            Some(Source::Key)
        );
        let ok = settings_source(widgets::Event::Up((0.0, 0.0), mods));
        assert_eq!(
            settings_closing(&ConfigIntent::Calls(Vec::new(), true), ok),
            Some(Source::Button)
        );
        let kept = ConfigIntent::Calls(Vec::new(), false);
        assert_eq!(settings_closing(&kept, escape), None);
        assert_eq!(settings_closing(&ConfigIntent::None, escape), None);
    }

    /// A notch of a wheel scrolls the tree by the rows its setting says; the same scroll by two
    /// fingers on a trackpad follows the fingers, a line a row, as every other list.
    #[test]
    fn the_tree_scrolls_by_its_setting_for_a_wheel_and_follows_the_fingers_on_a_trackpad() {
        let (rows_per_line, scale) = (3.0, 2.0);
        let points = crate::settings::WheelSettings::POINTS_PER_STEP_DEFAULT;
        let notch = (1.0, WheelUnit::Lines);
        let lines = lines_moved(notch, (scale, points));
        assert_eq!(lines, 1.0, "a notch, a line");
        assert_eq!(tree_rows(notch, lines, rows_per_line), -3.0);
        // The move of a line, in the pixels of a screen of two pixels a point.
        let fingers = (points * scale, WheelUnit::Pixels);
        let lines = lines_moved(fingers, (scale, points));
        assert_eq!(lines, 1.0, "its points, a line");
        assert_eq!(tree_rows(fingers, lines, rows_per_line), -1.0);
    }

    #[test]
    fn the_flyout_of_the_activity_keeps_the_lines_the_filters_of_the_journal_keep() {
        use crate::command::{LogLevel, LogTopic};
        let mut log = Log::new(command::LOG_ROOM);
        log.noted(["a", "1", "b"], (LogLevel::Info, LogTopic::Import));
        log.noted(["c", "2", "d"], (LogLevel::Error, LogTopic::Import));
        let samples = crate::sample_data::Samples::new();
        let chosen = [0; panels::LISTS];
        let activity = |filter| {
            let (lines, count) = status_lines(
                crate::ui::STATUS_ACTIVITY,
                (&log, Language::French, filter),
                (&samples, &chosen),
            );
            // Read from the log as they are drawn: no room of the most lines filled and copied.
            let weight = std::mem::size_of_val(&lines);
            assert!(weight <= STATUS_LINES_WEIGHT, "{weight} bytes");
            let words = lines.map(|line| line.0).collect::<Vec<_>>();
            assert_eq!(words.len(), count);
            words
        };
        assert_eq!(
            activity((0, 0)),
            ["c · 2 · d", "a · 1 · b"],
            "all, newest first"
        );
        let failures = widgets::bit(2);
        assert_eq!(activity((failures, 0)), ["c · 2 · d"], "the failures alone");
    }

    /// The scale of the text is the registry's alone: written by its name, the text of the editor
    /// takes it once, laid out once, and keeps it at the passes after; written by the line « Text
    /// size », the same; the line shows it either way, and its default once put back (lot E1b).
    #[test]
    fn the_scale_of_the_text_written_is_taken_once_and_kept() {
        /// Two passes of the editor over the settings: how many laid the text out again.
        fn passes(
            session: &Session,
            seen: &mut u64,
            text: &mut Text,
            densities: &mut Densities,
        ) -> usize {
            (0..2)
                .filter(|_| take_text_settings(&session.settings, seen, text, densities))
                .count()
        }
        let (_turn, _host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        let Some(line) = crate::sample_data::Samples::text_size() else {
            panic!("the line of the size of the text");
        };
        let mut write = |session: &mut Session, words: Option<&str>| {
            crate::test_kit::write_setting(session, &mut link, "controls.text.scale", words)
        };
        let shown = |session: &Session| session.samples.value(line).cloned();
        let near = |text: &Text, scale: f32| (text.text_scale() - scale).abs() < 1e-6;
        let mut text = crate::test_kit::text(1.0);
        let mut densities = Densities::new();
        let mut seen = session.settings.text_version();
        assert_eq!(write(&mut session, Some("1.2")), Ok(()));
        assert_eq!(passes(&session, &mut seen, &mut text, &mut densities), 1);
        assert!(near(&text, 1.2), "{}", text.text_scale());
        assert_eq!(
            shown(&session),
            Some(crate::sample_data::Value::Number(f64::from(1.2_f32)))
        );
        assert_eq!(write(&mut session, Some("1.3")), Ok(()));
        assert_eq!(session.settings.text().scale, 1.3);
        assert_eq!(passes(&session, &mut seen, &mut text, &mut densities), 1);
        assert!(near(&text, 1.3), "{}", text.text_scale());
        assert!(write(&mut session, Some("9")).is_err());
        assert_eq!(passes(&session, &mut seen, &mut text, &mut densities), 0);
        assert!(near(&text, 1.3), "a value refused leaves the scale");
        assert_eq!(write(&mut session, None), Ok(()));
        assert_eq!(passes(&session, &mut seen, &mut text, &mut densities), 1);
        assert!(near(&text, 1.0), "{}", text.text_scale());
        assert!(!session.samples.changed(line), "the line at its default");
    }

    /// The window of settings made again by the editor, for its language as for the schema come,
    /// presses the line `--open` named before the schema came, by the one function the editor calls
    /// in both cases. Fault caught: a window made again that forgets the line, or a line pressed
    /// before its schema and lost.
    #[test]
    fn a_window_made_again_presses_the_line_named_before_the_schema() {
        let mut turn = crate::test_kit::host_turn();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let name = "editor.tooltip.host";
        let bounds = Rect::new(0, 0, 3000, 2000);
        let page = {
            let (settings, _link) = turn.settings();
            let (_host, session) = crate::test_kit::opened_on(settings, 0);
            let config = Config::open(&session, (Language::French, &look, &text), bounds, None);
            config.page_of(name)
        };
        let mut link = turn.link();
        let settings = crate::engine_settings::EngineSettings::of_host(turn.follows());
        let (_host, mut session) = crate::test_kit::opened_on(settings, 0);
        let mut config = Config::open(&session, (Language::French, &look, &text), bounds, page);
        let mut press = config.press_when_ready(name.to_owned(), (&text, &look), &session);
        assert_eq!(press.as_deref(), Some(name), "kept until the schema comes");
        // Made again for its language before the schema: still kept.
        config = remade_settings(
            config,
            &session,
            (Language::English, &look, &text),
            bounds,
            &mut press,
        );
        assert_eq!(press.as_deref(), Some(name), "still kept");
        session.settings.read_schema_now(&mut link);
        let _config = remade_settings(
            config,
            &session,
            (Language::French, &look, &text),
            bounds,
            &mut press,
        );
        assert_eq!(press, None, "pressed once the schema came");
    }
}
