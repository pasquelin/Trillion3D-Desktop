//! The command line of the preview: every value it runs with has a default here, and each one can
//! be changed by an argument (the preview does not go through the registry of settings).

use std::ffi::OsString;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use t3dd_controls::settings::TextValues;

use crate::labels::Language;
use crate::settings::{MeasureSettings, ReadoutSettings, WindowSizeSettings};

/// The folder of the project the files show when `editor.project.path` names none: the sample of
/// the crate.
const SAMPLE_PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/sample-project");

/// What a measured run (the self-test, `--spin`) holds the images it asks to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CadenceRules {
    /// The share of the images asked that must be presented at least, between 0 and 1.
    pub(crate) least_presented: f64,
    /// The most turns of the loop in a row woken by its time without an image.
    pub(crate) most_idle_wakes: usize,
}

/// The help the preview prints for `--help`.
const USAGE: &str = "\
t3dd-editor: a window that shows the world of the engine in 3D, drawn on the processor (the engine
has no renderer yet) and presented through Metal.

Usage: t3dd-editor [options]

Options:
  --seconds <n>      close by itself after n seconds (exit code 0)
  --snapshot <path>  at the end, write the last image composed to <path> (BMP)
  --width <points>   width of the window at its opening, in points (without it nor --height, the
                     window opens filling the screen, 1440 when made smaller)
  --height <points>  height of the window at its opening, in points (default 900)
  --app-bundle <folder>  make « Trillion3D.app » in the folder (the program copied into it,
                     so that the system names it by its name) and stop; open it from there
  --full-screen      open the window in the full screen of the system, as its green button
                     does (with --spin, --seconds or --snapshot: a measure at the size the
                     editor is used at)
  --font <path>      the TrueType font of the text (default: the sans-serif of the system;
                     a font that cannot be read leaves a small font of dots)
  --swarm <n>        boxes that move, besides the scene, at the opening (default 0; keys + and -
                     change them by ten times)
  --language <code>  the language of the window: fr, en, de, es, hi, id, it, ja, ko, pt, ru, tr,
                     vi, zh, ar, or system (default: the language of the system)
  --zoom <factor>    the zoom of the interface (default 1)
  --project <path>   the folder of the project the files show (default: the sample beside the
                     preview)
  --history <n>      the edits undo keeps (default 64)
  --icons <n>        the icons each of the two generations of the cache of icons holds (an icon
                     at each of its sides apart; the setting controls.text.cache_icons, default
                     512, for the session)
  --icon-bytes <n>   the bytes of coverage each of those generations holds (the setting
                     controls.text.cache_icon_bytes, default 1048576, for the session)
  --camera <x,y,z,yaw,tilt>
                     place the camera of the view at the opening as the bar of the view writes it:
                     where it stands (metres) then its yaw and its tilt (degrees, looking down is
                     below zero); the values apart by commas with points (-6.6,4.78,-9.07,216,-21)
                     or by semicolons or spaces with either sign (-6,60;4,78;-9,07;216;-21), or the
                     bar's own words pasted; by the commands that restore and move the camera
                     (it turns around the target of the start, at the distance to the eye)
  --spin <radians>   turn the camera by that much at every image (a measure of the images while
                     the view moves; the end line gives the time of each part of an image)
  --least-presented <share>
                     the share, between 0 and 1, of the images the self-test or --spin asks
                     that must be presented at least (of those composed on the screen; with
                     --spin, of those the rate of the screen allows); fewer, and the run fails
                     (default 0.5)
  --most-idle-wakes <n>
                     the most turns of the loop in a row woken by its time without an image in
                     the self-test or with --spin; more, and the run fails (default 1000)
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
                     material, 2 a script…)
  --window <name>    open a window of the editor at the opening: modules, new_document or
                     licences
  --panel <name>     open a panel at the opening (again for another): palette, scene_tree,
                     properties, files, log, generation, library, quality, game_setup, problems
                     or history
  --self-test        resize, minimize, hide the window by itself, click the buttons, choose an
                     entity by the list and by the view, check every image, then close (exit
                     code 0 if every check passed); the mouse and keys of a person are ignored
                     meanwhile
  --readout-period <ms>
                     the period of the readout of the header (default 200): the window its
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
                     (system_ui.full_screen.exit_answer_wait_ms; 100 to 5000, default 500)
  --exit-resend-span <ms>
                     how long, after its first send, an exit the system did not take is sent
                     again (system_ui.full_screen.exit_resend_span_ms; 0 to 10000, default 2000)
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
the world.";

/// What the preview runs with.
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
    /// Whether the window opens in the full screen of the system.
    pub(crate) full_screen: bool,
    /// Whether to run the self-test.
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
    /// The edits undo keeps.
    pub(crate) history: usize,
    /// The icons and the bytes each of the two generations of the cache of icons holds, if given,
    /// within the bounds their settings declare: written for the session in the settings of the
    /// text of the controls.
    pub(crate) icon_bounds: (Option<u32>, Option<u32>),
    /// Where the camera of the view stands at the opening (x, y, z in metres), its yaw and its
    /// tilt in degrees, as the bar of the view writes them, if asked.
    pub(crate) camera: Option<([f32; crate::numbers::AXES], f32, f32)>,
    /// A turn of the camera at every image, in radians, for a measure of the images while it
    /// turns.
    pub(crate) spin: Option<f64>,
    /// What the self-test and `--spin` hold the images they ask to.
    pub(crate) cadence: CadenceRules,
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
    /// The head of the window in the full screen of the system (`system_ui.full_screen.*`).
    pub(crate) full_screen_head: crate::system_buttons::FullScreenSettings,
    /// The settings of the editor the command line gives, each by its name with its words,
    /// written for the session at the opening: the command line is one of their sources
    /// (docs/design/editeur.md §9).
    pub(crate) given: Vec<(&'static str, String)>,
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

/// The help text.
pub(crate) fn usage() -> &'static str {
    USAGE
}

impl Options {
    /// Takes the values of the settings of the editor the run reads at the opening from
    /// `settings`, where the command line wrote what it gave (`given`) for the session, over the
    /// file of the user, over the defaults.
    pub(crate) fn adopt(&mut self, settings: &crate::engine_settings::EngineSettings) {
        let followed = settings.followed();
        let size = followed.window_size.now();
        (self.width_points, self.height_points) = (size.width, size.height);
        self.size_given |= !followed.window.now().open_maximized;
        let measure = followed.measure.now();
        self.cadence = CadenceRules {
            least_presented: measure.least_presented,
            most_idle_wakes: usize::try_from(measure.most_idle_wakes).unwrap_or(usize::MAX),
        };
        self.readout_period_ms = followed.readout.now().period_ms;
        self.history = usize::try_from(followed.history.now().depth).unwrap_or(usize::MAX);
        let project = &followed.project.now().path;
        self.project = PathBuf::from(if project.is_empty() {
            SAMPLE_PROJECT
        } else {
            project
        });
        let font = &followed.font.now().path;
        self.font = (!font.is_empty()).then(|| PathBuf::from(font));
        self.language = Language::from_code(&settings.editor().language);
        (self.zoom, self.swarm) = (settings.editor().zoom, settings.editor().swarm);
        self.full_screen_head =
            crate::system_buttons::FullScreenSettings::of(followed.full_screen.now());
    }

    /// Whether the run closes by itself (the self-test, a snapshot, a run of seconds): it then
    /// never takes the hand from the application the person works in.
    pub(crate) fn unattended(&self) -> bool {
        self.self_test || self.snapshot.is_some() || self.seconds.is_some()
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
        full_screen: false,
        self_test: false,
        swarm: crate::settings::EditorSettings::SWARM_DEFAULT,
        font: None,
        language: None,
        zoom: crate::settings::EditorSettings::ZOOM_DEFAULT,
        project: PathBuf::from(SAMPLE_PROJECT),
        history: crate::history::DEPTH,
        icon_bounds: (None, None),
        camera: None,
        spin: None,
        cadence: CadenceRules {
            least_presented: MeasureSettings::LEAST_PRESENTED_DEFAULT,
            most_idle_wakes: MeasureSettings::MOST_IDLE_WAKES_DEFAULT as usize,
        },
        settings: None,
        open: None,
        window: None,
        panels: Vec::new(),
        events_log: None,
        readout_period_ms: ReadoutSettings::PERIOD_MS_DEFAULT,
        given: Vec::new(),
        full_screen_head: crate::system_buttons::FullScreenSettings::DEFAULT,
    };
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let name = argument.to_string_lossy().into_owned();
        match name.as_str() {
            "--help" | "-h" => return Ok(Parsed::Help),
            "--self-test" => options.self_test = true,
            "--full-screen" => options.full_screen = true,
            "--swarm" => {
                // The bound of the boxes of a swarm, the one the settings of the preview keep.
                let most = *crate::settings::EditorSettings::MOST_BOXES_RANGE.end();
                let value = positive(&name, arguments.next())?;
                if value.fract() != 0.0 || value > most as f64 {
                    return Err(format!("{name} needs a whole number up to {most}"));
                }
                options.swarm = value as u64;
                options
                    .given
                    .push(("editor.swarm", options.swarm.to_string()));
            }
            "--history" => {
                options.history = whole(&name, arguments.next())?;
                options
                    .given
                    .push(("editor.history.depth", options.history.to_string()));
            }
            "--icons" => {
                let bounds = TextValues::CACHE_ICONS_RANGE;
                options.icon_bounds.0 = Some(whole_within(&name, arguments.next(), bounds)?);
            }
            "--icon-bytes" => {
                let bounds = TextValues::CACHE_ICON_BYTES_RANGE;
                options.icon_bounds.1 = Some(whole_within(&name, arguments.next(), bounds)?);
            }
            "--zoom" => {
                options.zoom = positive(&name, arguments.next())?;
                options
                    .given
                    .push(("editor.zoom", options.zoom.to_string()));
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
                let share = positive(&name, arguments.next())?;
                if share > 1.0 {
                    return Err(format!("{name} needs a share from 0 to 1, not {share}"));
                }
                options.cadence.least_presented = share;
                options
                    .given
                    .push(("editor.measure.least_presented", share.to_string()));
            }
            "--most-idle-wakes" => {
                options.cadence.most_idle_wakes = whole(&name, arguments.next())?;
                let wakes = options.cadence.most_idle_wakes.to_string();
                options
                    .given
                    .push(("editor.measure.most_idle_wakes", wakes));
            }
            "--language" => {
                let code = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a code"))?;
                let code = code.to_string_lossy();
                options
                    .given
                    .push(("editor.language", code.clone().into_owned()));
                options.language = match code.as_ref() {
                    "system" => None,
                    other => Some(
                        Language::from_code(other)
                            .ok_or_else(|| format!("{name}: no language {other}"))?,
                    ),
                };
            }
            "--project" => {
                let path = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a path"))?;
                options
                    .given
                    .push(("editor.project.path", path.to_string_lossy().into_owned()));
                options.project = PathBuf::from(path);
            }
            "--seconds" => options.seconds = Some(positive(&name, arguments.next())?),
            "--width" => {
                options.width_points = positive(&name, arguments.next())?;
                options.size_given = true;
                let width = options.width_points.to_string();
                options
                    .given
                    .push(("editor.window.default_size_pt.width", width));
            }
            "--height" => {
                options.height_points = positive(&name, arguments.next())?;
                options.size_given = true;
                let height = options.height_points.to_string();
                options
                    .given
                    .push(("editor.window.default_size_pt.height", height));
            }
            "--font" => {
                let path = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs a path"))?;
                options
                    .given
                    .push(("editor.font.path", path.to_string_lossy().into_owned()));
                options.font = Some(PathBuf::from(path));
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
            "--readout-period" => {
                options.readout_period_ms = positive(&name, arguments.next())?;
                let period = options.readout_period_ms.to_string();
                options.given.push(("editor.readout.period_ms", period));
            }
            "--hold-head" => {
                let on = on_off(&name, arguments.next())?;
                options.full_screen_head.hold_head = on;
                options
                    .given
                    .push(("system_ui.full_screen.hold_head", on.to_string()));
            }
            "--reserve-menu-band" => {
                let on = on_off(&name, arguments.next())?;
                options.full_screen_head.reserve_menu_band = on;
                options
                    .given
                    .push(("system_ui.full_screen.reserve_menu_band", on.to_string()));
            }
            "--hover-signs" => {
                let on = on_off(&name, arguments.next())?;
                options.full_screen_head.hover_signs = on;
                options
                    .given
                    .push(("system_ui.full_screen.hover_signs", on.to_string()));
            }
            "--band-fill" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| format!("{name} needs black or header"))?;
                let value = value.to_string_lossy();
                let fill = crate::system_buttons::BandFill::named(&value)
                    .ok_or_else(|| format!("{name} needs black or header, not {value}"))?;
                options.full_screen_head.band_fill = fill;
                let rank = crate::system_buttons::BandFill::NAMED
                    .iter()
                    .position(|(named, _)| *named == fill)
                    .unwrap_or_default();
                options
                    .given
                    .push(("system_ui.full_screen.band_fill", rank.to_string()));
            }
            "--exit-answer-wait" => {
                let range = crate::settings::FullScreenSettings::EXIT_ANSWER_WAIT_MS_RANGE;
                let wait = millis_within(&name, arguments.next(), (*range.start(), *range.end()))?;
                options.full_screen_head.exit_answer_wait = wait;
                let millis = wait.as_millis().to_string();
                options
                    .given
                    .push(("system_ui.full_screen.exit_answer_wait_ms", millis));
            }
            "--exit-resend-span" => {
                let range = crate::settings::FullScreenSettings::EXIT_RESEND_SPAN_MS_RANGE;
                let span = millis_within(&name, arguments.next(), (*range.start(), *range.end()))?;
                options.full_screen_head.exit_resend_span = span;
                let millis = span.as_millis().to_string();
                options
                    .given
                    .push(("system_ui.full_screen.exit_resend_span_ms", millis));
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
    Ok(Parsed::Run(Box::new(options)))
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

/// The value of `name`: a whole number above zero.
fn whole(name: &str, value: Option<OsString>) -> Result<usize, String> {
    let value = value.ok_or_else(|| format!("{name} needs a number"))?;
    let text = value.to_string_lossy();
    match text.parse::<usize>() {
        Ok(number) if number > 0 => Ok(number),
        _ => Err(format!(
            "{name} needs a whole number above zero, not {text}"
        )),
    }
}

/// The value of `name`: a whole number within `bounds`, both included, the bounds its setting
/// declares; a number past them is refused here, said with them, before the editor opens.
fn whole_within(
    name: &str,
    value: Option<OsString>,
    bounds: RangeInclusive<u32>,
) -> Result<u32, String> {
    let value = value.ok_or_else(|| format!("{name} needs a number"))?;
    let text = value.to_string_lossy();
    match text.parse::<u32>() {
        Ok(number) if bounds.contains(&number) => Ok(number),
        _ => Err(format!(
            "{name} needs a whole number from {} to {}, not {text}",
            bounds.start(),
            bounds.end()
        )),
    }
}

/// The value of `name`: whole milliseconds within `bounds`, both included.
fn millis_within(
    name: &str,
    value: Option<OsString>,
    (least, most): (u64, u64),
) -> Result<std::time::Duration, String> {
    let value = value.ok_or_else(|| format!("{name} needs milliseconds"))?;
    let text = value.to_string_lossy();
    match text.parse::<u64>() {
        Ok(millis) if (least..=most).contains(&millis) => {
            Ok(std::time::Duration::from_millis(millis))
        }
        _ => Err(format!(
            "{name} needs whole milliseconds from {least} to {most}, not {text}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn the_bounds_of_the_cache_of_icons_are_read_within_those_their_settings_declare() {
        let Ok(Parsed::Run(options)) = parse(words("--icons 64 --icon-bytes 1048576")) else {
            panic!("the bounds are read");
        };
        assert_eq!(options.icon_bounds, (Some(64), Some(1_048_576)));
        let (icons, bytes) = (
            TextValues::CACHE_ICONS_RANGE,
            TextValues::CACHE_ICON_BYTES_RANGE,
        );
        let edges = format!("--icons {} --icon-bytes {}", icons.start(), bytes.end());
        let Ok(Parsed::Run(options)) = parse(words(&edges)) else {
            panic!("the edges of the bounds are taken");
        };
        assert_eq!(
            options.icon_bounds,
            (Some(*icons.start()), Some(*bytes.end()))
        );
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

    #[test]
    fn the_head_in_full_screen_is_held_by_default_and_each_of_its_settings_is_read() {
        use crate::system_buttons::{BandFill, FullScreenSettings};
        let Ok(Parsed::Run(options)) = parse(words("")) else {
            panic!("the defaults");
        };
        assert_eq!(options.full_screen_head, FullScreenSettings::DEFAULT);
        assert!(options.full_screen_head.hold_head);
        let line = "--hold-head off --reserve-menu-band off --hover-signs off --band-fill header \
                    --exit-answer-wait 250 --exit-resend-span 0";
        let Ok(Parsed::Run(options)) = parse(words(line)) else {
            panic!("{line}");
        };
        assert_eq!(
            options.full_screen_head,
            FullScreenSettings {
                hold_head: false,
                reserve_menu_band: false,
                hover_signs: false,
                band_fill: BandFill::Header,
                exit_answer_wait: std::time::Duration::from_millis(250),
                exit_resend_span: std::time::Duration::ZERO,
            }
        );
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

    #[test]
    fn the_rules_of_a_measured_run_are_read_and_a_share_is_at_most_one() {
        let Ok(Parsed::Run(options)) = parse(words("--least-presented 0.8 --most-idle-wakes 20"))
        else {
            panic!("the rules are read");
        };
        assert_eq!(options.cadence.least_presented, 0.8);
        assert_eq!(options.cadence.most_idle_wakes, 20);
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

    /// The command line writes the settings of the editor it gives for the session, and the run
    /// takes them back from the registry; a value a setting refuses stops the opening.
    #[test]
    fn the_command_line_is_one_source_of_the_settings_of_the_editor() {
        let Ok(Parsed::Run(options)) = parse(words(
            "--history 9 --width 800 --language fr --readout-period 500 --most-idle-wakes 7",
        )) else {
            panic!("the arguments are read");
        };
        let mut options = *options;
        let settings = match crate::app::open_settings(&options.given) {
            Ok(settings) => settings,
            Err(error) => panic!("{error}"),
        };
        let followed = settings.followed();
        assert_eq!(followed.history.now().depth, 9);
        assert_eq!(followed.window_size.now().width, 800.0);
        assert_eq!(settings.editor().language, "fr");
        assert_eq!(followed.readout.now().period_ms, 500.0);
        assert_eq!(followed.measure.now().most_idle_wakes, 7);
        options.adopt(&settings);
        assert_eq!(
            (
                options.history,
                options.width_points,
                options.readout_period_ms
            ),
            (9, 800.0, 500.0)
        );
        assert_eq!(options.language, Language::from_code("fr"));
        assert!(options.size_given);
        // Past its bounds, refused by the setting, named.
        let Ok(Parsed::Run(narrow)) = parse(words("--width 100")) else {
            panic!("the arguments are read");
        };
        let refused = crate::app::open_settings(&narrow.given).err();
        assert!(
            refused.is_some_and(|message| message.contains("editor.window.default_size_pt.width")),
            "a width the setting refuses"
        );
    }

    #[test]
    fn defaults_and_values_are_read() {
        let Ok(Parsed::Run(options)) = parse(words("")) else {
            panic!("no argument runs with the defaults");
        };
        assert_eq!(options.seconds, None);
        assert_eq!(options.width_points, WindowSizeSettings::WIDTH_DEFAULT);
        let Ok(Parsed::Run(options)) = parse(words("--seconds 5 --snapshot out.bmp --width 640"))
        else {
            panic!("the arguments are read");
        };
        assert_eq!(options.seconds, Some(5.0));
        assert_eq!(options.snapshot, Some(PathBuf::from("out.bmp")));
        assert_eq!(options.width_points, 640.0);
        assert!(
            parse(words("--pattern card")).is_err(),
            "no pattern but the 3D view"
        );
        let Ok(Parsed::Run(options)) = parse(words("--self-test")) else {
            panic!("the self-test is read");
        };
        assert!(options.self_test);
        assert_eq!(
            options.swarm,
            crate::settings::EditorSettings::SWARM_DEFAULT
        );
        let Ok(Parsed::Run(options)) = parse(words("--swarm 40000 --language fr --zoom 0.8"))
        else {
            panic!("the values are read");
        };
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
}
