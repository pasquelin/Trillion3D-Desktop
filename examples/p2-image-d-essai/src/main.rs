//! The first image of the engine, written to a PNG file without a window, or shown in a window.
//!
//! The facade starts a game without a window, with the module `gpu` and the module of the
//! example, `test_pattern` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): `gpu` opens its device on the
//! reference backend (`gpu.backend = reference`, `gpu.headless = offscreen`), or on Metal
//! (`--backend metal`).
//! Once the device is open, a thread of the module of the example, `t3dd-drawing`, draws the test
//! pattern: sent through a background region of the upload ring and copied into a texture, a part
//! of it cleared in a render pass and copied in. The texture is then written to a file by the
//! command `gpu.texture.export`, called through the registry as any client calls it, and the
//! engine is stopped by `engine.stop`. The thread reaches the device through
//! `t3dd_gpu::module_device`, a weak reference it upgrades for one step of its work, and for as
//! long as the test pattern is lent.
//!
//! With `--window <ms>`, on Metal only, the conductor of the engine runs on a thread of its own,
//! the test pattern is drawn at the size of a window and shown in it for that long, by the path
//! `copy`, from a thread of presentation that follows the display link of the screen, never the
//! main thread (`window.rs`); nothing is written then.
//!
//! ```text
//! cargo run -p p2-image-d-essai -- [--project <dir>] [--file <path>] [--size <w>x<h>]
//!                                  [--wait-ms <ms>] [--lease-attempts <n>]
//!                                  [--look-pause-ms <ms>] [--prepare-warn-ms <ms>]
//!                                  [--backend reference|metal]
//!                                  [--window <ms> [--minimize-at-ms <ms>] [--minimized-ms <ms>]
//!                                                 [--fallback-rate-hz <hz>]]
//! ```
//!
//! The answer of `gpu.texture.export` is written on the standard output; what the example says
//! otherwise goes to the standard error.

use core::time::Duration;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Weak};
use std::time::Instant;

use p2_image_d_essai::{
    Extent, GPU, Outcome, TestPatternSettings, size_fits_device, submit_test_pattern,
    test_pattern_in,
};
use t3dd_base::{
    EngineError, HostKind, HostProfile, HostSet, ModuleName, NO_MODULES, NanoDuration,
};
use t3dd_command::{CallRequest, CallSource, CallTicket, Grants, Registry, Status};
use t3dd_engine::settings::foundation::{
    DEFAULT_PREPARE_WARN_MS, EngineSettings, PREPARE_WARN_MS_HIGHEST, PREPARE_WARN_MS_LOWEST,
};
use t3dd_engine::{EngineBuilder, error_text};
use t3dd_gpu::{
    BackendChoice, BackgroundState, BackgroundSubmit, BackgroundTicket, DeviceObject, GpuDevice,
    GpuSettings, GpuWaitSettings, TextureFormat, TextureId, TimelinePoint, WatchOptions,
    module_device,
};
use t3dd_module::{
    BuildMark, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StopContext,
};
use t3dd_tasks::{DedicatedContext, DedicatedSpec, DedicatedThread};

t3dd_alloc::install_engine_allocator!(auto);

/// Setting default (p2_image_d_essai.file): the default of `--file`, the path of the file, in
/// the project.
pub const DEFAULT_FILE: &str = "captures/test-pattern.png";
/// Setting default (p2_image_d_essai.project): the default of `--project`, the folder of the
/// project, in the temporary folder of the system,
/// followed by the name of the person: launched from the repository, the example leaves nothing
/// in it; each launch of a person writes over the same folder, and two people sharing the
/// temporary folder never write into the same one.
pub const DEFAULT_PROJECT: &str = "p2-image-d-essai-capture";
/// Fixed (format): the variables of the environment that name the person who launches the
/// example, read in this order: the one of the systems of the Unix family, then the one of
/// Windows.
const PERSON_VARIABLES: [&str; 2] = ["USER", "USERNAME"];
/// Setting default (p2_image_d_essai.lease_attempts): the default of `--lease-attempts`, how
/// many times a lease refused because every background region is busy is asked again, a service
/// point of the device between two.
pub const DEFAULT_LEASE_ATTEMPTS: u32 = 8;
/// Setting default (p2_image_d_essai.minimized_ms): how long a window made small stays small,
/// in milliseconds.
pub const DEFAULT_MINIMIZED_MS: u64 = 1_000;
/// Setting default (p2_image_d_essai.fallback_rate_hz): the rate asked of the display link when
/// the screen of the window gives none, in hertz: the rate of most screens.
pub const DEFAULT_FALLBACK_RATE_HZ: u32 = 60;

/// Fixed (format): the name of the module of the example, as its list names it. It requires
/// nothing, and the start goes by the rank of the requirements, then by name: this name, after
/// `gpu`'s, starts it after `gpu` and stops it before. Its stop never waits for its thread,
/// which holds the device until the texture lent is given back: the device closes with that
/// reference, never under it.
const MODULE_NAME: &str = "test_pattern";
/// Fixed (format): the name of the order the program offers its module at the launch.
const ORDER: &str = "p2_image_d_essai.order";
/// Fixed (format): the name of the thread of the module that draws the test pattern.
const DRAWER_THREAD: &str = "t3dd-drawing";
/// Fixed (format): the command that writes the texture to a file.
const EXPORT: &str = "gpu.texture.export";
/// Fixed (format): the command that stops the engine.
const STOP: &str = "engine.stop";
/// Fixed (format): the format of the test pattern written to a file, the one a PNG file holds.
const FILE_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// Fixed (structure): the backends `--backend` takes, the default first.
const BACKENDS: [BackendChoice; 2] = [BackendChoice::Reference, BackendChoice::Metal];

/// What `--help` says, each default read from its one writing.
fn usage() -> String {
    let [reference, metal] = BACKENDS.map(BackendChoice::as_str);
    let TestPatternSettings {
        headless_width,
        headless_height,
        wait_ms,
        look_pause_ms,
    } = TestPatternSettings::default();
    format!(
        "p2-image-d-essai: writes the test pattern of the engine to a PNG file, without a window, \
on the {reference} backend or on Metal; or, under Metal, shows it in a window.\n\
options:\n  --project <dir>   the folder of the project (default: {DEFAULT_PROJECT}-<your name on \
the system> in the temporary folder of the system, {DEFAULT_PROJECT} without a name it can use; \
each launch writes over it)\n  \
--file <path>     the path of the file in the project (default: {DEFAULT_FILE})\n  \
--size <w>x<h>    the size of the test pattern, in texels (default: \
{headless_width}x{headless_height})\n  \
--wait-ms <ms>    the bound of each wait, at most the default of {wait_max} (default: \
{wait_ms})\n  \
--lease-attempts <n>     how many times a background region all busy is asked again, at least 1 \
(default: {DEFAULT_LEASE_ATTEMPTS})\n  \
--look-pause-ms <ms>     the sleep between two looks of a wait, at least 1 (default: \
{look_pause_ms})\n  \
--prepare-warn-ms <ms>   past this, a preparation is said slow in the journal (default: \
{DEFAULT_PREPARE_WARN_MS})\n  \
--backend <name>  {reference} or {metal} (default: {reference})\n  \
--window <ms>     under Metal, shows the test pattern in a window for that long instead of \
writing it; the size is the window's, --size its size in pixels\n  \
--minimize-at-ms <ms>    with --window, makes the window small at that time, then shows it \
again\n  \
--minimized-ms <ms>      with --minimize-at-ms, how long it stays small (default: \
{DEFAULT_MINIMIZED_MS})\n  \
--fallback-rate-hz <hz>  with --window, the rate asked of the display link when the screen \
gives none, at least 1 (default: {DEFAULT_FALLBACK_RATE_HZ})",
        wait_max = GpuWaitSettings::MAX_MS_NAME,
    )
}

/// What the command line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Options {
    /// The folder of the project, where the file is written.
    project: PathBuf,
    /// The path of the file, in the project.
    file: String,
    /// The width and the height of the test pattern, in texels.
    size: Extent,
    /// The bound of each wait, in milliseconds.
    wait_ms: u64,
    /// How many times a lease refused because every background region is busy is asked again.
    lease_attempts: u32,
    /// The sleep between two looks of a wait, in milliseconds.
    look_pause_ms: u64,
    /// Past this, in milliseconds, a preparation is said slow in the journal; the default of
    /// `engine.module_prepare_warn_ms` when not given.
    prepare_warn_ms: Option<u32>,
    /// The backend the module `gpu` opens its device on.
    backend: BackendChoice,
    /// What the window shows, when one is asked.
    window: Option<WindowRun>,
}

/// What `--window` asks: how long the window shows the test pattern, and when it is made small
/// and shown again, in milliseconds since it was first shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WindowRun {
    /// How long the window is shown.
    shown_ms: u64,
    /// When the window is made small, if it is; it is shown again `minimized_ms` later.
    minimize_at_ms: Option<u64>,
    /// How long it stays small.
    minimized_ms: u64,
    /// The rate asked of the display link when the screen of the window gives none, in hertz.
    fallback_rate_hz: u32,
}

/// The folder of the project when `--project` is not given: the one of the person who launches
/// the example, as the system names them.
fn default_project() -> PathBuf {
    let person = PERSON_VARIABLES
        .iter()
        .find_map(|variable| std::env::var(variable).ok().filter(|name| !name.is_empty()));
    project_of(person.as_deref())
}

/// The folder of the project of `person`, in the temporary folder of the system: the default
/// name followed by theirs, or the default name alone when theirs is missing or would not be one
/// name of a folder.
fn project_of(person: Option<&str>) -> PathBuf {
    let folder = match person {
        Some(name)
            if !name.is_empty()
                && name.chars().all(|letter| {
                    letter.is_alphanumeric() || matches!(letter, '-' | '_' | '.')
                }) =>
        {
            format!("{DEFAULT_PROJECT}-{name}")
        }
        _ => DEFAULT_PROJECT.to_owned(),
    };
    std::env::temp_dir().join(folder)
}

/// `value`, the number `option` takes, read.
fn number_of<T: core::str::FromStr>(option: &str, value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("{option} takes a number, not {value}"))
}

impl Options {
    /// The options `arguments` give; `None` for `--help`. The size, the wait and the pause take
    /// the defaults of the settings of a drawing of the test pattern, read from their
    /// declaration.
    fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Option<Self>, String> {
        let drawing = TestPatternSettings::default();
        let mut options = Self {
            project: default_project(),
            file: DEFAULT_FILE.to_owned(),
            size: [drawing.headless_width, drawing.headless_height],
            wait_ms: u64::from(drawing.wait_ms),
            lease_attempts: DEFAULT_LEASE_ATTEMPTS,
            look_pause_ms: u64::from(drawing.look_pause_ms),
            prepare_warn_ms: None,
            backend: BACKENDS[0],
            window: None,
        };
        let mut shown_ms = None;
        let mut minimize_at_ms = None;
        let mut minimized_ms = None;
        let mut fallback_rate_hz = None;
        let mut arguments = arguments.into_iter();
        while let Some(option) = arguments.next() {
            if option == "--help" {
                return Ok(None);
            }
            let value = arguments
                .next()
                .ok_or_else(|| format!("{option} takes a value"))?;
            match option.as_str() {
                "--project" => options.project = PathBuf::from(value),
                "--file" => options.file = value,
                "--size" => options.size = size_of(&value)?,
                "--wait-ms" => options.wait_ms = number_of(&option, &value)?,
                "--lease-attempts" => options.lease_attempts = number_of(&option, &value)?,
                "--look-pause-ms" => options.look_pause_ms = number_of(&option, &value)?,
                "--prepare-warn-ms" => options.prepare_warn_ms = Some(number_of(&option, &value)?),
                "--backend" => {
                    options.backend = BACKENDS
                        .into_iter()
                        .find(|backend| backend.as_str() == value)
                        .ok_or_else(|| {
                            let [reference, metal] = BACKENDS.map(BackendChoice::as_str);
                            format!("--backend takes {reference} or {metal}, not {value}")
                        })?;
                }
                "--window" => shown_ms = Some(number_of(&option, &value)?),
                "--minimize-at-ms" => minimize_at_ms = Some(number_of(&option, &value)?),
                "--minimized-ms" => minimized_ms = Some(number_of(&option, &value)?),
                "--fallback-rate-hz" => fallback_rate_hz = Some(number_of(&option, &value)?),
                _ => return Err(format!("unknown option {option}")),
            }
        }
        match shown_ms {
            Some(shown_ms) if options.backend == BackendChoice::Metal => {
                options.window = Some(WindowRun {
                    shown_ms,
                    minimize_at_ms,
                    minimized_ms: minimized_ms.unwrap_or(DEFAULT_MINIMIZED_MS),
                    fallback_rate_hz: fallback_rate_hz.unwrap_or(DEFAULT_FALLBACK_RATE_HZ),
                });
            }
            Some(_) => return Err("--window takes --backend metal: a window shows Metal's".into()),
            None if minimize_at_ms.is_some() => {
                return Err("--minimize-at-ms takes --window".into());
            }
            None if minimized_ms.is_some() => {
                return Err("--minimized-ms takes --window".into());
            }
            None if fallback_rate_hz.is_some() => {
                return Err("--fallback-rate-hz takes --window".into());
            }
            None => {}
        }
        if fallback_rate_hz == Some(0) {
            return Err("--fallback-rate-hz takes at least 1: a link asks a rate".into());
        }
        if minimized_ms.is_some() && minimize_at_ms.is_none() {
            return Err("--minimized-ms takes --minimize-at-ms".into());
        }
        if options.lease_attempts == 0 {
            return Err("--lease-attempts takes at least 1: with none, no region is asked".into());
        }
        if let Some(ms) = options.prepare_warn_ms
            && !(PREPARE_WARN_MS_LOWEST..=PREPARE_WARN_MS_HIGHEST).contains(&ms)
        {
            return Err(format!(
                "--prepare-warn-ms takes {PREPARE_WARN_MS_LOWEST} to {PREPARE_WARN_MS_HIGHEST}, \
                 the bounds of {setting}, not {ms}",
                setting = EngineSettings::MODULE_PREPARE_WARN_MS_NAME,
            ));
        }
        if options.look_pause_ms == 0 {
            return Err(
                "--look-pause-ms takes at least 1: with none, a wait turns a core without rest"
                    .into(),
            );
        }
        // The device of the example runs with the default settings: a wait past the default of
        // `gpu.wait.max_ms` would be refused by the device, after the work.
        let most = WatchOptions::default()
            .wait_max_ms()
            .map_err(|error| error.to_string())?;
        if options.wait_ms > u64::from(most) {
            return Err(format!(
                "--wait-ms takes at most {most}, the default of {setting}, not {}",
                options.wait_ms,
                setting = GpuWaitSettings::MAX_MS_NAME,
            ));
        }
        Ok(Some(options))
    }

    /// The bound of each wait.
    fn wait(&self) -> Duration {
        Duration::from_millis(self.wait_ms)
    }

    /// The sleep between two looks of a wait.
    fn look_pause(&self) -> Duration {
        Duration::from_millis(self.look_pause_ms)
    }

    /// The arguments of the engine, after `launch` (the folder of the project, and the folders of
    /// the user a test gives): the backend of the module `gpu`, a device off screen, and the
    /// preparation said slow past `--prepare-warn-ms` when it is given.
    fn engine_arguments(&self, launch: Vec<String>) -> Vec<String> {
        let mut arguments = launch;
        arguments.extend([
            t3dd_settings::file::SET_FLAG.to_owned(),
            format!("{}={}", GpuSettings::BACKEND_NAME, self.backend.as_str()),
            t3dd_settings::file::SET_FLAG.to_owned(),
            t3dd_base::joined_text!(GpuSettings::HEADLESS_NAME, "=offscreen").to_owned(),
        ]);
        if let Some(ms) = self.prepare_warn_ms {
            arguments.extend([
                t3dd_settings::file::SET_FLAG.to_owned(),
                format!("{}={ms}", EngineSettings::MODULE_PREPARE_WARN_MS_NAME),
            ]);
        }
        arguments
    }

    /// What the module of the example is asked: the test pattern of `size` in `format`, then
    /// `then`; what it says goes to `told`.
    fn order(&self, size: Extent, format: TextureFormat, then: Then, told: Sender<Told>) -> Order {
        Order {
            size,
            format,
            wait: self.wait(),
            look_pause: self.look_pause(),
            lease_attempts: self.lease_attempts,
            then,
            told,
        }
    }
}

/// The size `text` writes, `<width>x<height>`, each at least one texel.
fn size_of(text: &str) -> Result<Extent, String> {
    let refused = || format!("--size takes <width>x<height>, not {text}");
    let (width, height) = text.split_once('x').ok_or_else(refused)?;
    let width: u32 = width.parse().map_err(|_| refused())?;
    let height: u32 = height.parse().map_err(|_| refused())?;
    if width == 0 || height == 0 {
        return Err(refused());
    }
    Ok([width, height])
}

/// What the program asks of the module of the example, offered at the launch.
struct Order {
    /// The size of the test pattern, in texels.
    size: Extent,
    /// Its format.
    format: TextureFormat,
    /// The bound of each wait.
    wait: Duration,
    /// The sleep between two looks of a wait.
    look_pause: Duration,
    /// How many times a lease refused because every background region is busy is asked again.
    lease_attempts: u32,
    /// What is done with the test pattern drawn.
    then: Then,
    /// Where the module says what it did.
    told: Sender<Told>,
}

/// What is done with the test pattern once drawn.
enum Then {
    /// Written to the file of the project at this path by `gpu.texture.export`.
    Export(String),
    /// Lent to the main thread, which shows it in a window, until a word comes on the receiver,
    /// or every sender is gone: the main thread's once the window is done, or the module's as it
    /// stops. The sender of the module is taken out by the module before the order goes to its
    /// thread, which keeps none: the end of the main thread alone closes the way.
    #[cfg_attr(
        not(any(test, target_os = "macos")),
        expect(
            dead_code,
            reason = "only a window lends the test pattern, under macOS alone"
        )
    )]
    Lend(Receiver<()>, Option<Sender<()>>),
}

/// What the module of the example says to the program.
enum Told {
    /// The test pattern drawn and lent: the device it is on, and its texture.
    #[cfg_attr(
        not(target_os = "macos"),
        expect(
            dead_code,
            reason = "only a window lends the test pattern, under macOS alone"
        )
    )]
    Drawn(Weak<GpuDevice>, TextureId),
    /// The answer of `gpu.texture.export`, written in JSON, and whether it is done.
    Exported(String, bool),
    /// Why the test pattern was not drawn or written.
    Failed(String),
    /// The device of the module, once the work is over: the program reads whether it closed.
    Over(Weak<GpuDevice>),
    /// The registry of the engine, given once the module is prepared when it is to lend the
    /// test pattern: the main thread asks the stop through it when nothing is lent in time.
    #[cfg_attr(
        not(any(test, target_os = "macos")),
        expect(
            dead_code,
            reason = "only a window lends the test pattern, under macOS alone"
        )
    )]
    Commands(Arc<Registry>),
}

/// The module of the example: it draws the test pattern the program asks, once the device is
/// open, on a thread of its own.
#[derive(Debug)]
struct DrawingModule;

/// The module of the example, as its list names it.
static DRAWING: DrawingModule = DrawingModule;

impl ModuleDefinition for DrawingModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.takes_from_host(ORDER);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        let order = context
            .take_host_offer(ORDER)?
            .value_mut()
            .downcast_mut::<Option<Order>>()
            .and_then(Option::take);
        if let Some(order) = &order
            && matches!(order.then, Then::Lend(..))
        {
            let _ = order.told.send(Told::Commands(context.shared_commands()));
        }
        Ok(Box::new(Drawing {
            order,
            asked: Instant::now(),
            commands: context.shared_commands(),
            opener: context.opener().clone(),
            drawer: None,
            wake: None,
        }))
    }
}

/// The module of the example running: the order not taken yet, when it was prepared, the thread
/// that draws, and what wakes it when the module stops while its test pattern is lent.
struct Drawing {
    order: Option<Order>,
    asked: Instant,
    wake: Option<Sender<()>>,
    commands: Arc<Registry>,
    opener: ModuleOpener,
    drawer: Option<DedicatedThread>,
}

impl PreparedModule for Drawing {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Drawing {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let Some(device) = module_device(ctx.world) else {
            if let Some(order) = &self.order {
                // The device opens at a later service point of `gpu`: looked at again at the next
                // lot, within the wait.
                if self.asked.elapsed() < order.wait {
                    self.opener.request_service();
                } else {
                    self.give_up(t3dd_base::joined_text!(
                        "the module ",
                        t3dd_gpu::MODULE_NAME.0,
                        " opened no device within the wait"
                    ));
                }
            }
            return;
        };
        let Some(mut order) = self.order.take() else {
            return;
        };
        if let Then::Lend(_, wake) = &mut order.then {
            self.wake = wake.take();
        }
        // Kept out of the thread: its start refused, the order is gone with its closure.
        let told = order.told.clone();
        let commands = Arc::clone(&self.commands);
        match self.opener.spawn_dedicated(
            DedicatedSpec::sleeping_service(DRAWER_THREAD),
            Box::new(move |context| draw_and_tell(context, &order, &device, &commands)),
        ) {
            Ok(thread) => self.drawer = Some(thread),
            Err(error) => {
                let _ = told.send(Told::Failed(format!(
                    "the thread of drawing did not start: {error}"
                )));
                ask_stop(&self.commands);
            }
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        if let Some(drawer) = &self.drawer {
            drawer.request_stop();
        }
        // A test pattern lent comes back now: the thread that waits for it is woken, not waited
        // for (a stop never waits); it holds the device until the texture is given back.
        if let Some(wake) = &self.wake {
            let _ = wake.send(());
        }
    }
}

impl Drawing {
    /// Says `why` to the program, then stops the engine: nothing more will be drawn.
    fn give_up(&mut self, why: &str) {
        if let Some(order) = self.order.take() {
            let _ = order.told.send(Told::Failed(why.to_owned()));
        }
        ask_stop(&self.commands);
    }
}

/// A source of the calls of the module of the example, granted every class: the code of the game
/// of the person who launched it. `None` when no number of source is left.
fn caller(commands: &Registry) -> Option<CallSource> {
    let mut source = CallSource::interface(commands.take_source_number()?);
    source.set_grants(Grants::interface().grant_all());
    Some(source)
}

/// Asks the stop of the engine: the conductor returns from its run at its next boundary.
fn ask_stop(commands: &Registry) {
    if let Some(mut source) = caller(commands) {
        let _ = commands.call(&mut source, CallRequest::json(STOP, "{}"));
    }
}

/// The work of the thread of drawing: the test pattern of `order` drawn on the device of
/// `device`, then written or lent as `order` says; what it did told, the engine stopped at its
/// end whatever happened.
fn draw_and_tell(
    context: &DedicatedContext,
    order: &Order,
    device: &Weak<GpuDevice>,
    commands: &Registry,
) {
    // The device held from the last step of the drawing until the texture is given back, or
    // left with the device: a stop asked from outside stops `gpu` right after this module, whose
    // stop wakes this thread but never waits for it; still held, the device closes with this
    // reference, once the texture is given back. Each way is bounded by the wait of `order`.
    let outcome = draw(context, order, device).and_then(|(holding, image)| match &order.then {
        Then::Export(file) => match export(order, commands, image, file) {
            // The command may still read the texture: it is not given back, it leaves with the
            // device.
            Ok(Exported::Late) => {
                Err(format!("{EXPORT} did not answer within {:?}", order.wait).into())
            }
            // Given back whatever the answer said.
            exported => {
                let given = give_back(&holding, image);
                exported.and(given)
            }
        },
        Then::Lend(back, _) => {
            let lent = order
                .told
                .send(Told::Drawn(device.clone(), image))
                .map_err(|_| "the program no longer waits for the test pattern".into());
            if lent.is_err() {
                return lent.and(give_back(&holding, image));
            }
            // Asleep until the window is done or the module stops; both gone, nobody shows it.
            let _ = back.recv();
            // Woken by the stop of the module: the window may still copy the texture, which
            // goes back once the main thread says it no longer shows it, or leaves with the
            // device past the wait.
            if context.should_stop()
                && matches!(
                    back.recv_timeout(order.wait),
                    Err(RecvTimeoutError::Timeout)
                )
            {
                return Err(format!(
                    "the window still showed the test pattern {:?} after the stop",
                    order.wait
                )
                .into());
            }
            give_back(&holding, image)
        }
    });
    if let Err(error) = outcome {
        let _ = order.told.send(Told::Failed(error.to_string()));
    }
    let _ = order.told.send(Told::Over(device.clone()));
    ask_stop(commands);
}

/// The device of `device`, held for one step of the drawing; that of its last step is held on
/// until the texture drawn is given back: through the whole loan when the test pattern is lent.
/// An error once the device is closed.
fn held(device: &Weak<GpuDevice>) -> Outcome<Arc<GpuDevice>> {
    Ok(device.upgrade().ok_or(t3dd_base::joined_text!(
        "the device of the module ",
        t3dd_gpu::MODULE_NAME.0,
        " is closed"
    ))?)
}

/// Gives `texture` back to `device`.
fn give_back(device: &GpuDevice, texture: TextureId) -> Outcome {
    device.destroy(DeviceObject::Texture(texture))?;
    Ok(())
}

/// Draws the test pattern of `order` into a texture: a lease of a background region taken, a
/// service point of the device let pass between two refusals, the device held for each step
/// alone. The texture drawn, and the device still held by the step that drew it.
fn draw(
    context: &DedicatedContext,
    order: &Order,
    device: &Weak<GpuDevice>,
) -> Outcome<(Arc<GpuDevice>, TextureId)> {
    // Refused before the test pattern is made: a pattern past what the device takes would
    // allocate the pattern, then be refused.
    size_fits_device(&*held(device)?, order.size, order.format)?;
    let pattern = test_pattern_in(order.size, order.format);
    for _ in 0..order.lease_attempts {
        let step = held(device)?;
        let served = step.count_service_points();
        if let Some(texture) = draw_step(&step, &pattern, order)? {
            return Ok((step, texture));
        }
        // Not held while it waits for the conductor.
        drop(step);
        eprintln!(
            "every background region of the upload ring is busy: a service point, then again"
        );
        // The regions come back at a service point of the device, which the conductor serves.
        let deadline = Instant::now() + order.wait;
        while held(device)?.count_service_points() == served {
            if context.should_stop() || Instant::now() >= deadline {
                return Err("no service point of the device came within the wait".into());
            }
            std::thread::sleep(order.look_pause);
        }
    }
    Err("every background region stayed busy".into())
}

/// One step on `device`: the test pattern `pattern` of `order` drawn (`submit_test_pattern`),
/// then waited for at most the wait of `order`, and its cleared part given back. The image;
/// `None` when every background region is busy, nothing made.
fn draw_step(device: &GpuDevice, pattern: &[u8], order: &Order) -> Outcome<Option<TextureId>> {
    let Some(drawn) = submit_test_pattern(device, pattern, (order.size, order.format))? else {
        return Ok(None);
    };
    let point = match drawn.submitted {
        BackgroundSubmit::Submitted(point) => point,
        BackgroundSubmit::Queued(ticket) => left(device, ticket, order)?,
    };
    device.wait_until(point, NanoDuration::from_duration(order.wait))?;
    device.destroy(DeviceObject::Texture(drawn.cleared))?;
    Ok(Some(drawn.image))
}

/// The point of the submission of `ticket` once it left the background queue of `device`, looked at
/// for at most the wait of `order`. A service point that drains that queue as the submission enters
/// it takes it for itself: the submission is told queued, and leaves a moment later.
fn left(device: &GpuDevice, ticket: BackgroundTicket, order: &Order) -> Outcome<TimelinePoint> {
    let deadline = Instant::now() + order.wait;
    loop {
        match device.background_state(ticket)? {
            BackgroundState::Submitted(point) => return Ok(point),
            BackgroundState::Pending if Instant::now() < deadline => {
                std::thread::sleep(order.look_pause);
            }
            BackgroundState::Pending => {
                return Err("the submission stayed queued for the whole wait".into());
            }
            BackgroundState::Lost => {
                return Err("the submission was thrown with its device".into());
            }
            BackgroundState::Refused(code) => {
                return Err(format!("the submission was refused: {}", code.as_str()).into());
            }
        }
    }
}

/// What became of a call of `gpu.texture.export`.
#[derive(Debug, PartialEq, Eq)]
enum Exported {
    /// Its answer came, and was told.
    Answered,
    /// No answer came within the wait: the command may still read the texture.
    Late,
}

/// Writes `image` to `file` of the project by `gpu.texture.export`, called through `commands`,
/// its answer waited for at most the wait of `order`; the answer told.
fn export(order: &Order, commands: &Registry, image: TextureId, file: &str) -> Outcome<Exported> {
    let raw = image.raw();
    let args = format!(
        r#"{{"handle":"texture:{}v{}","path":"project:{}"}}"#,
        raw.index(),
        raw.generation(),
        json_text(file)
    );
    let mut source = caller(commands).ok_or("no number of source is left for the module")?;
    let answer = match commands.call(&mut source, CallRequest::json(EXPORT, &args)) {
        CallTicket::Ready(envelope) => *envelope,
        CallTicket::Queued(invocation) => {
            let deadline = Instant::now() + order.wait;
            loop {
                let mut answer = None;
                while let Some(envelope) = commands.take_outbound() {
                    if envelope.invocation == invocation && envelope.status != Status::Pending {
                        answer = Some(*envelope);
                    }
                }
                if let Some(answer) = answer {
                    break answer;
                }
                if Instant::now() >= deadline {
                    return Ok(Exported::Late);
                }
                std::thread::sleep(order.look_pause);
            }
        }
    };
    let _ = order.told.send(Told::Exported(
        answer.to_json(commands),
        answer.status == Status::Done,
    ));
    Ok(Exported::Answered)
}

/// `text` as the inside of a string of JSON: a quote, a backslash and a control character
/// escaped, so that a path holding them stays one value of the arguments.
fn json_text(text: &str) -> String {
    use core::fmt::Write;

    let mut escaped = String::with_capacity(text.len());
    for each in text.chars() {
        match each {
            '"' | '\\' => {
                escaped.push('\\');
                escaped.push(each);
            }
            control if control.is_control() => {
                // Writing into a `String` never fails.
                let _ = write!(escaped, "\\u{:04x}", u32::from(control));
            }
            other => escaped.push(other),
        }
    }
    escaped
}

/// The module of the example. It does not require `gpu`: a module `gpu` blocked, without an
/// adapter, would leave it unserved and the engine never stopped; served, it says that no device
/// opened within the wait and stops the engine. Both of rank 0, its name orders it after `gpu`
/// (`MODULE_NAME`): started after it, stopped before it, whoever asks the stop; its thread
/// holds the device until the texture lent is given back, past that stop if it must.
static DRAWING_ENTRY: PresentModule = PresentModule::new(
    ModuleName(MODULE_NAME),
    &[],
    HostSet::of(&[HostKind::Game]),
    &DRAWING,
);

/// The modules of the example, in start order.
static MODULES: &[&PresentModule] = &[&GPU, &DRAWING_ENTRY];

/// Fixed (format): the build mark of the example, which names no build: its list is written by
/// hand.
const MARK: BuildMark = BuildMark("");

/// The engine of the example on the arguments `arguments`, with `modules` (`MODULES`, or those
/// of a test), its module asked `order`: started, run until its module stops it, then stopped.
///
/// # Errors
///
/// The refusal of the start or of the run, said.
fn run_engine(
    arguments: Vec<String>,
    modules: &'static [&'static PresentModule],
    order: Order,
) -> Result<(), String> {
    let mut engine = EngineBuilder::new(HostKind::Game, HostProfile::Headless)
        .arguments(arguments)
        .modules(modules, NO_MODULES, MARK)
        .allocator(ENGINE_ALLOCATOR)
        .host_offer(ORDER, Box::new(Some(order)))
        .start()
        .map_err(|refused| error_text(&refused))?;
    let ran = engine.run().map_err(|failed| error_text(&failed));
    let stopped = engine.stop();
    ran?;
    if stopped.exit_code() == ExitCode::SUCCESS {
        Ok(())
    } else {
        Err(format!("the engine stopped on {:?}", stopped.cause))
    }
}

/// What the example ran: the answer of `gpu.texture.export`, written in JSON; whether the device
/// was closed once the engine stopped.
#[derive(Debug)]
struct Report {
    exported: String,
    closed_after_stop: bool,
}

/// Runs the example with `options` on the engine started with the arguments `launch` first (the
/// folder of the project, and the folders of the user a test gives) and `modules`: the test
/// pattern written to the file of the project.
fn run(
    options: &Options,
    launch: Vec<String>,
    modules: &'static [&'static PresentModule],
) -> Outcome<Report> {
    let (told, hear) = channel();
    let order = options.order(
        options.size,
        FILE_FORMAT,
        Then::Export(options.file.clone()),
        told,
    );
    let ran = run_engine(options.engine_arguments(launch), modules, order);
    let mut exported = None;
    let mut device = None;
    let mut failure = None;
    hear_until_over(&hear, options.wait(), |word| match word {
        Told::Exported(answer, done) => exported = Some((answer, done)),
        Told::Failed(why) => {
            failure.get_or_insert(why);
        }
        Told::Over(on) => device = Some(on),
        Told::Drawn(..) | Told::Commands(_) => {}
    });
    ran?;
    if let Some(why) = failure {
        return Err(why.into());
    }
    let (exported, done) = exported.ok_or("the module of the example wrote nothing")?;
    if !done {
        return Err(format!("{EXPORT}: {exported}").into());
    }
    Ok(Report {
        exported,
        closed_after_stop: device
            .is_some_and(|device| closed_within(&device, options.wait(), options.look_pause())),
    })
}

/// Gives each word `hear` brings to `each`, up to `Told::Over`, the last word of the thread of
/// drawing, which may end after the engine: its stop never waits for that thread. At most `wait`
/// from now, or until every sender is gone.
fn hear_until_over(hear: &Receiver<Told>, wait: Duration, mut each: impl FnMut(Told)) {
    let deadline = Instant::now() + wait;
    while let Ok(word) = hear.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        let over = matches!(word, Told::Over(_));
        each(word);
        if over {
            break;
        }
    }
}

/// Whether the device of `device` closed once the engine stopped: its thread of watch closes it
/// after the stop, having waited for the work in flight at most `gpu.device.close_wait_ms`. The
/// value the engine runs with cannot be read by the program: the device keeps it to itself, and
/// the files of the project or of the person may set it, or `gpu.watch.hang_ms` it follows. So
/// the device is looked at until it is gone, or until the default of that setting passed plus
/// `margin`, the bound of each wait of the example, for the thread of watch to run and close it
/// once its wait ends; `look_pause` between two looks. A closing waited for longer, by a setting
/// above its default, is said open.
fn closed_within(device: &Weak<GpuDevice>, margin: Duration, look_pause: Duration) -> bool {
    let wait = WatchOptions::default()
        .close_wait_ms()
        .map_or(Duration::ZERO, |ms| Duration::from_millis(u64::from(ms)));
    let deadline = Instant::now() + wait.saturating_add(margin);
    while device.strong_count() > 0 && Instant::now() < deadline {
        std::thread::sleep(look_pause);
    }
    device.strong_count() == 0
}

/// The arguments of the launch of the program: its folder of the project, made if missing.
fn launch_of(options: &Options) -> Outcome<Vec<String>> {
    std::fs::create_dir_all(&options.project)?;
    Ok(vec![
        "--project".to_owned(),
        options.project.display().to_string(),
    ])
}

/// Shows the test pattern in a window as `run` says, under Metal: the report of its images.
#[cfg(target_os = "macos")]
fn show_window(options: &Options, run: WindowRun) -> Outcome<String> {
    Ok(window::show(options, run, launch_of(options)?)?.lines())
}

/// A window is shown under Metal only, on the systems of Apple where this example opens one.
#[cfg(not(target_os = "macos"))]
fn show_window(_options: &Options, _run: WindowRun) -> Outcome<String> {
    Err("--window shows Metal's, under macOS".into())
}

fn main() -> ExitCode {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => {
            eprintln!("{}", usage());
            return ExitCode::SUCCESS;
        }
        Err(refused) => {
            eprintln!("{refused}\n{}", usage());
            return ExitCode::FAILURE;
        }
    };
    if let Some(window) = options.window {
        return match show_window(&options, window) {
            Ok(report) => {
                eprintln!("{report}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    match launch_of(&options).and_then(|launch| run(&options, launch, MODULES)) {
        Ok(report) => {
            println!("{}", report.exported);
            eprintln!(
                "written: {}; the device closed after the stop: {}",
                options.project.join(&options.file).display(),
                report.closed_after_stop
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(target_os = "macos")]
mod window;
