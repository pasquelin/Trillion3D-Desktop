//! The command line of the editor: every value it runs with has a default here, and each one can
//! be changed by an argument (the editor does not go through the registry of settings).

use std::ffi::OsString;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use t3dd_controls::settings::TextValues;

use crate::labels::Language;
use crate::settings::{
    AtLaunch, EditorSettings, EngineHostSettings, FontSettings, HistorySettings, MeasureSettings,
    PresentSettings, ProjectSettings, ReadoutSettings, SceneFileSettings, WindowSizeSettings,
};
use t3dd_system_ui::{BandFill, FullScreenSettings};

/// The folder of the project the files show when `editor.project.path` names none: the sample of
/// the crate.
pub(crate) const SAMPLE_PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/sample-project");

impl CadenceRules {
    /// The rules the settings `measure` give (`editor.measure.*`).
    pub(crate) fn of(measure: &MeasureSettings) -> Self {
        Self {
            least_presented: measure.least_presented,
            most_idle_wakes: usize::try_from(measure.most_idle_wakes).unwrap_or(usize::MAX),
        }
    }
}

/// What a run measured by `--sweep` changes of the interface at every image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sweep {
    /// The pointer goes from the first row of the tree of the scene to the second, and back.
    Hover,
    /// A letter typed in the search of the tree of the scene, then taken away.
    Type,
}

/// What a measured run (`--spin`, `--sweep`, and the self-test in its build) holds the images it
/// asks to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CadenceRules {
    /// The share of the images asked that must be presented at least, between 0 and 1.
    pub(crate) least_presented: f64,
    /// The most turns of the loop in a row woken by its time without an image.
    pub(crate) most_idle_wakes: usize,
}

/// The help the editor prints for `--help`, up to the options of a build of the self-test, joined
/// at compile time: each setting it names is taken from the constant of its name, each default and
/// bound it says from the constant of its declaration, so that the help follows a default changed
/// (`001-socle-du-moteur-et-reglages/236-reglages-decision-058-le-nom-de-chaque-reglage-une-constante-une-le.md`, point 11 (d)). The share of `--least-presented` alone is
/// written: a fraction has no writing at compile time; a test holds it to its default (point 5 (k)).
const USAGE: &str = t3dd_base::joined_text!(
    "t3dd-editor: a window that shows the world of the engine in 3D, drawn by the engine under an
interface drawn on the processor.

Usage: t3dd-editor [options]

Options:
  --seconds <n>      close by itself after n seconds (exit code 0)
  --snapshot <path>  at the end, write the last image composed to <path> (BMP); the run ends
                     by --seconds (or the self-test, or a quit): without, it waits
  --width <points>   width of the window at its opening, in points (without it nor --height, the
                     window opens filling the screen, ",
    t3dd_base::decimal_text!(whole(WindowSizeSettings::WIDTH_DEFAULT)),
    " when made smaller)
  --height <points>  height of the window at its opening, in points (default ",
    t3dd_base::decimal_text!(whole(WindowSizeSettings::HEIGHT_DEFAULT)),
    ")
  --app-bundle <folder>  make « Trillion3D.app » in the folder (the program copied into it,
                     so that the system names it by its name, with the tool t3dd built
                     beside it, which connects an AI) and stop; open it from there
  --full-screen      open the window in the full screen of the system, as its green button
                     does (with --spin, --seconds or --snapshot: a measure at the size the
                     editor is used at)
  --font <path>      the TrueType font of the text (default: the sans-serif of the system;
                     a font that cannot be read leaves a small font of dots)
  --swarm <n>        boxes that move, besides the scene, at the opening (default ",
    t3dd_base::decimal_text!(EditorSettings::SWARM_DEFAULT),
    "; keys + and -
                     change them by ten times)
  --language <code>  the language of the window: fr, en, de, es, hi, id, it, ja, ko, pt, ru, tr,
                     vi, zh, ar, or system (default: the language of the system)
  --zoom <factor>    the zoom of the interface (default ",
    t3dd_base::decimal_text!(whole(EditorSettings::ZOOM_DEFAULT)),
    ")
  --project <path>   the folder of the project the files show (default: the sample beside the
                     editor)
  --scene <file>     the file of the scene opened at the launch, in the folder of the project
                     (default: the scene of example)
  --history <n>      the edits undo keeps (default ",
    t3dd_base::decimal_text!(HistorySettings::DEPTH_DEFAULT as u64),
    ")
  --icons <n>        the icons each of the two generations of the cache of icons holds (an icon
                     at each of its sides apart; the setting ",
    TextValues::CACHE_ICONS_NAME,
    ", default
                     ",
    t3dd_base::decimal_text!(TextValues::CACHE_ICONS_DEFAULT as u64),
    ", for the session)
  --icon-bytes <n>   the bytes of coverage each of those generations holds (the setting
                     ",
    TextValues::CACHE_ICON_BYTES_NAME,
    ", default ",
    t3dd_base::decimal_text!(TextValues::CACHE_ICON_BYTES_DEFAULT as u64),
    ", for the session)
  --camera <x,y,z,yaw,tilt>
                     place the camera of the view at the opening as the bar of the view writes it:
                     where it stands (metres) then its yaw and its tilt (degrees, looking down is
                     below zero); the values apart by commas with points (-6.6,4.78,-9.07,216,-21)
                     or by semicolons or spaces with either sign (-6,60;4,78;-9,07;216;-21), or the
                     bar's own words pasted; by the commands that restore and move the camera
                     (it turns around the target of the start, at the distance to the eye)
  --spin <radians>   turn the camera by that much at every image (a measure of the images while
                     the view moves; the end line gives the time of each part of an image)
  --sweep hover|type change a little of the interface at every image, as --spin turns the camera
                     (a measure of a change of the interface alone): hover, the pointer goes
                     from the first row of the tree of the scene to the second and back; type,
                     a letter typed in the search of the tree, then taken away
  --tab <path>       open the project of the folder in a tab beside the one of --project, once it
                     is served; given again, one more tab; the last one stays shown
  --returns <n>      with --tab, show each project open again in turn, n times in all, and say in
                     --events-log what each took (a measure of the tabs; 0: none); the run reads
                     and writes nothing of what you keep: recent projects, windows, copies
  --images-in-flight <n>
                     the images handed to the GPU at once, at most, for the session (the
                     setting ",
    PresentSettings::IMAGES_IN_FLIGHT_NAME,
    "; ",
    t3dd_base::decimal_text!(*PresentSettings::IMAGES_IN_FLIGHT_RANGE.start() as u64),
    " to ",
    t3dd_base::decimal_text!(*PresentSettings::IMAGES_IN_FLIGHT_RANGE.end() as u64),
    ", default ",
    t3dd_base::decimal_text!(PresentSettings::IMAGES_IN_FLIGHT_DEFAULT as u64),
    ")
  --least-presented <share>
                     the share, between 0 and 1, of the images a measured run (--spin,
                     --sweep) asks that must be presented at least (of those composed on the
                     screen; with --spin, of those the rate of the screen allows); fewer, and
                     the run fails (default 0.5)
  --most-idle-wakes <n>
                     the most turns of the loop in a row woken by its time without an image in
                     a measured run (--spin, --sweep); more, and the run fails (default ",
    t3dd_base::decimal_text!(MeasureSettings::MOST_IDLE_WAKES_DEFAULT as u64),
    ")
  --settings <page>  open the window of settings at the opening, on the page: general,
                     appearance, keys, project, quality, rendering, world, physics, audio,
                     debug, compiler, view, devices, shortcuts or mcp
  --open <line>      with --settings, press the control of the line of that name at the opening:
                     its list or its picker opens in a window of its own (general.theme…;
                     shortcut.held: the capture of the undo given the key of the pause;
                     shortcut.replaced: the second place of the undo given Backspace, taken
                     from removing);
                     without, press that control of the main window: view.add, view.light,
                     view.views, view.mode, view.speed, view.field, view.surface, view.grid, view.angle,
                     view.scale, palette.category, browser.order, project, properties.background, quality.<rank>, quality.scope, quality.mode, scene_tree.order,
                     generation.family, generation.operation, game_setup.view,
                     scene.view; status.jobs, status.activity (the flyout of that face of
                     the status bar); colour (the box nearest the eye chosen, the picker of its
                     colour opened: when the properties show it whole); welcome (the tab of the
                     scene closed), welcome.recent (the same, its recent documents in front)
                     or document.<place> (that recent document opened from the welcome: 1 a
                     material, 2 a script…); calibrator.<views> (the calibrator of the test
                     scenes, each view opened as its row of Tools › Debug does, apart by
                     commas: a test scene by its name, a test image by test-image@<backend>,
                     as calibrator.test-image@reference,test-image@metal)
  --window <name>    open a window of the editor at the opening: modules, new_document or
                     licences
  --panel <name>     open a panel at the opening (again for another): palette, scene_tree,
                     properties, files, log, generation, library, quality, game_setup, problems
                     or history
",
);

/// The help of the self-test, in a build of the self-test alone (the feature `self-test`): the
/// editor shipped neither knows nor names it.
#[cfg(feature = "self-test")]
const USAGE_SELF_TEST: &str =
    "  --self-test        resize, minimize, hide the window by itself, click the buttons, choose an
                     entity by the list and by the view, check every image, then close (exit
                     code 0 if every check passed); the mouse and keys of a person are ignored
                     meanwhile; a measured run, it is held to --least-presented and
                     --most-idle-wakes too
";

/// The rest of the help the editor prints for `--help`, joined at compile time as `USAGE` is.
const USAGE_END: &str = t3dd_base::joined_text!(
    "  --host-restart-factor <n>
                     how many times the stop of the host of the engine the editor waits for it to
                     end before it starts another on another project (the setting
                     ",
    EngineHostSettings::RESTART_WAIT_FACTOR_NAME,
    ", default ",
    t3dd_base::decimal_text!(EngineHostSettings::RESTART_WAIT_FACTOR_DEFAULT as u64),
    ")
  --host-stop-margin <ms>
                     what the editor waits at its close for the stop of the host of the engine,
                     besides its budget for the files of the person (the setting
                     ",
    EngineHostSettings::STOP_MARGIN_MS_NAME,
    ", default ",
    t3dd_base::decimal_text!(EngineHostSettings::STOP_MARGIN_MS_DEFAULT as u64),
    ")
  --host-wait <ms>   how long the editor waits at most for the host of the engine before its
                     first image (the setting ",
    EngineHostSettings::START_WAIT_MS_NAME,
    ", default ",
    t3dd_base::decimal_text!(EngineHostSettings::START_WAIT_MS_DEFAULT as u64),
    ");
                     past it, the editor opens on the defaults and its window of settings says why
  --readout-period <ms>
                     the period of the readout of the header (default ",
    t3dd_base::decimal_text!(whole(ReadoutSettings::PERIOD_MS_DEFAULT)),
    "): the window its
                     figures are smoothed over when a click on it asked so (by default each
                     figure is the last image's, no average); its memory is read again once a
                     period while images are drawn; a period after the last image of the
                     view, the memory alone
  --hold-head on|off in the full screen of the system, hold the head of the window whole: the
                     band of the menu bar kept free at the top, the header under it with the
                     three buttons of the window on its line, nothing coming down over it
                     (default on; off: the buttons and the bar of the system, as before)
  --reserve-menu-band on|off
                     in that full screen, keep the band of the menu bar free where the system
                     leaves none (default on)
  --hover-signs on|off
                     in that full screen, close and zoom show their signs while the pointer is
                     over the three buttons (default on)
  --band-fill black|header
                     what that band is painted with (default black)
  --exit-answer-wait <ms>
                     an exit from that full screen asked by a command is taken as under way for
                     that long while the window keeps the full screen, then sent again
                     (",
    FullScreenSettings::EXIT_ANSWER_WAIT_MS_NAME,
    "; ",
    t3dd_base::decimal_text!(*FullScreenSettings::EXIT_ANSWER_WAIT_MS_RANGE.start()),
    " to ",
    t3dd_base::decimal_text!(*FullScreenSettings::EXIT_ANSWER_WAIT_MS_RANGE.end()),
    ", default ",
    t3dd_base::decimal_text!(FullScreenSettings::EXIT_ANSWER_WAIT_MS_DEFAULT),
    ")
  --exit-resend-span <ms>
                     how long, after its first send, an exit the system did not take is sent
                     again (",
    FullScreenSettings::EXIT_RESEND_SPAN_MS_NAME,
    "; ",
    t3dd_base::decimal_text!(*FullScreenSettings::EXIT_RESEND_SPAN_MS_RANGE.start()),
    " to ",
    t3dd_base::decimal_text!(*FullScreenSettings::EXIT_RESEND_SPAN_MS_RANGE.end()),
    ", default ",
    t3dd_base::decimal_text!(FullScreenSettings::EXIT_RESEND_SPAN_MS_DEFAULT),
    ")
  --events-log <path>
                     write to <path> one line a fact, the milliseconds since the opening first:
                     each event a window gets from the system, each row of the bar of menus the
                     system gives back, each turn of the loop and what woke it, each command
                     called and its answer, each image drawn (why, how long), each window over
                     the content opened or closed
  --help             print this help

The window is laid out as the editor of the style: the header, the rails of icons that open and
close the panels, the palette on the left, the 3D view in the middle with its tools, the tree of the
scene and the properties on the right, the files (or the log of the commands) at the bottom, the
status bar. Every action is a command of the engine's registry.

In the 3D view, a click chooses the entity under the mouse; drag (or A, D, W, S) to turn the camera,
the wheel (or Z, X) brings it closer or farther, C puts it back. N makes a box, Delete removes the
one chosen, Escape chooses nothing, Cmd+Z undoes, Cmd+Shift+Z redoes, Cmd+Q closes. M takes the
tool that moves (a drag on an axis of the entity chosen moves it along that axis), V the tool that
chooses. K gives the entity chosen the next colour; + and - change the swarm ten times, P pauses
the world.",
);

/// The whole number a default of a float holds, for the help; a fraction is refused at compile
/// time, so that the help never says a default cut.
const fn whole(value: f64) -> u64 {
    // A cast of a float: exact when the check below holds, which the compiler proves.
    let whole = value as u64;
    assert!(
        whole as f64 == value,
        "a default the help writes whole holds no fraction"
    );
    whole
}

/// What the editor runs with.
#[derive(Debug, Clone)]
pub(crate) struct Options {
    /// Close by itself after that many seconds, if given.
    pub(crate) seconds: Option<f64>,
    /// Where to write the last image composed, at the end, if given.
    pub(crate) snapshot: Option<PathBuf>,
    /// The width of the window at its opening, in points.
    pub(crate) width_points: f64,
    /// The height of the window at its opening, in points.
    pub(crate) height_points: f64,
    /// Whether its width or its height was given: else it opens filling the screen.
    pub(crate) size_given: bool,
    /// Whether the command line gave its width or its height: what [`Options::adopt`] adds to the
    /// settings, never accumulated from one call to the next.
    size_on_the_line: bool,
    /// Whether the window opens in the full screen of the system.
    pub(crate) full_screen: bool,
    /// Whether the command line asked it (`--full-screen`).
    full_screen_on_the_line: bool,
    /// Whether to run the self-test (a build of the self-test alone).
    #[cfg(feature = "self-test")]
    pub(crate) self_test: bool,
    /// The boxes of the swarm at the opening.
    pub(crate) swarm: u64,
    /// The font of the text: the sans-serif of the system, asked by its generic family, without
    /// one.
    pub(crate) font: Option<PathBuf>,
    /// The language asked, if not the system's.
    pub(crate) language: Option<Language>,
    /// The zoom of the interface.
    pub(crate) zoom: f64,
    /// The folder of the project.
    pub(crate) project: PathBuf,
    /// The folders of the projects to open in tabs beside it, one after the other.
    pub(crate) tabs: Vec<PathBuf>,
    /// The returns to the tabs to measure, if the launch measures: it then neither reads nor
    /// writes what the person keeps.
    pub(crate) returns: Option<usize>,
    /// Whether the editor opens on no project: on the window of the projects.
    pub(crate) no_project: bool,
    /// Where the camera of the view stands at the opening (x, y, z in metres), its yaw and its
    /// tilt in degrees, as the bar of the view writes them, if asked.
    pub(crate) camera: Option<([f32; crate::numbers::AXES], f32, f32)>,
    /// A turn of the camera at every image, in radians, for a measure of the images while it
    /// turns.
    pub(crate) spin: Option<f64>,
    /// A change of the interface alone at every image, for a measure of such images.
    pub(crate) sweep: Option<Sweep>,
    /// The page the window of settings opens on at the opening, if it opens.
    pub(crate) settings: Option<crate::sample_data::PageId>,
    /// The line of the window of settings whose control is pressed at the opening, if one is.
    pub(crate) open: Option<String>,
    /// The window of the editor open at the opening, if one is.
    pub(crate) window: Option<crate::session::WindowKind>,
    /// The panels opened at the opening (each closes the others of its zone).
    pub(crate) panels: Vec<crate::session::PanelId>,
    /// Where the journal of the events is written, if it is.
    pub(crate) events_log: Option<PathBuf>,
    /// The period of the readout of the header, in milliseconds: how often its memory is read,
    /// and the longest time between two images that is not a pause.
    pub(crate) readout_period_ms: f64,
    /// The settings of the editor the command line gives, each by its name with its words,
    /// written for the session at the opening: the command line is one of their sources
    /// (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9).
    pub(crate) given: Vec<(&'static str, String)>,
    /// The folder of the project and the font the command line gave, as it gave them: a path of
    /// the system need not be words its setting holds whole.
    given_paths: (Option<PathBuf>, Option<PathBuf>),
    /// The scene the command line named and the project of the launch, once another opened.
    launch_scene: Option<(PathBuf, String)>,
}

/// What the command line asks.
#[derive(Debug)]
pub(crate) enum Parsed {
    /// Run with these options (read once, at the opening).
    Run(Box<Options>),
    /// Print the help and stop.
    Help,
    /// Make the bundle of the application in this folder and stop.
    Bundle(PathBuf),
}

/// The help text: the options of the self-test only in a build of it.
pub(crate) fn usage() -> String {
    let mut text = String::from(USAGE);
    #[cfg(feature = "self-test")]
    text.push_str(USAGE_SELF_TEST);
    text.push_str(USAGE_END);
    text
}

impl Options {
    /// Writes the setting `name` with `words` for the session, from the command line.
    fn give(&mut self, name: &'static str, words: impl std::fmt::Display) {
        self.given.push((name, words.to_string()));
    }

    /// The next host starts on `project`, whole: `editor.project.path` says it, and the scene the
    /// command line names opens in the project of the launch alone, gone back to comprised.
    pub(crate) fn open_project(&mut self, project: PathBuf) {
        const SCENE: &str = SceneFileSettings::OPEN_AT_START_NAME;
        let scene = self.given.iter().rfind(|(name, _)| *name == SCENE);
        if let Some((_, words)) = scene.cloned()
            && self.launch_scene.is_none()
        {
            let launch =
                std::path::absolute(&self.project).unwrap_or_else(|_| self.project.clone());
            self.launch_scene = Some((launch, words));
        }
        self.given
            .retain(|(name, _)| ![ProjectSettings::PATH_NAME, SCENE].contains(name));
        self.give(ProjectSettings::PATH_NAME, project.display());
        let scene = self.launch_scene.as_ref();
        if let Some((_, words)) = scene.filter(|(launch, _)| *launch == project) {
            let words = words.clone();
            self.give(SCENE, words);
        }
        self.project = project;
    }

    /// Takes the values of the settings of the editor the run reads at the opening from
    /// `settings`, where the command line wrote what it gave (`given`) for the session, over the
    /// file of the user, over the defaults.
    pub(crate) fn adopt(&mut self, settings: &crate::engine_settings::EngineSettings) {
        let followed = settings.followed();
        let size = followed.window_size.now();
        (self.width_points, self.height_points) = (size.width, size.height);
        self.size_given = self.size_on_the_line || !followed.window.now().open_maximized;
        let full_screen = followed.window.now().open_full_screen;
        self.full_screen = self.full_screen_on_the_line || full_screen && !self.size_on_the_line;
        self.readout_period_ms = followed.readout.now().period_ms;
        // A path the command line gave is kept as it gave it.
        let project = &followed.project.now().path;
        self.project = self.given_paths.0.clone().unwrap_or_else(|| {
            PathBuf::from(if project.is_empty() {
                SAMPLE_PROJECT
            } else {
                project
            })
        });
        let font = &followed.font.now().path;
        self.font = self
            .given_paths
            .1
            .clone()
            .or_else(|| (!font.is_empty()).then(|| PathBuf::from(font)));
        self.language = Language::from_code(&settings.editor().language);
        (self.zoom, self.swarm) = (settings.editor().zoom, settings.editor().swarm);
    }

    /// The folder of the project the host of the engine starts on: the one the command line gives,
    /// else the sample (`009-editeur`).
    pub(crate) fn launch_project(&self) -> PathBuf {
        self.given_paths
            .0
            .clone()
            .unwrap_or_else(|| PathBuf::from(SAMPLE_PROJECT))
    }

    /// Takes the values the run reads at the opening from `settings` ([`Self::adopt`]), the project
    /// kept as `project`: what a host started again on that project gives.
    pub(crate) fn adopt_keeping_project(
        &mut self,
        settings: &crate::engine_settings::EngineSettings,
        project: PathBuf,
    ) {
        self.adopt(settings);
        self.project = project;
    }

    /// Whether the editor opens on what a person left, or chooses: neither a run nobody follows, nor
    /// one told on its command line what to show, which keeps the project of example.
    fn opens_for_a_person(&self) -> bool {
        let told = self.given_paths.0.is_some()
            || self.launch_scene.is_some()
            || self.spin.is_some()
            || self.sweep.is_some()
            || self.returns.is_some()
            || self.settings.is_some()
            || self.open.is_some()
            || self.window.is_some()
            || self.camera.is_some();
        !self.unattended() && !told
    }

    /// What the editor opens on, by `rule` (`editor.project.at_launch`) and `path`
    /// (`editor.project.path`): the project opened last, which `last` gives when `path` names none, or
    /// no project. The host of an editor without a project starts on the one of example, then stops.
    pub(crate) fn opens_on(
        &mut self,
        (rule, path): (AtLaunch, &str),
        last: impl FnOnce() -> Option<PathBuf>,
    ) {
        if !self.opens_for_a_person() {
            return;
        }
        let project = match rule {
            AtLaunch::ProjectsWindow => None,
            AtLaunch::LastProject if path.is_empty() => last(),
            AtLaunch::LastProject => Some(PathBuf::from(path)),
        };
        self.no_project = project.is_none();
        self.project = project.unwrap_or_else(|| self.launch_project());
    }

    /// Whether the project of the editor is not the one its host was started on: the host is then
    /// started again on it, one project for both.
    pub(crate) fn host_project_differs(&self) -> bool {
        self.project != self.launch_project()
    }

    /// The number the command line gives the setting `name` of the host of the editor
    /// (`editor.engine_host.*`, read before the host answers), the last one given as the host reads
    /// its command line, else `default`, its declared default.
    fn given_number(&self, name: &str, default: u32) -> u32 {
        self.given
            .iter()
            .rfind(|(given, _)| *given == name)
            .and_then(|(_, words)| words.parse().ok())
            .unwrap_or(default)
    }

    /// The margin of the stop of the host of the engine, in milliseconds, as the command line gives
    /// it, else its declared default (`editor.engine_host.stop_margin_ms`): what bounds the end of
    /// a host before it answered; once it answered, the editor reads the margin the host holds.
    pub(crate) fn host_stop_margin_ms(&self) -> u32 {
        self.given_number(
            EngineHostSettings::STOP_MARGIN_MS_NAME,
            EngineHostSettings::STOP_MARGIN_MS_DEFAULT,
        )
    }

    /// How long the editor waits for the host of the engine (`editor.engine_host.start_wait_ms`).
    pub(crate) fn host_wait(&self) -> std::time::Duration {
        std::time::Duration::from_millis(u64::from(self.given_number(
            EngineHostSettings::START_WAIT_MS_NAME,
            EngineHostSettings::START_WAIT_MS_DEFAULT,
        )))
    }

    /// The font the command line gives, as it gave it: what the fonts are read with while the host
    /// of the engine starts.
    pub(crate) fn given_font(&self) -> Option<PathBuf> {
        self.given_paths.1.clone()
    }

    /// Whether the run is unattended (the self-test, a snapshot, a run of seconds): it then never
    /// takes the hand from the application the person works in. Only `--seconds` and the self-test
    /// end it by themselves; a snapshot is written at that end.
    pub(crate) fn unattended(&self) -> bool {
        self.self_testing() || self.snapshot.is_some() || self.seconds.is_some()
    }

    /// Whether the self-test runs.
    #[cfg(feature = "self-test")]
    pub(crate) fn self_testing(&self) -> bool {
        self.self_test
    }

    /// Whether the self-test runs: never, in a build without it.
    #[cfg(not(feature = "self-test"))]
    pub(crate) fn self_testing(&self) -> bool {
        false
    }
}

/// Reads the arguments (the program's name already taken off).
pub(crate) fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Parsed, String> {
    let mut options = Options {
        seconds: None,
        snapshot: None,
        width_points: WindowSizeSettings::WIDTH_DEFAULT,
        height_points: WindowSizeSettings::HEIGHT_DEFAULT,
        size_given: false,
        size_on_the_line: false,
        full_screen: false,
        full_screen_on_the_line: false,
        #[cfg(feature = "self-test")]
        self_test: false,
        swarm: EditorSettings::SWARM_DEFAULT,
        font: None,
        language: None,
        zoom: EditorSettings::ZOOM_DEFAULT,
        project: PathBuf::from(SAMPLE_PROJECT),
        tabs: Vec::new(),
        returns: None,
        no_project: false,
        camera: None,
        spin: None,
        sweep: None,
        settings: None,
        open: None,
        window: None,
        panels: Vec::new(),
        events_log: None,
        readout_period_ms: ReadoutSettings::PERIOD_MS_DEFAULT,
        given: Vec::new(),
        given_paths: (None, None),
        launch_scene: None,
    };
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let name = argument.to_string_lossy().into_owned();
        match name.as_str() {
            "--help" | "-h" => return Ok(Parsed::Help),
            #[cfg(feature = "self-test")]
            "--self-test" => options.self_test = true,
            "--full-screen" => {
                (options.full_screen, options.full_screen_on_the_line) = (true, true);
            }
            "--swarm" => {
                let boxes = within(&name, arguments.next(), &EditorSettings::SWARM_RANGE)?;
                options.give(EditorSettings::SWARM_NAME, boxes);
            }
            "--history" => {
                let depth = within(&name, arguments.next(), &HistorySettings::DEPTH_RANGE)?;
                options.give(HistorySettings::DEPTH_NAME, depth);
            }
            "--icons" => {
                let icons = within(&name, arguments.next(), &TextValues::CACHE_ICONS_RANGE)?;
                options.give(TextValues::CACHE_ICONS_NAME, icons);
            }
            "--icon-bytes" => {
                let bytes = within(&name, arguments.next(), &TextValues::CACHE_ICON_BYTES_RANGE)?;
                options.give(TextValues::CACHE_ICON_BYTES_NAME, bytes);
            }
            "--zoom" => {
                let zoom = within(&name, arguments.next(), &EditorSettings::ZOOM_RANGE)?;
                options.give(EditorSettings::ZOOM_NAME, zoom);
            }
            "--settings" => {
                let page = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a page"))?;
                let page = page.to_string_lossy();
                options.settings = Some(
                    crate::config::page_named(&page)
                        .ok_or_else(|| format!("{name}: no page {page}"))?,
                );
            }
            "--open" => {
                let line = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs the name of a line"))?;
                options.open = Some(line.to_string_lossy().into_owned());
            }
            "--window" => {
                let named = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a window"))?;
                let named = named.to_string_lossy();
                options.window = Some(
                    crate::editor_windows::named(&named)
                        .ok_or_else(|| format!("{name}: no window {named}"))?,
                );
            }
            "--panel" => {
                let named = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a panel"))?;
                let named = named.to_string_lossy();
                options.panels.push(
                    crate::session::PanelId::named(&named)
                        .ok_or_else(|| format!("{name}: no panel {named}"))?,
                );
            }
            "--spin" => options.spin = Some(positive(&name, arguments.next())?),
            "--sweep" => {
                let what = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs hover or type"))?;
                options.sweep = Some(match what.to_string_lossy().as_ref() {
                    "hover" => Sweep::Hover,
                    "type" => Sweep::Type,
                    other => return Err(format!("{name}: hover or type, not {other}")),
                });
            }
            "--images-in-flight" => {
                let range = PresentSettings::IMAGES_IN_FLIGHT_RANGE;
                let images = within(&name, arguments.next(), &range)?;
                options.give(PresentSettings::IMAGES_IN_FLIGHT_NAME, images);
            }
            "--camera" => {
                let text = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs x,y,z,yaw,tilt"))?;
                options.camera = Some(camera_placed(&text.to_string_lossy()).ok_or_else(|| {
                    format!(
                        "{name} needs five numbers, x,y,z,yaw,tilt (commas with points, or \
                         semicolons with either sign), not {}",
                        text.to_string_lossy()
                    )
                })?);
            }
            "--least-presented" => {
                let range = MeasureSettings::LEAST_PRESENTED_RANGE;
                let share = within(&name, arguments.next(), &range)?;
                options.give(MeasureSettings::LEAST_PRESENTED_NAME, share);
            }
            "--most-idle-wakes" => {
                let range = MeasureSettings::MOST_IDLE_WAKES_RANGE;
                let wakes = within(&name, arguments.next(), &range)?;
                options.give(MeasureSettings::MOST_IDLE_WAKES_NAME, wakes);
            }
            "--language" => {
                let code = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a code"))?;
                let code = code.to_string_lossy();
                // « system »: the language of the system, the setting left empty.
                let code = match code.as_ref() {
                    "system" => "",
                    other => Language::from_code(other)
                        .map(Language::code)
                        .ok_or_else(|| format!("{name}: no language {other}"))?,
                };
                options.give(EditorSettings::LANGUAGE_NAME, code);
            }
            "--project" => {
                let path = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a path"))?;
                options.give(ProjectSettings::PATH_NAME, path.to_string_lossy());
                options.given_paths.0 = Some(PathBuf::from(path));
            }
            "--tab" => {
                let path = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a path"))?;
                options.tabs.push(PathBuf::from(path));
            }
            "--returns" => {
                options.returns = Some(within(&name, arguments.next(), &(0..=usize::MAX))?);
            }
            "--scene" => {
                let file = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a file"))?;
                options.give(
                    SceneFileSettings::OPEN_AT_START_NAME,
                    file.to_string_lossy(),
                );
            }
            "--seconds" => options.seconds = Some(positive(&name, arguments.next())?),
            "--width" => {
                let range = WindowSizeSettings::WIDTH_RANGE;
                let width = within(&name, arguments.next(), &range)?;
                options.size_given = true;
                options.size_on_the_line = true;
                options.give(WindowSizeSettings::WIDTH_NAME, width);
            }
            "--height" => {
                let range = WindowSizeSettings::HEIGHT_RANGE;
                let height = within(&name, arguments.next(), &range)?;
                options.size_given = true;
                options.size_on_the_line = true;
                options.give(WindowSizeSettings::HEIGHT_NAME, height);
            }
            "--font" => {
                let path = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a path"))?;
                options.give(FontSettings::PATH_NAME, path.to_string_lossy());
                options.given_paths.1 = Some(PathBuf::from(path));
            }
            "--snapshot" => {
                let path = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a path"))?;
                options.snapshot = Some(PathBuf::from(path));
            }
            "--app-bundle" => {
                let path = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a path"))?;
                return Ok(Parsed::Bundle(PathBuf::from(path)));
            }
            "--host-restart-factor" => {
                let range = EngineHostSettings::RESTART_WAIT_FACTOR_RANGE;
                let factor = within(&name, arguments.next(), &range)?;
                options.give(EngineHostSettings::RESTART_WAIT_FACTOR_NAME, factor);
            }
            "--host-stop-margin" => {
                let range = EngineHostSettings::STOP_MARGIN_MS_RANGE;
                let margin = within(&name, arguments.next(), &range)?;
                options.give(EngineHostSettings::STOP_MARGIN_MS_NAME, margin);
            }
            "--host-wait" => {
                let range = EngineHostSettings::START_WAIT_MS_RANGE;
                let wait = within(&name, arguments.next(), &range)?;
                options.give(EngineHostSettings::START_WAIT_MS_NAME, wait);
            }
            "--readout-period" => {
                let range = ReadoutSettings::PERIOD_MS_RANGE;
                let period = within(&name, arguments.next(), &range)?;
                options.give(ReadoutSettings::PERIOD_MS_NAME, period);
            }
            "--hold-head" => {
                let on = on_off(&name, arguments.next())?;
                options.give(FullScreenSettings::HOLD_HEAD_NAME, on);
            }
            "--reserve-menu-band" => {
                let on = on_off(&name, arguments.next())?;
                options.give(FullScreenSettings::RESERVE_MENU_BAND_NAME, on);
            }
            "--hover-signs" => {
                let on = on_off(&name, arguments.next())?;
                options.give(FullScreenSettings::HOVER_SIGNS_NAME, on);
            }
            "--band-fill" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs black or header"))?;
                let value = value.to_string_lossy();
                // Given by its name, as the host reads a choice.
                let named = [BandFill::Black, BandFill::Header]
                    .map(BandFill::name)
                    .into_iter()
                    .find(|named| *named == value)
                    .ok_or_else(|| format!("{name} needs black or header, not {value}"))?;
                options.give(FullScreenSettings::BAND_FILL_NAME, named);
            }
            "--exit-answer-wait" => {
                let range = FullScreenSettings::EXIT_ANSWER_WAIT_MS_RANGE;
                let wait = within(&name, arguments.next(), &range)?;
                options.give(FullScreenSettings::EXIT_ANSWER_WAIT_MS_NAME, wait);
            }
            "--exit-resend-span" => {
                let range = FullScreenSettings::EXIT_RESEND_SPAN_MS_RANGE;
                let span = within(&name, arguments.next(), &range)?;
                options.give(FullScreenSettings::EXIT_RESEND_SPAN_MS_NAME, span);
            }
            "--events-log" => {
                let path = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a path"))?;
                options.events_log = Some(PathBuf::from(path));
            }
            _ => return Err(format!("unknown argument: {name} (see --help)")),
        }
    }
    // One measure at a time: a turn of the camera at every image, or a change of the interface.
    if options.spin.is_some() && options.sweep.is_some() {
        return Err("--spin and --sweep measure one thing each: give one of them".to_owned());
    }
    if options.tabs.is_empty() && options.returns.is_some_and(|returns| returns > 0) {
        return Err("--returns goes back to tabs: give --tab".to_owned());
    }
    Ok(Parsed::Run(Box::new(options)))
}

/// The value of `name`, within the bounds `range` of the setting it writes; refused with them
/// said.
fn within<T>(name: &str, value: Option<OsString>, range: &RangeInclusive<T>) -> Result<T, String>
where
    T: std::str::FromStr + PartialOrd + std::fmt::Display,
{
    let value = value.ok_or_else(|| format!("{name} needs a value"))?;
    let text = value.to_string_lossy();
    match text.parse::<T>() {
        Ok(read) if range.contains(&read) => Ok(read),
        _ => Err(format!(
            "{name} needs a value from {} to {}, not {text}",
            range.start(),
            range.end()
        )),
    }
}

/// The value of `name`: a finite number above zero.
fn positive(name: &str, value: Option<OsString>) -> Result<f64, String> {
    let value = value.ok_or_else(|| format!("{name} needs a number"))?;
    let text = value.to_string_lossy();
    match text.parse::<f64>() {
        Ok(number) if number.is_finite() && number > 0.0 => Ok(number),
        _ => Err(format!("{name} needs a number above zero, not {text}")),
    }
}

/// Fixed (format): the values a place of the camera holds: x, y, z, the yaw, the tilt.
const CAMERA_VALUES: usize = 5;

/// A place of the camera as `--camera` takes it: five numbers, x, y, z (metres), the yaw and the
/// tilt (degrees). Apart by commas when the numbers write their decimals with points; else apart
/// by semicolons, spaces or anything but a digit, a sign or a decimal sign (the bar of the view's
/// own words: « X -6,60 · Y 4,78 · Z -9,07 m · Lacet 216° · Tangage -21° »), each number with a
/// point or a comma. None when it does not hold five numbers.
fn camera_placed(text: &str) -> Option<([f32; crate::numbers::AXES], f32, f32)> {
    let number = |part: &str| {
        part.replace(',', ".")
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
    };
    let apart_by_commas = !text.contains(|sign: char| sign == ';' || sign.is_whitespace())
        && text.matches(',').count() + 1 == CAMERA_VALUES;
    let mut values = [0.0_f32; CAMERA_VALUES];
    let mut count = 0;
    let keeps = |sign: char| sign.is_ascii_digit() || matches!(sign, '-' | '+' | '.' | ',');
    let parts: Box<dyn Iterator<Item = &str>> = if apart_by_commas {
        Box::new(text.split(','))
    } else {
        Box::new(
            text.split(|sign: char| !keeps(sign))
                .filter(|part| part.chars().any(|sign| sign.is_ascii_digit())),
        )
    };
    for part in parts {
        *values.get_mut(count)? = number(part)?;
        count += 1;
    }
    let [x, y, z, yaw, tilt] = values;
    (count == CAMERA_VALUES).then_some(([x, y, z], yaw, tilt))
}

/// The value of `name`: on or off.
fn on_off(name: &str, value: Option<OsString>) -> Result<bool, String> {
    let value = value.ok_or_else(|| format!("{name} needs on or off"))?;
    match value.to_string_lossy().as_ref() {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(format!("{name} needs on or off, not {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::Fnv;

    /// The next host starts on the project opened: its path in place of the one of the launch, and
    /// the scene of the launch asked in its own project alone, tried again comprised. Fault posed:
    /// the values of the launch given to every host → the scene of a project asked in another.
    #[test]
    fn the_scene_of_the_launch_opens_in_no_other_project() {
        let line = ["--project", "/work/Castle", "--scene", "Hall"].map(OsString::from);
        let Ok(Parsed::Run(mut options)) = parse(line) else {
            panic!("the arguments are read");
        };
        options.project = PathBuf::from("/work/Castle");
        let given = |options: &Options, name: &str| {
            let mut found = options.given.iter().filter(|(given, _)| *given == name);
            let value = found.next().map(|(_, words)| words.clone());
            assert!(found.next().is_none(), "{name} once");
            value
        };
        let (path, scene) = (
            ProjectSettings::PATH_NAME,
            SceneFileSettings::OPEN_AT_START_NAME,
        );
        options.open_project(PathBuf::from("/work/Castle"));
        assert_eq!(given(&options, scene).as_deref(), Some("Hall"));
        options.open_project(PathBuf::from("/work/Forest"));
        assert_eq!(given(&options, path).as_deref(), Some("/work/Forest"));
        assert_eq!(given(&options, scene), None);
        options.open_project(PathBuf::from("/work/Castle"));
        assert_eq!(given(&options, scene).as_deref(), Some("Hall"), "back");
    }

    #[test]
    fn the_help_joined_from_the_declarations_is_the_help_written_before() {
        // The bytes of the help as written, the build of the self-test naming it, the editor
        // shipped not (`009-editeur`): its length and their hash, so that
        // the text is not written twice. A default changed changes the help, and this test with it.
        #[cfg(not(feature = "self-test"))]
        const LEN_BEFORE: usize = 11_019;
        #[cfg(not(feature = "self-test"))]
        const HASH_BEFORE: u64 = 14_021_802_117_854_223_777;
        #[cfg(feature = "self-test")]
        const LEN_BEFORE: usize = 11_429;
        #[cfg(feature = "self-test")]
        const HASH_BEFORE: u64 = 14_717_106_954_564_842_743;
        let hash = Fnv::start().bytes(usage().as_bytes()).value();
        assert_eq!((usage().len(), hash), (LEN_BEFORE, HASH_BEFORE));
        // The share of `--least-presented`, the one default the help writes, is its default.
        let share = format!("(default {})", MeasureSettings::LEAST_PRESENTED_DEFAULT);
        assert!(usage().contains(&share), "{share}");
        // Fault caught: `--snapshot` alone, read as a run that ends by itself, waits forever; its
        // help says what ends the run.
        let help = usage();
        let snapshot = help
            .split("--snapshot <path>")
            .nth(1)
            .and_then(|rest| rest.split("\n  --").next())
            .unwrap_or_default();
        assert!(snapshot.contains("--seconds"), "{snapshot}");
    }

    #[test]
    fn a_place_of_the_camera_is_read_as_the_bar_of_the_view_writes_it() {
        let asked = ([-6.6, 4.78, -9.07], 216.0, -21.0);
        for line in [
            "--camera -6.6,4.78,-9.07,216,-21",
            "--camera -6,60;4,78;-9,07;216;-21",
        ] {
            let Ok(Parsed::Run(options)) = parse(words(line)) else {
                panic!("{line}");
            };
            assert_eq!(options.camera, Some(asked), "{line}");
        }
        // The bar's own words, pasted as one argument.
        let bar = "X -6,60 · Y 4,78 · Z -9,07 m   Lacet 216° · Tangage -21°";
        let Ok(Parsed::Run(options)) = parse([OsString::from("--camera"), OsString::from(bar)])
        else {
            panic!("{bar}");
        };
        assert_eq!(options.camera, Some(asked));
        // Decimal commas apart by commas cannot be read: refused, as four numbers are.
        assert!(parse(words("--camera -6,60,4,78,-9,07,216,-21")).is_err());
        assert!(parse(words("--camera 1,2,3,4")).is_err());
        let Ok(Parsed::Run(options)) = parse(words("")) else {
            panic!("the defaults");
        };
        assert_eq!(options.camera, None);
    }

    /// The options of `line` as a run takes them: read, its settings written for the session, then
    /// taken back from the registry, the one writer of the values of the settings.
    fn opened(line: &str) -> Options {
        crate::test_kit::run_options(words(line))
    }

    /// The written value of `setting` the command line `line` gives, if it gives one.
    fn given(line: &str, setting: &str) -> Option<String> {
        let Ok(Parsed::Run(options)) = parse(words(line)) else {
            panic!("{line} is read");
        };
        options
            .given
            .iter()
            .find(|(name, _)| *name == setting)
            .map(|(_, words)| words.clone())
    }

    #[test]
    fn the_bounds_of_the_cache_of_icons_are_read_within_those_their_settings_declare() {
        let (icons, bytes) = (
            TextValues::CACHE_ICONS_RANGE,
            TextValues::CACHE_ICON_BYTES_RANGE,
        );
        // Written for the session with the other settings the command line gives (finding 20).
        let edges = format!("--icons {} --icon-bytes {}", icons.start(), bytes.end());
        assert_eq!(
            given(&edges, TextValues::CACHE_ICONS_NAME),
            Some(icons.start().to_string())
        );
        let Ok(Parsed::Run(options)) = parse(words(&edges)) else {
            panic!("{edges} is read");
        };
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let (settings, _link) = crate::app::open_settings(&options, &folder.facts());
        assert_eq!(settings.text().cache_icons, *icons.start());
        // Past the bounds: refused, the bounds said, rather than an editor that does not open.
        for (asked, bounds) in [
            (format!("--icons {}", icons.start() - 1), &icons),
            (format!("--icon-bytes {}", bytes.start() - 1), &bytes),
            ("--icon-bytes 4096".to_owned(), &bytes),
            ("--icons 0".to_owned(), &icons),
        ] {
            let Err(said) = parse(words(&asked)) else {
                panic!("{asked} is refused");
            };
            let named = format!("from {} to {}", bounds.start(), bounds.end());
            assert!(said.contains(&named), "{said}");
        }
        assert!(parse(words("--history 1.5")).is_err());
    }

    /// A value its setting refuses is refused by the command line, its bounds said, never by an
    /// editor that does not open (finding 18); « system » leaves the language empty (finding 23).
    #[test]
    fn a_value_past_the_bounds_of_its_setting_is_refused_by_the_command_line() {
        for asked in [
            "--height 480",
            "--zoom 9",
            "--readout-period 20",
            "--history 0",
            "--width 100",
        ] {
            let Err(said) = parse(words(asked)) else {
                panic!("{asked} is refused");
            };
            assert!(said.contains("from "), "{asked}: {said}");
        }
        assert_eq!(
            given("--language system", EditorSettings::LANGUAGE_NAME),
            Some(String::new())
        );
        assert_eq!(opened("--language system").language, None);
    }

    /// A path the command line gives is kept as given, the words of its setting aside (finding
    /// 19).
    #[cfg(unix)]
    #[test]
    fn a_path_of_the_command_line_is_kept_whole() {
        use std::os::unix::ffi::OsStringExt;
        let odd = OsString::from_vec(b"/tmp/a\xffb".to_vec());
        let options = crate::test_kit::run_options([OsString::from("--project"), odd.clone()]);
        assert_eq!(options.project, PathBuf::from(odd));
    }

    #[test]
    fn the_head_in_full_screen_is_a_setting_and_each_of_its_arguments_writes_its_own() {
        assert_eq!(given("", FullScreenSettings::HOLD_HEAD_NAME), None);
        let line = "--hold-head off --reserve-menu-band off --hover-signs off --band-fill header \
                    --exit-answer-wait 250 --exit-resend-span 0";
        for (setting, words) in [
            (FullScreenSettings::HOLD_HEAD_NAME, "false"),
            (FullScreenSettings::RESERVE_MENU_BAND_NAME, "false"),
            (FullScreenSettings::HOVER_SIGNS_NAME, "false"),
            (FullScreenSettings::BAND_FILL_NAME, "header"),
            (FullScreenSettings::EXIT_ANSWER_WAIT_MS_NAME, "250"),
            (FullScreenSettings::EXIT_RESEND_SPAN_MS_NAME, "0"),
        ] {
            assert_eq!(given(line, setting).as_deref(), Some(words), "{setting}");
        }
        assert!(parse(words("--hold-head yes")).is_err());
        assert!(parse(words("--band-fill grey")).is_err());
        // The bounds of the exit, both included.
        assert!(parse(words("--exit-answer-wait 100 --exit-resend-span 10000")).is_ok());
        assert!(parse(words("--exit-answer-wait 99")).is_err());
        assert!(parse(words("--exit-answer-wait 5001")).is_err());
        assert!(parse(words("--exit-resend-span 10001")).is_err());
        assert!(parse(words("--exit-resend-span -1")).is_err());
    }

    fn words(line: &str) -> Vec<OsString> {
        line.split_whitespace().map(OsString::from).collect()
    }

    /// The tabs to open are kept in their order, and returns are refused without one. Fault posed:
    /// the last folder alone kept, returns counted without a tab to go back to.
    #[test]
    fn the_tabs_to_open_are_kept_in_order_and_returns_need_one() {
        let Ok(Parsed::Run(options)) = parse(words("--tab /work/B --tab /work/C --returns 4"))
        else {
            panic!("the tabs are read");
        };
        assert_eq!(options.tabs, ["/work/B", "/work/C"].map(PathBuf::from));
        assert_eq!(options.returns, Some(4));
        assert!(!options.opens_for_a_person(), "a measure");
        assert!(parse(words("--returns 4")).is_err(), "no tab to go back to");
        assert!(parse(words("--returns 0")).is_ok(), "one project alone");
        assert!(parse(words("--tab")).is_err() && parse(words("--returns many")).is_err());
        assert!(usage().contains("--tab") && usage().contains("--returns"));
    }

    #[test]
    fn the_rules_of_a_measured_run_are_read_and_a_share_is_at_most_one() {
        let line = "--least-presented 0.8 --most-idle-wakes 20";
        assert_eq!(
            given(line, MeasureSettings::LEAST_PRESENTED_NAME).as_deref(),
            Some("0.8")
        );
        assert_eq!(
            given(line, MeasureSettings::MOST_IDLE_WAKES_NAME).as_deref(),
            Some("20")
        );
        assert!(parse(words("--least-presented 1.5")).is_err());
        assert!(parse(words("--most-idle-wakes 0")).is_err());
    }

    #[test]
    fn the_full_screen_is_asked_by_its_option_and_goes_with_a_measure() {
        let Ok(Parsed::Run(options)) = parse(words("")) else {
            panic!("no argument runs with the defaults");
        };
        assert!(!options.full_screen, "a window, by default");
        let Ok(Parsed::Run(options)) = parse(words(
            "--full-screen --spin 0.01 --seconds 10 --snapshot out.bmp",
        )) else {
            panic!("the full screen goes with a measure");
        };
        assert!(options.full_screen);
        assert_eq!(options.spin, Some(0.01));
        assert_eq!(options.seconds, Some(10.0));
        assert!(usage().contains("--full-screen"), "the help says it");
    }

    /// The full screen is asked by its setting too (`editor.window.open_full_screen`), except when
    /// the command line gives a size. Fault to see failing: the setting read by nobody.
    #[test]
    fn the_full_screen_of_the_setting_opens_the_window_in_it_unless_a_size_is_given() {
        let settings = crate::engine_settings::EngineSettings::without_host_given(
            String::new(),
            &[(
                crate::settings::WindowSettings::OPEN_FULL_SCREEN_NAME,
                "true".to_owned(),
            )],
        );
        for (line, asked) in [("", true), ("--width 900 --height 700", false)] {
            let Ok(Parsed::Run(options)) = parse(words(line)) else {
                panic!("« {line} » is read");
            };
            let mut options = *options;
            options.adopt(&settings);
            assert_eq!(options.full_screen, asked, "« {line} »");
        }
        // The values of a host started again are the last read: the setting off there opens a
        // window, unless the command line asks the full screen. Fault to see failing: the first
        // « on » kept for good.
        let off = crate::engine_settings::EngineSettings::without_host_given(String::new(), &[]);
        for (line, asked) in [("", false), ("--full-screen", true)] {
            let Ok(Parsed::Run(options)) = parse(words(line)) else {
                panic!("« {line} » is read");
            };
            let mut options = *options;
            options.adopt(&settings);
            options.adopt(&off);
            assert_eq!(options.full_screen, asked, "« {line} », then off");
        }
    }

    /// A measure of a change of the interface alone: what changes at every image, and the images
    /// in flight it runs with, written for the session; anything else refused.
    #[test]
    fn a_sweep_names_what_changes_and_the_images_in_flight_are_given_for_the_session() {
        let Ok(Parsed::Run(options)) = parse(words(
            "--full-screen --sweep type --images-in-flight 2 --seconds 10",
        )) else {
            panic!("a sweep goes with a measure");
        };
        assert_eq!(options.sweep, Some(Sweep::Type));
        assert!(
            options
                .given
                .contains(&(PresentSettings::IMAGES_IN_FLIGHT_NAME, "2".to_owned()))
        );
        assert!(parse(words("--sweep drag")).is_err());
        assert!(
            parse(words("--sweep hover --spin 0.01")).is_err(),
            "one measure at a time"
        );
        assert!(parse(words("--images-in-flight 9")).is_err());
        assert!(usage().contains("--sweep") && usage().contains("--images-in-flight"));
    }

    /// The command line writes the settings of the editor it gives for the session, and the run
    /// takes them back from the registry, its one writer.
    #[test]
    fn the_command_line_is_one_source_of_the_settings_of_the_editor() {
        let line = "--history 9 --width 800 --language fr --readout-period 500 --most-idle-wakes 7";
        let Ok(Parsed::Run(options)) = parse(words(line)) else {
            panic!("the arguments are read");
        };
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let (settings, link) = crate::app::open_settings(&options, &folder.facts());
        drop(link);
        drop(turn);
        let followed = settings.followed();
        assert_eq!(followed.history.now().depth, 9);
        assert_eq!(followed.window_size.now().width, 800.0);
        assert_eq!(settings.editor().language, "fr");
        assert_eq!(followed.readout.now().period_ms, 500.0);
        assert_eq!(followed.measure.now().most_idle_wakes, 7);
        let options = opened(line);
        assert_eq!(
            (options.width_points, options.readout_period_ms),
            (800.0, 500.0)
        );
        assert_eq!(options.language, Language::from_code("fr"));
        assert!(options.size_given);
    }

    #[test]
    fn defaults_and_values_are_read() {
        let options = opened("");
        assert_eq!(options.seconds, None);
        assert_eq!(options.width_points, WindowSizeSettings::WIDTH_DEFAULT);
        let options = opened("--seconds 5 --snapshot out.bmp --width 640");
        assert_eq!(options.seconds, Some(5.0));
        assert_eq!(options.snapshot, Some(PathBuf::from("out.bmp")));
        assert_eq!(options.width_points, 640.0);
        assert!(
            parse(words("--pattern card")).is_err(),
            "no pattern but the 3D view"
        );
        assert_eq!(
            options.swarm,
            crate::settings::EditorSettings::SWARM_DEFAULT
        );
        let options = opened("--swarm 40000 --language fr --zoom 0.8");
        assert_eq!(options.swarm, 40_000);
        assert_eq!(options.language, Some(Language::French));
        assert!(parse(words("--menus window")).is_err());
        assert_eq!(options.zoom, 0.8);
        assert!(parse(words("--swarm 1.5")).is_err());
        assert!(parse(words("--language xx")).is_err());
    }

    #[test]
    fn wrong_arguments_are_refused() {
        assert!(parse(words("--seconds")).is_err());
        assert!(parse(words("--seconds -1")).is_err());
        assert!(parse(words("--seconds nan")).is_err());
        assert!(parse(words("--frobnicate")).is_err());
        assert!(matches!(parse(words("--help")), Ok(Parsed::Help)));
    }

    /// The self-test is known, and named by the help, in a build of it alone. Fault caught: its
    /// option read, or its help printed, by the editor shipped.
    #[test]
    fn the_self_test_is_known_only_in_a_build_of_it() {
        let named = usage().contains("--self-test");
        let parsed = parse(words("--self-test"));
        #[cfg(feature = "self-test")]
        {
            assert!(named, "the help of a build of the self-test names it");
            assert!(matches!(&parsed, Ok(Parsed::Run(options)) if options.self_test));
        }
        #[cfg(not(feature = "self-test"))]
        {
            assert!(
                !named,
                "the help of the editor shipped never names the self-test"
            );
            assert!(parsed.is_err(), "the editor shipped refuses --self-test");
        }
    }

    /// Without a host of the engine (its project is no folder), what the command line gives holds
    /// all the same: the size, the language, the history, the zoom. Fault caught: an editor
    /// without a host that forgets its command line.
    #[test]
    fn without_a_host_the_command_line_holds() {
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let missing = folder.project().join("no-such-folder");
        let mut arguments = vec![OsString::from("--project"), missing.into_os_string()];
        arguments.extend(words(
            "--width 900 --height 700 --language fr --history 9 --zoom 1.5",
        ));
        let options = match parse(arguments) {
            Ok(Parsed::Run(options)) => options,
            other => panic!("the arguments are read: {other:?}"),
        };
        let mut options = *options;
        let (settings, link) = crate::app::open_settings(&options, &folder.facts());
        assert!(link.is_none() && settings.absent().is_some(), "no host");
        assert_eq!(settings.followed().history.now().depth, 9);
        options.adopt(&settings);
        assert_eq!(
            (options.width_points, options.height_points),
            (900.0, 700.0)
        );
        assert_eq!(options.language, Language::from_code("fr"));
        assert_eq!(options.zoom, 1.5);
    }

    /// One project for the editor and for its host: the one the command line gives, else
    /// `editor.project.path`, else the sample; a host started on another one is started again
    /// on it. Fault caught: an editor that shows one project while its host reads another.
    #[test]
    fn the_editor_and_its_host_open_one_project() {
        let Ok(Parsed::Run(options)) = parse(words("")) else {
            panic!("no argument");
        };
        let mut options = *options;
        let elsewhere = "/a/project/elsewhere";
        let settings = crate::engine_settings::EngineSettings::without_host_given(
            String::new(),
            &[(ProjectSettings::PATH_NAME, elsewhere.to_owned())],
        );
        options.adopt(&settings);
        assert_eq!(options.project, PathBuf::from(elsewhere));
        assert!(
            options.host_project_differs(),
            "the host starts again on it"
        );
        let Ok(Parsed::Run(given)) = parse(words("--project /given")) else {
            panic!("--project is read");
        };
        let mut given = *given;
        given.adopt(&settings);
        assert_eq!(given.project, PathBuf::from("/given"));
        assert!(!given.host_project_differs(), "the command line wins");
    }

    /// The editor opens on the project of the setting, else on the one opened last, else on none; a run
    /// told what to show, or that nobody follows, keeps the project of example. Faults caught: the
    /// project of example opened by itself; a self-test stopped on a window nobody closes.
    #[test]
    fn the_editor_opens_on_the_last_project_or_on_none() {
        let opened = |line: &str, rule: AtLaunch, path: &str, last: Option<&str>| {
            let Ok(Parsed::Run(options)) = parse(words(line)) else {
                panic!("{line} is read");
            };
            let mut options = *options;
            options.opens_on((rule, path), || last.map(PathBuf::from));
            (options.no_project, options.project)
        };
        let (last, window) = (AtLaunch::LastProject, AtLaunch::ProjectsWindow);
        let example = PathBuf::from(SAMPLE_PROJECT);
        let of = |folder: &str| (false, PathBuf::from(folder));
        assert_eq!(opened("", last, "/set", Some("/last")), of("/set"));
        assert_eq!(opened("", last, "", Some("/last")), of("/last"));
        assert_eq!(opened("", last, "", None), (true, example.clone()));
        assert_eq!(opened("", window, "/set", Some("/last")), (true, example));
        // The folder given is a setting of its own, taken with the host: only the rule is read here.
        assert!(!opened("--project /given", window, "", None).0);
        for told in ["--seconds 1", "--spin 0.1", "--window modules"] {
            assert_eq!(opened(told, last, "", None), of(SAMPLE_PROJECT), "{told}");
        }
    }

    /// A host started again on the project kept gives the values the editor opens with: its size,
    /// its language, its zoom come from that host, the project stays the one kept. Fault caught: a
    /// second host whose values the editor never takes.
    #[test]
    fn a_host_started_again_gives_its_values_and_keeps_the_project() {
        let Ok(Parsed::Run(options)) = parse(words("")) else {
            panic!("no argument");
        };
        let mut options = *options;
        let kept = PathBuf::from("/a/project/kept");
        let first = crate::engine_settings::EngineSettings::without_host_given(
            String::new(),
            &[(ProjectSettings::PATH_NAME, kept.display().to_string())],
        );
        options.adopt(&first);
        let second = crate::engine_settings::EngineSettings::without_host_given(
            String::new(),
            &[
                (ProjectSettings::PATH_NAME, "/another".to_owned()),
                (WindowSizeSettings::WIDTH_NAME, "1000".to_owned()),
                (EditorSettings::ZOOM_NAME, "2".to_owned()),
                (EditorSettings::LANGUAGE_NAME, "de".to_owned()),
            ],
        );
        options.adopt_keeping_project(&second, kept.clone());
        assert_eq!(options.project, kept);
        assert_eq!(options.width_points, 1000.0);
        assert_eq!(options.zoom, 2.0);
        assert_eq!(options.language, Language::from_code("de"));
    }
}
