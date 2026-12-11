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
//! `present` asks the service of the module each time one of its outputs is added, made anew or
//! let go, or published anew (`PresentShared::follow_outputs`): a window resized, or a surface
//! whose format changes, gets the pattern drawn again, without a look at each lot. There is no
//! camera.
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

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::Thread;
use std::time::Instant;

use p2_image_d_essai::{Extent, PatternSubmitted, size_fits, submit_test_pattern, test_pattern_in};
use t3dd_alloc::{AccountsFull, TrimReport, TrimScope};
use t3dd_base::{
    EngineError, ErrorCode, HasErrorCode, HostKind, HostProfile, HostSet, KnownModule, ModuleName,
    MonotonicClock, NanoDuration, Nanos,
};
use t3dd_collections::NameError;
#[cfg(feature = "module-window")]
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, CallTicket, Effect, Grants, Registry,
};
use t3dd_engine::{EngineBuilder, error_text};
use t3dd_gpu::codes as gpu_codes;
use t3dd_gpu::{
    BackgroundState, BackgroundSubmit, BackgroundTicket, DeviceObject, GpuDevice, GpuError,
    TextureFormat, TextureId, TimelinePoint, module_device,
};
use t3dd_journal::JournalLevel;
use t3dd_module::{
    BuildMark, InitialState, LoadFingerprint, ModuleDeclarations, ModuleDefinition, ModuleOpener,
    PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput,
    StopContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::Settings;
use t3dd_tasks::{DedicatedContext, DedicatedSpec, DedicatedThread};

t3dd_alloc::install_engine_allocator!(auto);

/// The outputs of `present`, with the module (`module-present`).
#[cfg(feature = "module-present")]
mod outputs {
    pub(crate) use t3dd_present::OutputShared as Output;

    /// The images the output rendered.
    pub(crate) fn rendered(output: &Output) -> u64 {
        t3dd_present::OutputCounters::read(&output.counters.rendered)
    }

    /// The number of the window of the output, as the journal says it.
    pub(crate) fn window_number(output: &Output) -> String {
        output.window().raw().to_string()
    }
}

/// No output without the module `present`: a type with no value, so that nothing of an output is
/// in the binary.
#[cfg(not(feature = "module-present"))]
mod outputs {
    use p2_image_d_essai::Extent;
    use t3dd_gpu::{TextureFormat, TextureId};

    /// An output, which never exists here.
    pub(crate) enum Output {}

    impl Output {
        /// Never called: no output exists.
        pub(crate) fn show(&self, _shown: Option<(TextureId, Extent, TextureFormat)>) {
            match *self {}
        }

        /// Never called: no output exists.
        pub(crate) fn alive(&self) -> bool {
            match *self {}
        }
    }

    /// Never called: no output exists.
    pub(crate) fn rendered(output: &Output) -> u64 {
        match *output {}
    }

    /// Never called: no output exists.
    pub(crate) fn window_number(output: &Output) -> String {
        match *output {}
    }
}

use outputs::Output;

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
#[cfg(feature = "module-window")]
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
struct TestPatternSettings {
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

    /// The longest wait of the thread of drawing: for the card to reach a test pattern, for its
    /// submission to leave, or for a test pattern to be read no more at the end of the thread;
    /// its longest sleep, the longest gap between two tries of a drawing that fails, and the gap
    /// between two looks of the module for `present` while it is absent.
    #[reflect(range(1..=60_000), unit = "ms")]
    #[setting(default = 5_000, machine = none,
              origin = "reasoning: the bound of each wait of p2-image-d-essai, under the default of gpu.wait.max_ms",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the thread of drawing reads it when it starts"))]
    pub wait_ms: u32,

    /// The slice of a wait of the thread of drawing, between two looks at a stop asked, at a
    /// submission queued behind a held token, or at background regions all busy; the first gap
    /// before a drawing that failed is tried again, and between two looks at a test pattern to
    /// give back.
    #[reflect(range(1..=1_000), unit = "ms")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: a millisecond, never a spin of a core, as p2-image-d-essai looks",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the thread of drawing reads it when it starts"))]
    pub look_pause_ms: u32,
}

/// The module of the example: it gives each output the test pattern.
#[derive(Debug)]
struct TestPatternModule;

/// The module of the example, as its list names it.
static TEST_PATTERN: TestPatternModule = TestPatternModule;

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
        Ok(Box::new(TestPatternRunning {
            settings,
            #[cfg(feature = "module-window")]
            commands: context.shared_commands(),
            opener: context.opener().clone(),
            #[cfg(feature = "module-window")]
            window: WindowAsk::NotYet,
            #[cfg(feature = "module-window")]
            views: Vec::new(),
            clock: context.clock(),
            #[cfg(feature = "module-present")]
            following: None,
            next_look: None,
            headless_ordered: false,
            #[cfg(feature = "module-present")]
            outputs: Vec::new(),
            orders: Arc::new(Orders::default()),
            drawer: None,
        }))
    }
}

/// A test pattern to draw: the output it is given to (`None` without a window), its size and its
/// format; and, once a drawing of it failed, its texels made once, when it is tried again, and
/// how long the thread waits before the next try.
struct Wanted {
    shared: Option<Arc<Output>>,
    size: Extent,
    format: TextureFormat,
    retry: Option<Retry>,
}

/// What a drawing that failed keeps for its next try.
struct Retry {
    /// The texels of the test pattern, made once.
    pattern: Vec<u8>,
    /// When it is tried again.
    at: Instant,
    /// The wait before the try after it, doubled each time up to `test_pattern.wait_ms`.
    backoff: Duration,
    /// The kind of the last failure said in the journal: a new kind is said again.
    said: Option<ReasonKind>,
}

impl Wanted {
    /// Whether it is for the same output as `other`, or both without a window.
    fn same_output(&self, other: &Self) -> bool {
        same_output(&self.shared, &other.shared)
    }

    /// Whether it is for the output `shared`.
    fn is_for(&self, shared: &Arc<Output>) -> bool {
        is_output(&self.shared, shared)
    }
}

/// Whether `one` and `two` are the same output, or both without a window.
fn same_output(one: &Option<Arc<Output>>, two: &Option<Arc<Output>>) -> bool {
    match (one, two) {
        (Some(one), Some(two)) => Arc::ptr_eq(one, two),
        (None, None) => true,
        _ => false,
    }
}

/// Whether `held` is the output `shared`.
fn is_output(held: &Option<Arc<Output>>, shared: &Arc<Output>) -> bool {
    held.as_ref().is_some_and(|held| Arc::ptr_eq(held, shared))
}

/// The orders not taken yet, bounded by the outputs: at most one drawing per output (a later
/// one replaces it), and each output let go once.
#[derive(Default)]
struct Pending {
    draws: Vec<Wanted>,
    forgets: Vec<Arc<Output>>,
}

/// The orders not taken yet and the generation of the thread that takes them, under one lock: a
/// thread asked to stop never takes an order meant for the one after it.
#[derive(Default)]
struct Queue {
    pending: Pending,
    /// The generation of the thread that takes the orders: one asked to stop never takes more.
    generation: u64,
}

/// What the module and its thread of drawing share: the orders, the thread to wake.
#[derive(Default)]
struct Orders {
    /// A lock taken at the point of service of the module and by its thread, never on an image.
    queue: Mutex<Queue>,
    /// The thread of drawing that takes the orders now, set as it starts: a thread started
    /// after a device changed takes the place of the one before.
    thread: Mutex<Option<Thread>>,
    /// Whether the module stops: its thread then takes the test patterns off their outputs.
    module_stops: AtomicBool,
}

impl Orders {
    /// The pending orders and their generation, locked.
    fn lock(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Orders `wanted`, in place of the drawing of the same output not taken yet.
    fn draw(&self, wanted: Wanted) {
        {
            let pending = &mut self.lock().pending;
            pending.draws.retain(|older| !older.same_output(&wanted));
            pending.draws.push(wanted);
        }
        self.wake();
    }

    /// Lets the output `shared` go: its drawing not taken yet is dropped.
    #[cfg(feature = "module-present")]
    fn forget(&self, shared: Arc<Output>) {
        {
            let pending = &mut self.lock().pending;
            pending.draws.retain(|older| !older.is_for(&shared));
            pending.forgets.push(shared);
        }
        self.wake();
    }

    /// Wakes the thread of drawing, once one started.
    fn wake(&self) {
        if let Some(thread) = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            thread.unpark();
        }
    }

    /// The orders for the thread of `generation`: none once a later thread took its place.
    fn take(&self, generation: u64) -> Pending {
        let mut queue = self.lock();
        if queue.generation != generation {
            return Pending::default();
        }
        core::mem::take(&mut queue.pending)
    }

    /// Raises the generation of the orders: the thread of drawing of the new generation alone
    /// takes them from now on.
    fn next_generation(&self) -> u64 {
        let mut queue = self.lock();
        queue.generation += 1;
        queue.generation
    }

    /// Names the calling thread as the one to wake, when it is still of `generation`: read under
    /// the lock of the orders.
    /// Whether it was: a thread of a generation before takes no order and ends at once.
    fn enlist(&self, generation: u64) -> bool {
        let queue = self.lock();
        let current = queue.generation == generation;
        if current {
            *self.thread.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(std::thread::current());
        }
        current
    }
}

/// One output the module gives the test pattern to: the size and the format it last ordered.
#[cfg(feature = "module-present")]
struct Followed {
    shared: Arc<Output>,
    ordered: Option<(Extent, TextureFormat)>,
}

/// Where the window of the example is.
#[cfg(feature = "module-window")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WindowAsk {
    /// Not asked yet.
    NotYet,
    /// `window.create` posed, its answer not seen yet: the module looks at the next lot.
    Posed,
    /// Asked, and its answer seen.
    Done,
}

/// The module running: the window it opened, the outputs it follows, its thread of drawing.
struct TestPatternRunning {
    settings: TestPatternSettings,
    #[cfg(feature = "module-window")]
    commands: Arc<Registry>,
    opener: ModuleOpener,
    #[cfg(feature = "module-window")]
    window: WindowAsk,
    /// The windows read while the answer of `window.create` is looked for: kept, so that no look
    /// allocates once it grew.
    #[cfg(feature = "module-window")]
    views: Vec<t3dd_platform::WindowView>,
    /// The clock of the engine, which a look at the module `present` is due on.
    clock: MonotonicClock,
    /// The outputs of `present` the module follows, in the life of `present` it asked to be told
    /// in; another life (`present` switched off and on, or reloaded) is followed anew.
    #[cfg(feature = "module-present")]
    following: Option<Arc<t3dd_present::PresentShared>>,
    /// Until `present` is found — no device, no window, or `present` absent or off —, when the
    /// module looks again: after `test_pattern.wait_ms`, never at each lot.
    next_look: Option<Nanos>,
    /// Whether the test pattern without a window was ordered to the thread that draws now.
    headless_ordered: bool,
    #[cfg(feature = "module-present")]
    outputs: Vec<Followed>,
    orders: Arc<Orders>,
    /// The thread of drawing, and the device it draws on.
    drawer: Option<(DedicatedThread, Weak<GpuDevice>)>,
}

impl PreparedModule for TestPatternRunning {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for TestPatternRunning {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        #[cfg(all(test, feature = "module-window", feature = "module-present"))]
        tests::SERVES.fetch_add(1, Ordering::Relaxed);
        // Looked at again after the longest wait, never at each lot, until `present` is found:
        // without a device, without a window, or without `present`.
        let wait = NanoDuration::from_millis(u64::from(self.settings.wait_ms));
        self.next_look = Some(self.clock.now().saturating_add(wait));
        let Some(device) = module_device(ctx.world) else {
            return;
        };
        self.follow_device(device);
        #[cfg(feature = "module-window")]
        let windowed = match t3dd_platform::window_client(ctx.world) {
            Some(client) => {
                self.open_window(&client);
                true
            }
            None => false,
        };
        #[cfg(not(feature = "module-window"))]
        let windowed = false;
        if windowed {
            #[cfg(feature = "module-present")]
            self.follow_present(ctx);
        } else if !self.headless_ordered {
            self.headless_ordered = true;
            self.orders.draw(Wanted {
                shared: None,
                size: [self.settings.headless_width, self.settings.headless_height],
                format: HEADLESS_FORMAT,
                retry: None,
            });
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        self.next_look
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        // Never a wait: the thread asked to stop and woken takes the test patterns off their
        // outputs and gives back what it drew.
        self.orders.module_stops.store(true, Ordering::Release);
        if let Some((drawer, _)) = &self.drawer {
            drawer.request_stop();
        }
        self.orders.wake();
    }
}

impl TestPatternRunning {
    /// Follows the outputs of `present` in `ctx`, in its life of now; `present` absent, off or
    /// stopped, its outputs forgotten.
    #[cfg(feature = "module-present")]
    fn follow_present(&mut self, ctx: &ServiceContext<'_>) {
        match t3dd_present::present_outputs(ctx.world) {
            Some(present) => {
                self.next_look = None;
                if !self
                    .following
                    .as_ref()
                    .is_some_and(|held| Arc::ptr_eq(held, &present))
                {
                    // Asked by `present` each time an output is added, made anew or let go, each
                    // time one is published anew, and as it stops: no look at each lot.
                    present.follow_outputs(self.opener.service_requester());
                    self.following = Some(Arc::clone(&present));
                }
                self.follow_outputs(&present);
            }
            None => {
                // `present` absent, off or stopped: its outputs are gone, their test patterns
                // given back; looked at again as set above.
                self.following = None;
                for followed in self.outputs.drain(..) {
                    self.orders.forget(followed.shared);
                }
            }
        }
    }
    /// Follows the device of the module `gpu`: a thread of drawing started on it, or started
    /// again when the one before ended or drew on another device; every test pattern is then
    /// ordered again.
    fn follow_device(&mut self, device: Weak<GpuDevice>) {
        let alive = self
            .drawer
            .as_ref()
            .is_some_and(|(thread, on)| !thread.is_finished() && Weak::ptr_eq(on, &device));
        if alive {
            return;
        }
        if let Some((before, _)) = self.drawer.take() {
            before.request_stop();
        }
        let generation = self.orders.next_generation();
        self.orders.wake();
        #[cfg(feature = "module-present")]
        for followed in &mut self.outputs {
            followed.ordered = None;
        }
        self.headless_ordered = false;
        let orders = Arc::clone(&self.orders);
        let pace = Pace {
            wait: Duration::from_millis(u64::from(self.settings.wait_ms)),
            look: Duration::from_millis(u64::from(self.settings.look_pause_ms)),
        };
        let on = device.clone();
        match self.opener.spawn_dedicated(
            DedicatedSpec::sleeping_service(DRAWER_THREAD),
            Box::new(move |context| {
                Drawer {
                    context,
                    orders: &orders,
                    device: &on,
                    pace,
                    generation,
                }
                .run();
            }),
        ) {
            Ok(thread) => self.drawer = Some((thread, device)),
            Err(error) => t3dd_journal::journal!(
                warn,
                CHANNEL,
                "the thread of drawing of the test pattern did not start: {}",
                error.to_string()
            ),
        }
    }

    /// Asks the window of the example once, by the command `window.create`, applied at the
    /// boundary of the commands; then reads its answer: a window asked, or a refusal said in
    /// the journal.
    #[cfg(feature = "module-window")]
    fn open_window(&mut self, client: &t3dd_platform::WindowClient) {
        match self.window {
            WindowAsk::Done => {}
            WindowAsk::Posed => {
                // A window the loop was writing as it was read is a window asked or open too.
                let skipped = client.windows(&mut self.views);
                if !self.views.is_empty() || skipped > 0 {
                    self.window = WindowAsk::Done;
                } else if self.commands.global_work() {
                    // Not applied yet: looked at again at the next lot, a cause that passes.
                    self.opener.request_service();
                } else {
                    // Applied, and no window asked nor open, none skipped: refused at its boundary.
                    self.window = WindowAsk::Done;
                    t3dd_journal::journal!(
                        warn,
                        CHANNEL,
                        "window.create was refused at its boundary: no window is asked nor open (window.status says why)"
                    );
                }
            }
            WindowAsk::NotYet => {
                self.window = WindowAsk::Done;
                let Some(mut caller) = self.commands.take_source_number().map(|number| {
                    CallSource::new(
                        number,
                        CallOrigin::System,
                        Grants::NONE.grant(Effect::Control),
                        (AuthorKind::Person, 0),
                        false,
                    )
                }) else {
                    t3dd_journal::journal!(
                        warn,
                        CHANNEL,
                        "no number of source is left for the module: the window is not opened"
                    );
                    return;
                };
                match self
                    .commands
                    .call(&mut caller, CallRequest::json(CREATE_COMMAND, "{}"))
                {
                    CallTicket::Ready(envelope) => {
                        if envelope.error.is_some() {
                            t3dd_journal::journal!(
                                warn,
                                CHANNEL,
                                "window.create was refused: {}",
                                envelope.to_json(&self.commands)
                            );
                        }
                    }
                    CallTicket::Queued(_) => {
                        self.window = WindowAsk::Posed;
                        self.opener.request_service();
                    }
                }
            }
        }
    }

    /// Follows the outputs of `present`: a new one followed, one let go or made anew forgotten,
    /// each given the test pattern at its size and in its format, drawn again when they change.
    #[cfg(feature = "module-present")]
    fn follow_outputs(&mut self, present: &t3dd_present::PresentShared) {
        let records = present.outputs();
        let orders = &self.orders;
        self.outputs.retain(|followed| {
            let kept = records
                .iter()
                .any(|record| Arc::ptr_eq(&record.shared, &followed.shared));
            if !kept {
                orders.forget(Arc::clone(&followed.shared));
            }
            kept
        });
        for record in records.iter() {
            if !self
                .outputs
                .iter()
                .any(|followed| Arc::ptr_eq(&followed.shared, &record.shared))
            {
                self.outputs.push(Followed {
                    shared: Arc::clone(&record.shared),
                    ordered: None,
                });
            }
        }
        drop(records);
        for followed in &mut self.outputs {
            let (Some((_, size)), Some(format)) =
                (followed.shared.output(), followed.shared.output_format())
            else {
                continue;
            };
            if followed.ordered != Some((size, format)) {
                // The thread of drawing tries a drawing that fails again, itself.
                followed.ordered = Some((size, format));
                orders.draw(Wanted {
                    shared: Some(Arc::clone(&followed.shared)),
                    size,
                    format,
                    retry: None,
                });
            }
        }
    }
}

/// The bounds of the thread of drawing: the longest wait for the card and the longest sleep of
/// the thread (`test_pattern.wait_ms`), and the slice of a wait, between two looks at a stop
/// asked (`test_pattern.look_pause_ms`).
#[derive(Clone, Copy)]
struct Pace {
    wait: Duration,
    look: Duration,
}

impl Pace {
    /// `wait` doubled, never past the longest wait.
    fn grown(self, wait: Duration) -> Duration {
        (wait * BACKOFF_GROWTH).min(self.wait)
    }
}

/// A test pattern no longer shown, given back once its output launched an image since it was
/// replaced: the copy that may have read it is recorded by then, and the retirement of the card
/// waits for its submission.
struct Retiring {
    texture: TextureId,
    shared: Option<Arc<Output>>,
    rendered_at: u64,
}

impl Retiring {
    /// `texture`, replaced on `shared` now: given back once `shared` rendered an image since.
    fn new(texture: TextureId, shared: Option<Arc<Output>>) -> Self {
        let rendered_at = shared
            .as_ref()
            .map_or(0, |shared| outputs::rendered(shared));
        Self {
            texture,
            shared,
            rendered_at,
        }
    }

    /// Whether no copy of its output can read it any more.
    fn unread(&self) -> bool {
        self.shared
            .as_ref()
            .is_none_or(|shared| outputs::rendered(shared) > self.rendered_at || !shared.alive())
    }
}

/// A drawing whose submission stayed queued behind a held token past its wait: its textures are
/// kept until the card says what became of it.
struct Stranded {
    textures: [TextureId; DRAWN_TEXTURES],
    ticket: BackgroundTicket,
    /// The output it is for, which is not drawn again until it resolves.
    shared: Option<Arc<Output>>,
}

/// Fixed (math): how much a backoff grows each time, up to `test_pattern.wait_ms`: doubled.
const BACKOFF_GROWTH: u32 = 2;

/// Fixed (structure): the refusals of the card no retry passes — a use, a description, a bound, a
/// device, a backend, a handle, a queue or a thread that is wrong, or a setting, a name or an
/// account refused (amendment 25 line 10). Every other refusal, and every failure that is not a
/// refusal of the card, is tried again with its backoff.
const REFUSED_FOR_GOOD: [ErrorCode; 16] = [
    gpu_codes::USAGE_MISMATCH,
    gpu_codes::INVALID_DESCRIPTION,
    gpu_codes::OUT_OF_BOUNDS,
    gpu_codes::WRONG_DEVICE,
    gpu_codes::BACKEND_ABSENT,
    gpu_codes::STALE_HANDLE,
    gpu_codes::ALREADY_RETIRING,
    gpu_codes::USE_AFTER_DESTROY,
    gpu_codes::UNKNOWN_QUEUE,
    gpu_codes::WAIT_NOT_SUBMITTED,
    gpu_codes::WAIT_IN_FRAME,
    gpu_codes::BACKGROUND_IN_FRAME,
    gpu_codes::NOT_MAIN_THREAD,
    gpu_codes::SETTING_OUT_OF_RANGE,
    gpu_codes::NAME_REFUSED,
    gpu_codes::ACCOUNT_REFUSED,
];

/// How a drawing failed: tried again, or refused for good.
enum Failure {
    /// Tried again after its backoff, why.
    Passes(Reason),
    /// Refused for good, why: never tried again.
    Final(String),
    /// The device closed, as when the module `gpu` opens another: the thread of the next device
    /// draws it, nothing to warn of.
    Closed,
}

/// Why a drawing failed this time: what tells one reason from another (the code of a refusal of
/// the card, or the kind of a failure that is not one), and what the journal says of it.
struct Reason {
    kind: ReasonKind,
    why: String,
}

/// What tells one reason of a failure from another: the journal says a reason again only when it
/// changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ReasonKind {
    /// A refusal of the card, by its code.
    Card(ErrorCode),
    /// Every background region of the upload ring stayed busy.
    RegionsBusy,
    /// The submission stayed queued behind a held token.
    Queued,
    /// The card did not reach the test pattern in time.
    Late,
    /// A failure that is neither a refusal of the card nor a name or an account refused.
    Other,
}

impl Failure {
    /// The failure of the refusal `code`, said by `why`.
    fn of_code(code: ErrorCode, why: String) -> Self {
        if REFUSED_FOR_GOOD.contains(&code) {
            Self::Final(why)
        } else {
            Self::passes(ReasonKind::Card(code), why)
        }
    }

    /// A failure of `kind` tried again, said by `why`.
    fn passes(kind: ReasonKind, why: String) -> Self {
        Self::Passes(Reason { kind, why })
    }

    /// The failure of `error`.
    fn of(error: &GpuError) -> Self {
        Self::of_code(error.code(), error.to_string())
    }
}

/// Fixed (structure): the textures of a drawing, its image and its cleared part.
const DRAWN_TEXTURES: usize = 2;

/// What a drawing gives.
enum Drawing {
    /// The image, the card past it.
    Done(TextureId),
    /// Refused for good (a size the device does not take, a refusal no retry can pass): never
    /// tried again.
    Refused,
    /// Failed this time, why: tried again after its backoff, said in the journal the first time
    /// and when the reason changes.
    Again(Reason),
}

/// The thread of drawing: the orders taken as they come, the thread asleep between, never
/// longer than the longest wait; the device held for one step at a time, never across a wait.
struct Drawer<'a> {
    context: &'a DedicatedContext,
    orders: &'a Orders,
    device: &'a Weak<GpuDevice>,
    pace: Pace,
    generation: u64,
}

impl Drawer<'_> {
    /// The body of the thread: at its end, the test patterns taken off their outputs when the
    /// module stops, and every texture given back once nothing reads it.
    fn run(&self) {
        if !self.orders.enlist(self.generation) {
            return;
        }
        let mut shown: Vec<(Option<Arc<Output>>, TextureId)> = Vec::new();
        let mut retiring: Vec<Retiring> = Vec::new();
        let mut stranded: Vec<Stranded> = Vec::new();
        let mut again: Vec<Wanted> = Vec::new();
        // The sleep between two looks at what waits to be given back.
        let mut idle = self.pace.look;
        while !self.context.should_stop() {
            let Pending { draws, forgets } = self.orders.take(self.generation);
            for shared in forgets {
                shown.retain(|(held, texture)| {
                    let gone = is_output(held, &shared);
                    if gone {
                        retiring.push(Retiring::new(*texture, Some(Arc::clone(&shared))));
                    }
                    !gone
                });
                again.retain(|wanted| !wanted.is_for(&shared));
            }
            // A drawing ordered again replaces the one to try again.
            again.retain(|wanted| !draws.iter().any(|newer| newer.same_output(wanted)));
            again.extend(draws);
            let now = Instant::now();
            for mut wanted in core::mem::take(&mut again) {
                // Not before its time, nor while a submission for its output still waits.
                if wanted.retry.as_ref().is_some_and(|retry| retry.at > now)
                    || stranded
                        .iter()
                        .any(|held| same_output(&held.shared, &wanted.shared))
                {
                    again.push(wanted);
                    continue;
                }
                match self.draw(&mut wanted, &mut stranded) {
                    Drawing::Done(image) => self.show(&wanted, image, &mut shown, &mut retiring),
                    Drawing::Refused => {}
                    Drawing::Again(reason) => {
                        self.back_off(&mut wanted, reason);
                        again.push(wanted);
                    }
                }
            }
            let gave_back = self.give_back_unread(&mut retiring) | self.resolve(&mut stranded);
            // Asleep until an order, a stop, a drawing to try again, or a look at what waits to
            // be given back: soon after a texture was given back, then less and less often while
            // nothing moves (a window hidden renders no image), never longer than the longest
            // wait.
            if gave_back {
                idle = self.pace.look;
            }
            let waits = !(retiring.is_empty() && stranded.is_empty());
            let mut sleep = if waits { idle } else { self.pace.wait };
            // A drawing whose output waits for a queued submission is looked at with that
            // submission, at the pace of `idle`, never sooner: counting its try, already due,
            // would turn the thread without rest while the token is held.
            if let Some(next) = again
                .iter()
                .filter(|wanted| {
                    !stranded
                        .iter()
                        .any(|held| same_output(&held.shared, &wanted.shared))
                })
                .filter_map(|wanted| wanted.retry.as_ref())
                .map(|retry| retry.at)
                .min()
            {
                sleep = sleep.min(next.saturating_duration_since(Instant::now()));
            }
            let asleep = Instant::now();
            std::thread::park_timeout(sleep);
            // Grown only after a sleep to its end: an order or a stop that woke the thread is no
            // sign that nothing moves.
            if waits && asleep.elapsed() >= sleep {
                idle = self.pace.grown(idle);
            }
        }
        self.end(shown, retiring, stranded);
    }

    /// Gives the image `image` of `wanted` to its output, the one before given back once nothing
    /// reads it; without a window, keeps it.
    fn show(
        &self,
        wanted: &Wanted,
        image: TextureId,
        shown: &mut Vec<(Option<Arc<Output>>, TextureId)>,
        retiring: &mut Vec<Retiring>,
    ) {
        let [width, height] = wanted.size;
        match &wanted.shared {
            Some(shared) => {
                shared.show(Some((image, wanted.size, wanted.format)));
                t3dd_journal::journal!(
                    info,
                    CHANNEL,
                    "the test pattern is shown on the window {}: {}x{}, {}",
                    outputs::window_number(shared),
                    width,
                    height,
                    wanted.format.as_str()
                );
            }
            None => t3dd_journal::journal!(
                info,
                CHANNEL,
                "the test pattern is drawn without a window: {}x{}, {}",
                width,
                height,
                wanted.format.as_str()
            ),
        }
        let at = shown
            .iter()
            .position(|(held, _)| same_output(held, &wanted.shared));
        let before = match at {
            Some(at) => Some(core::mem::replace(&mut shown[at].1, image)),
            None => {
                shown.push((wanted.shared.clone(), image));
                None
            }
        };
        if let Some(texture) = before {
            retiring.push(Retiring::new(texture, wanted.shared.clone()));
        }
    }

    /// The device for one step: `None` once it is closed.
    fn device(&self) -> Option<Arc<GpuDevice>> {
        self.device.upgrade()
    }

    /// Whether the thread is asked to stop, or `deadline` passed.
    fn over(&self, deadline: Instant) -> bool {
        self.context.should_stop() || Instant::now() >= deadline
    }

    /// Sets the next try of `wanted`, failed for `why`: after its backoff, doubled each time up to
    /// `test_pattern.wait_ms`; said in the journal at its first failure, and again when the
    /// reason changes.
    fn back_off(&self, wanted: &mut Wanted, reason: Reason) {
        let Some(retry) = wanted.retry.as_mut() else {
            return;
        };
        if retry.said != Some(reason.kind) {
            t3dd_journal::journal!(
                warn,
                CHANNEL,
                "the test pattern is not drawn yet, tried again up to every test_pattern.wait_ms: {}",
                reason.why
            );
            retry.said = Some(reason.kind);
        }
        retry.backoff = if retry.backoff.is_zero() {
            self.pace.look
        } else {
            self.pace.grown(retry.backoff)
        };
        retry.at = Instant::now() + retry.backoff;
    }

    /// The test pattern of `wanted` drawn and waited for, within `test_pattern.wait_ms`: the
    /// wait sliced, the stop read between two slices, the device let go between them; its texels
    /// made once and kept by `wanted` for a try after a failure. A submission still queued at the
    /// end is kept in `stranded` with its textures.
    fn draw(&self, wanted: &mut Wanted, stranded: &mut Vec<Stranded>) -> Drawing {
        let (size, format) = (wanted.size, wanted.format);
        let Some((side, region)) = self.device().map(|device| {
            (
                device.capabilities().profile().limits.max_texture_2d_side,
                device.upload_ring().region_bytes(),
            )
        }) else {
            return self.failed(Failure::Closed);
        };
        if let Err(why) = size_fits(size, side, region) {
            return self.failed(Failure::Final(why));
        }
        let retry = wanted.retry.get_or_insert_with(|| Retry {
            pattern: test_pattern_in(size, format),
            at: Instant::now(),
            backoff: Duration::ZERO,
            said: None,
        });
        let pattern = &retry.pattern;
        let deadline = Instant::now() + self.pace.wait;
        let made = loop {
            let Some(device) = self.device() else {
                return self.failed(Failure::Closed);
            };
            match submit_test_pattern(&device, pattern, (size, format)) {
                Ok(Some(made)) => break made,
                Ok(None) => {}
                Err(error) => {
                    let failure = if let Some(refusal) = error.downcast_ref::<GpuError>() {
                        Failure::of(refusal)
                    } else if error.is::<AccountsFull>() || error.is::<NameError>() {
                        // Every account or every name of the process taken: no retry passes.
                        Failure::Final(error.to_string())
                    } else {
                        Failure::passes(ReasonKind::Other, error.to_string())
                    };
                    return self.failed(failure);
                }
            }
            drop(device);
            if self.over(deadline) {
                return Drawing::Again(Reason {
                    kind: ReasonKind::RegionsBusy,
                    why: "every background region of the upload ring stayed busy".into(),
                });
            }
            std::thread::sleep(self.pace.look);
        };
        let PatternSubmitted {
            image,
            cleared,
            submitted,
        } = made;
        let point = match submitted {
            BackgroundSubmit::Submitted(point) => point,
            BackgroundSubmit::Queued(ticket) => match self.left(ticket, deadline) {
                Ok(point) => point,
                Err(None) => {
                    // Still queued: kept until the card says what became of it, its output not
                    // drawn again until then.
                    stranded.push(Stranded {
                        textures: [image, cleared],
                        ticket,
                        shared: wanted.shared.clone(),
                    });
                    return Drawing::Again(Reason {
                        kind: ReasonKind::Queued,
                        why: "the submission stayed queued".into(),
                    });
                }
                Err(Some(failure)) => {
                    self.give_back_all(&[image, cleared]);
                    return self.failed(failure);
                }
            },
        };
        let reached = self.reached(point, deadline);
        // Submitted: its textures are given back to a retirement that waits for the card.
        self.give_back_all(&[cleared]);
        match reached {
            Ok(()) => Drawing::Done(image),
            Err(failure) => {
                self.give_back_all(&[image]);
                self.failed(failure)
            }
        }
    }

    /// What `failure` makes of a drawing: tried again, or refused for good and said.
    fn failed(&self, failure: Failure) -> Drawing {
        match failure {
            Failure::Passes(reason) => Drawing::Again(reason),
            Failure::Final(why) => {
                t3dd_journal::journal!(warn, CHANNEL, "the test pattern is not drawn: {}", why);
                Drawing::Refused
            }
            Failure::Closed => {
                t3dd_journal::journal!(
                    info,
                    CHANNEL,
                    "the device closed: the thread of the next device draws the test pattern"
                );
                Drawing::Refused
            }
        }
    }

    /// The value the queued submission `ticket` signals once it left, looked at once per slice
    /// until `deadline`; `Err(None)` while it is still queued, `Err(Some(failure))` when it was
    /// thrown with a device lost, refused, or its device closed.
    fn left(
        &self,
        ticket: BackgroundTicket,
        deadline: Instant,
    ) -> Result<TimelinePoint, Option<Failure>> {
        loop {
            let state = self.device().map(|device| device.background_state(ticket));
            match state {
                Some(Ok(BackgroundState::Submitted(point))) => return Ok(point),
                Some(Ok(BackgroundState::Pending)) => {}
                Some(Ok(BackgroundState::Lost)) => {
                    return Err(Some(Failure::Final(
                        "the submission was thrown with its device".into(),
                    )));
                }
                Some(Ok(BackgroundState::Refused(code))) => {
                    return Err(Some(Failure::of_code(code, code.as_str().into())));
                }
                Some(Err(error)) => return Err(Some(Failure::of(&error))),
                None => return Err(Some(Failure::Closed)),
            }
            if self.over(deadline) {
                return Err(None);
            }
            std::thread::sleep(self.pace.look);
        }
    }

    /// Waits for the card to reach `point`, one slice at a time, each at most what is left until
    /// `deadline`, the device let go between two.
    fn reached(&self, point: TimelinePoint, deadline: Instant) -> Result<(), Failure> {
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let slice = NanoDuration::from_duration(self.pace.look.min(left));
            let Some(device) = self.device() else {
                return Err(Failure::Closed);
            };
            match device.wait_until(point, slice) {
                Ok(()) => return Ok(()),
                Err(GpuError::WaitTimedOut { .. }) => {}
                Err(error) => return Err(Failure::of(&error)),
            }
            drop(device);
            if self.over(deadline) {
                return Err(Failure::passes(
                    ReasonKind::Late,
                    "the card did not reach the test pattern in test_pattern.wait_ms".into(),
                ));
            }
        }
    }

    /// Gives `textures` back to the device, when it is still open.
    fn give_back_all(&self, textures: &[TextureId]) {
        if let Some(device) = self.device() {
            for texture in textures {
                give_back(&device, *texture);
            }
        }
    }

    /// Gives back the test patterns no copy reads any more: whether one was.
    fn give_back_unread(&self, retiring: &mut Vec<Retiring>) -> bool {
        let before = retiring.len();
        retiring.retain(|old| {
            let unread = old.unread();
            if unread {
                self.give_back_all(&[old.texture]);
            }
            !unread
        });
        retiring.len() != before
    }

    /// Gives back the textures of the queued submissions the card says submitted, lost or
    /// refused: whether one was.
    fn resolve(&self, stranded: &mut Vec<Stranded>) -> bool {
        let Some(device) = self.device() else {
            let some = !stranded.is_empty();
            stranded.clear();
            return some;
        };
        let before = stranded.len();
        stranded.retain(|held| {
            let pending = matches!(
                device.background_state(held.ticket),
                Ok(BackgroundState::Pending)
            );
            if !pending {
                for texture in held.textures {
                    give_back(&device, texture);
                }
            }
            pending
        });
        stranded.len() != before
    }

    /// The end of the thread: the test patterns taken off their outputs when the module stops
    /// (a thread stopped for another device leaves them to the one after it), every texture given
    /// back once nothing reads it, within the longest wait; past it, given back all the same,
    /// said.
    fn end(
        &self,
        shown: Vec<(Option<Arc<Output>>, TextureId)>,
        mut retiring: Vec<Retiring>,
        mut stranded: Vec<Stranded>,
    ) {
        let stops = self.orders.module_stops.load(Ordering::Acquire);
        for (shared, texture) in shown {
            // Taken off its output when the module stops: nothing shows it from now on, so no
            // copy to come reads it, and it is given back at once. A thread stopped for another
            // device keeps it with its output, given back once no copy reads it or its output has
            // no thread, within the longest wait below.
            let kept = match shared {
                Some(shared) if stops => {
                    shared.show(None);
                    None
                }
                kept => kept,
            };
            retiring.push(Retiring::new(texture, kept));
        }
        let deadline = Instant::now() + self.pace.wait;
        loop {
            self.give_back_unread(&mut retiring);
            self.resolve(&mut stranded);
            if retiring.is_empty() && stranded.is_empty() {
                return;
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(self.pace.look);
        }
        t3dd_journal::journal!(
            warn,
            CHANNEL,
            "{} textures of the test pattern given back at the end of the thread while a copy or a submission may still read them",
            retiring.len() + stranded.len() * DRAWN_TEXTURES
        );
        let textures: Vec<TextureId> = retiring
            .iter()
            .map(|old| old.texture)
            .chain(stranded.iter().flat_map(|held| held.textures))
            .collect();
        self.give_back_all(&textures);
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
static PRESENT: PresentModule = PresentModule {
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
    &PRESENT,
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
