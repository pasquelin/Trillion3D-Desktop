//! The first visible result of the engine: a window that shows the test pattern
//! (`docs/design/presentation.md` §12, §14, amendment 25).
//!
//! The facade starts a game with the modules of the engine `gpu`, `input`, `window` and
//! `present`, `link` in a build for development, and the module of the example, `test_pattern`.
//! The loop of the windows takes the main thread and the conductor runs on a thread of its own.
//! At its point of service, off the image, the module of the example opens a window by the
//! command `window.create`, and follows each output `present` poses on a window. A thread of the
//! module, `t3dd-test-pattern`, asleep between two orders, draws the test pattern of the engine at
//! the size and in the format of the output by one submission off the image, waits for the card
//! there — never on a thread of the image or of the conductor —, then gives it to the output
//! (`OutputShared::show`), whose graph copies it into the image of the surface, the path `copy`.
//! The output asks the service of the module each time it is published anew
//! (`OutputShared::follow_output`): a window resized, or a surface whose format changes, gets the
//! pattern drawn again, without a look at each lot. There is no camera.
//!
//! The example is driven by commands, as every host is: `window.*`, `input.event.simulate`,
//! `present.status`, `engine.stop`, by the terminal through the module `link` in a build for
//! development. Closing the window stops it.
//!
//! Without a window (`--set module.window.initial_state=off`), the conductor runs on the calling
//! thread, the device opens off screen (`gpu.headless = offscreen`), and the test pattern is drawn
//! into a texture of the size of `test_pattern.headless_width` and `test_pattern.headless_height`:
//! `present` shows no output there yet (`present.status` says `no_window`).
//!
//! ```text
//! cargo run -p p2-fenetre --features t3dd-development
//! cargo run -p p2-fenetre --features t3dd-development -- --set module.window.initial_state=off
//! ```
//!
//! What the program says goes to the standard error, and to the journal, channel `test_pattern`.

use core::time::Duration;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::thread::Thread;
use std::time::Instant;

use p2_image_d_essai::{Extent, PatternSubmitted, size_fits, submit_test_pattern, test_pattern_in};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{
    EngineError, HostKind, HostProfile, HostSet, KnownModule, ModuleName, NanoDuration,
};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, CallTicket, Effect, Grants, Registry,
};
use t3dd_engine::{EngineBuilder, error_text};
use t3dd_gpu::{
    BackgroundState, BackgroundSubmit, DeviceObject, GpuDevice, TextureFormat, TextureId,
    TimelinePoint, module_device,
};
use t3dd_journal::JournalLevel;
use t3dd_module::{
    BuildMark, InitialState, LoadFingerprint, ModuleDeclarations, ModuleDefinition, ModuleOpener,
    PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput,
    StopContext,
};
use t3dd_present::OutputShared;
use t3dd_reflect::Reflect;
use t3dd_settings::Settings;
use t3dd_tasks::{DedicatedContext, DedicatedSpec, DedicatedThread};

t3dd_alloc::install_engine_allocator!(auto);

/// The launch profile of a build for development.
#[cfg(feature = "t3dd-development")]
const LAUNCH_PROFILE: HostProfile = HostProfile::Development;

/// The launch profile of a shipped game, in the outputs "test" and "production".
#[cfg(not(feature = "t3dd-development"))]
const LAUNCH_PROFILE: HostProfile = HostProfile::ShippedGame;

/// Fixed (format): the name of the module of the example, as its list names it.
const MODULE_NAME: ModuleName = ModuleName("test_pattern");

/// Fixed (format): the journal channel of the module of the example.
const CHANNEL: &str = "test_pattern";

/// Setting default (journal.level.test_pattern): what the module says of the test pattern it
/// draws and shows, read in development; a shipped game keeps its warnings only.
pub const CHANNEL_LEVEL: JournalLevel = JournalLevel::Info;

/// Fixed (format): the command that opens the window of the example.
const CREATE_COMMAND: &str = "window.create";

/// Fixed (format): the format of the test pattern without a window, the one the test pattern is
/// written in.
const HEADLESS_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// Fixed (format): the name of the thread that draws the test pattern, off the image.
const DRAWER_THREAD: &str = "t3dd-test-pattern";

/// Fixed (structure): the load fingerprint of a module of this list, written by hand until the
/// generated list of a game takes the module of its own crate (lot `projet-module-du-jeu`).
const NO_FINGERPRINT: LoadFingerprint = LoadFingerprint {
    toolchain: [0; t3dd_module::FINGERPRINT_PART_BYTES],
    build_options: [0; t3dd_module::FINGERPRINT_PART_BYTES],
    api_catalog: [0; t3dd_module::FINGERPRINT_PART_BYTES],
};

/// Fixed (structure): on at the launch, in development and shipped alike.
const ALWAYS_ON: InitialState = InitialState {
    development: true,
    shipped: true,
};

/// The settings `test_pattern.*` of the module of the example.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "test_pattern.settings", version = 1, default)]
#[settings(domain = "test_pattern", group = none)]
pub struct TestPatternSettings {
    /// The width of the test pattern drawn without a window.
    #[reflect(range(1..=16_384), unit = "px")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: the size the test pattern of the engine is written at by p2-image-d-essai",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the test pattern is drawn once the module starts"))]
    pub headless_width: u32,

    /// The height of the test pattern drawn without a window.
    #[reflect(range(1..=16_384), unit = "px")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: the size the test pattern of the engine is written at by p2-image-d-essai",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the test pattern is drawn once the module starts"))]
    pub headless_height: u32,

    /// The longest wait of the thread of drawing for the card to reach the test pattern, or for
    /// its submission to leave.
    #[reflect(range(1..=60_000), unit = "ms")]
    #[setting(default = 5_000, machine = none,
              origin = "reasoning: the bound of each wait of p2-image-d-essai, under the default of gpu.wait.max_ms",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the thread of drawing reads it when it starts"))]
    pub wait_ms: u32,

    /// The pause of the thread of drawing between two looks at a submission queued behind a held
    /// token, or at background regions all busy.
    #[reflect(range(1..=1_000), unit = "ms")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: a millisecond, never a spin of a core, as p2-image-d-essai looks",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the thread of drawing reads it when it starts"))]
    pub look_pause_ms: u32,
}

/// The module of the example: it gives each output the test pattern.
#[derive(Debug)]
pub struct TestPatternModule;

/// The module of the example, as its list names it.
pub static TEST_PATTERN: TestPatternModule = TestPatternModule;

impl ModuleDefinition for TestPatternModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(TestPatternSettings::DECL);
        declared.journal_channel(CHANNEL, t3dd_module::channel_level!(CHANNEL_LEVEL));
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        let settings: TestPatternSettings = context.settings_or_default(TestPatternSettings::DECL);
        Ok(Box::new(Shower {
            settings,
            commands: context.shared_commands(),
            opener: context.opener().clone(),
            caller: None,
            window_asked: false,
            headless_ordered: false,
            outputs: Vec::new(),
            orders: Arc::new(Orders::default()),
            drawer: None,
        }))
    }
}

/// A test pattern drawn: its texture, its size and its format.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Drawn {
    image: TextureId,
    size: Extent,
    format: TextureFormat,
}

/// What the module asks of its thread of drawing.
enum Order {
    /// Draw the test pattern of `size` in `format` and give it to the output `shared` to show.
    Show {
        shared: Arc<OutputShared>,
        size: Extent,
        format: TextureFormat,
    },
    /// The window of the output `shared` closed: its test pattern is given back.
    Forget(Arc<OutputShared>),
    /// Draw the test pattern without a window, at `size`.
    Headless(Extent),
}

/// What the module and its thread of drawing share: the orders, the thread to wake.
#[derive(Default)]
struct Orders {
    /// The orders not taken yet: a lock taken at the point of service of the module and by its
    /// thread, never on an image.
    queue: Mutex<Vec<Order>>,
    /// The thread of drawing, set as it starts.
    thread: OnceLock<Thread>,
}

impl Orders {
    /// Posts `order` and wakes the thread of drawing.
    fn post(&self, order: Order) {
        self.queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(order);
        self.wake();
    }

    /// Wakes the thread of drawing, once it started.
    fn wake(&self) {
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }

    /// The orders posted since the last take.
    fn take(&self) -> Vec<Order> {
        core::mem::take(&mut *self.queue.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// One output the module gives the test pattern to: the size and the format it last ordered.
struct Followed {
    shared: Arc<OutputShared>,
    ordered: Option<(Extent, TextureFormat)>,
}

/// The module running: the window it opened, the outputs it follows, its thread of drawing.
struct Shower {
    settings: TestPatternSettings,
    commands: Arc<Registry>,
    opener: ModuleOpener,
    /// The source through which the module poses its commands, made at its first call.
    caller: Option<CallSource>,
    /// Whether the window of the example was asked.
    window_asked: bool,
    /// Whether the test pattern without a window was ordered.
    headless_ordered: bool,
    outputs: Vec<Followed>,
    orders: Arc<Orders>,
    drawer: Option<DedicatedThread>,
}

impl PreparedModule for Shower {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Shower {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let Some(device) = module_device(ctx.world) else {
            return;
        };
        if self.drawer.is_none() {
            self.drawer = self.start_drawer(device);
        }
        if t3dd_platform::window_client(ctx.world).is_some() {
            self.open_window();
            self.follow_outputs(ctx);
            // Until the output of its window is posed, the module looks again at the next lot:
            // a cause that passes.
            if self.outputs.is_empty() {
                self.opener.request_service();
            }
        } else if !self.headless_ordered {
            self.headless_ordered = true;
            self.orders.post(Order::Headless([
                self.settings.headless_width,
                self.settings.headless_height,
            ]));
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        // Never a wait: the thread asked to stop and woken gives back what it drew.
        if let Some(drawer) = &self.drawer {
            drawer.request_stop();
        }
        self.orders.wake();
    }
}

impl Shower {
    /// Starts the thread of drawing on the device `device`.
    fn start_drawer(&self, device: Weak<GpuDevice>) -> Option<DedicatedThread> {
        let orders = Arc::clone(&self.orders);
        let pace = Pace {
            wait: Duration::from_millis(u64::from(self.settings.wait_ms)),
            look: Duration::from_millis(u64::from(self.settings.look_pause_ms)),
        };
        match self.opener.spawn_dedicated(
            DedicatedSpec::sleeping_service(DRAWER_THREAD),
            Box::new(move |context| draw_orders(context, &orders, &device, pace)),
        ) {
            Ok(thread) => Some(thread),
            Err(error) => {
                t3dd_journal::journal!(
                    warn,
                    CHANNEL,
                    "the thread of drawing of the test pattern did not start: {}",
                    error.to_string()
                );
                None
            }
        }
    }

    /// Asks the window of the example once, by the command `window.create`, applied at the next
    /// boundary of the commands.
    fn open_window(&mut self) {
        if self.window_asked {
            return;
        }
        self.window_asked = true;
        if self.caller.is_none() {
            self.caller = self.commands.take_source_number().map(|number| {
                CallSource::new(
                    number,
                    CallOrigin::System,
                    Grants::NONE.grant(Effect::Control),
                    (AuthorKind::Person, 0),
                    false,
                )
            });
        }
        let Some(caller) = self.caller.as_mut() else {
            t3dd_journal::journal!(
                warn,
                CHANNEL,
                "no number of source is left for the module: the window is not opened"
            );
            return;
        };
        if let CallTicket::Ready(envelope) = self
            .commands
            .call(caller, CallRequest::json(CREATE_COMMAND, "{}"))
            && envelope.error.is_some()
        {
            t3dd_journal::journal!(
                warn,
                CHANNEL,
                "window.create was refused: {}",
                envelope.to_json(&self.commands)
            );
        }
    }

    /// Follows the outputs of `present`: a new one followed, one whose window closed let go,
    /// each given the test pattern at its size and in its format, drawn again when they change.
    fn follow_outputs(&mut self, ctx: &ServiceContext<'_>) {
        let Some(present) = t3dd_present::present_outputs(ctx.world) else {
            return;
        };
        let records = present.outputs();
        let orders = &self.orders;
        self.outputs.retain(|followed| {
            let kept = records
                .iter()
                .any(|record| Arc::ptr_eq(&record.shared, &followed.shared));
            if !kept {
                orders.post(Order::Forget(Arc::clone(&followed.shared)));
            }
            kept
        });
        for record in records.iter() {
            if !self
                .outputs
                .iter()
                .any(|followed| Arc::ptr_eq(&followed.shared, &record.shared))
            {
                // Asked again each time the output is published anew: no look at each lot.
                record.shared.follow_output(self.opener.service_requester());
                self.outputs.push(Followed {
                    shared: Arc::clone(&record.shared),
                    ordered: None,
                });
            }
        }
        for followed in &mut self.outputs {
            let (Some((_, size)), Some(format)) =
                (followed.shared.output(), followed.shared.output_format())
            else {
                continue;
            };
            if followed.ordered != Some((size, format)) {
                followed.ordered = Some((size, format));
                orders.post(Order::Show {
                    shared: Arc::clone(&followed.shared),
                    size,
                    format,
                });
            }
        }
    }
}

/// The bounds of the thread of drawing: the longest wait for the card, the pause between two
/// looks at a submission queued behind a held token or at busy background regions.
#[derive(Clone, Copy)]
struct Pace {
    wait: Duration,
    look: Duration,
}

/// The body of the thread of drawing: the orders taken as they come, the thread asleep between;
/// at its end, every test pattern it drew taken off its output and given back.
fn draw_orders(context: &DedicatedContext, orders: &Orders, device: &Weak<GpuDevice>, pace: Pace) {
    let _ = orders.thread.set(std::thread::current());
    let mut shown: Vec<(Arc<OutputShared>, Drawn)> = Vec::new();
    let mut retiring: Vec<TextureId> = Vec::new();
    let mut headless: Option<Drawn> = None;
    while !context.should_stop() {
        let taken = orders.take();
        if taken.is_empty() {
            std::thread::park();
            continue;
        }
        // The device for the orders taken alone: never held while the thread sleeps.
        let Some(device) = device.upgrade() else {
            break;
        };
        // A test pattern replaced at the last orders is given back now: a copy of an image that
        // read it just before it was replaced has recorded it since.
        for texture in retiring.drain(..) {
            give_back(&device, texture);
        }
        for order in taken {
            match order {
                Order::Show {
                    shared,
                    size,
                    format,
                } => {
                    let Some(drawn) = draw(&device, size, format, pace) else {
                        continue;
                    };
                    shared.show(Some((drawn.image, drawn.size, drawn.format)));
                    t3dd_journal::journal!(
                        info,
                        CHANNEL,
                        "the test pattern is shown on the window {}: {}x{}, {}",
                        shared.window().raw(),
                        size[0],
                        size[1],
                        format.as_str()
                    );
                    match shown
                        .iter_mut()
                        .find(|(held, _)| Arc::ptr_eq(held, &shared))
                    {
                        Some((_, held)) => retiring.push(core::mem::replace(held, drawn).image),
                        None => shown.push((shared, drawn)),
                    }
                }
                Order::Forget(shared) => {
                    shown.retain(|(held, drawn)| {
                        let gone = Arc::ptr_eq(held, &shared);
                        if gone {
                            retiring.push(drawn.image);
                        }
                        !gone
                    });
                }
                Order::Headless(size) if headless.is_none() => {
                    headless = draw(&device, size, HEADLESS_FORMAT, pace);
                    if headless.is_some() {
                        t3dd_journal::journal!(
                            info,
                            CHANNEL,
                            "the test pattern is drawn without a window: {}x{}, {}",
                            size[0],
                            size[1],
                            HEADLESS_FORMAT.as_str()
                        );
                    }
                }
                Order::Headless(_) => {}
            }
        }
    }
    let Some(device) = device.upgrade() else {
        return;
    };
    for (shared, drawn) in shown {
        shared.show(None);
        retiring.push(drawn.image);
    }
    retiring.extend(headless.map(|drawn| drawn.image));
    for texture in retiring {
        give_back(&device, texture);
    }
}

/// Gives `texture` back to `device`, said in the journal when it is refused.
fn give_back(device: &GpuDevice, texture: TextureId) {
    if let Err(error) = device.destroy(DeviceObject::Texture(texture)) {
        t3dd_journal::journal!(
            warn,
            CHANNEL,
            "a texture of the test pattern was not given back: {}",
            error.to_string()
        );
    }
}

/// The test pattern of `size` in `format` drawn on `device` and waited for, within `pace`:
/// `None`, said in the journal, when the size does not fit, the device refused, or the card did
/// not reach it; every background region busy, it is asked again after a pause.
fn draw(device: &GpuDevice, size: Extent, format: TextureFormat, pace: Pace) -> Option<Drawn> {
    let refused = |why: String| {
        t3dd_journal::journal!(warn, CHANNEL, "the test pattern is not drawn: {}", why);
    };
    let side = device.capabilities().profile().limits.max_texture_2d_side;
    let region = device.upload_ring().region_bytes();
    if let Err(why) = size_fits(size, side, region) {
        refused(why);
        return None;
    }
    let pattern = test_pattern_in(size, format);
    let deadline = Instant::now() + pace.wait;
    let PatternSubmitted {
        image,
        cleared,
        submitted,
    } = loop {
        match submit_test_pattern(device, &pattern, (size, format)) {
            Ok(Some(submitted)) => break submitted,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(pace.look),
            Ok(None) => {
                refused("every background region of the upload ring stayed busy".into());
                return None;
            }
            Err(error) => {
                refused(error.to_string());
                return None;
            }
        }
    };
    let reached = submitted_point(device, submitted, deadline, pace.look).and_then(|point| {
        device
            .wait_until(point, NanoDuration::from_duration(pace.wait))
            .map_err(|error| error.to_string())
    });
    give_back(device, cleared);
    match reached {
        Ok(()) => Some(Drawn {
            image,
            size,
            format,
        }),
        Err(why) => {
            give_back(device, image);
            refused(why);
            None
        }
    }
}

/// The value the submission `submitted` signals on its queue, once it left: a submission queued
/// behind a held token is looked at again after `look`, until `deadline`.
fn submitted_point(
    device: &GpuDevice,
    submitted: BackgroundSubmit,
    deadline: Instant,
    look: Duration,
) -> Result<TimelinePoint, String> {
    let ticket = match submitted {
        BackgroundSubmit::Submitted(point) => return Ok(point),
        BackgroundSubmit::Queued(ticket) => ticket,
    };
    loop {
        match device.background_state(ticket) {
            Ok(BackgroundState::Submitted(point)) => return Ok(point),
            Ok(BackgroundState::Pending) if Instant::now() < deadline => {
                std::thread::sleep(look);
            }
            Ok(BackgroundState::Pending) => return Err("the submission stayed queued".into()),
            Ok(BackgroundState::Lost) => return Err("the submission was lost".into()),
            Ok(BackgroundState::Refused(code)) => return Err(code.as_str().into()),
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// The module `gpu`, with the realization of the platform.
static GPU: PresentModule = PresentModule {
    name: t3dd_gpu::MODULE_NAME,
    extra_domains: &[],
    requires: &[],
    hosts: HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Tool]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: ALWAYS_ON,
    module: &t3dd_gpu_module::MODULE,
    reloadable: false,
    fingerprint: NO_FINGERPRINT,
};

/// The module `input`.
#[cfg(feature = "module-input")]
static INPUT: PresentModule = PresentModule {
    name: t3dd_input::MODULE_NAME,
    extra_domains: &[],
    requires: &[],
    hosts: HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Tool]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: ALWAYS_ON,
    module: &t3dd_input::MODULE,
    reloadable: false,
    fingerprint: NO_FINGERPRINT,
};

/// The module `window`, on winit.
#[cfg(feature = "module-window")]
static WINDOW: PresentModule = PresentModule {
    name: t3dd_platform::MODULE_NAME,
    extra_domains: &[],
    requires: &["input"],
    hosts: HostSet::of(&[HostKind::Game, HostKind::Editor]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: ALWAYS_ON,
    module: &t3dd_platform::MODULE,
    reloadable: false,
    fingerprint: NO_FINGERPRINT,
};

/// The module `present`.
#[cfg(feature = "module-present")]
static PRESENT_OUTPUTS: PresentModule = PresentModule {
    name: t3dd_present::MODULE_NAME,
    extra_domains: &[],
    requires: &["gpu"],
    hosts: HostSet::of(&[HostKind::Game, HostKind::Editor]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: ALWAYS_ON,
    module: &t3dd_present::MODULE,
    reloadable: false,
    fingerprint: NO_FINGERPRINT,
};

/// The module `link`, marked `test`: on in development, present and off in the output "test".
#[cfg(feature = "t3dd-test")]
static LINK: PresentModule = PresentModule {
    name: t3dd_link::MODULE_NAME,
    extra_domains: &[],
    requires: &[],
    hosts: HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Server]),
    switch_needs_admin: true,
    needs: &[],
    initial_state: InitialState {
        development: true,
        shipped: false,
    },
    module: &t3dd_link::MODULE,
    reloadable: false,
    fingerprint: NO_FINGERPRINT,
};

/// The module of the example, last: it reads the outputs of `present`.
static TEST_PATTERN_ENTRY: PresentModule = PresentModule {
    name: MODULE_NAME,
    extra_domains: &[],
    requires: &["gpu"],
    hosts: HostSet::of(&[HostKind::Game]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: ALWAYS_ON,
    module: &TEST_PATTERN,
    reloadable: false,
    fingerprint: NO_FINGERPRINT,
};

/// The modules of the example, in start order.
#[rustfmt::skip]
static MODULES: &[&PresentModule] = &[
    &GPU,
    #[cfg(feature = "module-input")]
    &INPUT,
    #[cfg(feature = "module-window")]
    &WINDOW,
    #[cfg(feature = "module-present")]
    &PRESENT_OUTPUTS,
    #[cfg(feature = "t3dd-test")]
    &LINK,
    &TEST_PATTERN_ENTRY,
];

/// The directory of the example: no module beyond those present.
static DIRECTORY: &[KnownModule] = &[];

/// Fixed (format): the build mark of the example, which names no build: its list is written by
/// hand.
const MARK: BuildMark = BuildMark("");

fn main() -> ExitCode {
    let builder =
        EngineBuilder::new(HostKind::Game, LAUNCH_PROFILE).modules(MODULES, DIRECTORY, MARK);
    let mut engine = match builder.start() {
        Ok(engine) => engine,
        Err(refused) => {
            eprintln!("{}", error_text(&refused));
            return ExitCode::FAILURE;
        }
    };
    if let Err(failed) = engine.run() {
        eprintln!("{}", error_text(&failed));
        let _report = engine.stop();
        return ExitCode::FAILURE;
    }
    engine.stop().exit_code()
}

#[cfg(all(test, feature = "module-window", feature = "module-present"))]
mod tests;
